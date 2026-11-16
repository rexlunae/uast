use std::path::PathBuf;
use std::str::{self, FromStr};

fn minor(version: &str) -> Option<u32> {
    let mut pieces = version.split('.');
    if pieces.next() != Some("rustc 1") {
        return None;
    }
    let next = match pieces.next() {
        Some(next) => next,
        None => return None,
    };
    u32::from_str(next).ok()
}

struct Version(u32, u32);

impl FromStr for Version {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let mut parts = s.split('.');
        let major = parts.next().ok_or("no major")?;
        let minor = parts.next().ok_or("no minor")?;
        Ok(Version(
            u32::from_str(major).map_err(|e| e.to_string())?,
            u32::from_str(minor).map_err(|e| e.to_string())?,
        ))
    }
}

fn main() {
    let bytes = [b'8', b'2'];
    println!("{:?}", str::from_utf8(&bytes));
    println!("{:?} {:?} {:?}", minor("rustc 1.82.0"), minor("rustc 1.x.0"), minor("rustc 2.0"));
    println!("{:?} {:?}", i8::from_str("-128"), u8::from_str("256").is_err());
    println!("{:?} {:?}", f64::from_str("2.5"), bool::from_str("true"));
    println!("{} {:?}", char::from_str("x").unwrap(), char::from_str("xy").is_err());
    println!("{:?} {:?}", String::from_str("text"), PathBuf::from_str("a/b"));
    println!("{:?}", u32::from_str("").map_err(|e| e.to_string()));
    println!("{:?}", usize::from_str("+7"));
    let v = Version::from_str("3.4").unwrap();
    println!("{} {}", v.0, v.1);
    println!("{:?}", Version::from_str("3").map(|v| v.0));
    let w: Version = "5.6".parse().unwrap();
    println!("{} {}", w.0, w.1);
    println!("{:?}", "9.x".parse::<Version>().map(|v| v.0));
}
