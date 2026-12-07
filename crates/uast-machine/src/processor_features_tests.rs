use super::{needed, x86_evex};
use uast_core::ProcessorFeature;

fn names(features: Vec<ProcessorFeature>) -> Vec<&'static str> {
    features.into_iter().map(ProcessorFeature::name).collect()
}

fn x86(groups: &[&str], text: &str) -> Vec<&'static str> {
    instruction("x86-64", groups, text, &[0xc5])
}

/// An x86 instruction in AVX-512's EVEX encoding.
fn evex(groups: &[&str], text: &str) -> Vec<&'static str> {
    instruction("x86-64", groups, text, &[0x62])
}

fn arm(groups: &[&str], text: &str) -> Vec<&'static str> {
    instruction("aarch64", groups, text, &[])
}

fn instruction(isa: &str, groups: &[&str], text: &str, bytes: &[u8]) -> Vec<&'static str> {
    let groups: Vec<String> = groups.iter().map(|group| group.to_string()).collect();
    let (mnemonic, operands) = text.split_once(' ').unwrap_or((text, ""));
    names(needed(
        isa.parse().unwrap(),
        &groups,
        mnemonic,
        operands,
        bytes,
    ))
}

#[test]
fn capstone_groups_name_x86_features_as_llvm_does() {
    assert_eq!(x86(&["avx2", "novlx"], "vpaddd ymm0, ymm1, ymm2"), ["avx2"]);
    assert_eq!(x86(&["sse41"], "ptest xmm0, xmm1"), ["sse4.1"]);
    assert_eq!(x86(&["sse42"], "crc32 eax, bl"), ["sse4.2"]);
    assert_eq!(x86(&["sse1"], "addps xmm0, xmm1"), ["sse"]);
    assert_eq!(x86(&["fc16"], "vcvtph2ps ymm0, xmm1"), ["f16c"]);
    assert_eq!(
        evex(&["avx512", "vlx"], "vpaddd ymm16, ymm1, ymm2"),
        ["avx512f", "avx512vl"]
    );
    assert_eq!(
        evex(&["bwi"], "vpaddb zmm0, zmm1, zmm2"),
        ["avx512bw", "avx512f"]
    );
    // Groups that name no feature (a mode, a branch) need nothing.
    assert!(x86(&["mode64", "jump", "branch_relative"], "jmp 0x10").is_empty());
}

#[test]
fn x86_mnemonics_name_what_capstone_leaves_out() {
    assert_eq!(x86(&[], "popcnt eax, ebx"), ["popcnt"]);
    assert_eq!(x86(&[], "lzcnt eax, ebx"), ["lzcnt"]);
    assert_eq!(x86(&["bmi"], "tzcnt eax, ebx"), ["bmi"]);
    assert_eq!(x86(&[], "movbe eax, dword ptr [rbx]"), ["movbe"]);
    assert_eq!(x86(&[], "cmpxchg16b xmmword ptr [rax]"), ["cx16"]);
    assert_eq!(x86(&[], "lahf "), ["sahf"]);
    assert_eq!(x86(&[], "xsave ptr [rax]"), ["xsave"]);
    // FMA3 needs FMA; its AVX-512 encoding needs AVX-512F instead.
    assert_eq!(x86(&[], "vfmadd231ps ymm0, ymm1, ymm2"), ["fma"]);
    assert_eq!(x86(&[], "vfmaddsub132pd xmm0, xmm1, xmm2"), ["fma"]);
    assert_eq!(evex(&[], "vfmadd231ps zmm0, zmm1, zmm2"), ["avx512f"]);
    // FMA4 names no operand order, and no x86-64 processor here has it.
    assert_eq!(x86(&["fma4"], "vfmaddps xmm0, xmm1, xmm2, xmm3"), ["fma4"]);
    assert_eq!(
        evex(&[], "vpermb zmm0, zmm1, zmm2"),
        ["avx512f", "avx512vbmi"]
    );
    assert_eq!(
        evex(&[], "vpopcntb zmm0, zmm1"),
        ["avx512f", "avx512bitalg"]
    );
    assert_eq!(
        evex(&[], "vpopcntq zmm0, zmm1"),
        ["avx512f", "avx512vpopcntdq"]
    );
    assert_eq!(
        evex(&[], "vpshldd zmm0, zmm1, zmm2, 1"),
        ["avx512f", "avx512vbmi2"]
    );
    // The dot products, IFMA and BF16 conversion have VEX forms of their own.
    assert_eq!(
        evex(&[], "vpdpbusd zmm0, zmm1, zmm2"),
        ["avx512f", "avx512vnni"]
    );
    assert_eq!(x86(&[], "vpdpbusd ymm0, ymm1, ymm2"), ["avxvnni"]);
    assert_eq!(
        evex(&[], "vpmadd52luq zmm0, zmm1, zmm2"),
        ["avx512f", "avx512ifma"]
    );
    assert!(x86(&[], "vpmadd52luq ymm0, ymm1, ymm2").is_empty());
    assert!(x86(&[], "vcvtneps2bf16 xmm0, ymm1").is_empty());
    // AES and carry-less multiply on 128 bits; VAES and VPCLMULQDQ wider.
    assert_eq!(
        x86(&["avx", "aes"], "vaesenc xmm0, xmm1, xmm2"),
        ["avx", "aes"]
    );
    assert_eq!(x86(&[], "vaesenc ymm0, ymm1, ymm2"), ["vaes"]);
    assert_eq!(evex(&[], "vaesenc xmm16, xmm1, xmm2"), ["avx512f", "vaes"]);
    assert_eq!(x86(&[], "vpclmulqdq xmm0, xmm1, xmm2, 0"), ["pclmul"]);
    assert_eq!(x86(&[], "vpclmulqdq ymm0, ymm1, ymm2, 0"), ["vpclmulqdq"]);
    assert_eq!(x86(&[], "gf2p8mulb xmm0, xmm1"), ["gfni"]);
    // The EVEX encoding is AVX-512's, whatever its operands; VEX is not.
    assert_eq!(evex(&[], "vaddps zmm0 {k1}, zmm1, zmm2"), ["avx512f"]);
    assert_eq!(evex(&[], "vaddps xmm0 {k1}, xmm1, xmm2"), ["avx512f"]);
    assert_eq!(x86(&["avx"], "vaddps xmm15, xmm1, xmm2"), ["avx"]);
    assert!(x86(&[], "mov eax, ebx").is_empty());
    // Unmasked on low registers, the EVEX and VEX forms print alike.
    assert_eq!(
        evex(&[], "vpdpbusd ymm0, ymm1, ymm2"),
        ["avx512f", "avx512vnni"]
    );
    assert_eq!(
        evex(&[], "vpmadd52luq ymm0, ymm1, ymm2"),
        ["avx512f", "avx512ifma"]
    );
    assert_eq!(
        evex(&[], "vcvtneps2bf16 xmm0, ymm1"),
        ["avx512f", "avx512bf16"]
    );
    assert_eq!(
        evex(&[], "vpclmulqdq xmm0, xmm1, xmm2, 0"),
        ["avx512f", "vpclmulqdq"]
    );
    // A printed prefix stays on Capstone's mnemonic.
    let lock = names(needed(
        "x86-64".parse().unwrap(),
        &[],
        "lock cmpxchg16b",
        "xmmword ptr [rax]",
        &[0xf0],
    ));
    assert_eq!(lock, ["cx16"]);
    let elided = names(needed(
        "x86-64".parse().unwrap(),
        &[],
        "xacquire lock cmpxchg16b",
        "xmmword ptr [rax]",
        &[0xf2, 0xf0],
    ));
    assert_eq!(elided, ["cx16"]);
}

#[test]
fn evex_is_the_62_byte_past_the_legacy_prefixes() {
    assert!(x86_evex(&[0x62, 0xf1, 0x75, 0x48, 0xfe, 0xc2]));
    assert!(x86_evex(&[0x67, 0x62, 0xf1]));
    assert!(x86_evex(&[0x65, 0x66, 0x62, 0xf1]));
    assert!(!x86_evex(&[0xc5, 0xf5, 0xfe, 0xc2]));
    // A REX prefix is not legacy: what follows it is an opcode.
    assert!(!x86_evex(&[0x48, 0x62]));
    assert!(!x86_evex(&[0x66, 0x66]));
    assert!(!x86_evex(&[]));
}

#[test]
fn aarch64_features_come_from_groups_mnemonics_and_registers() {
    assert_eq!(arm(&["crc"], "crc32b w0, w1, w2"), ["crc"]);
    assert_eq!(arm(&["neon"], "fadd v0.4s, v1.4s, v2.4s"), ["neon"]);
    assert_eq!(arm(&["fparmv8"], "fadd s0, s1, s2"), ["fp-armv8"]);
    assert_eq!(arm(&["pointer authentication"], "pacia x0, x1"), ["pauth"]);
    // The hint-space forms run as no-ops without pointer authentication.
    assert!(arm(&["pointer authentication"], "paciasp ").is_empty());
    assert!(arm(&["pointer authentication"], "autibsp ").is_empty());
    // SVE by its vector and predicate registers.
    assert_eq!(arm(&[], "add z0.s, z0.s, z1.s"), ["sve"]);
    assert_eq!(arm(&[], "ptrue p0.s"), ["sve"]);
    assert_eq!(arm(&[], "ld1w {z0.s}, p0/z, [x0]"), ["sve"]);
    assert_eq!(arm(&[], "sdot z0.s, z1.b, z2.b"), ["sve"]);
    // SVE's matrix multiplies need BF16 or I8MM besides.
    assert_eq!(arm(&[], "bfmmla z0.s, z1.h, z2.h"), ["sve", "bf16"]);
    assert_eq!(arm(&[], "bfcvtnt z0.h, p0/m, z1.s"), ["sve", "bf16"]);
    assert_eq!(arm(&[], "smmla z0.s, z1.b, z2.b"), ["sve", "i8mm"]);
    // `zt0` and `za` are SME's; `x0`, `w30`, `sp` and a prefetch's `pldl1keep`
    // name nothing.
    assert!(arm(&[], "zero {za}").is_empty());
    assert!(arm(&[], "ldr zt0, [x0]").is_empty());
    assert!(arm(&[], "ldr x0, [sp, #16]").is_empty());
    assert!(arm(&[], "prfm pldl1keep, [x0]").is_empty());
    // LSE's atomics with their suffixes, but not LSE128's.
    assert_eq!(arm(&[], "ldadd w0, w1, [x2]"), ["lse"]);
    assert_eq!(arm(&[], "ldaddal w0, w1, [x2]"), ["lse"]);
    assert_eq!(arm(&[], "casp w0, w1, w2, w3, [x4]"), ["lse"]);
    assert_eq!(arm(&[], "swpalb w0, w1, [x2]"), ["lse"]);
    assert_eq!(arm(&[], "stumin w0, [x2]"), ["lse"]);
    assert!(arm(&[], "ldclrp x0, x1, [x2]").is_empty());
    assert!(arm(&[], "swpp x0, x1, [x2]").is_empty());
    assert!(arm(&[], "ldar w0, [x1]").is_empty());
    assert_eq!(arm(&[], "ldapr w0, [x1]"), ["rcpc"]);
    assert_eq!(arm(&[], "sqrdmlah v0.4s, v1.4s, v2.4s"), ["rdm"]);
    assert_eq!(arm(&[], "sdot v0.4s, v1.16b, v2.16b"), ["dotprod"]);
    assert_eq!(arm(&[], "usdot v0.4s, v1.16b, v2.16b"), ["i8mm"]);
    assert_eq!(arm(&[], "bfdot v0.4s, v1.8h, v2.8h"), ["bf16"]);
    // Half-precision arithmetic, but not a conversion to or from halves.
    assert_eq!(arm(&[], "fadd h0, h1, h2"), ["fullfp16"]);
    assert_eq!(arm(&[], "fadd v0.4h, v1.4h, v2.4h"), ["fullfp16"]);
    assert_eq!(arm(&[], "fmul v0.8h, v1.8h, v2.8h"), ["fullfp16"]);
    assert_eq!(arm(&[], "fmov h0, w0"), ["fullfp16"]);
    assert_eq!(arm(&["fparmv8"], "fcvt h0, s0"), ["fp-armv8"]);
    assert!(arm(&[], "fcvtn v0.4h, v1.4s").is_empty());
    assert!(arm(&[], "fmlal v0.2s, v1.2h, v2.2h").is_empty());
    assert!(arm(&[], "fadd s0, s1, s2").is_empty());
}

#[test]
fn other_instruction_sets_need_nothing_named_here() {
    assert!(instruction("riscv64", &["hasStdExtM"], "mul a0, a1, a2", &[]).is_empty());
    assert!(instruction("x86", &["avx2"], "vpaddd ymm0, ymm1, ymm2", &[0x62]).is_empty());
}
