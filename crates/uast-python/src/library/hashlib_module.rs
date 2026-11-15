//! The `hashlib` module: message digests (`md5`, `sha1` and the SHA-2
//! family), by name or by constructor.

use crate::library::helpers::{Outcome, arg, fail, native, text};
use crate::library::modules::module_of;
use sha2::digest::DynDigest;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};

/// The algorithms by Python's name, with their block size in bytes.
const ALGORITHMS: [(&str, usize); 7] = [
    ("md5", 64),
    ("sha1", 64),
    ("sha224", 64),
    ("sha256", 64),
    ("sha384", 128),
    ("sha512", 128),
    ("sha512_256", 128),
];

fn hasher(name: &str) -> Option<Box<dyn DynDigest>> {
    Some(match name {
        "md5" => Box::new(md5::Md5::default()),
        "sha1" => Box::new(sha1::Sha1::default()),
        "sha224" => Box::new(sha2::Sha224::default()),
        "sha256" => Box::new(sha2::Sha256::default()),
        "sha384" => Box::new(sha2::Sha384::default()),
        "sha512" => Box::new(sha2::Sha512::default()),
        "sha512_256" => Box::new(sha2::Sha512_256::default()),
        _ => return None,
    })
}

pub(crate) fn module() -> Map {
    let mut entries = vec![(
        "new",
        native("new", |i, a| {
            let name = arg(i, &a, 0, "name")?;
            let name = text(i, &name)?;
            let lower = name.to_ascii_lowercase().replace('-', "_");
            make(i, &lower, &a, 1).unwrap_or_else(|| {
                Err(fail(
                    i,
                    ErrorKind::Value,
                    format!("unsupported hash type {name}"),
                ))
            })
        }),
    )];
    for (name, _) in ALGORITHMS {
        entries.push((
            name,
            native(name, move |i, a| {
                make(i, name, &a, 0).expect("a known algorithm")
            }),
        ));
    }
    let names = ALGORITHMS
        .iter()
        .map(|(n, _)| Value::str(n))
        .collect::<Vec<_>>();
    entries.push(("algorithms_guaranteed", Value::list(names.clone())));
    entries.push(("algorithms_available", Value::list(names)));
    module_of("hashlib", entries)
}

/// A new hash object for `name`, fed the data at argument `at` (or the
/// `data`/`string` keyword) if given; `None` for an unknown algorithm.
fn make(i: &mut Interpreter, name: &str, a: &Arguments, at: usize) -> Option<Outcome> {
    let state = hasher(name)?;
    let &(name, block) = ALGORITHMS.iter().find(|(n, _)| *n == name)?;
    let data = a.get(at, "data").or_else(|| a.keyword("string")).cloned();
    let state = Rc::new(RefCell::new(state));
    if let Some(data) = data
        && let Err(e) = feed(i, &state, &data)
    {
        return Some(Err(e));
    }
    Some(Ok(object(name, block, state)))
}

/// Adds `data`, which must be bytes-like, to the digest.
fn feed(
    i: &mut Interpreter,
    state: &Rc<RefCell<Box<dyn DynDigest>>>,
    data: &Value,
) -> Result<(), uast_eval::Exception> {
    if crate::library::helpers::text(i, data).is_ok() {
        return Err(fail(
            i,
            ErrorKind::Type,
            "Strings must be encoded before hashing",
        ));
    }
    // Bytes, or what a bytearray, a memoryview or an array holds now.
    let Some(bytes) = crate::library::bytes_methods::bytes_like(i, data)? else {
        return Err(fail(
            i,
            ErrorKind::Type,
            "object supporting the buffer API required",
        ));
    };
    state.borrow_mut().update(&bytes);
    Ok(())
}

/// The digest so far, leaving the state as it is.
fn digest(state: &Rc<RefCell<Box<dyn DynDigest>>>) -> Vec<u8> {
    state.borrow().box_clone().finalize().to_vec()
}

fn object(name: &'static str, block: usize, state: Rc<RefCell<Box<dyn DynDigest>>>) -> Value {
    let mut m = Map::new();
    let size = state.borrow().output_size();
    m.insert_str("name", Value::str(name));
    m.insert_str("digest_size", Value::Int(size as i128));
    m.insert_str("block_size", Value::Int(block as i128));
    let s = state.clone();
    m.insert_str(
        "update",
        native("update", move |i, a| {
            let data = arg(i, &a, 0, "data")?;
            feed(i, &s, &data)?;
            Ok(Value::None)
        }),
    );
    let s = state.clone();
    m.insert_str(
        "digest",
        native("digest", move |_, _| Ok(Value::bytes(digest(&s)))),
    );
    let s = state.clone();
    m.insert_str(
        "hexdigest",
        native("hexdigest", move |_, _| {
            let hex: String = digest(&s).iter().map(|b| format!("{b:02x}")).collect();
            Ok(Value::str(hex))
        }),
    );
    m.insert_str(
        "copy",
        native("copy", move |_, _| {
            let copied = Rc::new(RefCell::new(state.borrow().box_clone()));
            Ok(object(name, block, copied))
        }),
    );
    Value::map(m)
}
