use super::{Standard, X86Feature};

/// The flags given that change what clang predefines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flags {
    /// The language standard: `c++17`, `gnu++20` and so on.
    pub standard: Standard,
    pub exceptions: bool,
    pub rtti: bool,
    pub optimize: bool,
    /// 0 for no position-independent code, 1 for small (`-fpic`), 2 for
    /// large (`-fPIC`).
    pub pic: u8,
    /// Whether the code is a position-independent executable.
    pub pie: bool,
    pub unsigned_char: bool,
    pub math_errno: bool,
    pub threadsafe_statics: bool,
    pub aligned_new: bool,
    pub char8_t: bool,
    pub stack_protector: bool,
    /// The x86 instruction set extensions given beyond x86-64's own
    /// (`-msse4.2`, `-mno-avx2`), in the order given, with whether each
    /// is turned on. Flags that name none this knows are dropped.
    pub features: Vec<(X86Feature, bool)>,
}

impl Default for Flags {
    fn default() -> Flags {
        Flags {
            standard: Standard::default(),
            exceptions: true,
            rtti: true,
            optimize: false,
            pic: 2,
            pie: true,
            unsigned_char: false,
            math_errno: true,
            threadsafe_statics: true,
            aligned_new: true,
            char8_t: true,
            stack_protector: false,
            features: vec![],
        }
    }
}

impl Flags {
    /// Takes in one flag, if it is one of these.
    pub fn read(&mut self, a: &str) {
        match a {
            "-fexceptions" | "-fcxx-exceptions" => self.exceptions = true,
            "-fno-exceptions" | "-fno-cxx-exceptions" => self.exceptions = false,
            "-frtti" => self.rtti = true,
            "-fno-rtti" => self.rtti = false,
            "-O0" => self.optimize = false,
            "-fPIC" => (self.pic, self.pie) = (2, false),
            "-fpic" => (self.pic, self.pie) = (1, false),
            "-fPIE" => (self.pic, self.pie) = (2, true),
            "-fpie" => (self.pic, self.pie) = (1, true),
            "-fno-PIC" | "-fno-pic" | "-fno-PIE" | "-fno-pie" => (self.pic, self.pie) = (0, false),
            "-funsigned-char" => self.unsigned_char = true,
            "-fsigned-char" => self.unsigned_char = false,
            "-fmath-errno" => self.math_errno = true,
            "-fno-math-errno" | "-ffast-math" => self.math_errno = false,
            "-fthreadsafe-statics" => self.threadsafe_statics = true,
            "-fno-threadsafe-statics" => self.threadsafe_statics = false,
            "-faligned-new" => self.aligned_new = true,
            "-fno-aligned-new" => self.aligned_new = false,
            "-fchar8_t" => self.char8_t = true,
            "-fno-char8_t" => self.char8_t = false,
            "-fno-stack-protector" => self.stack_protector = false,
            _ if a.starts_with("-fstack-protector") => self.stack_protector = true,
            _ if a.starts_with("-O") => self.optimize = true,
            _ if a.starts_with("-std=") => self.standard = Standard::from_name(&a["-std=".len()..]),
            _ if a.starts_with("--std=") => {
                self.standard = Standard::from_name(&a["--std=".len()..])
            }
            _ if a.starts_with("-m") && !a.starts_with("-march") && !a.starts_with("-mtune") => {
                let (on, name) = match a[2..].strip_prefix("no-") {
                    Some(n) => (false, n),
                    None => (true, &a[2..]),
                };
                if let Some(f) = X86Feature::from_name(name) {
                    self.features.push((f, on));
                }
            }
            _ => {}
        }
    }
}
