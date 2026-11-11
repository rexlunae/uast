//! Writing and removing the elements a slice (`start:stop:step`) covers.

use crate::{ErrorKind, Exception, Interpreter, Value};
use std::cell::RefCell;

impl Interpreter {
    /// Where a slice of a sequence of `length` elements starts and stops,
    /// and the positions it covers in order, as Python counts them: a
    /// negative bound from the end, bounds past either end at that end.
    pub fn slice_positions(
        &mut self,
        length: usize,
        start: &Value,
        stop: &Value,
        step: &Value,
    ) -> Result<(usize, usize, Vec<usize>), Exception> {
        let length = length as i128;
        let step = match step {
            Value::None => 1,
            v => self.slice_bound(v)?,
        };
        if step == 0 {
            return Err(self.error(ErrorKind::Value, "slice step cannot be zero"));
        }
        let bound = |i: &mut Interpreter, v: &Value, default: i128| -> Result<i128, Exception> {
            Ok(match v {
                Value::None => default,
                v => {
                    let n = i.slice_bound(v)?;
                    let n = if n < 0 { n + length } else { n };
                    if step > 0 {
                        n.clamp(0, length)
                    } else {
                        n.clamp(-1, length - 1)
                    }
                }
            })
        };
        let (first, last) = if step > 0 {
            (0, length)
        } else {
            (length - 1, -1)
        };
        let start = bound(self, start, first)?;
        let stop = bound(self, stop, last)?;
        let mut out = vec![];
        let mut at = start;
        while (step > 0 && at < stop) || (step < 0 && at > stop) {
            out.push(at as usize);
            at += step;
        }
        Ok((start.max(0) as usize, stop.max(start).max(0) as usize, out))
    }

    fn slice_bound(&mut self, v: &Value) -> Result<i128, Exception> {
        match v {
            Value::Int(n) => Ok(*n),
            Value::Bool(b) => Ok(i128::from(*b)),
            other => Err(self.error(
                ErrorKind::Type,
                &format!(
                    "slice indices must be integers or None, not {}",
                    other.kind_name()
                ),
            )),
        }
    }

    /// `list[start:stop:step] = values`, or with no values `del
    /// list[start:stop:step]`.
    pub fn store_slice(
        &mut self,
        list: &RefCell<Vec<Value>>,
        start: &Value,
        stop: &Value,
        step: &Value,
        values: Option<Vec<Value>>,
    ) -> Result<(), Exception> {
        let length = list.borrow().len();
        let (first, last, positions) = self.slice_positions(length, start, stop, step)?;
        let stepped = !matches!(step, Value::None | Value::Int(1));
        if !stepped {
            list.borrow_mut()
                .splice(first..last.max(first), values.unwrap_or_default());
            return Ok(());
        }
        match values {
            Some(values) => {
                if values.len() != positions.len() {
                    return Err(self.error(
                        ErrorKind::Value,
                        &format!(
                            "attempt to assign sequence of size {} to extended slice of size {}",
                            values.len(),
                            positions.len()
                        ),
                    ));
                }
                let mut items = list.borrow_mut();
                for (at, v) in positions.into_iter().zip(values) {
                    items[at] = v;
                }
            }
            None => {
                let mut positions = positions;
                positions.sort_unstable();
                let mut items = list.borrow_mut();
                for at in positions.into_iter().rev() {
                    items.remove(at);
                }
            }
        }
        Ok(())
    }
}
