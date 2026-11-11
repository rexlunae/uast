//! The features an instruction needs, as LLVM names them, so a reader for a processor
//! can refuse an instruction the processor lacks (plan step M10b).
//!
//! Capstone states some of an instruction's features as its groups (`avx2`, `bwi`,
//! `crc`), but leaves many out: FMA, POPCNT and most of AVX-512's later extensions on
//! x86, and LSE, SVE and the dot products on AArch64. Those are read from the
//! mnemonic and the operands, each rule checked against `llvm-mc`'s own refusals. What
//! neither names is not refused: a reader only refuses what it knows.

/// The features an instruction of `isa` needs, given Capstone's `groups` for it and its
/// `mnemonic` and `operands` as Capstone printed them.
pub(crate) fn needed(
    isa: &str,
    groups: &[String],
    mnemonic: &str,
    operands: &str,
) -> Vec<&'static str> {
    let mut features = Vec::new();
    match isa {
        "x86-64" => {
            features.extend(groups.iter().filter_map(|group| x86_group(group)));
            // Capstone leaves the groups off some AVX-512 instructions, but only
            // AVX-512 names a `zmm` register, one past `xmm15` or `ymm15`, or a mask.
            let evex_operands = x86_evex_operands(operands);
            if evex_operands {
                features.push("avx512f");
            }
            let evex = evex_operands
                || groups
                    .iter()
                    .any(|group| X86_EVEX_GROUPS.contains(&group.as_str()));
            features.extend(x86_mnemonic(mnemonic, operands, evex));
        }
        "aarch64" => {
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

/// The Capstone groups an EVEX-encoded (AVX-512) instruction carries.
const X86_EVEX_GROUPS: [&str; 7] = ["avx512", "bwi", "cdi", "dqi", "eri", "pfi", "vlx"];

/// Whether x86 `operands` name a register or mask only AVX-512 encodes.
fn x86_evex_operands(operands: &str) -> bool {
    operands.contains('{')
        || operands
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| {
                token.starts_with("zmm")
                    || ["xmm", "ymm"].iter().any(|width| {
                        token
                            .strip_prefix(width)
                            .and_then(|number| number.parse::<u8>().ok())
                            .is_some_and(|number| number >= 16)
                    })
            })
}

/// The feature a Capstone x86 group names.
fn x86_group(group: &str) -> Option<&'static str> {
    Some(match group {
        "3dnow" => "3dnow",
        "aes" => "aes",
        "adx" => "adx",
        "avx" => "avx",
        "avx2" => "avx2",
        "avx512" => "avx512f",
        "bmi" => "bmi",
        "bmi2" => "bmi2",
        "bwi" => "avx512bw",
        "cdi" => "avx512cd",
        "cmov" => "cmov",
        "dqi" => "avx512dq",
        "eri" => "avx512er",
        // Capstone spells F16C's group `fc16`.
        "fc16" => "f16c",
        "fma" => "fma",
        "fma4" => "fma4",
        "fsgsbase" => "fsgsbase",
        "hle" => "hle",
        "mmx" => "mmx",
        "pclmul" => "pclmul",
        "pfi" => "avx512pf",
        "rtm" => "rtm",
        "sgx" => "sgx",
        "sha" => "sha",
        "sse1" => "sse",
        "sse2" => "sse2",
        "sse3" => "sse3",
        "sse41" => "sse4.1",
        "sse42" => "sse4.2",
        "sse4a" => "sse4a",
        "ssse3" => "ssse3",
        "tbm" => "tbm",
        "vlx" => "avx512vl",
        "xop" => "xop",
        _ => return None,
    })
}

/// The features an x86 mnemonic needs where Capstone states none; `evex` when the
/// instruction is AVX-512's encoding of it.
fn x86_mnemonic(mnemonic: &str, operands: &str, evex: bool) -> Vec<&'static str> {
    let wide = operands.contains("ymm") || operands.contains("zmm");
    let feature = match mnemonic {
        "popcnt" => "popcnt",
        "lzcnt" => "lzcnt",
        "tzcnt" => "bmi",
        "movbe" => "movbe",
        "rdrand" => "rdrnd",
        "rdseed" => "rdseed",
        "cmpxchg16b" => "cx16",
        "lahf" | "sahf" => "sahf",
        "xsave" | "xsave64" | "xrstor" | "xrstor64" | "xgetbv" | "xsetbv" => "xsave",
        "clflushopt" => "clflushopt",
        "clwb" => "clwb",
        "clzero" => "clzero",
        "rdpid" => "rdpid",
        "wbnoinvd" => "wbnoinvd",
        "invpcid" => "invpcid",
        "rdpkru" | "wrpkru" => "pku",
        "movdiri" => "movdiri",
        "movdir64b" => "movdir64b",
        "prefetchit0" | "prefetchit1" => "prefetchi",
        "rdfsbase" | "rdgsbase" | "wrfsbase" | "wrgsbase" => "fsgsbase",
        "vpermb" | "vpermi2b" | "vpermt2b" | "vpmultishiftqb" => "avx512vbmi",
        "vpcompressb" | "vpcompressw" | "vpexpandb" | "vpexpandw" => "avx512vbmi2",
        "vpopcntb" | "vpopcntw" | "vpshufbitqmb" => "avx512bitalg",
        "vpopcntd" | "vpopcntq" => "avx512vpopcntdq",
        "vp2intersectd" | "vp2intersectq" => "avx512vp2intersect",
        "vdpbf16ps" | "vcvtne2ps2bf16" => "avx512bf16",
        "vcvtneps2bf16" if evex => "avx512bf16",
        "vpmadd52luq" | "vpmadd52huq" if evex => "avx512ifma",
        "vpdpbusd" | "vpdpbusds" | "vpdpwssd" | "vpdpwssds" if evex => "avx512vnni",
        "vpdpbusd" | "vpdpbusds" | "vpdpwssd" | "vpdpwssds" => "avxvnni",
        "gf2p8affineqb" | "gf2p8affineinvqb" | "gf2p8mulb" | "vgf2p8affineqb"
        | "vgf2p8affineinvqb" | "vgf2p8mulb" => "gfni",
        "vaesenc" | "vaesenclast" | "vaesdec" | "vaesdeclast" if wide || evex => "vaes",
        "vaesenc" | "vaesenclast" | "vaesdec" | "vaesdeclast" | "vaesimc" | "vaeskeygenassist" => {
            "aes"
        }
        "vpclmulqdq" if wide || evex => "vpclmulqdq",
        "vpclmulqdq" => "pclmul",
        "vpshldw" | "vpshldd" | "vpshldq" | "vpshldvw" | "vpshldvd" | "vpshldvq" | "vpshrdw"
        | "vpshrdd" | "vpshrdq" | "vpshrdvw" | "vpshrdvd" | "vpshrdvq" => "avx512vbmi2",
        // FMA3 names its operand order (132, 213, 231); AVX-512's encoding needs only
        // AVX-512F, which its group states.
        fma if !evex
            && fma.starts_with("vf")
            && ["132", "213", "231"]
                .iter()
                .any(|order| fma.contains(order)) =>
        {
            "fma"
        }
        _ => return Vec::new(),
    };
    vec![feature]
}

/// The feature a Capstone AArch64 group names. Pointer authentication's hint-space
/// instructions (`paciasp`, `autiasp`) run as no-ops where it is absent, so they need
/// nothing.
fn aarch64_group(group: &str, mnemonic: &str) -> Option<&'static str> {
    Some(match group {
        "crc" => "crc",
        "dotprod" => "dotprod",
        "f32mm" => "f32mm",
        "f64mm" => "f64mm",
        "fparmv8" => "fp-armv8",
        "fullfp16" => "fullfp16",
        "i8mm" => "i8mm",
        "lse" => "lse",
        "neon" => "neon",
        "pointer authentication" if !AARCH64_PAUTH_HINTS.contains(&mnemonic) => "pauth",
        "rcpc" => "rcpc",
        "rdm" => "rdm",
        "sme" => "sme",
        "sve" => "sve",
        "sve2" => "sve2",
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
fn aarch64_mnemonic(mnemonic: &str, operands: &str) -> Vec<&'static str> {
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
    // SVE's vectors are `z0`–`z31` and its predicates `p0`–`p15`; nothing else names
    // them.
    if numbered('z') || numbered('p') {
        return vec!["sve"];
    }
    let feature = match mnemonic {
        "ldapr" | "ldaprb" | "ldaprh" => "rcpc",
        "sqrdmlah" | "sqrdmlsh" => "rdm",
        "sdot" | "udot" => "dotprod",
        "smmla" | "ummla" | "usmmla" | "usdot" | "sudot" => "i8mm",
        "bfdot" | "bfmmla" | "bfmlalb" | "bfmlalt" | "bfcvt" | "bfcvtn" | "bfcvtn2" => "bf16",
        lse if AARCH64_LSE.iter().any(|base| {
            // The 128-bit forms (`ldclrp`, `swpp`) are LSE128's, not LSE's.
            lse.strip_prefix(base)
                .is_some_and(|rest| *base == "cas" || !rest.starts_with('p'))
        }) =>
        {
            "lse"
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
            "fullfp16"
        }
        _ => return Vec::new(),
    };
    vec![feature]
}

#[cfg(test)]
#[path = "processor_features_tests.rs"]
mod tests;
