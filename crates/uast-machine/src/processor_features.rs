//! The features an instruction needs, as LLVM names them, so a reader for a processor
//! can refuse an instruction the processor lacks (plan step M10b).
//!
//! Capstone states some of an instruction's features as its groups (`avx2`, `bwi`,
//! `crc`), but leaves many out: FMA, POPCNT and most of AVX-512's later extensions on
//! x86, and LSE, SVE and the dot products on AArch64. Those are read from the
//! mnemonic, the operands and, for x86's AVX-512, the encoding. What none of them
//! names is not refused: a reader only refuses what it knows.

use uast_core::{InstructionSet, ProcessorFeature};

/// The features an instruction of `isa` needs, given Capstone's `groups` for it, its
/// `mnemonic` and `operands` as Capstone printed them, and its encoding `bytes`.
pub(crate) fn needed(
    isa: InstructionSet,
    groups: &[String],
    mnemonic: &str,
    operands: &str,
    bytes: &[u8],
) -> Vec<ProcessorFeature> {
    let mut features = Vec::new();
    match isa {
        InstructionSet::X86_64 => {
            features.extend(groups.iter().filter_map(|group| x86_group(group)));
            // Capstone leaves the groups off some AVX-512 instructions, and an
            // unmasked one on low registers prints as its VEX form does, so the
            // encoding decides.
            let evex = x86_evex(bytes);
            if evex {
                features.push(ProcessorFeature::Avx512f);
            }
            // The last word, past any printed prefix (`lock cmpxchg16b`).
            let mnemonic = mnemonic.split_whitespace().last().unwrap_or(mnemonic);
            features.extend(x86_mnemonic(mnemonic, operands, evex));
        }
        InstructionSet::AARCH64 => {
            features.extend(
                groups
                    .iter()
                    .filter_map(|group| aarch64_group(group, mnemonic)),
            );
            features.extend(aarch64_mnemonic(mnemonic, operands));
        }
        _ => {}
    }
    let mut unique = Vec::new();
    for feature in features {
        if !unique.contains(&feature) {
            unique.push(feature);
        }
    }
    unique
}

/// Whether an x86-64 instruction's `bytes` are AVX-512's EVEX encoding: past any
/// legacy prefixes, the `62` byte that 64-bit mode gives EVEX alone.
fn x86_evex(bytes: &[u8]) -> bool {
    const LEGACY: [u8; 11] = [
        0x66, 0x67, 0xf0, 0xf2, 0xf3, 0x2e, 0x36, 0x3e, 0x26, 0x64, 0x65,
    ];
    bytes.iter().find(|byte| !LEGACY.contains(byte)) == Some(&0x62)
}

/// The feature a Capstone x86 group names.
fn x86_group(group: &str) -> Option<ProcessorFeature> {
    Some(match group {
        "3dnow" => ProcessorFeature::ThreeDNow,
        "aes" => ProcessorFeature::Aes,
        "adx" => ProcessorFeature::Adx,
        "avx" => ProcessorFeature::Avx,
        "avx2" => ProcessorFeature::Avx2,
        "avx512" => ProcessorFeature::Avx512f,
        "bmi" => ProcessorFeature::Bmi,
        "bmi2" => ProcessorFeature::Bmi2,
        "bwi" => ProcessorFeature::Avx512bw,
        "cdi" => ProcessorFeature::Avx512cd,
        "cmov" => ProcessorFeature::Cmov,
        "dqi" => ProcessorFeature::Avx512dq,
        "eri" => ProcessorFeature::Avx512er,
        // Capstone spells F16C's group `fc16`.
        "fc16" => ProcessorFeature::F16c,
        "fma" => ProcessorFeature::Fma,
        "fma4" => ProcessorFeature::Fma4,
        "fsgsbase" => ProcessorFeature::Fsgsbase,
        "hle" => ProcessorFeature::Hle,
        "mmx" => ProcessorFeature::Mmx,
        "pclmul" => ProcessorFeature::Pclmul,
        "pfi" => ProcessorFeature::Avx512pf,
        "rtm" => ProcessorFeature::Rtm,
        "sgx" => ProcessorFeature::Sgx,
        "sha" => ProcessorFeature::Sha,
        "sse1" => ProcessorFeature::Sse,
        "sse2" => ProcessorFeature::Sse2,
        "sse3" => ProcessorFeature::Sse3,
        "sse41" => ProcessorFeature::Sse41,
        "sse42" => ProcessorFeature::Sse42,
        "sse4a" => ProcessorFeature::Sse4a,
        "ssse3" => ProcessorFeature::Ssse3,
        "tbm" => ProcessorFeature::Tbm,
        "vlx" => ProcessorFeature::Avx512vl,
        "xop" => ProcessorFeature::Xop,
        _ => return None,
    })
}

/// The features an x86 mnemonic needs where Capstone states none; `evex` when the
/// instruction is AVX-512's encoding of it.
fn x86_mnemonic(mnemonic: &str, operands: &str, evex: bool) -> Vec<ProcessorFeature> {
    let wide = operands.contains("ymm") || operands.contains("zmm");
    let feature = match mnemonic {
        "popcnt" => ProcessorFeature::Popcnt,
        "lzcnt" => ProcessorFeature::Lzcnt,
        "tzcnt" => ProcessorFeature::Bmi,
        "movbe" => ProcessorFeature::Movbe,
        "rdrand" => ProcessorFeature::Rdrnd,
        "rdseed" => ProcessorFeature::Rdseed,
        "cmpxchg16b" => ProcessorFeature::Cx16,
        "lahf" | "sahf" => ProcessorFeature::Sahf,
        "xsave" | "xsave64" | "xrstor" | "xrstor64" | "xgetbv" | "xsetbv" => {
            ProcessorFeature::Xsave
        }
        "clflushopt" => ProcessorFeature::Clflushopt,
        "clwb" => ProcessorFeature::Clwb,
        "clzero" => ProcessorFeature::Clzero,
        "rdpid" => ProcessorFeature::Rdpid,
        "wbnoinvd" => ProcessorFeature::Wbnoinvd,
        "invpcid" => ProcessorFeature::Invpcid,
        "rdpkru" | "wrpkru" => ProcessorFeature::Pku,
        "movdiri" => ProcessorFeature::Movdiri,
        "movdir64b" => ProcessorFeature::Movdir64b,
        "prefetchit0" | "prefetchit1" => ProcessorFeature::Prefetchi,
        "rdfsbase" | "rdgsbase" | "wrfsbase" | "wrgsbase" => ProcessorFeature::Fsgsbase,
        "vpermb" | "vpermi2b" | "vpermt2b" | "vpmultishiftqb" => ProcessorFeature::Avx512vbmi,
        "vpcompressb" | "vpcompressw" | "vpexpandb" | "vpexpandw" => ProcessorFeature::Avx512vbmi2,
        "vpopcntb" | "vpopcntw" | "vpshufbitqmb" => ProcessorFeature::Avx512bitalg,
        "vpopcntd" | "vpopcntq" => ProcessorFeature::Avx512vpopcntdq,
        "vp2intersectd" | "vp2intersectq" => ProcessorFeature::Avx512vp2intersect,
        "vdpbf16ps" | "vcvtne2ps2bf16" => ProcessorFeature::Avx512bf16,
        "vcvtneps2bf16" if evex => ProcessorFeature::Avx512bf16,
        "vpmadd52luq" | "vpmadd52huq" if evex => ProcessorFeature::Avx512ifma,
        "vpdpbusd" | "vpdpbusds" | "vpdpwssd" | "vpdpwssds" if evex => ProcessorFeature::Avx512vnni,
        "vpdpbusd" | "vpdpbusds" | "vpdpwssd" | "vpdpwssds" => ProcessorFeature::Avxvnni,
        "gf2p8affineqb" | "gf2p8affineinvqb" | "gf2p8mulb" | "vgf2p8affineqb"
        | "vgf2p8affineinvqb" | "vgf2p8mulb" => ProcessorFeature::Gfni,
        "vaesenc" | "vaesenclast" | "vaesdec" | "vaesdeclast" if wide || evex => {
            ProcessorFeature::Vaes
        }
        "vaesenc" | "vaesenclast" | "vaesdec" | "vaesdeclast" | "vaesimc" | "vaeskeygenassist" => {
            ProcessorFeature::Aes
        }
        "vpclmulqdq" if wide || evex => ProcessorFeature::Vpclmulqdq,
        "vpclmulqdq" => ProcessorFeature::Pclmul,
        "vpshldw" | "vpshldd" | "vpshldq" | "vpshldvw" | "vpshldvd" | "vpshldvq" | "vpshrdw"
        | "vpshrdd" | "vpshrdq" | "vpshrdvw" | "vpshrdvd" | "vpshrdvq" => {
            ProcessorFeature::Avx512vbmi2
        }
        // FMA3 names its operand order (132, 213, 231); AVX-512's encoding needs only
        // AVX-512F, which its group states.
        fma if !evex
            && fma.starts_with("vf")
            && ["132", "213", "231"]
                .iter()
                .any(|order| fma.contains(order)) =>
        {
            ProcessorFeature::Fma
        }
        _ => return Vec::new(),
    };
    vec![feature]
}

/// The feature a Capstone AArch64 group names. Pointer authentication's hint-space
/// instructions (`paciasp`, `autiasp`) run as no-ops where it is absent, so they need
/// nothing.
fn aarch64_group(group: &str, mnemonic: &str) -> Option<ProcessorFeature> {
    Some(match group {
        "crc" => ProcessorFeature::Crc,
        "dotprod" => ProcessorFeature::Dotprod,
        "f32mm" => ProcessorFeature::F32mm,
        "f64mm" => ProcessorFeature::F64mm,
        "fparmv8" => ProcessorFeature::FpArmv8,
        "fullfp16" => ProcessorFeature::Fullfp16,
        "i8mm" => ProcessorFeature::I8mm,
        "lse" => ProcessorFeature::Lse,
        "neon" => ProcessorFeature::Neon,
        "pointer authentication" if !AARCH64_PAUTH_HINTS.contains(&mnemonic) => {
            ProcessorFeature::Pauth
        }
        "rcpc" => ProcessorFeature::Rcpc,
        "rdm" => ProcessorFeature::Rdm,
        "sme" => ProcessorFeature::Sme,
        "sve" => ProcessorFeature::Sve,
        "sve2" => ProcessorFeature::Sve2,
        _ => return None,
    })
}

/// The pointer-authentication instructions encoded in the hint space.
const AARCH64_PAUTH_HINTS: [&str; 13] = [
    "paciasp",
    "pacibsp",
    "autiasp",
    "autibsp",
    "paciaz",
    "pacibz",
    "autiaz",
    "autibz",
    "pacia1716",
    "pacib1716",
    "autia1716",
    "autib1716",
    "xpaclri",
];

/// The atomic operations LSE adds, each with ordering and width suffixes.
const AARCH64_LSE: [&str; 18] = [
    "ldadd", "ldclr", "ldeor", "ldset", "ldsmax", "ldsmin", "ldumax", "ldumin", "stadd", "stclr",
    "steor", "stset", "stsmax", "stsmin", "stumax", "stumin", "swp", "cas",
];

/// The features an AArch64 mnemonic and its operands need where Capstone states none.
fn aarch64_mnemonic(mnemonic: &str, operands: &str) -> Vec<ProcessorFeature> {
    let registers: Vec<&str> = operands
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .map(|token| token.split('.').next().unwrap_or(token))
        .collect();
    let numbered = |prefix: char| {
        registers.iter().any(|register| {
            register.strip_prefix(prefix).is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
            })
        })
    };
    let matrix = match mnemonic {
        "smmla" | "ummla" | "usmmla" | "usdot" | "sudot" => Some(ProcessorFeature::I8mm),
        "bfdot" | "bfmmla" | "bfmlalb" | "bfmlalt" | "bfcvt" | "bfcvtn" | "bfcvtn2" | "bfcvtnt" => {
            Some(ProcessorFeature::Bf16)
        }
        _ => None,
    };
    // SVE's vectors are `z0`–`z31` and its predicates `p0`–`p15`; nothing else names
    // them. Its BF16 and I8MM forms need those too, but its dot products need only
    // SVE.
    if numbered('z') || numbered('p') {
        return std::iter::once(ProcessorFeature::Sve)
            .chain(matrix)
            .collect();
    }
    if let Some(feature) = matrix {
        return vec![feature];
    }
    let feature = match mnemonic {
        "ldapr" | "ldaprb" | "ldaprh" => ProcessorFeature::Rcpc,
        "sqrdmlah" | "sqrdmlsh" => ProcessorFeature::Rdm,
        "sdot" | "udot" => ProcessorFeature::Dotprod,
        lse if AARCH64_LSE.iter().any(|base| {
            // The 128-bit forms (`ldclrp`, `swpp`) are LSE128's, not LSE's.
            lse.strip_prefix(base)
                .is_some_and(|rest| *base == "cas" || !rest.starts_with('p'))
        }) =>
        {
            ProcessorFeature::Lse
        }
        // Half-precision arithmetic: a floating-point instruction whose result is a
        // half (`h0`) or a vector of halves (`v0.4h`), other than a conversion.
        fp if fp.starts_with('f') && !fp.starts_with("fcvt") && !fp.starts_with("fjcvt") => {
            let first = operands.split(',').next().unwrap_or("").trim();
            let half = first.strip_prefix('h').is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
            }) || first.ends_with(".4h")
                || first.ends_with(".8h");
            if !half {
                return Vec::new();
            }
            ProcessorFeature::Fullfp16
        }
        _ => return Vec::new(),
    };
    vec![feature]
}

#[cfg(test)]
#[path = "processor_features_tests.rs"]
mod tests;
