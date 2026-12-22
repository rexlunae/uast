use super::run_value::RunValue;
use super::signal::Signal;
use std::collections::HashMap;
use uast_core::ByteOrder;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind, Literal, Program, Signedness, Statement, UnaryOp,
    ValueType,
};

/// What a declared function does, given the memory and its arguments.
pub type External = dyn Fn(&HashMap<u64, u8>, &[RunValue]) -> RunValue;

/// Runs functions of a semantic program over a byte-addressed memory.
pub struct Interpreter<'a> {
    program: &'a Program,
    pub memory: HashMap<u64, u8>,
    /// What each declared function does, by name.
    pub externals: HashMap<String, Box<External>>,
    /// Statements left to run before giving up.
    pub budget: usize,
    /// Where each global lives in `memory`.
    globals: HashMap<String, u64>,
}

/// Where globals are laid out.
const GLOBALS: u64 = 0x2000_0000;

/// The bytes of a global's constant initial value, little-endian: literals,
/// arrays of them, and zero.
fn initial(program: &Program, value: &Expression, at: u64, memory: &mut HashMap<u64, u8>) {
    match &value.kind {
        ExpressionKind::Literal(Literal::Fixed { value, bits, .. }) => {
            let number = value
                .parse::<u128>()
                .unwrap_or_else(|_| value.parse::<i128>().unwrap() as u128);
            for byte in 0..u64::from(bits.div_ceil(8)) {
                memory.insert(at + byte, (number >> (byte * 8)) as u8);
            }
        }
        ExpressionKind::Array {
            value_type,
            elements,
        } => {
            let ValueType::Aggregate(id) = value_type else {
                panic!("an array of {value_type:?}");
            };
            let Some(uast_semantic::TypeDefinition::Array { element, .. }) =
                program.definition(*id)
            else {
                panic!("not an array");
            };
            let size = program.layout(*element).expect("an element layout").size;
            for (index, element) in elements {
                initial(program, element, at + index * size, memory);
            }
        }
        ExpressionKind::Zero(_) | ExpressionKind::Text { .. } => {}
        other => panic!("no initial value {other:?} in a translation"),
    }
}

/// Whether `label` stands somewhere in `statement`.
fn holds(statement: &Statement, label: &str) -> bool {
    match statement {
        Statement::Label { name } => name == label,
        Statement::If {
            then_body,
            else_body,
            ..
        } => then_body.iter().chain(else_body).any(|s| holds(s, label)),
        Statement::While { body, .. } => body.iter().any(|s| holds(s, label)),
        _ => false,
    }
}

impl<'a> Interpreter<'a> {
    pub fn new(program: &'a Program) -> Self {
        let mut memory = HashMap::new();
        let mut globals = HashMap::new();
        let mut next = GLOBALS;
        for global in &program.globals {
            let layout = program
                .layout(global.value_type)
                .expect("a global's layout");
            next = next.div_ceil(layout.align.max(1)) * layout.align.max(1);
            initial(program, &global.value, next, &mut memory);
            globals.insert(global.name.clone(), next);
            next += layout.size;
        }
        Self {
            program,
            memory,
            externals: HashMap::new(),
            budget: 1_000_000,
            globals,
        }
    }

    pub fn call(&mut self, name: &str, arguments: &[RunValue]) -> RunValue {
        if let Some(function) = self.program.functions.iter().find(|f| f.name == name) {
            assert_eq!(function.parameters.len(), arguments.len(), "{name}");
            let mut frame: HashMap<String, RunValue> = function
                .parameters
                .iter()
                .zip(arguments)
                .map(|(parameter, value)| (parameter.name.clone(), *value))
                .collect();
            let mut target = None;
            loop {
                match self.run(&function.body, &mut frame, &mut target) {
                    Signal::Return(value) => return value,
                    Signal::Goto(label) => target = Some(label),
                    Signal::Normal => return RunValue::Unit,
                    _ => panic!("{name}: a break or continue left the function"),
                }
            }
        }
        let external = self
            .externals
            .get(name)
            .unwrap_or_else(|| panic!("no function {name}"));
        external(&self.memory, arguments)
    }

    fn run(
        &mut self,
        body: &[Statement],
        frame: &mut HashMap<String, RunValue>,
        target: &mut Option<String>,
    ) -> Signal {
        for statement in body {
            if let Some(label) = target.as_deref()
                && !holds(statement, label)
            {
                continue;
            }
            assert!(self.budget > 0, "the program runs on and on");
            self.budget -= 1;
            let signal = match statement {
                Statement::ForEach { .. }
                | Statement::Try { .. }
                | Statement::Raise { .. }
                | Statement::Remove { .. }
                | Statement::Spread { .. }
                | Statement::Unbind { .. } => panic!("a dynamic statement in a machine program"),
                Statement::Set { .. }
                | Statement::Push { .. }
                | Statement::Match { .. }
                | Statement::Defer { .. }
                | Statement::TypedTry { .. }
                | Statement::TypedRaise { .. }
                | Statement::VolatileStore { .. }
                | Statement::Fence { .. }
                | Statement::MapInsert { .. }
                | Statement::SetInsert { .. }
                | Statement::ContainerRemove { .. }
                | Statement::Select { .. } => {
                    panic!("lifted programs do not use high-level statements: {statement:?}")
                }
                Statement::Let { name, value, .. } | Statement::Assign { name, value, .. } => {
                    let value = self.evaluate(value, frame);
                    frame.insert(name.clone(), value);
                    Signal::Normal
                }
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    let take = match target.as_deref() {
                        Some(label) => then_body.iter().any(|s| holds(s, label)),
                        None => self.evaluate(condition, frame) == RunValue::Boolean(true),
                    };
                    self.run(if take { then_body } else { else_body }, frame, target)
                }
                Statement::While {
                    condition,
                    body,
                    label,
                } => loop {
                    if target.is_none()
                        && self.evaluate(condition, frame) != RunValue::Boolean(true)
                    {
                        break Signal::Normal;
                    }
                    let mine = |named: &Option<String>| named.is_none() || named == label;
                    match self.run(body, frame, target) {
                        Signal::Normal => {}
                        Signal::Continue(named) if mine(&named) => {}
                        Signal::Break(named) if mine(&named) => break Signal::Normal,
                        Signal::Goto(to) if body.iter().any(|s| holds(s, &to)) => {
                            *target = Some(to);
                        }
                        other => break other,
                    }
                },
                Statement::Return { value } => Signal::Return(self.evaluate(value, frame)),
                Statement::Print { .. } => Signal::Normal,
                Statement::Assert { condition } => {
                    assert_eq!(
                        self.evaluate(condition, frame),
                        RunValue::Boolean(true),
                        "an assertion failed"
                    );
                    Signal::Normal
                }
                Statement::Evaluate { value } => {
                    self.evaluate(value, frame);
                    Signal::Normal
                }
                Statement::Store {
                    address,
                    value,
                    order,
                } => {
                    let RunValue::Pointer(address) = self.evaluate(address, frame) else {
                        panic!("a store through no pointer");
                    };
                    let value = self.evaluate(value, frame);
                    let bytes = match value {
                        RunValue::Fixed { bits, .. } => usize::from(bits.div_ceil(8)),
                        RunValue::Vector { lanes, bits, .. } => usize::from((lanes * bits) / 8),
                        _ => 8,
                    };
                    let bits = value.bits();
                    for index in 0..bytes {
                        let shift = match order {
                            Some(ByteOrder::Big) => (bytes - 1 - index) * 8,
                            _ => index * 8,
                        };
                        self.memory
                            .insert(address + index as u64, (bits >> shift) as u8);
                    }
                    Signal::Normal
                }
                Statement::Break { label } => Signal::Break(label.clone()),
                Statement::Continue { label } => Signal::Continue(label.clone()),
                Statement::Goto { label } => Signal::Goto(label.clone()),
                Statement::Label { name } => {
                    if target.as_deref() == Some(name) {
                        *target = None;
                    }
                    Signal::Normal
                }
            };
            if !matches!(signal, Signal::Normal) {
                return signal;
            }
        }
        Signal::Normal
    }

    fn evaluate(&mut self, expression: &Expression, frame: &HashMap<String, RunValue>) -> RunValue {
        match &expression.kind {
            ExpressionKind::Map { .. }
            | ExpressionKind::Tuple { .. }
            | ExpressionKind::Function { .. }
            | ExpressionKind::FunctionAddress { .. }
            | ExpressionKind::Invoke { .. }
            | ExpressionKind::CallAddress { .. }
            | ExpressionKind::Conditional { .. }
            | ExpressionKind::Slice { .. }
            | ExpressionKind::Import { .. }
            | ExpressionKind::Namespace { .. }
            | ExpressionKind::Class { .. }
            | ExpressionKind::Bound { .. }
            | ExpressionKind::Assign { .. } => panic!("a dynamic expression in a machine program"),
            ExpressionKind::Address(place) if place.path.is_empty() => {
                RunValue::Pointer(*self.globals.get(&place.root).unwrap_or_else(|| {
                    panic!("only globals' addresses are taken, not {}", place.root)
                }))
            }
            ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Record { .. }
            | ExpressionKind::Array { .. }
            | ExpressionKind::Zero(_)
            | ExpressionKind::Address(_)
            | ExpressionKind::Target { .. }
            | ExpressionKind::Own { .. }
            | ExpressionKind::Repeat { .. }
            | ExpressionKind::Resize { .. }
            | ExpressionKind::Text { .. }
            | ExpressionKind::Measure { .. }
            | ExpressionKind::Count { .. }
            | ExpressionKind::Duplicate { .. }
            | ExpressionKind::Move { .. }
            | ExpressionKind::Borrow { .. }
            | ExpressionKind::New { .. }
            | ExpressionKind::Sequence { .. }
            | ExpressionKind::Length { .. }
            | ExpressionKind::CheckedBinary { .. }
            | ExpressionKind::CheckedUnary { .. }
            | ExpressionKind::Variant { .. }
            | ExpressionKind::Some { .. }
            | ExpressionKind::None { .. }
            | ExpressionKind::Closure { .. }
            | ExpressionKind::CallValue { .. }
            | ExpressionKind::Share { .. }
            | ExpressionKind::CloneRef { .. }
            | ExpressionKind::Downgrade { .. }
            | ExpressionKind::Upgrade { .. }
            | ExpressionKind::CellNew { .. }
            | ExpressionKind::CellGet { .. }
            | ExpressionKind::CellSet { .. }
            | ExpressionKind::IsInstance { .. }
            | ExpressionKind::Downcast { .. }
            | ExpressionKind::Await { .. }
            | ExpressionKind::Yield { .. }
            | ExpressionKind::Atomic { .. }
            | ExpressionKind::VolatileLoad { .. }
            | ExpressionKind::Spawn { .. }
            | ExpressionKind::Join { .. }
            | ExpressionKind::ChannelNew { .. }
            | ExpressionKind::Send { .. }
            | ExpressionKind::Receive { .. }
            | ExpressionKind::TypedTuple { .. }
            | ExpressionKind::TypedMap { .. }
            | ExpressionKind::SetLiteral { .. }
            | ExpressionKind::MapGet { .. }
            | ExpressionKind::MapContains { .. }
            | ExpressionKind::ContainerLen { .. } => {
                panic!(
                    "lifted programs hold no records, arrays, objects, lists, references or addresses of variables"
                )
            }
            ExpressionKind::Literal(literal) => match literal {
                Literal::Fixed {
                    value,
                    bits,
                    signedness,
                } => RunValue::fixed(
                    value
                        .parse::<u128>()
                        .unwrap_or_else(|_| value.parse::<i128>().unwrap() as u128),
                    ValueType::Fixed {
                        bits: *bits,
                        signedness: *signedness,
                    },
                ),
                Literal::Boolean(value) => RunValue::Boolean(*value),
                Literal::Unit => RunValue::Unit,
                other => panic!("no literal {other:?} in a translation"),
            },
            ExpressionKind::Name(name) => *frame
                .get(name)
                .unwrap_or_else(|| panic!("{name} has no value")),
            ExpressionKind::Call {
                function,
                arguments,
            } => {
                let arguments: Vec<RunValue> = arguments
                    .iter()
                    .map(|argument| self.evaluate(argument, frame))
                    .collect();
                self.call(function, &arguments)
            }
            ExpressionKind::Convert { to, value } => {
                let value = self.evaluate(value, frame);
                match (value, *to) {
                    (_, ValueType::Boolean) => RunValue::Boolean(value.bits() != 0),
                    (RunValue::Vector { .. }, _) | (_, ValueType::Vector { .. }) => {
                        RunValue::fixed(value.bits(), *to)
                    }
                    (RunValue::Fixed { .. }, ValueType::Fixed { .. }) => {
                        RunValue::fixed(value.number() as u128, *to)
                    }
                    _ => RunValue::fixed(value.bits(), *to),
                }
            }
            ExpressionKind::Load {
                value_type,
                address,
                order,
            } => {
                let RunValue::Pointer(address) = self.evaluate(address, frame) else {
                    panic!("a load through no pointer");
                };
                let bits = match value_type {
                    ValueType::Fixed { bits, .. } => *bits,
                    ValueType::Vector { lanes, bits, .. } => lanes * bits,
                    _ => panic!("a load of {value_type:?}"),
                };
                let bytes = usize::from(bits.div_ceil(8));
                let mut value = 0u128;
                for index in 0..bytes {
                    let byte =
                        u128::from(*self.memory.get(&(address + index as u64)).unwrap_or(&0));
                    let shift = match order {
                        Some(ByteOrder::Big) => (bytes - 1 - index) * 8,
                        _ => index * 8,
                    };
                    value |= byte << shift;
                }
                RunValue::fixed(value, *value_type)
            }
            ExpressionKind::Unary { op, operand } => {
                let value = self.evaluate(operand, frame);
                if let RunValue::Vector {
                    lanes,
                    bits,
                    signedness,
                    ..
                } = value
                {
                    let lane_type = ValueType::Fixed { bits, signedness };
                    let results: Vec<RunValue> = value
                        .lanes()
                        .into_iter()
                        .map(|lane| match op {
                            UnaryOp::Negate => {
                                RunValue::fixed(lane.bits().wrapping_neg(), lane_type)
                            }
                            UnaryOp::BitNot => RunValue::fixed(!lane.bits(), lane_type),
                            UnaryOp::Not => panic!("`not` of a vector"),
                        })
                        .collect();
                    let ty = ValueType::Vector {
                        lanes,
                        bits,
                        signedness,
                    };
                    return RunValue::from_lanes(&results, ty);
                }
                match (op, value) {
                    (UnaryOp::Not, RunValue::Boolean(b)) => RunValue::Boolean(!b),
                    (
                        UnaryOp::Negate,
                        RunValue::Fixed {
                            bits,
                            signedness,
                            value,
                        },
                    ) => {
                        RunValue::fixed(value.wrapping_neg(), ValueType::Fixed { bits, signedness })
                    }
                    (
                        UnaryOp::BitNot,
                        RunValue::Fixed {
                            bits,
                            signedness,
                            value,
                        },
                    ) => RunValue::fixed(!value, ValueType::Fixed { bits, signedness }),
                    other => panic!("no unary {other:?}"),
                }
            }
            ExpressionKind::Binary { op, left, right } => {
                let a = self.evaluate(left, frame);
                let b = self.evaluate(right, frame);
                binary(*op, a, b)
            }
        }
    }
}

fn binary(op: BinaryOp, a: RunValue, b: RunValue) -> RunValue {
    use BinaryOp as B;
    // Lane by lane; a shift by a number shifts every lane by it, and a comparison
    // gives each lane all ones where it holds.
    if let RunValue::Vector {
        lanes,
        bits,
        signedness,
        ..
    } = a
    {
        let ty = ValueType::Vector {
            lanes,
            bits,
            signedness,
        };
        let lane_type = ValueType::Fixed { bits, signedness };
        let right: Vec<RunValue> = match b {
            RunValue::Vector { .. } => b.lanes(),
            _ => vec![RunValue::fixed(b.bits(), lane_type); usize::from(lanes)],
        };
        let results: Vec<RunValue> = a
            .lanes()
            .into_iter()
            .zip(right)
            .map(|(x, y)| match binary(op, x, y) {
                RunValue::Boolean(holds) => {
                    RunValue::fixed(if holds { u128::MAX } else { 0 }, lane_type)
                }
                other => other,
            })
            .collect();
        return RunValue::from_lanes(&results, ty);
    }
    let compare = |result: bool| RunValue::Boolean(result);
    match op {
        B::Equal => return compare(a == b),
        B::NotEqual => return compare(a != b),
        B::And | B::Or => {
            let (RunValue::Boolean(x), RunValue::Boolean(y)) = (a, b) else {
                panic!("and/or of {a:?} {b:?}");
            };
            return RunValue::Boolean(if op == B::And { x && y } else { x || y });
        }
        _ => {}
    }
    if let RunValue::Pointer(address) = a {
        let offset = b.bits() as u64;
        return match op {
            B::Add => RunValue::Pointer(address.wrapping_add(offset)),
            B::Subtract => RunValue::Pointer(address.wrapping_sub(offset)),
            B::Less => compare(address < offset),
            B::LessEqual => compare(address <= offset),
            B::Greater => compare(address > offset),
            B::GreaterEqual => compare(address >= offset),
            _ => panic!("{op:?} on a pointer"),
        };
    }
    let RunValue::Fixed {
        bits,
        signedness,
        value: x,
    } = a
    else {
        panic!("{op:?} of {a:?}");
    };
    let ty = ValueType::Fixed { bits, signedness };
    let y = b.bits();
    let signed = signedness == Signedness::Signed;
    let (sx, sy) = (a.number(), b.number());
    match op {
        B::Add => RunValue::fixed(x.wrapping_add(y), ty),
        B::Subtract => RunValue::fixed(x.wrapping_sub(y), ty),
        B::Multiply => RunValue::fixed(x.wrapping_mul(y), ty),
        B::Divide if signed => RunValue::fixed(sx.wrapping_div(sy) as u128, ty),
        B::Divide => RunValue::fixed(x / y, ty),
        B::Remainder if signed => RunValue::fixed(sx.wrapping_rem(sy) as u128, ty),
        B::Remainder => RunValue::fixed(x % y, ty),
        B::BitAnd => RunValue::fixed(x & y, ty),
        B::BitOr => RunValue::fixed(x | y, ty),
        B::BitXor => RunValue::fixed(x ^ y, ty),
        B::ShiftLeft => {
            assert!(y < u128::from(bits), "shift by {y} of {bits} bits");
            RunValue::fixed(x << y, ty)
        }
        B::ShiftRight => {
            assert!(y < u128::from(bits), "shift by {y} of {bits} bits");
            if signed {
                RunValue::fixed((sx >> y) as u128, ty)
            } else {
                RunValue::fixed(x >> y, ty)
            }
        }
        B::Less if signed => compare(sx < sy),
        B::LessEqual if signed => compare(sx <= sy),
        B::Greater if signed => compare(sx > sy),
        B::GreaterEqual if signed => compare(sx >= sy),
        B::Less => compare(x < y),
        B::LessEqual => compare(x <= y),
        B::Greater => compare(x > y),
        B::GreaterEqual => compare(x >= y),
        other => panic!("{other:?} on fixed integers"),
    }
}
