//! x86-64 SSE code lifted to the semantic IR, simplified, compiled to a Rust crate,
//! built and run: lane-wise arithmetic, comparisons, shifts and byte shuffles come
//! out as Rust arrays computing what the processor computes.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_asm::AssemblyReader;
use uast_core::AssemblySyntax;
use uast_semantic::machine::{Abi, ControlFlowGraph, MachineLifter, MachineTranslation};

/// The `bits`-wide lanes of `x`, lowest first.
fn lanes_of(x: u128, bits: u32) -> Vec<u128> {
    (0..128 / bits)
        .map(|i| (x >> (i * bits)) & ((1u128 << bits) - 1))
        .collect()
}

/// `lanes`, each `bits` wide, put back together lowest first.
fn from_lanes(lanes: &[u128], bits: u32) -> u128 {
    lanes
        .iter()
        .enumerate()
        .fold(0, |x, (i, lane)| x | lane << (i as u32 * bits))
}

/// `f` applied lane by lane to the `bits`-wide lanes of `a` and `b`.
fn lane_wise(a: u128, b: u128, bits: u32, f: impl Fn(u128, u128) -> u128) -> u128 {
    let mask = (1u128 << bits) - 1;
    let lanes: Vec<u128> = lanes_of(a, bits)
        .into_iter()
        .zip(lanes_of(b, bits))
        .map(|(a, b)| f(a, b) & mask)
        .collect();
    from_lanes(&lanes, bits)
}

/// `lane`, `bits` wide, read as signed.
fn signed(lane: u128, bits: u32) -> i128 {
    ((lane << (128 - bits)) as i128) >> (128 - bits)
}

#[test]
fn lifted_sse_runs_as_rust() {
    run_with(uast_rustgen::SimdBackend::Wide);
}

#[test]
fn lifted_sse_runs_as_rust_through_fearless_simd() {
    run_with(uast_rustgen::SimdBackend::FearlessSimd);
}

/// Builds and runs the crate with its vectors going through `simd`.
fn run_with(simd: uast_rustgen::SimdBackend) {
    type Reference = fn(u128, u128) -> u128;
    let cases: [(&str, &str, Reference); 8] = [
        ("add_words", "paddw %xmm1, %xmm0", |a, b| {
            lane_wise(a, b, 16, |x, y| x + y)
        }),
        ("product", "pmuludq %xmm1, %xmm0", |a, b| {
            lane_wise(a, b, 64, |x, y| (x & 0xffff_ffff) * (y & 0xffff_ffff))
        }),
        ("greater", "pcmpgtd %xmm1, %xmm0", |a, b| {
            lane_wise(a, b, 32, |x, y| {
                if signed(x, 32) > signed(y, 32) {
                    u128::MAX
                } else {
                    0
                }
            })
        }),
        ("not_and", "pandn %xmm1, %xmm0", |a, b| !a & b),
        ("sign", "psraw %xmm1, %xmm0", |a, b| {
            let count = b as u64;
            lane_wise(a, 0, 16, |x, _| (signed(x, 16) >> count.min(15)) as u128)
        }),
        ("rotate", "pshufd $0x39, %xmm1, %xmm0", |_, b| {
            b.rotate_right(32)
        }),
        ("table", "pshufb %xmm1, %xmm0", |a, b| {
            let bytes = lanes_of(a, 8);
            let lanes: Vec<u128> = lanes_of(b, 8)
                .into_iter()
                .map(|s| {
                    if s & 0x80 != 0 {
                        0
                    } else {
                        bytes[(s & 15) as usize]
                    }
                })
                .collect();
            from_lanes(&lanes, 8)
        }),
        ("align", "palignr $7, %xmm1, %xmm0", |a, b| {
            (b >> 56) | (a << 72)
        }),
    ];
    let prologue = "\tmovq %rdi, %xmm0\n\tpinsrq $1, %rsi, %xmm0\n\tmovq %rdx, %xmm1\n\tpinsrq $1, %rcx, %xmm1\n";
    let mut source = String::new();
    for (name, body, _) in &cases {
        for (half, out) in [("lo", "movq %xmm0, %rax"), ("hi", "pextrq $1, %xmm0, %rax")] {
            source += &format!(
                "\t.globl {name}_{half}\n{name}_{half}:\n{prologue}\t{body}\n\t{out}\n\tret\n"
            );
        }
    }
    source += &format!("\t.globl mask\nmask:\n{prologue}\tpmovmskb %xmm0, %eax\n\tret\n");
    let tree = AssemblyReader::new("x86-64".parse().unwrap(), AssemblySyntax::Gnu)
        .read(&source)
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
    let tree = uast_rustgen::compile_program_with(&program, &exported, None, "sse", simd).unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("{}-{simd:?}", "uast-rustgen-machine-sse"));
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
    let inputs: [(u128, u128); 4] = [
        (0, u128::MAX),
        (
            0x8000_7fff_0123_4567_89ab_cdef_f00d_beef,
            0x0f0e_0d0c_0b0a_0908_8706_0504_0302_0100,
        ),
        (
            0xdead_beef_0bad_f00d_8899_aabb_ccdd_eeff,
            0x0000_0000_0000_0000_0000_0000_0000_0003,
        ),
        (
            0x7f80_ff01_8000_7fff_0080_8f0f_f00f_1234,
            0x0102_8304_0506_0708_090a_8b0c_0d0e_0f00,
        ),
    ];
    // Each function takes the stack pointer, then the argument registers it reads.
    let mut checks = String::new();
    for &(a, b) in &inputs {
        let arguments = format!(
            "sp, {:#x}, {:#x}, {:#x}, {:#x}",
            a as u64,
            (a >> 64) as u64,
            b as u64,
            (b >> 64) as u64
        );
        for (name, _, reference) in &cases {
            let expected = reference(a, b);
            checks += &format!(
                "assert_eq!({name}_lo({arguments}) as u64, {:#x}, \"{name}\");\n\
                 assert_eq!({name}_hi({arguments}) as u64, {:#x}, \"{name}\");\n",
                expected as u64,
                (expected >> 64) as u64
            );
        }
        let mask = lanes_of(a, 8)
            .into_iter()
            .enumerate()
            .fold(0u64, |m, (i, byte)| m | ((byte >> 7) as u64) << i);
        checks += &format!("assert_eq!(mask({arguments}) as u64, {mask:#x}, \"mask\");\n");
    }
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/run.rs"),
        format!(
            "use sse::*;\n#[test]\nfn runs() {{\n    let mut stack = [0u8; 4096];\n    \
             let sp = stack.as_mut_ptr() as u64 + 4000;\n    unsafe {{\n{checks}    }}\n}}\n"
        ),
    )
    .unwrap();
    let output = test_generated_crate(&dir);
    assert!(
        output.status.success(),
        "{}\n{}\n{lib}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Runs `cargo test` on the generated crate, resolving offline when the
/// registry cache can satisfy it and online when it cannot.
///
/// These two tests are the only ones here whose generated crate depends on a
/// published crate (`wide`, `fearless_simd`), because a vector's operations
/// come from that library. Offline resolution therefore needs a warm
/// `CARGO_HOME`, which a fresh CI runner does not have: there the offline run
/// fails with "no matching package named `wide`", and the test reports a
/// missing registry cache as a defect in generated code. Asking cargo online
/// is the same build, and it still fails if the generated manifest is wrong.
fn test_generated_crate(dir: &Path) -> std::process::Output {
    let run = |offline: bool| {
        let mut command = Command::new(env!("CARGO"));
        command.args(["test", "--quiet"]);
        if offline {
            command.arg("--offline");
        }
        command
            .arg("--manifest-path")
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .output()
            .unwrap()
    };
    let output = run(true);
    // Offline mode can fail in more than one way -- an index that cannot
    // resolve the requirement, and a package that resolves but cannot be
    // downloaded -- and each says so in its own words. Anything else is a
    // real failure in the generated crate and is returned as it is.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let offline_only = stderr.contains("offline mode")
        || stderr.contains("--offline was specified")
        || stderr.contains("no matching package");
    if output.status.success() || !offline_only {
        return output;
    }
    run(false)
}
