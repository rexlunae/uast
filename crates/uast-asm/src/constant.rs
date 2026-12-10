//! Constant expressions in operands: `$288+0+32`, `-128+32(%rsp)`, `$~15`, `$(1<<3)|1`.

use crate::Precedence;
use crate::constant_op::ConstantOp;
use crate::reading::integer;

/// The value of an integer constant expression, as the assembler whose operator
/// `precedence` is given evaluates it, or `None` when `text` is not one (it names a
/// symbol, divides by zero, shifts by 64 or more, or uses a comparison or logical
/// operator).
///
/// Unary `- + ~` and parentheses bind tightest; each binary level associates to the
/// left. The arithmetic wraps at 64 bits as the assemblers' does, and `>>` shifts in
/// zeros. The expression is read with explicit stacks, so no nesting depth exhausts
/// the call stack.
pub(crate) fn constant(text: &str, precedence: Precedence) -> Option<i64> {
    if let Some(value) = integer(text.trim()) {
        return Some(value);
    }
    let text = text.as_bytes();
    let mut values: Vec<i64> = Vec::new();
    let mut pending: Vec<Pending> = Vec::new();
    let mut at = 0;
    // Whether an operand (or a unary operator or `(` before one) comes next.
    let mut operand = true;
    loop {
        while text.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let Some(&next) = text.get(at) else {
            break;
        };
        if operand {
            match next {
                b'-' | b'+' | b'~' => pending.push(Pending::Unary(next)),
                b'(' => pending.push(Pending::Open),
                _ => {
                    let start = at;
                    while text.get(at).is_some_and(u8::is_ascii_alphanumeric) {
                        at += 1;
                    }
                    values.push(literal(&text[start..at])?);
                    operand = false;
                    continue;
                }
            }
            at += 1;
            continue;
        }
        if next == b')' {
            loop {
                match pending.pop()? {
                    Pending::Open => break,
                    other => reduce(other, &mut values, precedence)?,
                }
            }
            at += 1;
            continue;
        }
        let operator = ConstantOp::scan(&text[at..])?;
        let level = precedence.level(operator)?;
        while let Some(&top) = pending.last() {
            match top {
                Pending::Unary(_) => {}
                Pending::Binary(_, bound) if bound >= level => {}
                _ => break,
            }
            pending.pop();
            reduce(top, &mut values, precedence)?;
        }
        pending.push(Pending::Binary(operator, level));
        at += operator.as_str().len();
        operand = true;
    }
    if operand {
        return None;
    }
    while let Some(top) = pending.pop() {
        reduce(top, &mut values, precedence)?;
    }
    match values.as_slice() {
        [value] => Some(*value),
        _ => None,
    }
}

/// An operator waiting for its operands, or an open parenthesis.
#[derive(Clone, Copy)]
enum Pending {
    Unary(u8),
    Binary(ConstantOp, u8),
    Open,
}

/// Applies `operator` to the values on top of `values`.
fn reduce(operator: Pending, values: &mut Vec<i64>, precedence: Precedence) -> Option<()> {
    let value = match operator {
        Pending::Unary(sign) => {
            let operand = values.pop()?;
            match sign {
                b'-' => operand.wrapping_neg(),
                b'~' => !operand,
                _ => operand,
            }
        }
        Pending::Binary(operator, _) => {
            let right = values.pop()?;
            let left = values.pop()?;
            apply(operator, left, right, precedence)?
        }
        // An unclosed parenthesis.
        Pending::Open => return None,
    };
    values.push(value);
    Some(())
}

fn apply(operator: ConstantOp, left: i64, right: i64, precedence: Precedence) -> Option<i64> {
    let unsigned = precedence == Precedence::Nasm;
    let shift = || u32::try_from(right).ok().filter(|&n| n < 64);
    Some(match operator {
        ConstantOp::Add => left.wrapping_add(right),
        ConstantOp::Sub => left.wrapping_sub(right),
        ConstantOp::Mul => left.wrapping_mul(right),
        ConstantOp::Div if unsigned => (left as u64).checked_div(right as u64)? as i64,
        ConstantOp::Rem if unsigned => (left as u64).checked_rem(right as u64)? as i64,
        ConstantOp::Div | ConstantOp::DivSigned => left.checked_div(right)?,
        ConstantOp::Rem | ConstantOp::RemSigned => left.checked_rem(right)?,
        ConstantOp::Shl => left << shift()?,
        ConstantOp::Shr => ((left as u64) >> shift()?) as i64,
        ConstantOp::Or => left | right,
        ConstantOp::Xor => left ^ right,
        ConstantOp::And => left & right,
        ConstantOp::OrNot => left | !right,
        // Comparisons and logical operators are not evaluated.
        ConstantOp::LogicalOr
        | ConstantOp::LogicalAnd
        | ConstantOp::Eq
        | ConstantOp::Ne
        | ConstantOp::Le
        | ConstantOp::Ge
        | ConstantOp::NotEqual
        | ConstantOp::Lt
        | ConstantOp::Gt => return None,
    })
}

/// A number, which starts with a digit; a word that does not is a symbol.
fn literal(word: &[u8]) -> Option<i64> {
    let word = std::str::from_utf8(word).ok()?;
    if !word.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    integer(word)
}

#[cfg(test)]
mod tests {
    use super::constant;
    use crate::Precedence::{Gnu, Masm, Nasm};

    #[test]
    fn constant_expressions_are_evaluated() {
        assert_eq!(constant("288+0+32", Gnu), Some(320));
        assert_eq!(constant("-128+32", Gnu), Some(-96));
        assert_eq!(constant("~15", Gnu), Some(-16));
        assert_eq!(constant("3+2", Gnu), Some(5));
        assert_eq!(constant("(1<<3)|1", Gnu), Some(9));
        assert_eq!(constant("16*4 - 8", Gnu), Some(56));
        assert_eq!(constant("2+3*4", Gnu), Some(14));
        assert_eq!(constant("0x10 >> 2", Gnu), Some(4));
        assert_eq!(constant("-(4+4)", Gnu), Some(-8));
        assert_eq!(constant("0 ! 0", Gnu), Some(-1));
        assert_eq!(constant("42", Gnu), Some(42));
        // `>>` shifts in zeros.
        assert_eq!(constant("-1>>1", Gnu), Some(i64::MAX));
        assert_eq!(constant("-8/2", Gnu), Some(-4));
    }

    #[test]
    fn each_assembler_binds_its_operators_its_own_way() {
        // GNU binds `|` tighter than `+`; NASM, like C, the other way round.
        assert_eq!(constant("1|2+4", Gnu), Some(7));
        assert_eq!(constant("1|2+4", Nasm), Some(7));
        assert_eq!(constant("1|6-4", Gnu), Some(3));
        assert_eq!(constant("1|6-4", Nasm), Some(3));
        assert_eq!(constant("4+4&3", Gnu), Some(4));
        assert_eq!(constant("4+4&3", Nasm), Some((4 + 4) & 3));
        assert_eq!(constant("1<<2+1", Gnu), Some(5));
        assert_eq!(constant("1<<2+1", Nasm), Some(8));
        // NASM divides unsigned with `/` and signed with `//`.
        assert_eq!(constant("-8/2", Nasm), Some(((u64::MAX - 7) / 2) as i64));
        assert_eq!(constant("-8//2", Nasm), Some(-4));
        assert_eq!(constant("-8//2", Gnu), None);
        assert_eq!(constant("1!2", Nasm), None);
        // MASM binds `*` over `+`, and leaves `/` and symbolic bit operators alone.
        assert_eq!(constant("2+3*4", Masm), Some(14));
        assert_eq!(constant("-8/2", Masm), None);
        assert_eq!(constant("1|2", Masm), None);
    }

    #[test]
    fn what_is_not_a_constant_is_left_alone() {
        assert_eq!(constant("foo+8", Gnu), None);
        assert_eq!(constant(".Lend-.Lstart", Gnu), None);
        assert_eq!(constant("8/0", Gnu), None);
        assert_eq!(constant("1<<64", Gnu), None);
        assert_eq!(constant("(1+2", Gnu), None);
        assert_eq!(constant("1 && 2", Gnu), None);
        assert_eq!(constant("1 < 2", Gnu), None);
        assert_eq!(constant("", Gnu), None);
        assert_eq!(constant("1 2", Gnu), None);
        assert_eq!(constant("1)", Gnu), None);
        assert_eq!(constant("1+", Gnu), None);
    }

    #[test]
    fn deep_nesting_does_not_exhaust_the_stack() {
        let depth = 1_000_000;
        let tildes = format!("{}1", "~".repeat(depth));
        assert_eq!(constant(&tildes, Gnu), Some(1));
        let parens = format!("{}7{}", "(".repeat(depth), ")".repeat(depth));
        assert_eq!(constant(&parens, Gnu), Some(7));
    }
}
