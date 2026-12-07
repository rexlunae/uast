/// An x86 instruction set extension a `-m` flag turns on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum X86Feature {
    Sse3,
    Ssse3,
    Sse41,
    Sse42,
    Avx,
    Avx2,
    Fma,
    Popcnt,
    Lzcnt,
    Bmi,
    Bmi2,
    Aes,
    Pclmul,
    Cx16,
    F16c,
}

impl X86Feature {
    /// The extension a `-m` flag's name (after `-m`, without `no-`)
    /// names, if it is one this knows.
    pub fn from_name(name: &str) -> Option<X86Feature> {
        Some(match name {
            "sse3" => X86Feature::Sse3,
            "ssse3" => X86Feature::Ssse3,
            "sse4.1" => X86Feature::Sse41,
            "sse4.2" | "sse4" => X86Feature::Sse42,
            "avx" => X86Feature::Avx,
            "avx2" => X86Feature::Avx2,
            "fma" => X86Feature::Fma,
            "popcnt" => X86Feature::Popcnt,
            "lzcnt" => X86Feature::Lzcnt,
            "bmi" => X86Feature::Bmi,
            "bmi2" => X86Feature::Bmi2,
            "aes" => X86Feature::Aes,
            "pclmul" => X86Feature::Pclmul,
            "cx16" => X86Feature::Cx16,
            "f16c" => X86Feature::F16c,
            _ => return None,
        })
    }

    /// The macros it defines, those it implies first and its own last.
    pub fn macros(self) -> &'static [&'static str] {
        match self {
            X86Feature::Sse3 => &["__SSE3__"],
            X86Feature::Ssse3 => &["__SSE3__", "__SSSE3__"],
            X86Feature::Sse41 => &["__SSE3__", "__SSSE3__", "__SSE4_1__"],
            X86Feature::Sse42 => &[
                "__SSE3__",
                "__SSSE3__",
                "__SSE4_1__",
                "__SSE4_2__",
                "__CRC32__",
                "__POPCNT__",
            ],
            X86Feature::Avx => &[
                "__SSE3__",
                "__SSSE3__",
                "__SSE4_1__",
                "__SSE4_2__",
                "__CRC32__",
                "__POPCNT__",
                "__AVX__",
                "__XSAVE__",
            ],
            X86Feature::Avx2 => &[
                "__SSE3__",
                "__SSSE3__",
                "__SSE4_1__",
                "__SSE4_2__",
                "__CRC32__",
                "__POPCNT__",
                "__AVX__",
                "__XSAVE__",
                "__AVX2__",
            ],
            X86Feature::Fma => &[
                "__SSE3__",
                "__SSSE3__",
                "__SSE4_1__",
                "__SSE4_2__",
                "__CRC32__",
                "__POPCNT__",
                "__AVX__",
                "__XSAVE__",
                "__FMA__",
            ],
            X86Feature::Popcnt => &["__POPCNT__"],
            X86Feature::Lzcnt => &["__LZCNT__"],
            X86Feature::Bmi => &["__BMI__"],
            X86Feature::Bmi2 => &["__BMI2__"],
            X86Feature::Aes => &["__AES__"],
            X86Feature::Pclmul => &["__PCLMUL__"],
            X86Feature::Cx16 => &["__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16"],
            X86Feature::F16c => &["__F16C__"],
        }
    }
}
