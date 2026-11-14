//! Runs the lifted register transfers of clang's code for `fixtures/lift/lift.c` in a
//! small interpreter, and checks each function computes what the C source says.
//!
//! This checks the lifting tables' meaning, not just their coverage: a wrong carry
//! polarity, a swapped comparison or a missed sign extension changes a result here.

use std::collections::HashMap;
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, AttributeValue, ByteOrder, MachineNode, NodeId, Tree};
use uast_semantic::machine::{
    Behaviour, BitOp, Comparison, ControlEffect, Effect, Flag, LiftedProgram, Location,
    MachineLifter, RegisterRef, Target, Transfer, UnaryBitOp, Value,
};

/// The address a function returns to when it is done.
const SENTINEL: u64 = 0xdead_0000;
/// Where the stack starts.
const STACK: u64 = 0x8000_0000;
/// Where argument buffers live.
const DATA: u64 = 0x1000_0000;

/// How one target passes arguments and returns.
struct Convention {
    fixture: &'static str,
    isa: &'static str,
    syntax: AssemblySyntax,
    order: Option<ByteOrder>,
    /// Argument registers, in order; empty for the stack (i386).
    arguments: &'static [&'static str],
    result: &'static str,
    stack: &'static str,
    /// The link register, or `None` when calls push the return address.
    link: Option<&'static str>,
}

const TARGETS: [Convention; 10] = [
    Convention {
        fixture: "x86_64-linux-gnu",
        isa: "x86-64",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &["rdi", "rsi", "rdx", "rcx"],
        result: "rax",
        stack: "rsp",
        link: None,
    },
    Convention {
        fixture: "x86_64-linux-gnu-intel",
        isa: "x86-64",
        syntax: AssemblySyntax::Intel,
        order: None,
        arguments: &["rdi", "rsi", "rdx", "rcx"],
        result: "rax",
        stack: "rsp",
        link: None,
    },
    Convention {
        fixture: "i386-linux-gnu",
        isa: "x86",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &[],
        result: "eax",
        stack: "esp",
        link: None,
    },
    Convention {
        fixture: "aarch64-linux-gnu",
        isa: "aarch64",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &["x0", "x1", "x2", "x3"],
        result: "x0",
        stack: "sp",
        link: Some("x30"),
    },
    Convention {
        fixture: "armv7-linux-gnueabi",
        isa: "arm",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &["r0", "r1", "r2", "r3"],
        result: "r0",
        stack: "sp",
        link: Some("lr"),
    },
    Convention {
        fixture: "thumbv7-linux-gnueabi",
        isa: "thumb",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &["r0", "r1", "r2", "r3"],
        result: "r0",
        stack: "sp",
        link: Some("lr"),
    },
    Convention {
        fixture: "riscv64-linux-gnu",
        isa: "riscv64",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &["a0", "a1", "a2", "a3"],
        result: "a0",
        stack: "sp",
        link: Some("ra"),
    },
    Convention {
        fixture: "riscv32-linux-gnu",
        isa: "riscv32",
        syntax: AssemblySyntax::Gnu,
        order: None,
        arguments: &["a0", "a1", "a2", "a3"],
        result: "a0",
        stack: "sp",
        link: Some("ra"),
    },
    Convention {
        fixture: "mips-linux-gnu",
        isa: "mips",
        syntax: AssemblySyntax::Gnu,
        order: Some(ByteOrder::Big),
        arguments: &["a0", "a1", "a2", "a3"],
        result: "v0",
        stack: "sp",
        link: Some("ra"),
    },
    Convention {
        fixture: "mips64el-linux-gnuabi64",
        isa: "mips64",
        syntax: AssemblySyntax::Gnu,
        order: Some(ByteOrder::Little),
        arguments: &["a0", "a1", "a2", "a3"],
        result: "v0",
        stack: "sp",
        link: Some("ra"),
    },
];

fn mask(bits: u16) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    }
}

fn signed(value: u64, bits: u16) -> i64 {
    let shift = 64 - u32::from(bits.min(64));
    ((value << shift) as i64) >> shift
}

/// A lifted program, ready to run.
struct Machine {
    tree: Tree,
    source: String,
    program: LiftedProgram,
    order: ByteOrder,
    /// The instruction index each label names.
    labels: HashMap<String, usize>,
    registers: HashMap<String, u64>,
    flags: HashMap<Flag, bool>,
    memory: HashMap<u64, u8>,
    /// The register-file names the convention uses, resolved to whole registers by
    /// writing through the lifter's own names: `name -> (whole, bits)`.
    word: u16,
}

impl Machine {
    fn new(target: &Convention) -> Self {
        let path = format!(
            "{}/tests/fixtures/lift/{}.s",
            env!("CARGO_MANIFEST_DIR"),
            target.fixture
        );
        let source = std::fs::read_to_string(path).unwrap();
        let mut reader = AssemblyReader::new(target.isa.parse().unwrap(), target.syntax);
        if let Some(order) = target.order {
            reader = reader.with_byte_order(order);
        }
        let tree = reader.read(&source).unwrap();
        let program = MachineLifter::lift(&tree, source.as_bytes())
            .unwrap()
            .remove(0);
        let mut labels = HashMap::new();
        let mut pending = Vec::new();
        let mut index = 0;
        for id in tree.subtree_ids(program.program) {
            match MachineNode::from_type(tree.node(id).node_type) {
                Some(MachineNode::Label) => {
                    if let Some(AttributeValue::Text(name)) = tree.node(id).attribute("name") {
                        pending.push(name.clone());
                    }
                }
                Some(MachineNode::Instruction) => {
                    for name in pending.drain(..) {
                        labels.insert(name, index);
                    }
                    index += 1;
                }
                _ => {}
            }
        }
        let order = program.byte_order.unwrap();
        let word = program.isa.word_bits().unwrap();
        Self {
            tree,
            source,
            program,
            order,
            labels,
            registers: HashMap::new(),
            flags: HashMap::new(),
            memory: HashMap::new(),
            word,
        }
    }

    fn text(&self, node: NodeId) -> &str {
        let span = self.tree.node(node).span;
        &self.source[span.start as usize..span.end as usize]
    }

    /// The whole register a convention name denotes, found by lifting a move into it.
    fn whole(&self, name: &str) -> String {
        name_of(self.program.isa.as_str(), name)
    }

    fn set(&mut self, name: &str, value: u64) {
        let whole = self.whole(name);
        self.registers.insert(whole, value & mask(self.word));
    }

    fn get(&self, name: &str) -> u64 {
        self.registers.get(&self.whole(name)).copied().unwrap_or(0)
    }

    fn load(&self, address: u64, bytes: u16, order: Option<ByteOrder>) -> u64 {
        let mut value = 0u64;
        for i in 0..u64::from(bytes) {
            let byte = u64::from(*self.memory.get(&(address.wrapping_add(i))).unwrap_or(&0));
            match order {
                Some(ByteOrder::Big) => value = (value << 8) | byte,
                _ => value |= byte << (8 * i),
            }
        }
        value
    }

    fn store(&mut self, address: u64, bytes: u16, order: Option<ByteOrder>, value: u64) {
        for i in 0..u64::from(bytes) {
            let byte = match order {
                Some(ByteOrder::Big) => value >> (8 * (u64::from(bytes) - 1 - i)),
                _ => value >> (8 * i),
            };
            self.memory.insert(address.wrapping_add(i), byte as u8);
        }
    }

    fn read_register(&self, register: &RegisterRef) -> u64 {
        let whole = self.registers.get(&register.name).copied().unwrap_or(0);
        (whole >> register.offset) & mask(register.bits)
    }

    fn evaluate(&self, value: &Value, address: u64) -> u64 {
        let bits = value.bits();
        let result = match value {
            Value::Constant { value, .. } => *value,
            Value::Read(location) => match location.as_ref() {
                Location::Register(register) => self.read_register(register),
                Location::Flag(flag) => u64::from(*self.flags.get(flag).unwrap_or(&false)),
                Location::Memory {
                    address: at,
                    bytes,
                    order,
                } => self.load(self.evaluate(at, address), *bytes, *order),
            },
            Value::Binary { op, left, right } => {
                let width = left.bits();
                let a = self.evaluate(left, address);
                let b = self.evaluate(right, address);
                match op {
                    BitOp::Add => a.wrapping_add(b),
                    BitOp::Subtract => a.wrapping_sub(b),
                    BitOp::Multiply => a.wrapping_mul(b),
                    BitOp::UnsignedDivide => a.checked_div(b).unwrap_or(0),
                    BitOp::SignedDivide => {
                        signed(a, width).checked_div(signed(b, width)).unwrap_or(0) as u64
                    }
                    BitOp::UnsignedRemainder => a.checked_rem(b).unwrap_or(0),
                    BitOp::SignedRemainder => {
                        signed(a, width).checked_rem(signed(b, width)).unwrap_or(0) as u64
                    }
                    BitOp::And => a & b,
                    BitOp::Or => a | b,
                    BitOp::Xor => a ^ b,
                    BitOp::ShiftLeft => {
                        if b >= u64::from(width) {
                            0
                        } else {
                            a << b
                        }
                    }
                    BitOp::LogicalShiftRight => {
                        if b >= u64::from(width) {
                            0
                        } else {
                            a >> b
                        }
                    }
                    BitOp::ArithmeticShiftRight => {
                        (signed(a, width) >> b.min(u64::from(width) - 1)) as u64
                    }
                    BitOp::RotateRight => {
                        let b = b % u64::from(width);
                        if b == 0 {
                            a
                        } else {
                            (a >> b) | (a << (u64::from(width) - b))
                        }
                    }
                }
            }
            // This executor holds 64 bits; vectors run through their translation.
            Value::Lanes { .. } => panic!("lanes past 64 bits: {value}"),
            Value::Unary { op, operand } => {
                let a = self.evaluate(operand, address);
                match op {
                    UnaryBitOp::Not => !a,
                    UnaryBitOp::Negate => a.wrapping_neg(),
                    UnaryBitOp::ByteSwap => a.swap_bytes() >> (64 - u32::from(bits)),
                }
            }
            Value::Compare { op, left, right } => {
                let width = left.bits();
                let a = self.evaluate(left, address);
                let b = self.evaluate(right, address);
                let (sa, sb) = (signed(a, width), signed(b, width));
                u64::from(match op {
                    Comparison::Equal => a == b,
                    Comparison::NotEqual => a != b,
                    Comparison::UnsignedLess => a < b,
                    Comparison::UnsignedLessOrEqual => a <= b,
                    Comparison::SignedLess => sa < sb,
                    Comparison::SignedLessOrEqual => sa <= sb,
                })
            }
            Value::ZeroExtend { value, .. } | Value::Truncate { value, .. } => {
                self.evaluate(value, address)
            }
            Value::SignExtend { value, .. } => {
                signed(self.evaluate(value, address), value.bits()) as u64
            }
            Value::Select {
                condition,
                then,
                otherwise,
            } => {
                if self.evaluate(condition, address) != 0 {
                    self.evaluate(then, address)
                } else {
                    self.evaluate(otherwise, address)
                }
            }
            Value::InstructionAddress { .. } => address,
            Value::NextAddress { .. } => address + 1,
            Value::Undefined { .. } => 0,
            Value::Symbol { .. } | Value::Relocation { .. } => {
                panic!("the functions run here use no symbols as data")
            }
        };
        result & mask(bits)
    }

    /// Applies `transfers` together: every value from the state before.
    fn apply(&mut self, transfers: &[Transfer], address: u64) {
        let values: Vec<u64> = transfers
            .iter()
            .map(|transfer| self.evaluate(&transfer.value, address))
            .collect();
        let places: Vec<Option<(u64, u16, Option<ByteOrder>)>> = transfers
            .iter()
            .map(|transfer| match &transfer.destination {
                Location::Memory {
                    address: at,
                    bytes,
                    order,
                } => Some((self.evaluate(at, address), *bytes, *order)),
                _ => None,
            })
            .collect();
        for ((transfer, value), place) in transfers.iter().zip(values).zip(places) {
            match &transfer.destination {
                Location::Register(register) => {
                    let whole = self.registers.entry(register.name.clone()).or_insert(0);
                    let field = mask(register.bits) << register.offset;
                    *whole = (*whole & !field) | ((value << register.offset) & field);
                }
                Location::Flag(flag) => {
                    self.flags.insert(*flag, value != 0);
                }
                Location::Memory { .. } => {
                    let (at, bytes, order) = place.unwrap();
                    self.store(at, bytes, order, value);
                }
            }
        }
    }

    fn effect(&self, index: usize) -> &Effect {
        match &self.program.instructions[index].behaviour {
            Behaviour::Known(effect) => effect,
            Behaviour::Opaque(_) => panic!("instruction {index} is opaque"),
        }
    }

    fn target(&self, target: &Target, address: u64) -> u64 {
        match target {
            Target::Symbol(node) => self.labels[self.text(*node)] as u64,
            Target::Address(address) => *address,
            Target::Computed(value) => self.evaluate(value, address),
        }
    }

    /// Runs from `function` until it returns to the sentinel, and gives the result
    /// register. Instruction `i` is at address `i`, so a call's return address is the
    /// next index.
    fn run(&mut self, target: &Convention, function: &str) -> u64 {
        let mut at = self.labels[function];
        for _ in 0..100_000 {
            let effect = self.effect(at).clone();
            let address = at as u64;
            let taken = effect
                .guard
                .as_ref()
                .is_none_or(|guard| self.evaluate(guard, address) != 0);
            if !taken {
                at += 1;
                continue;
            }
            // Where control goes, from the state before the instruction.
            let next = match &effect.control {
                ControlEffect::FallThrough => None,
                ControlEffect::Jump(to) | ControlEffect::Call(to) => Some(self.target(to, address)),
                ControlEffect::Return(to) => Some(self.evaluate(to, address)),
                other => panic!("{other:?} in a leaf function"),
            };
            self.apply(&effect.transfers, address);
            if effect.delay_slot {
                let slot = self.effect(at + 1).clone();
                assert!(slot.guard.is_none());
                self.apply(&slot.transfers, address + 1);
            }
            match next {
                None => at += 1,
                Some(next) if next == SENTINEL & mask(self.word) => {
                    return self.get(target.result);
                }
                Some(next) => at = next as usize,
            }
        }
        panic!("{function} did not return");
    }

    /// Calls `function` with `arguments` under `target`'s convention.
    fn call(&mut self, target: &Convention, function: &str, arguments: &[i64]) -> u64 {
        self.registers.clear();
        self.flags.clear();
        self.set(target.stack, STACK);
        let word = u64::from(self.word / 8);
        if target.arguments.is_empty() {
            // cdecl: the return address, then the arguments, on the stack.
            for (i, argument) in arguments.iter().enumerate() {
                self.store(
                    STACK + word * (i as u64 + 1),
                    4,
                    Some(self.order),
                    *argument as u64,
                );
            }
        } else {
            for (name, argument) in target.arguments.iter().zip(arguments) {
                self.set(name, *argument as u64);
            }
        }
        match target.link {
            Some(link) => self.set(link, SENTINEL),
            None => self.store(STACK, self.word / 8, Some(self.order), SENTINEL),
        }
        self.run(target, function)
    }
}

/// The whole register a calling-convention name denotes on `isa`.
fn name_of(isa: &str, name: &str) -> String {
    let abi = |names: &[&str], prefix: &str| {
        names
            .iter()
            .position(|n| *n == name)
            .map(|n| format!("{prefix}{n}"))
    };
    match isa {
        "riscv64" | "riscv32" => abi(
            &[
                "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2",
                "a3",
            ],
            "x",
        ),
        "mips" | "mips64" => abi(
            &[
                "zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4",
                "t5", "t6", "t7", "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "t8", "t9", "k0",
                "k1", "gp", "sp", "fp", "ra",
            ],
            "r",
        ),
        "arm" | "thumb" => match name {
            "sp" => Some("r13".into()),
            "lr" => Some("r14".into()),
            _ => None,
        },
        "aarch64" => None,
        _ => None,
    }
    .unwrap_or_else(|| name.to_string())
}

fn each(check: impl Fn(&Convention, &mut Machine)) {
    for target in &TARGETS {
        let mut machine = Machine::new(target);
        check(target, &mut machine);
    }
}

fn int(value: u64) -> i64 {
    signed(value, 32)
}

#[test]
fn sum_adds_an_array() {
    each(|target, machine| {
        let values: [i32; 5] = [1, 2, 3, 4, 5];
        for (i, value) in values.iter().enumerate() {
            machine.store(DATA + 4 * i as u64, 4, Some(machine.order), *value as u64);
        }
        let memory = machine.memory.clone();
        let result = machine.call(target, "sum", &[DATA as i64, 5]);
        assert_eq!(int(result), 15, "{}", target.fixture);
        machine.memory = memory;
        let result = machine.call(target, "sum", &[DATA as i64, 0]);
        assert_eq!(int(result), 0, "{}", target.fixture);
    });
}

#[test]
fn scale_branches_and_shifts() {
    each(|target, machine| {
        assert_eq!(
            machine.call(target, "scale", &[200, 2]) as u32,
            (200u32 << 2) ^ (200 >> 3),
            "{}",
            target.fixture
        );
        assert_eq!(
            machine.call(target, "scale", &[10, 5]) as u32,
            37,
            "{}",
            target.fixture
        );
    });
}

#[test]
fn widen_extends_each_width() {
    each(|target, machine| {
        let result = machine.call(target, "widen", &[-5, -3, 200]);
        let result = signed(result, machine.word);
        assert_eq!(result, -208, "{}", target.fixture);
    });
}

#[test]
fn clamp_compares_signed() {
    each(|target, machine| {
        for (x, expected) in [(5, 5), (-3, 0), (42, 10), (i32::MIN as i64, 0)] {
            let result = machine.call(target, "clamp", &[x, 0, 10]);
            assert_eq!(int(result), expected, "{} clamp({x})", target.fixture);
        }
    });
}

#[test]
fn count_bits_loops_until_zero() {
    each(|target, machine| {
        let result = machine.call(target, "count_bits", &[0xF0F0_0001]);
        assert_eq!(int(result), 9, "{}", target.fixture);
    });
}

#[test]
fn copy_moves_bytes() {
    each(|target, machine| {
        let text = b"hello";
        for (i, byte) in text.iter().enumerate() {
            machine.memory.insert(DATA + i as u64, *byte);
        }
        let memory = machine.memory.clone();
        machine.call(target, "copy", &[(DATA + 0x100) as i64, DATA as i64, 5]);
        let copied: Vec<u8> = (0..5)
            .map(|i| *machine.memory.get(&(DATA + 0x100 + i)).unwrap_or(&0))
            .collect();
        assert_eq!(copied, text, "{}", target.fixture);
        machine.memory = memory;
    });
}
