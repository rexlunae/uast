//! Support code written into every compiled program as `mod uast_runtime`.
//!
//! `print` follows Python's formatting of the IR's scalars, the language of
//! the code vocabulary's seed: `True`/`False`, `None`, and the shortest
//! round-trip float spelling with Python's `repr` layout.

/// Helpers every program gets.
pub(crate) const CORE: &str = r#"
    pub fn show_bool(value: bool) -> ::std::string::String {
        ::std::string::String::from(if value { "True" } else { "False" })
    }

    pub fn show_unit(_: ()) -> ::std::string::String {
        ::std::string::String::from("None")
    }

    pub fn concat(mut left: ::std::string::String, right: ::std::string::String) -> ::std::string::String {
        left.push_str(&right);
        left
    }
"#;

/// Python's `repr` of a binary64: shortest round-trip digits, fixed notation
/// for decimal exponents in -4..16, otherwise `d.ddde+XX`.
pub(crate) const SHOW_FLOAT: &str = r#"
    pub fn show_float(value: f64) -> ::std::string::String {
        if value.is_nan() {
            return "nan".into();
        }
        if value.is_infinite() {
            return if value > 0.0 { "inf" } else { "-inf" }.into();
        }
        let scientific = format!("{value:e}");
        let (mantissa, exponent) = scientific.split_once('e').expect("LowerExp has an exponent");
        let exponent: i32 = exponent.parse().expect("LowerExp exponent is an integer");
        let (sign, mantissa) = match mantissa.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", mantissa),
        };
        let digits: ::std::string::String = mantissa.chars().filter(|&c| c != '.').collect();
        let body = if (-4..16).contains(&exponent) {
            let point = exponent + 1;
            if point <= 0 {
                format!("0.{}{}", "0".repeat(point.unsigned_abs() as usize), digits)
            } else if point as usize >= digits.len() {
                format!("{}{}.0", digits, "0".repeat(point as usize - digits.len()))
            } else {
                let (whole, fraction) = digits.split_at(point as usize);
                format!("{whole}.{fraction}")
            }
        } else {
            let (first, rest) = digits.split_at(1);
            let mantissa = if rest.is_empty() { first.to_string() } else { format!("{first}.{rest}") };
            let exponent_sign = if exponent < 0 { '-' } else { '+' };
            format!("{mantissa}e{exponent_sign}{:02}", exponent.unsigned_abs())
        };
        format!("{sign}{body}")
    }
"#;

/// Floor division and modulo for unbounded integers (the IR's semantics:
/// round toward negative infinity; division by zero is a runtime error).
pub(crate) const BIGINT: &str = r#"
    fn nonzero(divisor: &::num_bigint::BigInt) {
        if *divisor == ::num_bigint::BigInt::from(0) {
            panic!("integer division or modulo by zero");
        }
    }

    pub fn floor_div(left: ::num_bigint::BigInt, right: ::num_bigint::BigInt) -> ::num_bigint::BigInt {
        nonzero(&right);
        let zero = ::num_bigint::BigInt::from(0);
        let quotient = &left / &right;
        let remainder = &left % &right;
        if remainder != zero && ((remainder < zero) != (right < zero)) {
            quotient - 1
        } else {
            quotient
        }
    }

    pub fn floor_mod(left: ::num_bigint::BigInt, right: ::num_bigint::BigInt) -> ::num_bigint::BigInt {
        nonzero(&right);
        let zero = ::num_bigint::BigInt::from(0);
        let remainder = &left % &right;
        if remainder != zero && ((remainder < zero) != (right < zero)) {
            remainder + right
        } else {
            remainder
        }
    }
"#;
