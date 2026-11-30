//! The names [`ProgramLowering::fresh`] gives functions and globals.
use super::program_lowering::ProgramLowering;
use crate::sema::Sema;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use uast_preprocessor::{Config, Files, preprocess};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

/// The checked empty program, to give names in a lowering of.
fn sema() -> Sema {
    let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), String::new())]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    Sema::new(crate::parse(
        &preprocess(Path::new("main.cc"), &config, &mut files).unwrap(),
    ))
}

/// A name another spelling was given first is not given again: each
/// spelling takes the next number its name is free with.
#[test]
fn a_name_given_another_spelling_is_passed_over() {
    let mut sema = sema();
    let mut lowering = ProgramLowering::new(vec![&mut sema]);
    let names: Vec<String> = ["f_2", "f", "f", "f", "f_2", "~f", "_destructor_f"]
        .into_iter()
        .map(|spelling| lowering.fresh(spelling))
        .collect();
    assert_eq!(
        names,
        [
            "f_2",
            "f",
            "f_3",
            "f_4",
            "f_2_2",
            "destructor_f",
            "destructor_f_2"
        ]
    );
}

/// Many functions of one spelling are each given a name of their own,
/// the first the spelling and each other the next number after it, in
/// time near linear in them: four times as many in less than eight
/// times as long, where each tried every number given before it.
#[test]
fn many_functions_of_one_spelling_are_named_in_time_near_linear_in_them() {
    const COUNT: usize = 8000;
    let mut sema = sema();
    let mut least = [Duration::MAX; 2];
    for _ in 0..3 {
        for (at, count) in [COUNT / 4, COUNT].into_iter().enumerate() {
            let mut lowering = ProgramLowering::new(vec![&mut sema]);
            let started = Instant::now();
            let names: Vec<String> = (0..count).map(|_| lowering.fresh("S::get")).collect();
            least[at] = least[at].min(started.elapsed());
            let expected: Vec<String> = (1..=count)
                .map(|n| match n {
                    1 => "S_get".to_string(),
                    _ => format!("S_get_{n}"),
                })
                .collect();
            assert_eq!(names, expected);
        }
    }
    let [few, many] = least;
    assert!(
        many < few * 8,
        "{COUNT} functions took {many:?}, {} {few:?}",
        COUNT / 4
    );
}
