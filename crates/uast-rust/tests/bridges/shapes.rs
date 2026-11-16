//! A bridge of this test's own, with every kind of thing a
//! `#[cxx::bridge]` module declares.

pub struct Parser {
    depth: usize,
}

#[cxx::bridge(namespace = "shapes::glue")]
pub mod ffi {
    /// A point both sides know.
    #[derive(Clone, Debug, PartialEq)]
    struct Point {
        x: f64,
        y: f64,
        #[cxx_name = "labelText"]
        label: String,
    }

    #[repr(u8)]
    #[namespace = "shapes"]
    enum Kind {
        Round,
        Square = 4,
        #[cxx_name = "ThreeSided"]
        Triangle,
    }

    extern "Rust" {
        type Parser;

        fn new_parser(depth: usize) -> Box<Parser>;
        fn parse(&mut self, text: &str, out: Pin<&mut Canvas>) -> Result<bool>;
        fn depth(self: &Parser) -> usize;
        #[cxx_name = "ParseAll"]
        #[namespace = "shapes"]
        fn parse_all(inputs: &[u8], names: Vec<String>, kind: Kind) -> Vec<Point>;
        #[cfg(feature = "extras")]
        unsafe fn raw(bytes: *const u8, len: usize, on_done: fn(ok: bool)) -> i32;
    }

    #[namespace = "shapes::draw"]
    unsafe extern "C++" {
        include!("shapes/canvas.h");
        include!(<memory>);

        type Canvas;
        #[rust_name = "Color"]
        type SkColor = crate::colors::SkColor;

        fn make_canvas(width: u32, height: u32) -> UniquePtr<Canvas>;
        #[rust_name = "draw_point"]
        fn DrawPoint(self: Pin<&mut Canvas>, point: &Point, color: &Color);
        fn name(self: &Canvas) -> &CxxString;
        fn points<'a>(self: &'a Canvas) -> &'a CxxVector<Point>;
        fn share(canvas: SharedPtr<Canvas>, weak: WeakPtr<Canvas>, grid: [u16; 4]) -> *mut Canvas;
        fn sizes(c: c_char, a: i8, b: i16, d: i64, e: u64, f: isize, g: f32, h: &mut [i32]);
        #[Self = "Canvas"]
        fn blank(_: u32, _: bool) -> Result<()>;
    }

    impl UniquePtr<Canvas> {}
}

#[cxx::bridge]
mod plain {
    extern "Rust" {
        fn hello() -> String;
    }
}

mod inner {
    pub mod deeper {
        #[cfg(unix)]
        #[cxx::bridge(namespace = nested::glue)]
        mod ffi {
            enum Level {
                Low = -1,
                Mid,
                High = 0x7fff,
            }

            enum Wide {
                Big = 70_000u64,
            }

            #[cfg(feature = "poke")]
            extern "C++-unwind" {
                type Probe;
                unsafe fn poke(&self, at: *const c_char) -> ();
            }
        }
    }
}

mod not_a_bridge {
    extern "C" {
        fn abs(x: i32) -> i32;
    }
}
