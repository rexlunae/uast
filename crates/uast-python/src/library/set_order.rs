//! The order CPython iterates a set in.
//!
//! CPython keeps a set in an open-addressed table and iterates it slot by
//! slot, so the order follows the elements' hashes. Where every element
//! hashes the same in every CPython process (numbers, and tuples of them),
//! programs see that order, and their output can depend on it (a
//! generator that sorts a set with a key that ties). There the table is
//! worked out again, adding the elements in the order they were added to
//! the set. Where an element is a string, CPython's own order changes from
//! one process to the next, and the order they were added is kept.

use std::rc::Rc;
use uast_eval::{Set, Value};

/// The modulus of CPython's numeric hashes, 2**61 - 1.
const MODULUS: u64 = (1 << 61) - 1;
const BITS: u32 = 61;

/// CPython's `hash()` of `value`, where it is the same in every process.
pub(crate) fn stable_hash(value: &Value) -> Option<i64> {
    Some(match value {
        Value::Bool(b) => i64::from(*b),
        Value::Int(i) => int_hash(*i),
        Value::Float(f) => float_hash(*f)?,
        Value::Tuple(items) => tuple_hash(items)?,
        _ => return None,
    })
}

fn finish(x: i64) -> i64 {
    if x == -1 { -2 } else { x }
}

fn int_hash(i: i128) -> i64 {
    let x = (i.unsigned_abs() % u128::from(MODULUS)) as i64;
    finish(if i < 0 { -x } else { x })
}

/// `_Py_HashDouble`: an integral float hashes as its integer; any other
/// finite one as its value modulo 2**61 - 1. A NaN hashes by identity.
fn float_hash(f: f64) -> Option<i64> {
    if f.is_nan() {
        return None;
    }
    if f.is_infinite() {
        return Some(if f > 0.0 { 314_159 } else { -314_159 });
    }
    let (mut m, mut e) = frexp(f);
    let sign: i64 = if m < 0.0 {
        m = -m;
        -1
    } else {
        1
    };
    let mut x: u64 = 0;
    while m != 0.0 {
        x = ((x << 28) & MODULUS) | (x >> (BITS - 28));
        m *= 268_435_456.0;
        e -= 28;
        let y = m as u64;
        m -= y as f64;
        x += y;
        if x >= MODULUS {
            x -= MODULUS;
        }
    }
    let e = if e >= 0 {
        (e as u32) % BITS
    } else {
        BITS - 1 - (((-1 - e) as u32) % BITS)
    };
    x = ((x << e) & MODULUS) | (x >> (BITS - e));
    Some(finish(x as i64 * sign))
}

/// The mantissa in [0.5, 1) and the exponent of a finite, nonzero `f`.
fn frexp(f: f64) -> (f64, i32) {
    if f == 0.0 {
        return (f, 0);
    }
    let bits = f.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    if exponent == 0 {
        // Subnormal: scale into the normal range first.
        let (m, e) = frexp(f * 2f64.powi(64));
        return (m, e - 64);
    }
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1022 << 52));
    (m, exponent - 1022)
}

/// CPython's tuple hash, after xxHash.
fn tuple_hash(items: &Rc<[Value]>) -> Option<i64> {
    const PRIME_1: u64 = 11_400_714_785_074_694_791;
    const PRIME_2: u64 = 14_029_467_366_897_019_727;
    const PRIME_5: u64 = 2_870_177_450_012_600_261;
    let mut acc = PRIME_5;
    for item in items.iter() {
        let lane = stable_hash(item)? as u64;
        acc = acc.wrapping_add(lane.wrapping_mul(PRIME_2));
        acc = acc.rotate_left(31);
        acc = acc.wrapping_mul(PRIME_1);
    }
    acc = acc.wrapping_add((items.len() as u64) ^ (PRIME_5 ^ 3_527_539));
    Some(if acc as i64 == -1 {
        1_546_275_796
    } else {
        acc as i64
    })
}

/// The elements of `set` in the order iterating it gives them.
pub(crate) fn ordered(set: &Set) -> Vec<Value> {
    let keys = set.elements.borrow().keys();
    if set.view {
        return keys;
    }
    match keys.iter().map(stable_hash).collect::<Option<Vec<_>>>() {
        Some(hashes) => table_order(&keys, &hashes),
        None => keys,
    }
}

/// The table CPython's `set` builds adding elements of these hashes one
/// by one (`set_add_entry`, growing as `set_table_resize` does), read
/// slot by slot.
fn table_order(keys: &[Value], hashes: &[i64]) -> Vec<Value> {
    const MIN_SIZE: usize = 8;
    let mut table: Vec<Option<usize>> = vec![None; MIN_SIZE];
    let mut used = 0usize;
    for (n, &hash) in hashes.iter().enumerate() {
        insert_clean(&mut table, hash as u64, n);
        used += 1;
        let mask = table.len() - 1;
        if used * 5 >= mask * 3 {
            let wanted = if used > 50_000 { used * 2 } else { used * 4 };
            let mut size = MIN_SIZE;
            while size <= wanted {
                size <<= 1;
            }
            let old = std::mem::replace(&mut table, vec![None; size]);
            for m in old.into_iter().flatten() {
                insert_clean(&mut table, hashes[m] as u64, m);
            }
        }
    }
    table
        .into_iter()
        .flatten()
        .map(|n| keys[n].clone())
        .collect()
}

/// `set_insert_clean`: the first free slot of the probe sequence.
fn insert_clean(table: &mut [Option<usize>], hash: u64, n: usize) {
    const LINEAR_PROBES: usize = 9;
    const PERTURB_SHIFT: u32 = 5;
    let mask = table.len() - 1;
    let mut perturb = hash;
    let mut i = (hash as usize) & mask;
    loop {
        if table[i].is_none() {
            table[i] = Some(n);
            return;
        }
        if i + LINEAR_PROBES <= mask
            && let Some(free) = table[i + 1..=i + LINEAR_PROBES]
                .iter_mut()
                .find(|slot| slot.is_none())
        {
            *free = Some(n);
            return;
        }
        perturb >>= PERTURB_SHIFT;
        i = (i
            .wrapping_mul(5)
            .wrapping_add(1)
            .wrapping_add(perturb as usize))
            & mask;
    }
}
