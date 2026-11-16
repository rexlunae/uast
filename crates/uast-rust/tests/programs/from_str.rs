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

mod sizes {
    use std::str::FromStr;

    #[derive(Debug)]
    pub struct Size(pub u32, pub u32);

    impl FromStr for Size {
        type Err = String;
        fn from_str(s: &str) -> Result<Self, String> {
            let (wide, high) = s.split_once('x').ok_or("no x")?;
            Ok(Size(
                wide.parse().map_err(|_| "bad width")?,
                high.parse().map_err(|_| "bad height")?,
            ))
        }
    }
}

/// A type of the program's own with a standard type's name.
mod shadow {
    use std::str::FromStr;

    pub struct String(pub usize);

    impl FromStr for String {
        type Err = ();
        fn from_str(s: &str) -> Result<Self, ()> {
            Ok(String(s.len()))
        }
    }

    pub fn length(text: &str) -> usize {
        let parsed: String = text.parse().unwrap();
        let again: Result<String, ()> = text.parse();
        parsed.0 + again.map(|s| s.0).unwrap_or(0)
    }
}

/// A unit struct: its name stands for its one value.
#[derive(Debug, PartialEq)]
struct Marker;

impl FromStr for Marker {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        if s == "marker" { Ok(Marker) } else { Err(format!("not a marker: {s}")) }
    }
}

/// A variable with a type's name hides the type's value, not the type.
#[allow(non_camel_case_types)]
type number = u32;
type Mark = Marker;

struct Other(u32);

impl FromStr for Other {
    type Err = String;
    fn from_str(_: &str) -> Result<Self, String> {
        Ok(Other(1000))
    }
}

fn shadowed() {
    let number = Other(0);
    let parsed = "7".parse::<number>();
    println!("{:?} {}", parsed, number.0);
    let other: Other = "7".parse().unwrap();
    println!("{} {:?}", other.0, "marker".parse::<Mark>());
}

/// An impl for every type that parses: `Self` is the receiver's type.
trait Read: Sized {
    fn read(&self, s: &str) -> Self;
}

impl<T: FromStr> Read for T {
    fn read(&self, s: &str) -> Self {
        s.parse::<Self>().ok().unwrap()
    }
}

/// A type that parses nothing, wanted around a parse.
struct Count(u32);

impl From<u32> for Count {
    fn from(n: u32) -> Self {
        Count(n)
    }
}

use sizes::Size;
use sizes::Size as Tiny;

type Minor = u32;
type Area = sizes::Size;

fn first_size(text: &str) -> Option<Size> {
    let size: Size = text.split(' ').next()?.parse().ok()?;
    Some(size)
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
    // A type named through a module, an import and an alias.
    println!("{:?}", "3x4".parse::<sizes::Size>());
    println!("{:?}", "5x6".parse::<Size>());
    println!("{:?}", "7x8".parse::<Tiny>());
    println!("{:?}", "8x9".parse::<Area>());
    println!("{:?}", "9x".parse::<crate::sizes::Size>());
    // The type a `Result` or an `Option` holds, whatever its error type.
    let result: Result<Version, String> = "3.4".parse();
    println!("{}", result.unwrap().1);
    let failed: Result<Version, String> = "3".parse();
    println!("{:?}", failed.map(|v| v.0));
    let sized: Result<Size, String> = "1x2".parse();
    println!("{:?}", sized);
    let text: Result<String, std::convert::Infallible> = "12".parse();
    println!("{:?}", text);
    let number: Result<u8, std::num::ParseIntError> = "12".parse();
    println!("{:?}", number);
    let maybe: Option<Size> = "2x3".parse().ok();
    println!("{:?} {:?}", maybe, first_size("4x5 6x7"));
    println!("{:?} {:?}", "marker".parse::<Marker>(), "other".parse::<Marker>());
    let marker: Marker = "marker".parse().unwrap();
    println!("{:?} {}", marker, shadow::length("four"));
    println!("{} {}", 0u32.read("82"), 1.5f64.read("2.5"));
    let count: Count = "41".parse::<u32>().unwrap().into();
    println!("{}", count.0 + 1);
    shadowed();
    let minor: Minor = "82".parse().unwrap();
    let wrapped: Option<Minor> = "83".parse().ok();
    println!("{} {:?} {:?}", minor + 1, wrapped, "x".parse::<Minor>().is_err());
}
