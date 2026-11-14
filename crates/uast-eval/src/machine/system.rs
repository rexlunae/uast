//! The C library calls that reach outside the program: its arguments,
//! `exit`, `errno`, file descriptors and formatted output. Files go
//! through the host's [`Descriptors`](crate::Descriptors).

use super::format::{Argument, FormatError, format};
use super::operation::Operation;
use crate::{ErrorKind, Exception, Interpreter, Value, errno};

impl Interpreter {
    pub(super) fn system_operation(
        &mut self,
        operation: Operation,
        values: &[Value],
    ) -> Result<Value, Exception> {
        use Operation as O;
        let name = operation.name();
        let int = |this: &mut Self, i: usize| -> Result<i128, Exception> {
            match values.get(i) {
                Some(Value::Int(n)) => Ok(*n),
                Some(Value::Bool(b)) => Ok(i128::from(*b)),
                other => Err(this.error(
                    ErrorKind::Type,
                    &format!("{name}: argument {i} is {other:?}, not an integer"),
                )),
            }
        };
        let address = |this: &mut Self, i: usize| -> Result<u64, Exception> {
            let n = int(this, i)?;
            u64::try_from(n)
                .map_err(|_| this.error(ErrorKind::Memory, &format!("{name}: no address {n}")))
        };
        Ok(match operation {
            O::Exit => {
                let status = int(self, 0)?;
                let mut e = self.error(ErrorKind::Exit, &format!("exit({status})"));
                e.value = Value::Int(status);
                return Err(e);
            }
            O::Errno => Value::Int(i128::from(self.errno_cell()?)),
            O::Open => {
                let path = address(self, 0)?;
                let path = self.c_string(path)?;
                let flags = int(self, 1)? as i32;
                let mode = match values.get(2) {
                    Some(_) => int(self, 2)? as u32,
                    None => 0,
                };
                let result = self.with_descriptors(|d| d.open(&path, flags, mode));
                self.c_result(result.map(i128::from))?
            }
            O::Read => {
                let fd = int(self, 0)? as i32;
                let at = address(self, 1)?;
                let length = address(self, 2)? as usize;
                match self.with_descriptors(|d| d.read(fd, length)) {
                    Ok(bytes) => {
                        self.put(at, &bytes)?;
                        Value::Int(bytes.len() as i128)
                    }
                    Err(e) => self.c_result(Err(e))?,
                }
            }
            O::Write => {
                let fd = int(self, 0)? as i32;
                let at = address(self, 1)?;
                let length = address(self, 2)?;
                let bytes = self.bytes(at, length)?;
                let result = self.with_descriptors(|d| d.write(fd, &bytes));
                self.c_result(result.map(|n| n as i128))?
            }
            O::Close => {
                let fd = int(self, 0)? as i32;
                let result = self.with_descriptors(|d| d.close(fd));
                self.c_result(result.map(|()| 0))?
            }
            O::Puts => {
                let at = address(self, 0)?;
                let mut text = self.c_string(at)?;
                text.push(b'\n');
                let result = self.with_descriptors(|d| d.write(1, &text));
                self.c_result(result.map(|_| 0))?
            }
            O::Printf => {
                let at = address(self, 0)?;
                let text = self.formatted(at, &values[1..])?;
                let result = self.with_descriptors(|d| d.write(1, &text));
                self.c_result(result.map(|n| n as i128))?
            }
            O::Snprintf => {
                let buffer = address(self, 0)?;
                let size = address(self, 1)?;
                let at = address(self, 2)?;
                let text = self.formatted(at, &values[3..])?;
                if size > 0 {
                    let kept = text.len().min(size as usize - 1);
                    let mut bytes = text[..kept].to_vec();
                    bytes.push(0);
                    self.put(buffer, &bytes)?;
                }
                Value::Int(text.len() as i128)
            }
            O::ArgumentCount => Value::Int(self.memory.arguments.len() as i128),
            O::ArgumentVector => Value::Int(i128::from(self.argument_vector()?)),
            _ => unreachable!("not a system operation: {name}"),
        })
    }

    /// Runs `f` on the host's descriptors; `ENOSYS` when it has none.
    fn with_descriptors<T>(
        &mut self,
        f: impl FnOnce(&mut crate::Descriptors) -> Result<T, i32>,
    ) -> Result<T, i32> {
        match self.host().descriptors() {
            Some(d) => f(d),
            None => Err(errno::ENOSYS),
        }
    }

    /// A C call's result: the value, or -1 with `errno` set.
    fn c_result(&mut self, result: Result<i128, i32>) -> Result<Value, Exception> {
        match result {
            Ok(n) => Ok(Value::Int(n)),
            Err(code) => {
                let cell = self.errno_cell()?;
                self.put(cell, &code.to_le_bytes())?;
                Ok(Value::Int(-1))
            }
        }
    }

    /// The block `errno` is kept in, made the first time.
    fn errno_cell(&mut self) -> Result<u64, Exception> {
        if let Some(at) = self.memory.errno {
            return Ok(at);
        }
        let at = self
            .lasting(4)
            .ok_or_else(|| self.error(ErrorKind::Memory, "out of addresses"))?;
        self.memory.errno = Some(at);
        Ok(at)
    }

    /// The program's `argv`, made the first time: its arguments as
    /// zero-terminated strings, and an array of their addresses ended by
    /// null.
    fn argument_vector(&mut self) -> Result<u64, Exception> {
        if let Some(at) = self.memory.argv {
            return Ok(at);
        }
        let arguments = self.memory.arguments.clone();
        let mut addresses = vec![];
        for a in &arguments {
            let mut bytes = a.clone();
            bytes.push(0);
            let at = self
                .lasting(bytes.len() as u64)
                .ok_or_else(|| self.error(ErrorKind::Memory, "out of addresses"))?;
            self.put(at, &bytes)?;
            addresses.extend_from_slice(&at.to_le_bytes());
        }
        addresses.extend_from_slice(&0u64.to_le_bytes());
        let at = self
            .lasting(addresses.len() as u64)
            .ok_or_else(|| self.error(ErrorKind::Memory, "out of addresses"))?;
        self.put(at, &addresses)?;
        self.memory.argv = Some(at);
        Ok(at)
    }

    /// The format at `at` with `values` put in, as `printf` makes it.
    fn formatted(&mut self, at: u64, values: &[Value]) -> Result<Vec<u8>, Exception> {
        let pattern = self.c_string(at)?;
        let mut arguments = vec![];
        for v in values {
            arguments.push(match v {
                Value::Int(n) => Argument::Int(*n),
                Value::Bool(b) => Argument::Int(i128::from(*b)),
                Value::Float(f) => Argument::Float(*f),
                other => {
                    return Err(self.error(
                        ErrorKind::Type,
                        &format!("printf: an argument {other:?}, not a number"),
                    ));
                }
            });
        }
        let mut strings = vec![];
        // `%s` strings are read after formatting asks for them; the
        // memory is read here, so collect the addresses first.
        let mut read = |address: u64, limit: Option<usize>| -> Result<Vec<u8>, String> {
            strings.push((address, limit));
            Ok(vec![])
        };
        if let Err(e) = format(&pattern, &arguments, &mut read) {
            return Err(self.format_error(e));
        }
        let mut texts = std::collections::HashMap::new();
        for s in strings {
            let text = self.c_string_at_most(s.0, s.1)?;
            texts.insert(s, text);
        }
        let mut read = |address: u64, limit: Option<usize>| -> Result<Vec<u8>, String> {
            texts
                .get(&(address, limit))
                .cloned()
                .ok_or_else(|| format!("no string at {address:#x}"))
        };
        format(&pattern, &arguments, &mut read).map_err(|e| self.format_error(e))
    }

    fn format_error(&mut self, e: FormatError) -> Exception {
        match e {
            FormatError::Missing => {
                self.error(ErrorKind::Value, "printf: a conversion with no argument")
            }
            FormatError::Unsupported(what) => {
                self.error(ErrorKind::Unsupported, &format!("printf: {what}"))
            }
            FormatError::String(what) => self.error(ErrorKind::Memory, &format!("printf: {what}")),
        }
    }
}
