//! The operations the machine lowering calls (`$machine.load` and the
//! rest): what a program with machine types does with memory and with
//! `Fixed` integers, which the evaluator's own values do not.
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
        Ok(match name {
            "alloc" => {
                let size = address(self, 0)?;
                let align = address(self, 1)?;
                Value::Int(i128::from(self.machine_allocate(size, align)?))
            }
            "free" => {
                let at = address(self, 0)?;
                if at != 0 && !self.memory.free(at) {
                    return Err(self.error(
                        ErrorKind::Memory,
                        &format!("freeing {at:#x}, which is not the start of a live block"),
                    ));
                }
                Value::None
            }
            "load" | "load_big" => {
                let kind = scalar(self, 0)?;
                let at = address(self, 1)?;
                let mut bytes = self.bytes(at, kind.size())?;
                if name == "load_big" {
                    bytes.reverse();
                }
                read_scalar(kind, &bytes)
            }
            // Gives the value stored, as an assignment used as a value is.
            "store" | "store_big" => {
                let kind = scalar(self, 0)?;
                let at = address(self, 1)?;
                let value = values.get(2).cloned().unwrap_or(Value::None);
                let mut bytes = self.scalar_bytes(kind, &value)?;
                if name == "store_big" {
                    bytes.reverse();
                }
                self.put(at, &bytes)?;
                value
            }
            // A new block holding a scalar: a variable whose address is
            // taken.
            "cell" => {
                let kind = scalar(self, 0)?;
                let value = values.get(1).cloned().unwrap_or(Value::None);
                let at = self.machine_allocate(kind.size(), kind.size())?;
                let bytes = self.scalar_bytes(kind, &value)?;
                self.put(at, &bytes)?;
                Value::Int(i128::from(at))
            }
            // A new block holding a copy of the `size` bytes at `from`.
            "clone" => {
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
            "build" => {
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
            "copy" => {
                let to = address(self, 0)?;
                let from = address(self, 1)?;
                let size = address(self, 2)?;
                let bytes = self.bytes(from, size)?;
                self.put(to, &bytes)?;
                Value::Int(i128::from(to))
            }
            "zero" => {
                let at = address(self, 0)?;
                let size = address(self, 1)?;
                self.put(at, &vec![0; size as usize])?;
                Value::None
            }
            "wrap" => {
                let value = match values.first() {
                    Some(Value::Float(f)) => {
                        if !f.is_finite() || f.abs() >= 1.7e38 {
                            return Err(
                                self.error(ErrorKind::Overflow, &format!("{f} as an integer"))
                            );
                        }
                        f.trunc() as i128
                    }
                    _ => int(self, 0)?,
                };
                let bits = int(self, 1)? as u16;
                let signed = matches!(values.get(2), Some(Value::Bool(true)));
                Value::Int(wrap(value, bits, signed))
            }
            "divide" | "remainder" => {
                let a = int(self, 0)?;
                let b = int(self, 1)?;
                if b == 0 {
                    return Err(self.error(ErrorKind::ZeroDivision, "integer division by zero"));
                }
                let bits = int(self, 2)? as u16;
                let signed = matches!(values.get(3), Some(Value::Bool(true)));
                let result = if name == "divide" {
                    a.wrapping_div(b)
                } else {
                    a.wrapping_rem(b)
                };
                Value::Int(wrap(result, bits, signed))
            }
            "index" => {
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
            "unsupported" => {
                let what = match values.first() {
                    Some(Value::Str(s)) => s.to_string(),
                    _ => "a construct".into(),
                };
                return Err(self.error(ErrorKind::Unsupported, &what));
            }
            _ => {
                return Err(self.error(
                    ErrorKind::Name,
                    &format!("no machine operation {PREFIX}{name}"),
                ));
            }
        })
    }

    fn machine_allocate(&mut self, size: u64, align: u64) -> Result<u64, Exception> {
        match self.memory.allocate(size, align) {
            Some(at) => Ok(at),
            None => Err(self.error(ErrorKind::Memory, "out of addresses")),
        }
    }

    fn bytes(&mut self, at: u64, length: u64) -> Result<Vec<u8>, Exception> {
        match self.memory.read(at, length) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(self.error(
                ErrorKind::Memory,
                &format!("reading {length} bytes at {at:#x}, outside every live block"),
            )),
        }
    }

    fn put(&mut self, at: u64, bytes: &[u8]) -> Result<(), Exception> {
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
