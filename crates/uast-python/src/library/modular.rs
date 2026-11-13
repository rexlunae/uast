//! Powers of whole numbers in the residues of a modulus, which `pow` of
//! three arguments gives.

/// `base` to the `exponent` in the residues of `modulus`, with the sign
/// Python's `%` gives a remainder, which is the modulus's. A negative
/// exponent is a power of the base's inverse. A refusal is the message of
/// Python's `ValueError`.
pub(crate) fn power(base: i128, exponent: i128, modulus: i128) -> Result<i128, &'static str> {
    if modulus == 0 {
        return Err("pow() 3rd argument cannot be 0");
    }
    let m = modulus.unsigned_abs();
    let residue = base.unsigned_abs() % m;
    let residue = if base < 0 && residue != 0 {
        m - residue
    } else {
        residue
    };
    let mut square = if exponent < 0 {
        inverse(residue, m).ok_or("base is not invertible for the given modulus")?
    } else {
        residue
    };
    let mut left = exponent.unsigned_abs();
    let mut result = 1 % m;
    while left > 0 {
        if left & 1 == 1 {
            result = times(result, square, m);
        }
        square = times(square, square, m);
        left >>= 1;
    }
    // A residue is below the modulus's size, so either sign of it is a
    // number an `i128` holds.
    Ok(if modulus < 0 && result != 0 {
        -(m - result).cast_signed()
    } else {
        result.cast_signed()
    })
}

/// The product of two residues of `m`. One too large to multiply is added
/// up from its doublings.
fn times(a: u128, b: u128, m: u128) -> u128 {
    if let Some(product) = a.checked_mul(b) {
        return product % m;
    }
    let (mut sum, mut term, mut left) = (0, a, b);
    while left > 0 {
        if left & 1 == 1 {
            sum = plus(sum, term, m);
        }
        term = plus(term, term, m);
        left >>= 1;
    }
    sum
}

/// The sum of two residues of `m`. Each is below `m`, which is at most the
/// size of the least `i128`, so their sum is a number a `u128` holds.
fn plus(a: u128, b: u128, m: u128) -> u128 {
    (a + b) % m
}

/// The residue that times `a` is 1, `None` when `a` and `m` share a factor
/// (Euclid's algorithm, the coefficient of `a` kept as a residue).
fn inverse(a: u128, m: u128) -> Option<u128> {
    let (mut before, mut remainder) = (m, a);
    let (mut held, mut coefficient) = (0, 1 % m);
    while remainder != 0 {
        let quotient = before / remainder;
        (before, remainder) = (remainder, before - quotient * remainder);
        let step = times(quotient % m, coefficient, m);
        (held, coefficient) = (coefficient, plus(held, m - step, m));
    }
    (before == 1).then_some(held)
}

#[cfg(test)]
mod tests {
    use super::power;

    #[test]
    fn a_power_is_a_residue_with_the_sign_of_the_modulus() {
        assert_eq!(power(2, 100, 1_000_000_007), Ok(976_371_285));
        assert_eq!(power(-2, 3, 5), Ok(2));
        assert_eq!(power(2, 3, -5), Ok(-2));
        assert_eq!(power(2, 0, 1), Ok(0));
        assert_eq!(power(2, 1_000_000_000_000_000_000, 7), Ok(2));
    }

    #[test]
    fn a_negative_exponent_is_a_power_of_the_inverse() {
        assert_eq!(power(3, -1, 7), Ok(5));
        assert_eq!(power(3, -2, -7), Ok(-3));
        assert_eq!(power(2, -1, 1), Ok(0));
        assert_eq!(
            power(4, -1, 6),
            Err("base is not invertible for the given modulus")
        );
        assert_eq!(power(2, 3, 0), Err("pow() 3rd argument cannot be 0"));
    }

    #[test]
    fn residues_too_large_to_multiply_are_added_up() {
        let m = i128::MAX;
        // The modulus is 2^127 - 1, so 2^127 is 1 and 2^130 is 8.
        assert_eq!(power(2, 130, m), Ok(8));
        assert_eq!(power(m - 1, 2, m), Ok(1));
        assert_eq!(power(m - 1, -1, m), Ok(m - 1));
        assert_eq!(power(3, 1, i128::MIN), Ok(i128::MIN + 3));
    }
}
