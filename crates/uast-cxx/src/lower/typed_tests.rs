//! What [`ProgramLowering::describe`] states of a class's members.
use super::body::THIS;
use super::pending::Pending;
use super::pending_kind::PendingKind;
use super::program_lowering::ProgramLowering;
use crate::sema::{EntityId, Sema};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use uast_core::Span;
use uast_preprocessor::{Config, Files, preprocess};
use uast_semantic::{Function, MemberRole, Parameter, ValueType};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

/// The checked program of `source`.
fn sema(source: &str) -> Sema {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    Sema::new(crate::parse(
        &preprocess(Path::new("main.cc"), &config, &mut files).unwrap(),
    ))
}

/// Describes the method `get` of `S` `count` times, as the lowering of
/// as many functions of one name of the class would, where classes are
/// kept: how long that took, and the names the members were given.
fn described(sema: &mut Sema, count: usize) -> (Duration, Vec<String>) {
    let class = sema.lookup("S", EntityId::UNIT)[0];
    let class = sema.definition(class).unwrap();
    let get = sema.lookup_member(class, "get")[0];
    let pending = Pending {
        name: "S_get".into(),
        unit: 0,
        definition: get,
        kind: PendingKind::Function,
        env: None,
    };
    let function = Function {
        name: "S_get".into(),
        parameters: vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)],
        return_type: ValueType::Unit,
        body: vec![],
        span: Span::EMPTY,
    };
    let mut lowering = ProgramLowering::new(vec![sema]);
    lowering.typed = true;
    let started = Instant::now();
    for _ in 0..count {
        lowering.describe(&pending, &function);
    }
    let took = started.elapsed();
    let members = &lowering.program.members;
    assert!(members.iter().all(|m| m.role == MemberRole::Method));
    (took, members.iter().map(|m| m.name.clone()).collect())
}

/// Many members of a class that would have one name are each named, the
/// first by the name and each other with the next number after it, in
/// time near linear in them: four times as many in less than eight
/// times as long, where each scanned every member of the program for
/// each number tried, and a quarter as many took sixty-eight times as
/// long as a sixteenth.
#[test]
fn many_members_of_one_name_are_named_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let mut sema = sema("struct S { int v; int get() const { return v; } };\n");
    let mut least = [Duration::MAX; 2];
    for _ in 0..3 {
        for (at, count) in [COUNT / 4, COUNT].into_iter().enumerate() {
            let (took, names) = described(&mut sema, count);
            let expected: Vec<String> = (1..=count)
                .map(|n| match n {
                    1 => "get".to_string(),
                    _ => format!("get_{n}"),
                })
                .collect();
            assert_eq!(names, expected);
            least[at] = least[at].min(took);
        }
    }
    let [few, many] = least;
    assert!(
        many < few * 8,
        "{COUNT} members took {many:?}, {} {few:?}",
        COUNT / 4
    );
}
