//! The operations the machine lowering calls (`$machine.load` and the
//! rest): what a program with machine types does with memory and with
//! `Fixed` integers, which the evaluator's own values do not.
use super::operation::Operation;
use super::scalar::{Scalar, wrap};
use crate::{ErrorKind, Exception, Interpreter, Value};

/// The prefix of the functions the machine lowering calls.
pub(crate) const PREFIX: &str = "$machine.";

impl Interpreter {
    /// Runs the machine operation `name` (after [`PREFIX`]) on `values`.
    pub(crate) fn machine_call(
        &mut self,
        name: &str,
        values: Vec<Value>,
    ) -> Result<Value, Exception> {
        let Some(operation) = Operation::from_name(name) else {
            return Err(self.error(
                ErrorKind::Name,
                &format!("no machine operation {PREFIX}{name}"),
            ));
        };
        self.machine_operation(operation, values)
    }

    fn machine_operation(
        &mut self,
        operation: Operation,
        values: Vec<Value>,
    ) -> Result<Value, Exception> {
        let name = operation.name();
        let int = |this: &mut Self, i: usize| -> Result<i128, Exception> {
            match values.get(i) {
                Some(Value::Int(n)) => Ok(*n),
                Some(Value::Bool(b)) => Ok(i128::from(*b)),
                other => Err(this.error(
                    ErrorKind::Type,
                    &format!("{PREFIX}{name}: argument {i} is {other:?}, not an integer"),
                )),
            }
        };
        let address = |this: &mut Self, i: usize| -> Result<u64, Exception> {
            let n = int(this, i)?;
            u64::try_from(n).map_err(|_| {
                this.error(
                    ErrorKind::Memory,
                    &format!("{PREFIX}{name}: no address {n}"),
                )
            })
        };
        let scalar = |this: &mut Self, i: usize| -> Result<Scalar, Exception> {
            match values.get(i) {
                Some(Value::Str(s)) => Scalar::from_name(s).ok_or_else(|| {
                    this.error(ErrorKind::Type, &format!("{PREFIX}{name}: no scalar {s}"))
                }),
                _ => Err(this.error(ErrorKind::Type, &format!("{PREFIX}{name}: a scalar's name"))),
            }
        };
        // The width and signedness a `Fixed` operation's arguments give
        // from `i`.
        let width = |this: &mut Self, i: usize| -> Result<(u16, bool), Exception> {
            let bits = int(this, i)?;
            let signed = matches!(values.get(i + 1), Some(Value::Bool(true)));
            match u16::try_from(bits) {
                Ok(bits @ 1..=128) => Ok((bits, signed)),
                _ => Err(this.error(
                    ErrorKind::Type,
                    &format!("{PREFIX}{name}: no integer of {bits} bits"),
                )),
            }
        };
        use Operation as O;
        Ok(match operation {
            O::Alloc => {
                let size = address(self, 0)?;
                let align = address(self, 1)?;
                Value::Int(i128::from(self.machine_allocate(size, align)?))
            }
            O::Free => {
                let at = address(self, 0)?;
                if at != 0 && !self.memory.free(at) {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("freeing {at:#x}, which is not the start of a live block"),
                    ));
                }
                Value::None
            }
            O::Load | O::LoadBig => {
                let kind = scalar(self, 0)?;
                let at = address(self, 1)?;
                let mut bytes = self.bytes(at, kind.size())?;
                if operation == O::LoadBig {
                    bytes.reverse();
                }
                read_scalar(kind, &bytes)
            }
            // Gives the value stored, as an assignment used as a value is.
            O::Store | O::StoreBig => {
                let kind = scalar(self, 0)?;
                let at = address(self, 1)?;
                let value = values.get(2).cloned().unwrap_or(Value::None);
                let mut bytes = self.scalar_bytes(kind, &value)?;
                if operation == O::StoreBig {
                    bytes.reverse();
                }
                self.put(at, &bytes)?;
                value
            }
            // A new block holding a scalar: a variable whose address is
            // taken.
            O::Cell => {
                let kind = scalar(self, 0)?;
                let value = values.get(1).cloned().unwrap_or(Value::None);
                let at = self.machine_allocate(kind.size(), kind.size())?;
                let bytes = self.scalar_bytes(kind, &value)?;
                self.put(at, &bytes)?;
                Value::Int(i128::from(at))
            }
            // A new block holding a copy of the `size` bytes at `from`.
            O::Clone => {
                let from = address(self, 0)?;
                let size = address(self, 1)?;
                let align = address(self, 2)?;
                let bytes = self.bytes(from, size)?;
                let at = self.machine_allocate(size, align)?;
                self.put(at, &bytes)?;
                Value::Int(i128::from(at))
            }
            // A new block of `size` zero bytes but for the parts given after
            // its size and alignment, three arguments each: an offset, a
            // scalar's name (or `c` and a size, for bytes copied from an
            // address), and the value.
            O::Build => {
                let size = address(self, 0)?;
                let align = address(self, 1)?;
                let at = self.machine_allocate(size, align)?;
                let mut i = 2;
                while i + 2 < values.len() {
                    let offset = address(self, i)?;
                    let kind = match &values[i + 1] {
                        Value::Str(s) => s.to_string(),
                        _ => String::new(),
                    };
                    let value = values[i + 2].clone();
                    if let Some(copied) = kind.strip_prefix('c') {
                        let length: u64 = copied.parse().unwrap_or(0);
                        let from = address(self, i + 2)?;
                        let bytes = self.bytes(from, length)?;
                        self.put(at + offset, &bytes)?;
                    } else {
                        let Some(kind) = Scalar::from_name(&kind) else {
                            return Err(self.error(ErrorKind::Type, &format!("no scalar {kind}")));
                        };
                        let bytes = self.scalar_bytes(kind, &value)?;
                        self.put(at + offset, &bytes)?;
                    }
                    i += 3;
                }
                Value::Int(i128::from(at))
            }
            O::Resize => {
                let old = address(self, 0)?;
                let count = address(self, 1)?;
                let size = address(self, 2)?;
                let align = address(self, 3)?;
                let kind = match values.get(4) {
                    Some(Value::Str(s)) => s.to_string(),
                    _ => String::new(),
                };
                let each = if kind.starts_with('c') {
                    let from = address(self, 5)?;
                    self.bytes(from, size)?
                } else {
                    let Some(kind) = Scalar::from_name(&kind) else {
                        return Err(self.error(ErrorKind::Type, &format!("no scalar {kind}")));
                    };
                    let value = values.get(5).cloned().unwrap_or(Value::None);
                    self.scalar_bytes(kind, &value)?
                };
                let moved = count
                    .checked_mul(size)
                    .and_then(|total| self.memory.replace(old, total, align));
                let Some((at, kept)) = moved else {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("resizing {old:#x}, which is not the start of a live block"),
                    ));
                };
                if size > 0 && each.iter().any(|byte| *byte != 0) {
                    for i in kept.div_ceil(size)..count {
                        self.put(at + i * size, &each)?;
                    }
                }
                Value::Int(i128::from(at))
            }
            O::Repeat => {
                let count = address(self, 1)?;
                let size = address(self, 2)?;
                let align = address(self, 3)?;
                let kind = match values.get(4) {
                    Some(Value::Str(s)) => s.to_string(),
                    _ => String::new(),
                };
                let each = if kind.starts_with('c') {
                    let from = address(self, 0)?;
                    self.bytes(from, size)?
                } else {
                    let Some(kind) = Scalar::from_name(&kind) else {
                        return Err(self.error(ErrorKind::Type, &format!("no scalar {kind}")));
                    };
                    let value = values.first().cloned().unwrap_or(Value::None);
                    self.scalar_bytes(kind, &value)?
                };
                let Some(total) = count.checked_mul(size) else {
                    return Err(self.error(ErrorKind::Memory, "out of addresses"));
                };
                let at = self.machine_allocate(total, align)?;
                if each.iter().any(|byte| *byte != 0) {
                    for i in 0..count {
                        self.put(at + i * size, &each)?;
                    }
                }
                Value::Int(i128::from(at))
            }
            O::Copy => {
                let to = address(self, 0)?;
                let from = address(self, 1)?;
                let size = address(self, 2)?;
                let bytes = self.bytes(from, size)?;
                self.put(to, &bytes)?;
                Value::Int(i128::from(to))
            }
            O::Zero => {
                let at = address(self, 0)?;
                let size = address(self, 1)?;
                self.put(at, &vec![0; size as usize])?;
                Value::None
            }
            O::Wrap => {
                let bits = int(self, 1)? as u16;
                let signed = matches!(values.get(2), Some(Value::Bool(true)));
                let value = match values.first() {
                    Some(Value::Float(f)) => {
                        // Truncated; an unsigned 128-bit integer holds up
                        // to 2^128, its bits kept in the signed reading.
                        let f = f.trunc();
                        if !signed && bits >= 128 && (0.0..3.402_823_669_209_385e38).contains(&f) {
                            f as u128 as i128
                        } else if f.is_finite() && f.abs() < 1.7e38 {
                            f as i128
                        } else {
                            return Err(
                                self.error(ErrorKind::Overflow, &format!("{f} as an integer"))
                            );
                        }
                    }
                    _ => int(self, 0)?,
                };
                Value::Int(wrap(value, bits, signed))
            }
            O::ToFloat => {
                let value = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                Value::Float(if !signed && bits >= 128 {
                    value as u128 as f64
                } else {
                    value as f64
                })
            }
            // Rounded once, straight to binary32: through binary64 a wide
            // integer would be rounded twice.
            O::ToFloat32 => {
                let value = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                Value::Float(f64::from(if !signed && bits >= 128 {
                    value as u128 as f32
                } else {
                    value as f32
                }))
            }
            O::Narrow => {
                let value = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                if wrap(value, bits, signed) != value || (!signed && value < 0) {
                    return Err(self.error(
                        ErrorKind::Overflow,
                        &format!(
                            "{value} does not fit a {} {bits}-bit integer",
                            if signed { "signed" } else { "unsigned" }
                        ),
                    ));
                }
                Value::Int(value)
            }
            O::Negate => {
                let a = int(self, 0)?;
                let (bits, signed) = width(self, 1)?;
                Value::Int(wrap((a as u128).wrapping_neg() as i128, bits, signed))
            }
            O::Add
            | O::Subtract
            | O::Multiply
            | O::ShiftLeft
            | O::ShiftRight
            | O::Divide
            | O::Remainder
            | O::Compare => {
                let a = int(self, 0)?;
                let b = int(self, 1)?;
                let (bits, signed) = width(self, 2)?;
                // The operands' bits: an unsigned 128-bit value above the
                // signed range is held as its signed reading.
                let mask = if bits >= 128 {
                    u128::MAX
                } else {
                    (1u128 << bits) - 1
                };
                let (ua, ub) = (a as u128 & mask, b as u128 & mask);
                let result = match operation {
                    O::Add => ua.wrapping_add(ub) as i128,
                    O::Subtract => ua.wrapping_sub(ub) as i128,
                    O::Multiply => ua.wrapping_mul(ub) as i128,
                    O::ShiftLeft | O::ShiftRight => {
                        let Some(by) = u32::try_from(b).ok().filter(|by| *by < u32::from(bits))
                        else {
                            return Err(self.error(
                                ErrorKind::Overflow,
                                &format!("a shift by {b} of a {bits}-bit integer"),
                            ));
                        };
                        match (operation, signed) {
                            (O::ShiftLeft, _) => (ua << by) as i128,
                            (_, true) => a >> by,
                            (_, false) => (ua >> by) as i128,
                        }
                    }
                    O::Compare => {
                        let order = if signed { a.cmp(&b) } else { ua.cmp(&ub) };
                        return Ok(Value::Int(order as i128));
                    }
                    _ => {
                        // The divisor the operation uses.
                        if (signed && b == 0) || (!signed && ub == 0) {
                            return Err(
                                self.error(ErrorKind::ZeroDivision, "integer division by zero")
                            );
                        }
                        match (operation, signed) {
                            (O::Divide, true) => a.wrapping_div(b),
                            (O::Divide, false) => (ua / ub) as i128,
                            (_, true) => a.wrapping_rem(b),
                            (_, false) => (ua % ub) as i128,
                        }
                    }
                };
                Value::Int(wrap(result, bits, signed))
            }
            O::Enter => Value::Int(self.memory.enter() as i128),
            O::Depth => Value::Int(self.memory.depth() as i128),
            O::Leave => {
                let depth = usize::try_from(int(self, 0)?).unwrap_or(0);
                let keep = address(self, 1)?;
                self.memory.leave(depth, (keep != 0).then_some(keep));
                Value::None
            }
            O::Persist => {
                let at = address(self, 0)?;
                self.memory.persist(at);
                Value::Int(i128::from(at))
            }
            O::Adopt => {
                let at = address(self, 0)?;
                self.memory.adopt(at);
                Value::Int(i128::from(at))
            }
            O::Hold => {
                let at = address(self, 0)?;
                for i in 1..values.len() {
                    let part = at + address(self, i)?;
                    let held = self.pointer_at(part)?;
                    self.memory.hold(part, held);
                }
                Value::Int(i128::from(at))
            }
            O::Replace => {
                let at = address(self, 0)?;
                let value = address(self, 1)?;
                let before = self.pointer_at(at)?;
                if before != value {
                    self.memory.release(at, before);
                }
                self.put(at, &value.to_le_bytes())?;
                self.memory.hold(at, value);
                Value::Int(i128::from(value))
            }
            O::Give => {
                let to = address(self, 0)?;
                let from = address(self, 1)?;
                let size = address(self, 2)?;
                let mut parts = vec![];
                for i in 3..values.len() {
                    parts.push(address(self, i)?);
                }
                if to != from {
                    for part in &parts {
                        let before = self.pointer_at(to + part)?;
                        if before != self.pointer_at(from + part)? {
                            self.memory.release(to + part, before);
                        }
                    }
                    let bytes = self.bytes(from, size)?;
                    self.put(to, &bytes)?;
                }
                for part in parts {
                    let held = self.pointer_at(to + part)?;
                    self.memory.hold(to + part, held);
                }
                Value::Int(i128::from(to))
            }
            O::Mark => {
                let at = int(self, 0)?;
                let mark = int(self, 1)?;
                if at == 0 {
                    Value::Int(0)
                } else {
                    let marked = at.checked_add(mark).ok_or_else(|| {
                        self.error(
                            ErrorKind::Overflow,
                            &format!("{PREFIX}{name}: no room above {at} for {mark}"),
                        )
                    })?;
                    Value::Int(marked)
                }
            }
            O::Take => {
                let at = address(self, 0)?;
                let held = self.pointer_at(at)?;
                self.put(at, &0u64.to_le_bytes())?;
                self.memory.adopt(held);
                Value::Int(i128::from(held))
            }
            O::Element => {
                let run = address(self, 0)?;
                let index = int(self, 1)?;
                let size = address(self, 2)?;
                let at = u64::try_from(index)
                    .ok()
                    .and_then(|index| index.checked_mul(size))
                    .and_then(|offset| run.checked_add(offset))
                    .filter(|at| self.memory.together(run, *at, size));
                match at {
                    Some(at) => Value::Int(i128::from(at)),
                    None => {
                        return Err(self.error(
                            ErrorKind::Index,
                            &format!("index {index} outside the run at {run:#x}"),
                        ));
                    }
                }
            }
            O::Measure => {
                let run = address(self, 0)?;
                let size = address(self, 1)?;
                let within = match values.get(2) {
                    Some(_) => Some(address(self, 2)?),
                    None => None,
                };
                let mut count = 0u64;
                loop {
                    let at = count
                        .checked_mul(size)
                        .and_then(|offset| run.checked_add(offset))
                        .filter(|at| {
                            within.is_none_or(|within| count < within)
                                && size > 0
                                && self.memory.together(run, *at, size)
                        });
                    let Some(at) = at else {
                        return Err(self.error(
                            ErrorKind::Index,
                            &format!("no zero ends the run at {run:#x}"),
                        ));
                    };
                    if self.bytes(at, size)?.iter().all(|byte| *byte == 0) {
                        break Value::Int(i128::from(count));
                    }
                    count += 1;
                }
            }
            O::Index => {
                let index = int(self, 0)?;
                let length = int(self, 1)?;
                if index < 0 || index >= length {
                    return Err(self.error(
                        ErrorKind::Index,
                        &format!("index {index} outside an array of {length}"),
                    ));
                }
                Value::Int(index)
            }
            O::Malloc => {
                let size = address(self, 0)?;
                Value::Int(self.lasting(size).map_or(0, i128::from))
            }
            O::Calloc => {
                let count = address(self, 0)?;
                let size = address(self, 1)?;
                let block = count.checked_mul(size).and_then(|n| self.lasting(n));
                Value::Int(block.map_or(0, i128::from))
            }
            O::Realloc => {
                let from = address(self, 0)?;
                let size = address(self, 1)?;
                let old = if from == 0 {
                    0
                } else {
                    self.memory.lasting_size(from).ok_or_else(|| {
                        self.error(
                            ErrorKind::Memory,
                            &format!("realloc of {from:#x}, which malloc did not give"),
                        )
                    })?
                };
                let Some(to) = self.lasting(size) else {
                    return Ok(Value::Int(0));
                };
                if from != 0 {
                    let bytes = self.bytes(from, old.min(size))?;
                    self.put(to, &bytes)?;
                    self.memory.free(from);
                }
                Value::Int(i128::from(to))
            }
            O::Release => {
                let at = address(self, 0)?;
                if at != 0 {
                    if self.memory.lasting_size(at).is_none() {
                        return Err(self.error(
                            ErrorKind::Memory,
                            &format!("freeing {at:#x}, which malloc did not give"),
                        ));
                    }
                    self.memory.free(at);
                }
                Value::None
            }
            O::Memset => {
                let at = address(self, 0)?;
                let byte = int(self, 1)? as u8;
                let size = address(self, 2)?;
                self.put(at, &vec![byte; size as usize])?;
                Value::Int(i128::from(at))
            }
            O::Memcmp => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let size = address(self, 2)?;
                let left = self.bytes(a, size)?;
                let right = self.bytes(b, size)?;
                Value::Int(left.cmp(&right) as i128)
            }
            O::Strlen => {
                let at = address(self, 0)?;
                Value::Int(self.c_string(at)?.len() as i128)
            }
            O::Strcmp => {
                let a = address(self, 0)?;
                let b = address(self, 1)?;
                let left = self.c_string(a)?;
                let right = self.c_string(b)?;
                Value::Int(left.cmp(&right) as i128)
            }
            O::Abort => return Err(self.error(ErrorKind::Runtime, "abort() was called")),
            O::Exit
            | O::Errno
            | O::Open
            | O::Read
            | O::Write
            | O::Close
            | O::Printf
            | O::Snprintf
            | O::Puts
            | O::ArgumentCount
            | O::ArgumentVector => return self.system_operation(operation, &values),
            O::Unsupported => {
                let what = match values.first() {
                    Some(Value::Str(s)) => s.to_string(),
                    _ => "a construct".into(),
                };
                return Err(self.error(ErrorKind::Unsupported, &what));
            }
        })
    }

    /// A block `malloc` gives: aligned for any scalar, ended only when it
    /// is freed.
    pub(super) fn lasting(&mut self, size: u64) -> Option<u64> {
        self.memory.allocate_lasting(size, 16)
    }

    /// The bytes of the zero-terminated string at `at`, without the zero.
    pub(super) fn c_string(&mut self, at: u64) -> Result<Vec<u8>, Exception> {
        self.c_string_at_most(at, None)
    }

    /// The string at `at`: its bytes up to its terminating zero, or the
    /// first `limit` of them, reading nothing past them.
    pub(super) fn c_string_at_most(
        &mut self,
        at: u64,
        limit: Option<usize>,
    ) -> Result<Vec<u8>, Exception> {
        let found = self.memory.rest(at).and_then(|rest| {
            let rest = match limit {
                Some(n) => &rest[..n.min(rest.len())],
                None => rest,
            };
            match rest.iter().position(|b| *b == 0) {
                Some(end) => Some(rest[..end].to_vec()),
                None if limit.is_some_and(|n| rest.len() == n) => Some(rest.to_vec()),
                None => None,
            }
        });
        found.ok_or_else(|| {
            self.error(
                ErrorKind::Memory,
                &format!("the string at {at:#x} has no terminating zero in its block"),
            )
        })
    }

    fn machine_allocate(&mut self, size: u64, align: u64) -> Result<u64, Exception> {
        match self.memory.allocate(size, align) {
            Some(at) => Ok(at),
            None => Err(self.error(ErrorKind::Memory, "out of addresses")),
        }
    }

    /// The address stored at `at`.
    fn pointer_at(&mut self, at: u64) -> Result<u64, Exception> {
        let bytes = self.bytes(at, 8)?;
        let mut held = [0; 8];
        held.copy_from_slice(&bytes);
        Ok(u64::from_le_bytes(held))
    }

    pub(super) fn bytes(&mut self, at: u64, length: u64) -> Result<Vec<u8>, Exception> {
        // No bytes are read from anywhere, a null pointer included, as C2y
        // defines `memcpy(p, NULL, 0)` and C libraries run it.
        if length == 0 {
            return Ok(vec![]);
        }
        match self.memory.read(at, length) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(self.error(
                ErrorKind::Memory,
                &format!("reading {length} bytes at {at:#x}, outside every live block"),
            )),
        }
    }

    pub(super) fn put(&mut self, at: u64, bytes: &[u8]) -> Result<(), Exception> {
        if bytes.is_empty() {
            return Ok(());
        }
        match self.memory.write(at, bytes.len() as u64) {
            Some(place) => {
                place.copy_from_slice(bytes);
                Ok(())
            }
            None => Err(self.error(
                ErrorKind::Memory,
                &format!(
                    "writing {} bytes at {at:#x}, outside every live block",
                    bytes.len()
                ),
            )),
        }
    }

    fn scalar_bytes(&mut self, kind: Scalar, value: &Value) -> Result<Vec<u8>, Exception> {
        let int = match value {
            Value::Int(n) => Some(*n),
            Value::Bool(b) => Some(i128::from(*b)),
            _ => None,
        };
        Ok(match (kind, value) {
            (Scalar::Float, Value::Float(f)) => f.to_le_bytes().to_vec(),
            (Scalar::Float, _) if int.is_some() => (int.unwrap_or(0) as f64).to_le_bytes().to_vec(),
            (Scalar::Float32, Value::Float(f)) => (*f as f32).to_le_bytes().to_vec(),
            (Scalar::Float32, _) if int.is_some() => {
                (int.unwrap_or(0) as f32).to_le_bytes().to_vec()
            }
            (Scalar::Boolean, _) if int.is_some() => vec![u8::from(int != Some(0))],
            (_, _) if int.is_some() => {
                let size = kind.size() as usize;
                int.unwrap_or(0).to_le_bytes()[..size].to_vec()
            }
            _ => {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("storing {value:?} as {}", kind.name()),
                ));
            }
        })
    }
}

/// The value `bytes` (little-endian) hold as `kind`.
fn read_scalar(kind: Scalar, bytes: &[u8]) -> Value {
    match kind {
        Scalar::Float => {
            let mut b = [0u8; 8];
            b.copy_from_slice(bytes);
            Value::Float(f64::from_le_bytes(b))
        }
        Scalar::Float32 => {
            let mut b = [0u8; 4];
            b.copy_from_slice(bytes);
            Value::Float(f64::from(f32::from_le_bytes(b)))
        }
        Scalar::Boolean => Value::Bool(bytes[0] != 0),
        Scalar::Pointer => {
            let mut b = [0u8; 16];
            b[..8].copy_from_slice(bytes);
            Value::Int(i128::from_le_bytes(b))
        }
        Scalar::Integer { bits, signed } => {
            let mut b = [0u8; 16];
            b[..bytes.len()].copy_from_slice(bytes);
            Value::Int(wrap(i128::from_le_bytes(b), bits, signed))
        }
    }
}
