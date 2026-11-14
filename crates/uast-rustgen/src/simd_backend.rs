//! Which Rust SIMD library a generated crate's vector operations go through.
use std::str::FromStr;

/// The library that carries out lane-wise operations on vectors in the
/// generated crate. Both cover every integer vector of 8 to 64-bit lanes and
/// 128, 256 or 512 bits; other shapes are built lane by lane either way, and
/// both work on a stable toolchain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SimdBackend {
    /// The `wide` crate: the instructions are chosen when the crate is
    /// compiled, from the target's features (SSE2 on any x86-64, AVX2 or
    /// AVX-512 when the build enables them, NEON on AArch64, simd128 on wasm).
    #[default]
    Wide,
    /// The `fearless_simd` crate: the instructions are chosen when the program
    /// runs, from what the processor has (up to AVX2 or AVX-512 on x86). Each
    /// function that operates on vectors is generic over the level and is
    /// entered through a wrapper of its own signature that dispatches on it.
    FearlessSimd,
}

impl SimdBackend {
    /// The name of the backend's crate in Rust paths.
    pub(crate) fn crate_name(self) -> &'static str {
        match self {
            SimdBackend::Wide => "wide",
            SimdBackend::FearlessSimd => "fearless_simd",
        }
    }

    /// The `[dependencies]` line the generated manifest gains.
    pub(crate) fn dependency(self) -> &'static str {
        match self {
            SimdBackend::Wide => "wide = \"1.7\"",
            SimdBackend::FearlessSimd => "fearless_simd = \"1.2\"",
        }
    }
}

impl FromStr for SimdBackend {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "wide" => Ok(SimdBackend::Wide),
            "fearless_simd" | "fearless-simd" | "fearless" => Ok(SimdBackend::FearlessSimd),
            other => Err(format!(
                "unknown SIMD backend `{other}`: expected `wide` or `fearless_simd`"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SimdBackend;

    #[test]
    fn a_backend_is_named_by_its_crate() {
        assert_eq!("wide".parse(), Ok(SimdBackend::Wide));
        assert_eq!("fearless_simd".parse(), Ok(SimdBackend::FearlessSimd));
        assert_eq!("fearless".parse(), Ok(SimdBackend::FearlessSimd));
        assert!("std::simd".parse::<SimdBackend>().is_err());
        assert_eq!(SimdBackend::default(), SimdBackend::Wide);
    }
}
