//! x86-64 assembly whose functions read and write data sections, lifted to the
//! semantic IR, compiled to a Rust crate, built and run: the data become
//! `static mut` globals the translated functions reach through their addresses.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_asm::AssemblyReader;
use uast_core::AssemblySyntax;
use uast_semantic::machine::{Abi, ControlFlowGraph, MachineLifter, MachineTranslation};

#[test]
fn lifted_data_sections_run_as_rust_globals() {
    let source = include_str!("../../uast-semantic/tests/fixtures/data/x86_64-linux-gnu.s");
    let tree = AssemblyReader::new("x86-64".parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let lifted = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &lifted);
    let mut program =
        MachineTranslation::program(&tree, source.as_bytes(), &lifted, &graph, Abi::SystemV)
            .unwrap();
    program.simplify();
    let exported: HashSet<String> = program.functions.iter().map(|f| f.name.clone()).collect();
    let tree = uast_rustgen::compile_program(&program, &exported, None, "data").unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-machine-data");
    let _ = fs::remove_dir_all(&dir);
    for (path, contents) in &files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(target, contents).unwrap();
    }
    let lib = &files.iter().find(|(p, _)| p == "src/lib.rs").unwrap().1;
    for global in ["counter", "table", "bytes", "big", "greeting", "zeroed"] {
        assert!(
            lib.contains(&format!("static mut {global} :")),
            "{global}\n{lib}"
        );
    }
    // Each function takes the stack pointer, then the argument registers it reads.
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/run.rs"),
        r#"
use data::*;
#[test]
fn runs() {
    let mut stack = [0u8; 4096];
    let sp = stack.as_mut_ptr() as u64 + 4000;
    unsafe {
        assert_eq!(bump(sp, 3) as u32, 8);
        assert_eq!(bump(sp, 1) as u32, 9);
        assert_eq!(lookup(sp, 2) as u32, 30);
        assert_eq!(sum_bytes(sp) as u32, 258);
        assert_eq!(store(sp, 3, 7) as u32, 7);
        assert_eq!(store(sp, 0, 4) as u32, 8);
        assert_eq!(get_big(sp), 0x1_2345_6789);
        assert_eq!(nth_char(sp, 1) as u8, b'i');
    }
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}\n{lib}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn lifted_calls_to_the_systems_functions_are_not_declared_as_c() {
    // `release` calls `free` through the lifted machine's registers: the
    // stack pointer, then `rdi`. Declaring `free` as C's would pass the
    // stack pointer where the pointer to free goes.
    let source = "\t.text\n\t.globl release\nrelease:\n\tsubq $8, %rsp\n\tcall free\n\taddq $8, %rsp\n\tret\n";
    let tree = AssemblyReader::new("x86-64".parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let lifted = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &lifted);
    let program =
        MachineTranslation::program(&tree, source.as_bytes(), &lifted, &graph, Abi::SystemV)
            .unwrap();
    let free = program
        .declarations
        .iter()
        .find(|d| d.name == "free")
        .expect("free is declared");
    assert_eq!(free.kind, uast_semantic::DeclarationKind::MachineFunction);
    let exported: HashSet<String> = program.functions.iter().map(|f| f.name.clone()).collect();
    let refused = uast_rustgen::compile_program(&program, &exported, None, "release")
        .map(|_| ())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("lifted machine code"), "{refused}");
}
