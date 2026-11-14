//! Translates clang's code for `fixtures/lift/lift.c` into semantic programs, checks
//! them, and runs them on the inputs `execute.rs` runs the machine code on.

mod semantic_run;

use semantic_run::{Interpreter, Printer, RunValue};
use std::collections::HashMap;
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, ByteOrder, InstructionSet};
use uast_semantic::machine::{Abi, ControlFlowGraph, MachineLifter, MachineTranslation};
use uast_semantic::{Program, Signedness, Statement, ValueType};

/// Where the stack starts.
const STACK: u64 = 0x8000_0000;
/// Where argument buffers live.
const DATA: u64 = 0x1000_0000;

const FIXTURES: [(&str, &str, AssemblySyntax, Option<ByteOrder>); 10] = [
    ("x86_64-linux-gnu", "x86-64", AssemblySyntax::Gnu, None),
    (
        "x86_64-linux-gnu-intel",
        "x86-64",
        AssemblySyntax::Intel,
        None,
    ),
    ("i386-linux-gnu", "x86", AssemblySyntax::Gnu, None),
    ("aarch64-linux-gnu", "aarch64", AssemblySyntax::Gnu, None),
    ("armv7-linux-gnueabi", "arm", AssemblySyntax::Gnu, None),
    ("thumbv7-linux-gnueabi", "thumb", AssemblySyntax::Gnu, None),
    ("riscv64-linux-gnu", "riscv64", AssemblySyntax::Gnu, None),
    ("riscv32-linux-gnu", "riscv32", AssemblySyntax::Gnu, None),
    (
        "mips-linux-gnu",
        "mips",
        AssemblySyntax::Gnu,
        Some(ByteOrder::Big),
    ),
    (
        "mips64el-linux-gnuabi64",
        "mips64",
        AssemblySyntax::Gnu,
        Some(ByteOrder::Little),
    ),
];

/// A fixture's program, translated, with its convention and byte order.
struct Target {
    name: &'static str,
    program: Program,
    abi: Abi,
    order: ByteOrder,
    /// Functions that could not be translated.
    failed: Vec<String>,
    /// The width of the stack pointer, in bits.
    word: u16,
}

fn translate(fixture: (&'static str, &str, AssemblySyntax, Option<ByteOrder>)) -> Target {
    translate_from("lift", fixture)
}

/// A fixture of `directory`'s program, translated.
fn translate_from(
    directory: &str,
    (name, isa, syntax, order): (&'static str, &str, AssemblySyntax, Option<ByteOrder>),
) -> Target {
    let path = format!(
        "{}/tests/fixtures/{directory}/{name}.s",
        env!("CARGO_MANIFEST_DIR")
    );
    let source = std::fs::read_to_string(path).unwrap();
    let isa: InstructionSet = isa.parse().unwrap();
    let mut reader = AssemblyReader::new(isa, syntax);
    if let Some(order) = order {
        reader = reader.with_byte_order(order);
    }
    let tree = reader.read(&source).unwrap();
    let lifted = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &lifted);
    let abi = Abi::of(lifted.isa).unwrap();
    let (program, failed) =
        MachineTranslation::functions(&tree, source.as_bytes(), &lifted, &graph, abi);
    let failed = failed
        .into_iter()
        .map(|(index, _)| graph.functions[index].name.clone().unwrap_or_default())
        .collect();
    let word = match program
        .functions
        .first()
        .and_then(|f| f.parameters.first())
        .map(|p| p.value_type)
    {
        Some(ValueType::Fixed { bits, .. }) => bits,
        _ => 64,
    };
    Target {
        name,
        word,
        program,
        abi,
        order: order.unwrap_or(ByteOrder::Little),
        failed,
    }
}

impl Target {
    /// Calls `function` with integer `arguments`, in registers or on the stack as the
    /// convention says, and gives its result's bits.
    fn call(&self, interpreter: &mut Interpreter, function: &str, arguments: &[i64]) -> u128 {
        let semantic = self
            .program
            .functions
            .iter()
            .find(|f| f.name == function)
            .unwrap_or_else(|| panic!("{} has no {function}", self.name));
        let registers = self.abi.arguments();
        let word = self.word;
        let fixed = |value: i64, ty: ValueType| RunValue::fixed(value as u128, ty);
        // Stack arguments sit above the return address on entry.
        let stack = STACK - 64;
        for (index, value) in arguments.iter().enumerate().skip(registers.len()) {
            let slot = stack as i64
                + self.abi.stack_arguments()
                + (index - registers.len()) as i64 * i64::from(word / 8);
            for byte in 0..u64::from(word / 8) {
                let shift = match self.order {
                    ByteOrder::Big => (u64::from(word / 8) - 1 - byte) * 8,
                    ByteOrder::Little => byte * 8,
                };
                interpreter
                    .memory
                    .insert(slot as u64 + byte, (*value as u64 >> shift) as u8);
            }
        }
        let values: Vec<RunValue> = semantic
            .parameters
            .iter()
            .map(|parameter| {
                if parameter.name == self.abi.stack_pointer() {
                    return fixed(stack as i64, parameter.value_type);
                }
                let position = registers
                    .iter()
                    .position(|r| *r == parameter.name)
                    .unwrap_or_else(|| {
                        panic!("{} {function}: parameter {}", self.name, parameter.name)
                    });
                fixed(
                    arguments.get(position).copied().unwrap_or(0),
                    parameter.value_type,
                )
            })
            .collect();
        interpreter.call(function, &values).bits()
    }
}

fn int(value: u128) -> i64 {
    value as u32 as i32 as i64
}

/// How far a translation is taken before it runs.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Stage {
    Translated,
    Simplified,
    Typed,
}

/// `target`'s program taken to `stage`.
fn stage(target: &mut Target, stage: Stage) {
    if stage >= Stage::Simplified {
        target.program.simplify();
    }
    if stage >= Stage::Typed {
        target.program.infer_types();
    }
}

/// Runs `check` on each fixture's translation, as it is, simplified, and with its
/// types inferred.
fn each(check: impl Fn(&Target, &mut Interpreter)) {
    for (fixture, to) in FIXTURES.into_iter().flat_map(|fixture| {
        [Stage::Translated, Stage::Simplified, Stage::Typed].map(|to| (fixture, to))
    }) {
        let mut target = translate(fixture);
        stage(&mut target, to);
        let mut interpreter = Interpreter::new(&target.program);
        let abi = target.abi;
        // `external(x)` gives `x * 2`, wherever the convention passes `x`.
        interpreter.externals.insert(
            "external".into(),
            Box::new(move |memory: &HashMap<u64, u8>, arguments: &[RunValue]| {
                let x = if abi.arguments().is_empty() {
                    // cdecl: above the return address.
                    let at = arguments[0].bits() as u64 + 4;
                    (0..4).fold(0u128, |x, byte| {
                        x | u128::from(*memory.get(&(at + byte)).unwrap_or(&0)) << (8 * byte)
                    })
                } else {
                    arguments[1].bits()
                };
                RunValue::fixed(
                    x.wrapping_mul(2),
                    ValueType::Fixed {
                        bits: 64,
                        signedness: Signedness::Unsigned,
                    },
                )
            }),
        );
        check(&target, &mut interpreter);
    }
}

#[test]
fn every_translation_checks() {
    for fixture in FIXTURES {
        let target = translate(fixture);
        // MIPS64's position-independent call goes through the global offset table,
        // which the semantic program has no layout for.
        let expected: Vec<String> = if target.name == "mips64el-linux-gnuabi64" {
            vec!["call_twice".into()]
        } else {
            vec![]
        };
        assert_eq!(target.failed, expected, "{}", target.name);
        if let Err(errors) = target.program.check() {
            panic!("{}: {:?}", target.name, &errors[..errors.len().min(5)]);
        }
        let mut simplified = target.program.clone();
        simplified.simplify();
        if let Err(errors) = simplified.check() {
            panic!(
                "{} simplified: {:?}",
                target.name,
                &errors[..errors.len().min(5)]
            );
        }
        simplified.infer_types();
        if let Err(errors) = simplified.check() {
            panic!(
                "{} typed: {:?}",
                target.name,
                &errors[..errors.len().min(5)]
            );
        }
    }
}

#[test]
fn sum_adds_an_array() {
    each(|target, interpreter| {
        let values: [i32; 5] = [1, 2, 3, 4, 5];
        for (i, value) in values.iter().enumerate() {
            for (byte, b) in match target.order {
                ByteOrder::Big => value.to_be_bytes(),
                ByteOrder::Little => value.to_le_bytes(),
            }
            .iter()
            .enumerate()
            {
                interpreter
                    .memory
                    .insert(DATA + 4 * i as u64 + byte as u64, *b);
            }
        }
        assert_eq!(
            int(target.call(interpreter, "sum", &[DATA as i64, 5])),
            15,
            "{}",
            target.name
        );
        assert_eq!(
            int(target.call(interpreter, "sum", &[DATA as i64, 0])),
            0,
            "{}",
            target.name
        );
    });
}

#[test]
fn scale_branches_and_shifts() {
    each(|target, interpreter| {
        assert_eq!(
            target.call(interpreter, "scale", &[200, 2]) as u32,
            (200u32 << 2) ^ (200 >> 3),
            "{}",
            target.name
        );
        assert_eq!(
            target.call(interpreter, "scale", &[10, 5]) as u32,
            37,
            "{}",
            target.name
        );
    });
}

#[test]
fn widen_extends_each_width() {
    each(|target, interpreter| {
        let result = target.call(interpreter, "widen", &[-5, -3, 200]);
        assert_eq!(result as u32 as i32, -208, "{}", target.name);
    });
}

#[test]
fn clamp_compares_signed() {
    each(|target, interpreter| {
        for (x, expected) in [(5, 5), (-3, 0), (42, 10), (i32::MIN as i64, 0)] {
            let result = target.call(interpreter, "clamp", &[x, 0, 10]);
            assert_eq!(int(result), expected, "{} clamp({x})", target.name);
        }
    });
}

#[test]
fn count_bits_loops_until_zero() {
    each(|target, interpreter| {
        let result = target.call(interpreter, "count_bits", &[0xF0F0_0001]);
        assert_eq!(int(result), 9, "{}", target.name);
    });
}

#[test]
fn copy_moves_bytes() {
    each(|target, interpreter| {
        for (i, byte) in b"hello".iter().enumerate() {
            interpreter.memory.insert(DATA + i as u64, *byte);
        }
        target.call(
            interpreter,
            "copy",
            &[(DATA + 0x100) as i64, DATA as i64, 5],
        );
        let copied: Vec<u8> = (0..5)
            .map(|i| *interpreter.memory.get(&(DATA + 0x100 + i)).unwrap_or(&0))
            .collect();
        assert_eq!(copied, b"hello", "{}", target.name);
    });
}

#[test]
fn call_twice_calls_out() {
    each(|target, interpreter| {
        if target.failed.iter().any(|f| f == "call_twice") {
            return;
        }
        let result = target.call(interpreter, "call_twice", &[20]);
        assert_eq!(int(result), 20 * 2 + 21 * 2, "{}", target.name);
    });
}

/// The `isa` assembly `source` translated, each function on its own: the program
/// and the names of the functions that failed, with why.
fn translate_source(
    isa: &str,
    source: &str,
) -> (
    Program,
    Vec<(String, uast_semantic::machine::TranslationError)>,
) {
    translate_source_in(isa, AssemblySyntax::Gnu, source)
}

/// `source`, written in `syntax`, translated, with the functions that failed and why.
fn translate_source_in(
    isa: &str,
    syntax: AssemblySyntax,
    source: &str,
) -> (
    Program,
    Vec<(String, uast_semantic::machine::TranslationError)>,
) {
    let tree = AssemblyReader::new(isa.parse().unwrap(), syntax)
        .read(source)
        .unwrap();
    let lifted = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &lifted);
    let abi = Abi::of(lifted.isa).unwrap();
    let (program, failed) =
        MachineTranslation::functions(&tree, source.as_bytes(), &lifted, &graph, abi);
    let failed = failed
        .into_iter()
        .map(|(index, error)| {
            (
                graph.functions[index].name.clone().unwrap_or_default(),
                error,
            )
        })
        .collect();
    (program, failed)
}

/// The RISC-V `source` translated, or why it could not be.
fn riscv(source: &str) -> Result<Program, uast_semantic::machine::TranslationError> {
    let tree = AssemblyReader::new("riscv64".parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let lifted = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &lifted);
    MachineTranslation::program(&tree, source.as_bytes(), &lifted, &graph, Abi::RiscV)
}

#[test]
fn a_return_loads_its_result_first() {
    // Arm's `pop {r0, pc}` loads the result as it returns.
    let (program, failed) = translate_source(
        "arm",
        "\t.globl f\nf:\n\tsub sp, sp, #8\n\tstr r1, [sp]\n\tpop {r0, pc}\n",
    );
    assert!(failed.is_empty(), "{failed:?}");
    program.check().unwrap();
    let word = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Unsigned,
    };
    let f = &program.functions[0];
    let arguments: Vec<RunValue> = f
        .parameters
        .iter()
        .map(|p| match p.name.as_str() {
            "r13" => RunValue::fixed(0x8000, word),
            "r1" => RunValue::fixed(42, word),
            _ => RunValue::fixed(5, word),
        })
        .collect();
    assert_eq!(Interpreter::new(&program).call("f", &arguments).bits(), 42);
}

#[test]
fn reading_a_return_address_is_not_translated() {
    // The delay slot reads the return address `jal` leaves in `ra`.
    let (_, failed) = translate_source(
        "mips",
        "\t.globl f\nf:\n\tjal g\n\tmove $a0, $ra\n\tjr $ra\n\tnop\n",
    );
    assert!(
        matches!(
            failed.as_slice(),
            [(name, uast_semantic::machine::TranslationError::Address { .. })] if name == "f"
        ),
        "{failed:?}"
    );
}

#[test]
fn a_function_that_failed_is_declared_for_its_callers() {
    let (program, failed) = translate_source(
        "riscv64",
        "\t.globl caller\ncaller:\n\taddi sp, sp, -16\n\tsd ra, 8(sp)\n\tcall bad\n\
         \tld ra, 8(sp)\n\taddi sp, sp, 16\n\tret\n\t.globl bad\nbad:\n\tjr a0\n",
    );
    assert_eq!(
        failed
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["bad"]
    );
    assert_eq!(program.functions[0].name, "caller");
    assert!(program.declarations.iter().any(|d| d.name == "bad"));
    program.check().unwrap();
}

#[test]
fn a_halt_fails_an_assertion() {
    let program =
        riscv("\t.globl f\nf:\n\tbeqz a0, .Ltrap\n\tli a0, 7\n\tret\n.Ltrap:\n\tunimp\n").unwrap();
    program.check().unwrap();
    let word = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let arguments = [
        RunValue::fixed(STACK.into(), word),
        RunValue::fixed(1, word),
    ];
    assert_eq!(Interpreter::new(&program).call("f", &arguments).bits(), 7);
    let arguments = [
        RunValue::fixed(STACK.into(), word),
        RunValue::fixed(0, word),
    ];
    let trapped = std::panic::catch_unwind(|| Interpreter::new(&program).call("f", &arguments));
    assert!(trapped.is_err());
}

#[test]
fn an_indirect_jump_is_not_translated() {
    let error = riscv("\t.globl f\nf:\n\tjr a0\n").unwrap_err();
    assert!(
        matches!(
            error,
            uast_semantic::machine::TranslationError::Unresolved { .. }
        ),
        "{error}"
    );
}

fn statements(body: &[Statement]) -> usize {
    body.iter()
        .map(|statement| {
            1 + match statement {
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => statements(then_body) + statements(else_body),
                Statement::While { body, .. } => statements(body),
                _ => 0,
            }
        })
        .sum()
}

#[test]
fn simplifying_folds_flags_into_conditions() {
    for fixture in FIXTURES {
        let mut target = translate(fixture);
        let count = |program: &Program| -> usize {
            program.functions.iter().map(|f| statements(&f.body)).sum()
        };
        let before = count(&target.program);
        target.program.simplify();
        let after = count(&target.program);
        assert!(2 * after <= before, "{}: {before} to {after}", target.name);
        let text = |function: &str| {
            Printer::function(
                target
                    .program
                    .functions
                    .iter()
                    .find(|f| f.name == function)
                    .unwrap(),
            )
        };
        match target.name {
            "x86_64-linux-gnu" => {
                assert!(text("scale").contains("if (u32(rdi) < 101) {"));
                assert_eq!(
                    statements(&target.program.functions[2].body),
                    1,
                    "{}",
                    text("widen")
                );
            }
            "armv7-linux-gnueabi" => {
                let clamp = text("clamp");
                assert!(clamp.contains("if (i32(r0) < i32(r2)) {"), "{clamp}");
                assert!(clamp.contains("if (i32(r0) < i32(r1)) {"), "{clamp}");
                assert!(text("scale").contains("if (100 < r0) {"));
            }
            _ => {}
        }
    }
}

#[test]
fn inferring_types_narrows_signs_and_points() {
    let signature = |target: &Target, function: &str| {
        Printer::function(
            target
                .program
                .functions
                .iter()
                .find(|f| f.name == function)
                .unwrap(),
        )
        .lines()
        .next()
        .unwrap()
        .to_string()
    };
    for fixture in FIXTURES {
        let mut target = translate(fixture);
        stage(&mut target, Stage::Typed);
        match target.name {
            "x86_64-linux-gnu" => {
                assert_eq!(
                    signature(&target, "sum"),
                    "fn sum(rsp: u64, rdi: pointer, rsi: u32) -> u64 {"
                );
                assert_eq!(
                    signature(&target, "scale"),
                    "fn scale(rsp: u64, rdi: u32, rsi: u8) -> u64 {"
                );
                assert_eq!(
                    signature(&target, "widen"),
                    "fn widen(rsp: u64, rdi: i32, rsi: i32, rdx: u32) -> u64 {"
                );
                assert_eq!(
                    signature(&target, "copy"),
                    "fn copy(rsp: u64, rdi: pointer, rsi: pointer, rdx: u32) -> u64 {"
                );
            }
            // A 32-bit address wraps at 32 bits, which a pointer does not.
            "i386-linux-gnu" => {
                assert_eq!(signature(&target, "sum"), "fn sum(esp: u32) -> u32 {");
            }
            "aarch64-linux-gnu" => {
                assert_eq!(
                    signature(&target, "widen"),
                    "fn widen(sp: u64, x0: i32, x1: i16, x2: u8) -> u64 {"
                );
            }
            _ => {}
        }
    }
}

/// clang's code for `fixtures/data/data.c` reads and writes its globals: each
/// labelled object of `.data`, `.rodata` and `.bss` is a global, reached through
/// whichever address forms the target uses (`sym(%rip)`, `adrp` and `:lo12:`,
/// `%hi` and `%lo`, `movw` and `movt`).
#[test]
fn data_sections_become_globals() {
    for fixture in FIXTURES {
        for to in [Stage::Translated, Stage::Simplified, Stage::Typed] {
            let mut target = translate_from("data", fixture);
            if target.name == "mips64el-linux-gnuabi64" {
                // The N64 ABI reaches data through the global offset table.
                assert_eq!(target.failed.len(), 6, "{:?}", target.failed);
                continue;
            }
            assert!(
                target.failed.is_empty(),
                "{}: {:?}",
                target.name,
                target.failed
            );
            let names: Vec<&str> = target
                .program
                .globals
                .iter()
                .map(|g| g.name.as_str())
                .collect();
            assert_eq!(
                names,
                ["big", "bytes", "counter", "greeting", "table", "zeroed"],
                "{}",
                target.name
            );
            if let Err(errors) = target.program.check() {
                panic!("{}: {:?}", target.name, &errors[..errors.len().min(5)]);
            }
            stage(&mut target, to);
            if let Err(errors) = target.program.check() {
                panic!("{}: {:?}", target.name, &errors[..errors.len().min(5)]);
            }
            let mut interpreter = Interpreter::new(&target.program);
            let order = target.order;
            let mut call = |function: &str, arguments: &[i64]| {
                int(target.call(&mut interpreter, function, arguments))
            };
            assert_eq!(call("bump", &[3]), 8, "{}", target.name);
            assert_eq!(call("bump", &[1]), 9, "{}", target.name);
            assert_eq!(call("lookup", &[2]), 30, "{}", target.name);
            assert_eq!(call("lookup", &[5]), 20, "{}", target.name);
            assert_eq!(call("sum_bytes", &[]), 258, "{}", target.name);
            assert_eq!(call("store", &[3, 7]), 7, "{}", target.name);
            assert_eq!(call("store", &[0, 4]), 8, "{}", target.name);
            // 32-bit MIPS returns a 64-bit value's high word in the result register.
            let low_word = if order == ByteOrder::Big {
                1
            } else {
                0x23456789
            };
            assert_eq!(call("get_big", &[]), low_word, "{}", target.name);
            assert_eq!(call("nth_char", &[1]), 105, "{}", target.name);
            assert_eq!(call("nth_char", &[0]), 104, "{}", target.name);
        }
    }
}

/// Runs the x86-64 function `name` of the translated `program` on `arguments`, passed
/// in the System V argument registers, and gives `rax`.
fn run_x86_64(program: &Program, name: &str, arguments: &[u64]) -> u64 {
    let word = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    let registers = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
    let f = program
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"));
    let values: Vec<RunValue> = f
        .parameters
        .iter()
        .map(|p| {
            if p.name == "rsp" {
                return RunValue::fixed(u128::from(STACK), word);
            }
            let at = registers.iter().position(|r| *r == p.name);
            let value = at.and_then(|at| arguments.get(at)).copied().unwrap_or(0);
            RunValue::fixed(u128::from(value), p.value_type)
        })
        .collect();
    Interpreter::new(program).call(name, &values).bits() as u64
}

/// The integer instructions multi-word arithmetic is written with (BoringSSL's bignum
/// and curve code) run as the processor runs them.
#[test]
fn carries_wide_products_and_bit_fields_run() {
    let source = "\
\t.globl add_high
add_high:
\taddq %rdx, %rdi
\tadcq %rcx, %rsi
\tmovq %rsi, %rax
\tret
\t.globl sub_high
sub_high:
\tsubq %rdx, %rdi
\tsbbq %rcx, %rsi
\tmovq %rsi, %rax
\tret
\t.globl mul_high
mul_high:
\tmovq %rdi, %rax
\tmulq %rsi
\tmovq %rdx, %rax
\tret
\t.globl mulx_low
mulx_low:
\tmovq %rdi, %rdx
\tmulxq %rsi, %rax, %rcx
\tret
\t.globl mulx_high
mulx_high:
\tmovq %rdi, %rdx
\tmulxq %rsi, %rcx, %rax
\tret
\t.globl mulx_same
mulx_same:
\tmovq %rdi, %rdx
\tmulxq %rsi, %rax, %rax
\tret
\t.globl adx_carries
adx_carries:
\txorl %r8d, %r8d
\tmovq %rdi, %rax
\tadcxq %rsi, %rax
\tadoxq %rdx, %rax
\tmovl $0, %ecx
\tadcxq %rcx, %r8
\tadoxq %rcx, %r8
\tshlq $32, %r8
\txorq %r8, %rax
\tret
\t.globl double_right
double_right:
\tmovq %rdx, %rcx
\tshrdq %cl, %rsi, %rdi
\tsbbq %rax, %rax
\txorq %rdi, %rax
\tret
\t.globl double_zero
double_zero:
\txorl %ecx, %ecx
\tmovq %rdi, %rax
\tstc
\tshrdq %cl, %rsi, %rax
\tadcq $0, %rax
\tret
\t.globl double_left
double_left:
\tshldq $5, %rsi, %rdi
\tmovq %rdi, %rax
\tret
\t.globl bmi
bmi:
\trorxq $13, %rdi, %rax
\tandnq %rsi, %rax, %rax
\tshlxq %rdx, %rax, %rcx
\tsarxq %rdx, %rdi, %r8
\txorq %r8, %rcx
\tbzhiq %rdx, %rcx, %rax
\tret
\t.globl bit_test
bit_test:
\tbtq %rsi, %rdi
\tsbbq %rax, %rax
\tret
\t.globl carry_flips
carry_flips:
\tstc
\tcmc
\tsbbq %rax, %rax
\tclc
\tcmc
\tadcq $0, %rax
\tret
";
    let (program, failed) = translate_source("x86-64", source);
    assert!(failed.is_empty(), "{failed:?}");
    program.check().unwrap();
    let intel_source = "\
\t.globl mulx_low
mulx_low:
\tmov rdx, rdi
\tmulx rcx, rax, rsi
\tret
\t.globl mulx_high
mulx_high:
\tmov rdx, rdi
\tmulx rax, rcx, rsi
\tret
";
    let (intel, failed) = translate_source_in("x86-64", AssemblySyntax::Intel, intel_source);
    assert!(failed.is_empty(), "{failed:?}");
    let cases: [u64; 6] = [
        0,
        1,
        u64::MAX,
        0x8000_0000_0000_0000,
        0x0123_4567_89ab_cdef,
        0xfedc_ba98_7654_3210,
    ];
    for &a in &cases {
        for &b in &cases {
            let (c, d) = (b.rotate_left(17), a ^ 0x5555);
            let sum = (u128::from(a) | u128::from(b) << 64)
                .wrapping_add(u128::from(c) | u128::from(d) << 64);
            assert_eq!(
                run_x86_64(&program, "add_high", &[a, b, c, d]),
                (sum >> 64) as u64
            );
            let difference = (u128::from(a) | u128::from(b) << 64)
                .wrapping_sub(u128::from(c) | u128::from(d) << 64);
            assert_eq!(
                run_x86_64(&program, "sub_high", &[a, b, c, d]),
                (difference >> 64) as u64
            );
            let product = u128::from(a) * u128::from(b);
            assert_eq!(
                run_x86_64(&program, "mul_high", &[a, b]),
                (product >> 64) as u64
            );
            // `mulx` puts the high half in its last AT&T destination (its first in
            // Intel), the low half in the other, and the high half alone when they are
            // one register.
            let (low, high) = (product as u64, (product >> 64) as u64);
            assert_eq!(run_x86_64(&program, "mulx_low", &[a, b]), low);
            assert_eq!(run_x86_64(&program, "mulx_high", &[a, b]), high);
            assert_eq!(run_x86_64(&program, "mulx_same", &[a, b]), high);
            assert_eq!(run_x86_64(&intel, "mulx_low", &[a, b]), low);
            assert_eq!(run_x86_64(&intel, "mulx_high", &[a, b]), high);
            let (first, carry) = a.overflowing_add(b);
            let (second, overflow) = first.overflowing_add(c);
            let carries = u64::from(carry) + u64::from(overflow);
            assert_eq!(
                run_x86_64(&program, "adx_carries", &[a, b, c]),
                second ^ (carries << 32)
            );
            // Counts past the width are masked; `bzhi` reads eight bits of its index.
            for count in [0u64, 1, 5, 63, 64, 100, 300] {
                let c = count & 63;
                if c != 0 {
                    let shifted = (a >> c) | (b << (64 - c));
                    // The carry is the last bit shifted out.
                    let carry = (a >> (c - 1)) & 1 == 1;
                    let flags = if carry { u64::MAX } else { 0 };
                    assert_eq!(
                        run_x86_64(&program, "double_right", &[a, b, count]),
                        shifted ^ flags,
                        "shrd {a:#x} {b:#x} {count}"
                    );
                }
                let rotated = a.rotate_right(13);
                let masked = !rotated & b;
                let left = masked << (count & 63);
                let right = ((a as i64) >> (count & 63)) as u64;
                let mixed = left ^ right;
                let index = count & 0xff;
                let expected = if index < 64 {
                    mixed & ((1u64 << index) - 1)
                } else {
                    mixed
                };
                assert_eq!(
                    run_x86_64(&program, "bmi", &[a, b, count]),
                    expected,
                    "bmi {a:#x} {b:#x} {count}"
                );
                let bit = (a >> (count & 63)) & 1;
                assert_eq!(
                    run_x86_64(&program, "bit_test", &[a, count]),
                    0u64.wrapping_sub(bit)
                );
            }
            // A count of zero leaves the destination and the flags: the carry `stc`
            // set is still there for `adc`.
            assert_eq!(
                run_x86_64(&program, "double_zero", &[a, b]),
                a.wrapping_add(1)
            );
            assert_eq!(
                run_x86_64(&program, "double_left", &[a, b]),
                (a << 5) | (b >> 59)
            );
        }
    }
    // `stc; cmc` clears the carry, so `sbb` gives 0; `clc; cmc` sets it, so `adc`
    // adds 1.
    assert_eq!(run_x86_64(&program, "carry_flips", &[]), 1);
}

/// The `bits`-wide lanes of `x`, lowest first.
fn lanes_of(x: u128, bits: u32) -> Vec<u128> {
    let mask = if bits == 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    };
    (0..128 / bits).map(|i| (x >> (i * bits)) & mask).collect()
}

/// `lanes`, each `bits` wide, put back together lowest first.
fn from_lanes(lanes: &[u128], bits: u32) -> u128 {
    let mask = if bits == 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    };
    lanes
        .iter()
        .enumerate()
        .fold(0, |x, (i, lane)| x | (lane & mask) << (i as u32 * bits))
}

/// `f` applied lane by lane to the `bits`-wide lanes of `a` and `b`.
fn lane_wise(a: u128, b: u128, bits: u32, f: impl Fn(u128, u128) -> u128) -> u128 {
    let lanes: Vec<u128> = lanes_of(a, bits)
        .into_iter()
        .zip(lanes_of(b, bits))
        .map(|(a, b)| f(a, b))
        .collect();
    from_lanes(&lanes, bits)
}

/// `lane`, `bits` wide, read as signed.
fn signed(lane: u128, bits: u32) -> i128 {
    ((lane << (128 - bits)) as i128) >> (128 - bits)
}

/// All ones in a `bits`-wide lane when `holds`.
fn mask(holds: bool, bits: u32) -> u128 {
    if holds { (1u128 << bits) - 1 } else { 0 }
}

/// The SSE instructions vectorized C and BoringSSL's assembly are written with
/// run as the processor runs them, lane by lane, over both halves of the register.
#[test]
fn sse_lanes_run() {
    type Reference = Box<dyn Fn(u128, u128) -> u128>;
    let add = |bits: u32| -> Reference {
        Box::new(move |a, b| lane_wise(a, b, bits, |x, y| x.wrapping_add(y)))
    };
    let sub = |bits: u32| -> Reference {
        Box::new(move |a, b| lane_wise(a, b, bits, |x, y| x.wrapping_sub(y)))
    };
    let equal = |bits: u32| -> Reference {
        Box::new(move |a, b| lane_wise(a, b, bits, |x, y| mask(x == y, bits)))
    };
    let greater = |bits: u32| -> Reference {
        Box::new(move |a, b| {
            lane_wise(a, b, bits, |x, y| {
                mask(signed(x, bits) > signed(y, bits), bits)
            })
        })
    };
    let left = |bits: u32, n: u32| -> Reference {
        Box::new(move |a, _| lane_wise(a, 0, bits, |x, _| if n >= bits { 0 } else { x << n }))
    };
    let right = |bits: u32, n: u32| -> Reference {
        Box::new(move |a, _| lane_wise(a, 0, bits, |x, _| if n >= bits { 0 } else { x >> n }))
    };
    let arithmetic = |bits: u32, n: u32| -> Reference {
        Box::new(move |a, _| {
            lane_wise(a, 0, bits, |x, _| {
                (signed(x, bits) >> n.min(bits - 1)) as u128
            })
        })
    };
    let unpack = |bits: u32, high: bool| -> Reference {
        Box::new(move |a, b| {
            let (a, b) = (lanes_of(a, bits), lanes_of(b, bits));
            let half = a.len() / 2;
            let start = if high { half } else { 0 };
            let lanes: Vec<u128> = (start..start + half).flat_map(|i| [a[i], b[i]]).collect();
            from_lanes(&lanes, bits)
        })
    };
    let pick = |x: u128, imm: u32, i: u32| lanes_of(x, 32)[((imm >> (2 * i)) & 3) as usize];
    let cases: Vec<(&str, &str, Reference)> = vec![
        ("paddb", "paddb %xmm1, %xmm0", add(8)),
        ("paddw", "paddw %xmm1, %xmm0", add(16)),
        ("paddd", "paddd %xmm1, %xmm0", add(32)),
        ("paddq", "paddq %xmm1, %xmm0", add(64)),
        ("psubb", "psubb %xmm1, %xmm0", sub(8)),
        ("psubw", "psubw %xmm1, %xmm0", sub(16)),
        ("psubd", "psubd %xmm1, %xmm0", sub(32)),
        ("psubq", "psubq %xmm1, %xmm0", sub(64)),
        (
            "pmullw",
            "pmullw %xmm1, %xmm0",
            Box::new(|a, b| lane_wise(a, b, 16, |x, y| x * y)),
        ),
        (
            "pmulld",
            "pmulld %xmm1, %xmm0",
            Box::new(|a, b| lane_wise(a, b, 32, |x, y| x * y)),
        ),
        (
            "pmuludq",
            "pmuludq %xmm1, %xmm0",
            Box::new(|a, b| lane_wise(a, b, 64, |x, y| (x & 0xffff_ffff) * (y & 0xffff_ffff))),
        ),
        ("pxor", "pxor %xmm1, %xmm0", Box::new(|a, b| a ^ b)),
        ("xorps", "xorps %xmm1, %xmm0", Box::new(|a, b| a ^ b)),
        ("pand", "pand %xmm1, %xmm0", Box::new(|a, b| a & b)),
        ("por", "por %xmm1, %xmm0", Box::new(|a, b| a | b)),
        ("pandn", "pandn %xmm1, %xmm0", Box::new(|a, b| !a & b)),
        ("andnps", "andnps %xmm1, %xmm0", Box::new(|a, b| !a & b)),
        ("zero", "pxor %xmm0, %xmm0", Box::new(|_, _| 0)),
        ("pcmpeqb", "pcmpeqb %xmm1, %xmm0", equal(8)),
        ("pcmpeqw", "pcmpeqw %xmm1, %xmm0", equal(16)),
        ("pcmpeqd", "pcmpeqd %xmm1, %xmm0", equal(32)),
        ("pcmpeqq", "pcmpeqq %xmm1, %xmm0", equal(64)),
        ("pcmpgtb", "pcmpgtb %xmm1, %xmm0", greater(8)),
        ("pcmpgtw", "pcmpgtw %xmm1, %xmm0", greater(16)),
        ("pcmpgtd", "pcmpgtd %xmm1, %xmm0", greater(32)),
        ("pcmpgtq", "pcmpgtq %xmm1, %xmm0", greater(64)),
        ("psllw3", "psllw $3, %xmm0", left(16, 3)),
        ("psllw16", "psllw $16, %xmm0", left(16, 16)),
        ("pslld7", "pslld $7, %xmm0", left(32, 7)),
        ("psllq63", "psllq $63, %xmm0", left(64, 63)),
        ("psrlw5", "psrlw $5, %xmm0", right(16, 5)),
        ("psrld31", "psrld $31, %xmm0", right(32, 31)),
        ("psrlq64", "psrlq $64, %xmm0", right(64, 64)),
        ("psraw3", "psraw $3, %xmm0", arithmetic(16, 3)),
        ("psraw20", "psraw $20, %xmm0", arithmetic(16, 20)),
        ("psrad31", "psrad $31, %xmm0", arithmetic(32, 31)),
        ("pslldq", "pslldq $3, %xmm0", Box::new(|a, _| a << 24)),
        ("psrldq", "psrldq $5, %xmm0", Box::new(|a, _| a >> 40)),
        ("psrldq16", "psrldq $16, %xmm0", Box::new(|_, _| 0)),
        (
            "pshufd",
            "pshufd $0x1b, %xmm1, %xmm0",
            Box::new(move |_, b| {
                from_lanes(&(0..4).map(|i| pick(b, 0x1b, i)).collect::<Vec<_>>(), 32)
            }),
        ),
        (
            "pshuflw",
            "pshuflw $0xb1, %xmm1, %xmm0",
            Box::new(|_, b| {
                let words = lanes_of(b, 16);
                let mut out = words.clone();
                for i in 0..4 {
                    out[i] = words[(0xb1 >> (2 * i)) & 3];
                }
                from_lanes(&out, 16)
            }),
        ),
        (
            "pshufhw",
            "pshufhw $0x4e, %xmm1, %xmm0",
            Box::new(|_, b| {
                let words = lanes_of(b, 16);
                let mut out = words.clone();
                for i in 0..4 {
                    out[4 + i] = words[4 + ((0x4e >> (2 * i)) & 3)];
                }
                from_lanes(&out, 16)
            }),
        ),
        (
            "shufps",
            "shufps $0x93, %xmm1, %xmm0",
            Box::new(move |a, b| {
                from_lanes(
                    &[
                        pick(a, 0x93, 0),
                        pick(a, 0x93, 1),
                        pick(b, 0x93, 2),
                        pick(b, 0x93, 3),
                    ],
                    32,
                )
            }),
        ),
        ("punpcklbw", "punpcklbw %xmm1, %xmm0", unpack(8, false)),
        ("punpckhbw", "punpckhbw %xmm1, %xmm0", unpack(8, true)),
        ("punpcklwd", "punpcklwd %xmm1, %xmm0", unpack(16, false)),
        ("punpckhwd", "punpckhwd %xmm1, %xmm0", unpack(16, true)),
        ("punpckldq", "punpckldq %xmm1, %xmm0", unpack(32, false)),
        ("punpckhdq", "punpckhdq %xmm1, %xmm0", unpack(32, true)),
        ("punpcklqdq", "punpcklqdq %xmm1, %xmm0", unpack(64, false)),
        ("punpckhqdq", "punpckhqdq %xmm1, %xmm0", unpack(64, true)),
        (
            "palignr",
            "palignr $5, %xmm1, %xmm0",
            Box::new(|a, b| (b >> 40) | (a << 88)),
        ),
        ("palignr16", "palignr $16, %xmm1, %xmm0", Box::new(|a, _| a)),
        (
            "pshufb",
            "pshufb %xmm1, %xmm0",
            Box::new(|a, b| {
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
        ),
        (
            "pinsrw",
            "pinsrw $3, %edi, %xmm0",
            Box::new(|a, _| (a & !(0xffffu128 << 48)) | (a & 0xffff) << 48),
        ),
        (
            "pinsrb",
            "pinsrb $9, %edx, %xmm0",
            Box::new(|a, b| (a & !(0xffu128 << 72)) | (b & 0xff) << 72),
        ),
        (
            "pinsrd",
            "pinsrd $2, %ecx, %xmm0",
            Box::new(|a, b| (a & !(0xffff_ffffu128 << 64)) | ((b >> 64) & 0xffff_ffff) << 64),
        ),
        (
            "through_memory",
            "movdqu %xmm0, -40(%rsp)\n\tmovups -40(%rsp), %xmm2\n\tmovdqa %xmm2, %xmm0",
            Box::new(|a, _| a),
        ),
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
    // What leaves the register file for a general one, zero-extended.
    let scalars: Vec<(&str, &str, Reference)> = vec![
        (
            "pextrb",
            "pextrb $13, %xmm0, %eax",
            Box::new(|a, _| (a >> 104) & 0xff),
        ),
        (
            "pextrw",
            "pextrw $5, %xmm0, %eax",
            Box::new(|a, _| (a >> 80) & 0xffff),
        ),
        ("pextrd", "pextrd $3, %xmm0, %eax", Box::new(|a, _| a >> 96)),
        ("movd", "movd %xmm1, %eax", Box::new(|_, b| b & 0xffff_ffff)),
        (
            "pmovmskb",
            "pmovmskb %xmm0, %eax",
            Box::new(|a, _| {
                lanes_of(a, 8)
                    .into_iter()
                    .enumerate()
                    .fold(0, |m, (i, byte)| m | (byte >> 7) << i)
            }),
        ),
    ];
    for (name, body, _) in &scalars {
        source += &format!("\t.globl {name}\n{name}:\n{prologue}\t{body}\n\tret\n");
    }
    let (program, failed) = translate_source("x86-64", &source);
    assert!(failed.is_empty(), "{failed:?}");
    program.check().unwrap();
    let values: [u128; 6] = [
        0,
        u128::MAX,
        0x8000_0000_0000_0000_8000_0000_0000_0000,
        0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
        0x7f80_ff01_8000_7fff_0080_8f0f_f00f_1234,
        0xdead_beef_0bad_f00d_8899_aabb_ccdd_eeff,
    ];
    let mut pairs = Vec::new();
    for &a in &values {
        for &b in &values {
            pairs.push((a, b));
        }
        // Lanes that agree and lanes that do not, for the comparisons.
        pairs.push((a, a ^ 0x00ff_0000_0000_0001_0000_ff00_0000_0080));
    }
    let run = |name: &str, a: u128, b: u128| {
        let arguments = [a as u64, (a >> 64) as u64, b as u64, (b >> 64) as u64];
        u128::from(run_x86_64(&program, name, &arguments))
    };
    for &(a, b) in &pairs {
        for (name, _, reference) in &cases {
            let got = run(&format!("{name}_lo"), a, b) | run(&format!("{name}_hi"), a, b) << 64;
            assert_eq!(got, reference(a, b), "{name} {a:#x} {b:#x}");
        }
        for (name, _, reference) in &scalars {
            assert_eq!(run(name, a, b), reference(a, b), "{name} {a:#x} {b:#x}");
        }
    }
}

/// A shift by a count in a register shifts every lane by the count's low quad, and
/// a count past the lane clears it, or fills it with its sign, without a branch.
#[test]
fn sse_shifts_by_a_register_run() {
    let shifts = [
        ("psllw", 16u32, 0u8),
        ("pslld", 32, 0),
        ("psllq", 64, 0),
        ("psrlw", 16, 1),
        ("psrld", 32, 1),
        ("psrlq", 64, 1),
        ("psraw", 16, 2),
        ("psrad", 32, 2),
    ];
    let mut source = String::new();
    for (name, _, _) in &shifts {
        for (half, out) in [("lo", "movq %xmm0, %rax"), ("hi", "pextrq $1, %xmm0, %rax")] {
            source += &format!(
                "\t.globl {name}_{half}\n{name}_{half}:\n\tmovq %rdi, %xmm0\n\tpinsrq $1, %rsi, %xmm0\n\tmovq %rdx, %xmm1\n\tpinsrq $1, %rcx, %xmm1\n\t{name} %xmm1, %xmm0\n\t{out}\n\tret\n"
            );
        }
    }
    let (program, failed) = translate_source("x86-64", &source);
    assert!(failed.is_empty(), "{failed:?}");
    program.check().unwrap();
    for a in [
        0x8000_7fff_0123_4567_89ab_cdef_f00d_beefu128,
        0xffff_0000_8000_0001_7fff_ffff_8000_0000,
    ] {
        // The high quad of the count is ignored.
        for count in [0u64, 1, 7, 15, 16, 31, 32, 63, 64, 65, 1 << 40, u64::MAX] {
            for &(name, bits, kind) in &shifts {
                let arguments = [a as u64, (a >> 64) as u64, count, 0xffff];
                let got = u128::from(run_x86_64(&program, &format!("{name}_lo"), &arguments))
                    | u128::from(run_x86_64(&program, &format!("{name}_hi"), &arguments)) << 64;
                let expected = lane_wise(a, 0, bits, |x, _| match kind {
                    0 if count < u64::from(bits) => x << count,
                    1 if count < u64::from(bits) => x >> count,
                    2 => (signed(x, bits) >> count.min(u64::from(bits) - 1)) as u128,
                    _ => 0,
                });
                assert_eq!(got, expected, "{name} {a:#x} by {count}");
            }
        }
    }
}

/// `shrd` and `shld` on words: the count is masked to five bits, past the width, so
/// a count of 16 leaves the source and its last bit out in the carry, and a count of
/// zero changes nothing, flags included; no shift the program runs is by the width.
#[test]
fn word_double_shifts_run() {
    let mut source = String::new();
    for op in ["shrd", "shld"] {
        source += &format!(
            "\t.globl {op}_word\n{op}_word:\n\tmovq %rdx, %rcx\n\t{op}w %cl, %si, %di\n\
             \tmovzwl %di, %eax\n\tret\n\
             \t.globl {op}_carry\n{op}_carry:\n\tmovq %rdx, %rcx\n\tstc\n\t{op}w %cl, %si, %di\n\
             \tsbbq %rax, %rax\n\tret\n"
        );
    }
    let (program, failed) = translate_source("x86-64", &source);
    assert!(failed.is_empty(), "{failed:?}");
    program.check().unwrap();
    for (a, s) in [
        (0x8001u64, 0x7ffe),
        (0x1234, 0xabcd),
        (0xffff, 0),
        (0, 0xffff),
    ] {
        for count in [0u64, 1, 5, 15, 16, 48] {
            let c = count & 31;
            let (right, right_carry) = if c == 0 {
                (a, 1)
            } else {
                let both = s << 16 | a;
                ((both >> c) & 0xffff, (both >> (c - 1)) & 1)
            };
            let (left, left_carry) = if c == 0 {
                (a, 1)
            } else {
                let both = a << 16 | s;
                (((both << c) >> 16) & 0xffff, (both >> (32 - c)) & 1)
            };
            let arguments = [a | 0xdead_0000, s, count];
            let case = format!("{a:#x} {s:#x} by {count}");
            assert_eq!(
                run_x86_64(&program, "shrd_word", &arguments),
                right,
                "shrd {case}"
            );
            assert_eq!(
                run_x86_64(&program, "shld_word", &arguments),
                left,
                "shld {case}"
            );
            assert_eq!(
                run_x86_64(&program, "shrd_carry", &arguments),
                right_carry.wrapping_neg(),
                "shrd carry {case}"
            );
            assert_eq!(
                run_x86_64(&program, "shld_carry", &arguments),
                left_carry.wrapping_neg(),
                "shld carry {case}"
            );
        }
    }
}

/// A double shift by one sets the overflow flag when the sign changes.
#[test]
fn double_shift_by_one_sets_overflow_on_a_sign_change() {
    let source = "\
\t.globl shld_overflow
shld_overflow:
\tshldq $1, %rsi, %rdi
\tseto %al
\tmovzbl %al, %eax
\tret
\t.globl shrd_overflow
shrd_overflow:
\tshrdq $1, %rsi, %rdi
\tseto %al
\tmovzbl %al, %eax
\tret
\t.globl shldw_overflow
shldw_overflow:
\tshldw $1, %si, %di
\tseto %al
\tmovzbl %al, %eax
\tret
";
    let (program, failed) = translate_source("x86-64", source);
    assert!(failed.is_empty(), "{failed:?}");
    program.check().unwrap();
    let sign = 1u64 << 63;
    for (a, s) in [
        (sign >> 1, 0u64),
        (sign, 0),
        (0, sign),
        (1, 1),
        (sign, 1),
        (sign | 1, 0),
    ] {
        let left = (a << 1) | (s >> 63);
        assert_eq!(
            run_x86_64(&program, "shld_overflow", &[a, s]),
            ((left ^ a) >> 63),
            "shld {a:#x} {s:#x}"
        );
        let right = (a >> 1) | (s << 63);
        assert_eq!(
            run_x86_64(&program, "shrd_overflow", &[a, s]),
            ((right ^ a) >> 63),
            "shrd {a:#x} {s:#x}"
        );
        let (word, source) = (a >> 48, s >> 48);
        let left = ((word << 1) | (source >> 15)) & 0xffff;
        assert_eq!(
            run_x86_64(&program, "shldw_overflow", &[a >> 48, s >> 48]),
            ((left ^ word) >> 15) & 1,
            "shldw {word:#x} {source:#x}"
        );
    }
}
