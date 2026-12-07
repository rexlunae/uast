use super::{ProcessorFeature, ProcessorKind, ProcessorRecord};

const LEVEL: ProcessorKind = ProcessorKind::Level;
const PROFILE: ProcessorKind = ProcessorKind::Profile;
const MODEL: ProcessorKind = ProcessorKind::Model;
const GENERATION: ProcessorKind = ProcessorKind::Generation;

/// The processor registry. The x86-64 levels are the psABI's. Arm profiles, the models
/// and their features are named as LLVM names them, each row listing what it adds to
/// its base. NVIDIA generations are the `sm_` targets `ptxas` accepts, an `a` or `f`
/// target building on its plain one. AMD generations are the processors the AMDGPU
/// ELF flags name.
pub(crate) const PROCESSORS: &[ProcessorRecord] = &[
    // x86-64 micro-architecture levels.
    ProcessorRecord::new("x86-64", "x86-64 baseline", "x86-64", LEVEL).features(&[
        ProcessorFeature::Cmov,
        ProcessorFeature::Cx8,
        ProcessorFeature::Fxsr,
        ProcessorFeature::Mmx,
        ProcessorFeature::Sse,
        ProcessorFeature::Sse2,
    ]),
    ProcessorRecord::new("x86-64-v2", "x86-64-v2 (SSE4.2, POPCNT)", "x86-64", LEVEL)
        .base("x86-64")
        .features(&[
            ProcessorFeature::Cx16,
            ProcessorFeature::Sahf,
            ProcessorFeature::Popcnt,
            ProcessorFeature::Sse3,
            ProcessorFeature::Sse41,
            ProcessorFeature::Sse42,
            ProcessorFeature::Ssse3,
        ]),
    ProcessorRecord::new("x86-64-v3", "x86-64-v3 (AVX2, BMI, FMA)", "x86-64", LEVEL)
        .base("x86-64-v2")
        .features(&[
            ProcessorFeature::Avx,
            ProcessorFeature::Avx2,
            ProcessorFeature::Bmi,
            ProcessorFeature::Bmi2,
            ProcessorFeature::F16c,
            ProcessorFeature::Fma,
            ProcessorFeature::Lzcnt,
            ProcessorFeature::Movbe,
            ProcessorFeature::Xsave,
        ]),
    ProcessorRecord::new("x86-64-v4", "x86-64-v4 (AVX-512)", "x86-64", LEVEL)
        .base("x86-64-v3")
        .features(&[
            ProcessorFeature::Avx512f,
            ProcessorFeature::Avx512bw,
            ProcessorFeature::Avx512cd,
            ProcessorFeature::Avx512dq,
            ProcessorFeature::Avx512vl,
        ]),
    // x86-64 models.
    ProcessorRecord::new("haswell", "Intel Haswell", "x86-64", MODEL)
        .base("x86-64-v3")
        .features(&[
            ProcessorFeature::Aes,
            ProcessorFeature::Pclmul,
            ProcessorFeature::Fsgsbase,
            ProcessorFeature::Rdrnd,
            ProcessorFeature::Invpcid,
        ]),
    ProcessorRecord::new("skylake", "Intel Skylake", "x86-64", MODEL)
        .base("haswell")
        .features(&[
            ProcessorFeature::Adx,
            ProcessorFeature::Rdseed,
            ProcessorFeature::Clflushopt,
        ]),
    ProcessorRecord::new("skylake-avx512", "Intel Skylake-SP", "x86-64", MODEL)
        .base("skylake")
        .features(&[
            ProcessorFeature::Avx512f,
            ProcessorFeature::Avx512bw,
            ProcessorFeature::Avx512cd,
            ProcessorFeature::Avx512dq,
            ProcessorFeature::Avx512vl,
            ProcessorFeature::Clwb,
            ProcessorFeature::Pku,
        ]),
    ProcessorRecord::new("icelake-server", "Intel Ice Lake-SP", "x86-64", MODEL)
        .base("skylake-avx512")
        .features(&[
            ProcessorFeature::Avx512vbmi,
            ProcessorFeature::Avx512vbmi2,
            ProcessorFeature::Avx512vnni,
            ProcessorFeature::Avx512bitalg,
            ProcessorFeature::Avx512vpopcntdq,
            ProcessorFeature::Avx512ifma,
            ProcessorFeature::Gfni,
            ProcessorFeature::Vaes,
            ProcessorFeature::Vpclmulqdq,
            ProcessorFeature::Rdpid,
            ProcessorFeature::Sha,
            ProcessorFeature::Wbnoinvd,
        ]),
    ProcessorRecord::new("znver1", "AMD Zen", "x86-64", MODEL)
        .base("x86-64-v3")
        .features(&[
            ProcessorFeature::Aes,
            ProcessorFeature::Pclmul,
            ProcessorFeature::Fsgsbase,
            ProcessorFeature::Rdrnd,
            ProcessorFeature::Adx,
            ProcessorFeature::Rdseed,
            ProcessorFeature::Clflushopt,
            ProcessorFeature::Clzero,
            ProcessorFeature::Sha,
        ]),
    ProcessorRecord::new("znver2", "AMD Zen 2", "x86-64", MODEL)
        .base("znver1")
        .features(&[
            ProcessorFeature::Clwb,
            ProcessorFeature::Rdpid,
            ProcessorFeature::Wbnoinvd,
        ]),
    ProcessorRecord::new("znver3", "AMD Zen 3", "x86-64", MODEL)
        .base("znver2")
        .features(&[
            ProcessorFeature::Vaes,
            ProcessorFeature::Vpclmulqdq,
            ProcessorFeature::Pku,
            ProcessorFeature::Invpcid,
        ]),
    ProcessorRecord::new("znver4", "AMD Zen 4", "x86-64", MODEL)
        .base("znver3")
        .features(&[
            ProcessorFeature::Avx512f,
            ProcessorFeature::Avx512bw,
            ProcessorFeature::Avx512cd,
            ProcessorFeature::Avx512dq,
            ProcessorFeature::Avx512vl,
            ProcessorFeature::Avx512vbmi,
            ProcessorFeature::Avx512vbmi2,
            ProcessorFeature::Avx512vnni,
            ProcessorFeature::Avx512bitalg,
            ProcessorFeature::Avx512vpopcntdq,
            ProcessorFeature::Avx512bf16,
            ProcessorFeature::Avx512ifma,
            ProcessorFeature::Gfni,
        ]),
    ProcessorRecord::new("znver5", "AMD Zen 5", "x86-64", MODEL)
        .base("znver4")
        .features(&[
            ProcessorFeature::Avxvnni,
            ProcessorFeature::Movdiri,
            ProcessorFeature::Movdir64b,
            ProcessorFeature::Avx512vp2intersect,
            ProcessorFeature::Prefetchi,
        ]),
    // Arm A-profile versions, each building on the one before; Armv9.x builds on
    // Armv8.(x+5).
    ProcessorRecord::new("armv8-a", "Armv8.0-A", "aarch64", PROFILE)
        .features(&[ProcessorFeature::FpArmv8, ProcessorFeature::Neon]),
    ProcessorRecord::new("armv8.1-a", "Armv8.1-A", "aarch64", PROFILE)
        .base("armv8-a")
        .features(&[
            ProcessorFeature::Crc,
            ProcessorFeature::Lse,
            ProcessorFeature::Rdm,
        ]),
    ProcessorRecord::new("armv8.2-a", "Armv8.2-A", "aarch64", PROFILE)
        .base("armv8.1-a")
        .features(&[ProcessorFeature::Ras]),
    ProcessorRecord::new("armv8.3-a", "Armv8.3-A", "aarch64", PROFILE)
        .base("armv8.2-a")
        .features(&[
            ProcessorFeature::Rcpc,
            ProcessorFeature::Pauth,
            ProcessorFeature::Jsconv,
            ProcessorFeature::Complxnum,
        ]),
    ProcessorRecord::new("armv8.4-a", "Armv8.4-A", "aarch64", PROFILE)
        .base("armv8.3-a")
        .features(&[
            ProcessorFeature::Dotprod,
            ProcessorFeature::Dit,
            ProcessorFeature::Flagm,
        ]),
    ProcessorRecord::new("armv8.5-a", "Armv8.5-A", "aarch64", PROFILE)
        .base("armv8.4-a")
        .features(&[
            ProcessorFeature::Sb,
            ProcessorFeature::Ssbs,
            ProcessorFeature::Predres,
            ProcessorFeature::Bti,
            ProcessorFeature::Altnzcv,
            ProcessorFeature::Fptoint,
        ]),
    ProcessorRecord::new("armv8.6-a", "Armv8.6-A", "aarch64", PROFILE)
        .base("armv8.5-a")
        .features(&[ProcessorFeature::Bf16, ProcessorFeature::I8mm]),
    ProcessorRecord::new("armv8.7-a", "Armv8.7-A", "aarch64", PROFILE)
        .base("armv8.6-a")
        .features(&[ProcessorFeature::Wfxt, ProcessorFeature::Xs]),
    ProcessorRecord::new("armv8.8-a", "Armv8.8-A", "aarch64", PROFILE)
        .base("armv8.7-a")
        .features(&[ProcessorFeature::Hbc, ProcessorFeature::Mops]),
    ProcessorRecord::new("armv8.9-a", "Armv8.9-A", "aarch64", PROFILE)
        .base("armv8.8-a")
        .features(&[
            ProcessorFeature::Cssc,
            ProcessorFeature::Clrbhb,
            ProcessorFeature::Rasv2,
        ]),
    ProcessorRecord::new("armv9-a", "Armv9.0-A", "aarch64", PROFILE)
        .base("armv8.5-a")
        .features(&[
            ProcessorFeature::Fullfp16,
            ProcessorFeature::Sve,
            ProcessorFeature::Sve2,
        ]),
    ProcessorRecord::new("armv9.1-a", "Armv9.1-A", "aarch64", PROFILE)
        .base("armv9-a")
        .features(&[ProcessorFeature::Bf16, ProcessorFeature::I8mm]),
    ProcessorRecord::new("armv9.2-a", "Armv9.2-A", "aarch64", PROFILE)
        .base("armv9.1-a")
        .features(&[ProcessorFeature::Wfxt, ProcessorFeature::Xs]),
    ProcessorRecord::new("armv9.3-a", "Armv9.3-A", "aarch64", PROFILE)
        .base("armv9.2-a")
        .features(&[ProcessorFeature::Hbc, ProcessorFeature::Mops]),
    ProcessorRecord::new("armv9.4-a", "Armv9.4-A", "aarch64", PROFILE)
        .base("armv9.3-a")
        .features(&[
            ProcessorFeature::Cssc,
            ProcessorFeature::Clrbhb,
            ProcessorFeature::Rasv2,
        ]),
    ProcessorRecord::new("armv9.5-a", "Armv9.5-A", "aarch64", PROFILE)
        .base("armv9.4-a")
        .features(&[
            ProcessorFeature::Cpa,
            ProcessorFeature::Faminmax,
            ProcessorFeature::Lut,
        ]),
    // Arm models.
    ProcessorRecord::new("cortex-a53", "Arm Cortex-A53", "aarch64", MODEL)
        .base("armv8-a")
        .features(&[ProcessorFeature::Crc]),
    ProcessorRecord::new("cortex-a72", "Arm Cortex-A72", "aarch64", MODEL)
        .base("armv8-a")
        .features(&[ProcessorFeature::Crc]),
    ProcessorRecord::new("cortex-a76", "Arm Cortex-A76", "aarch64", MODEL)
        .base("armv8.2-a")
        .features(&[
            ProcessorFeature::Dotprod,
            ProcessorFeature::Rcpc,
            ProcessorFeature::Fullfp16,
            ProcessorFeature::Ssbs,
        ]),
    ProcessorRecord::new("neoverse-n1", "Arm Neoverse N1", "aarch64", MODEL)
        .base("armv8.2-a")
        .features(&[
            ProcessorFeature::Dotprod,
            ProcessorFeature::Rcpc,
            ProcessorFeature::Fullfp16,
            ProcessorFeature::Ssbs,
            ProcessorFeature::Spe,
        ]),
    ProcessorRecord::new("neoverse-v1", "Arm Neoverse V1", "aarch64", MODEL)
        .base("armv8.4-a")
        .features(&[
            ProcessorFeature::Fullfp16,
            ProcessorFeature::Sve,
            ProcessorFeature::Bf16,
            ProcessorFeature::I8mm,
            ProcessorFeature::Rand,
        ]),
    ProcessorRecord::new("neoverse-n2", "Arm Neoverse N2", "aarch64", MODEL)
        .base("armv9-a")
        .features(&[
            ProcessorFeature::Bf16,
            ProcessorFeature::I8mm,
            ProcessorFeature::Mte,
        ]),
    ProcessorRecord::new("neoverse-v2", "Arm Neoverse V2", "aarch64", MODEL)
        .base("armv9-a")
        .features(&[
            ProcessorFeature::Bf16,
            ProcessorFeature::I8mm,
            ProcessorFeature::Sve2Bitperm,
            ProcessorFeature::Rand,
        ]),
    // NVIDIA SM generations.
    ProcessorRecord::new("sm_20", "NVIDIA Fermi", "sass", GENERATION),
    ProcessorRecord::new("sm_21", "NVIDIA Fermi", "sass", GENERATION),
    ProcessorRecord::new("sm_30", "NVIDIA Kepler", "sass", GENERATION),
    ProcessorRecord::new("sm_32", "NVIDIA Kepler", "sass", GENERATION),
    ProcessorRecord::new("sm_35", "NVIDIA Kepler", "sass", GENERATION),
    ProcessorRecord::new("sm_37", "NVIDIA Kepler", "sass", GENERATION),
    ProcessorRecord::new("sm_50", "NVIDIA Maxwell", "sass", GENERATION),
    ProcessorRecord::new("sm_52", "NVIDIA Maxwell", "sass", GENERATION),
    ProcessorRecord::new("sm_53", "NVIDIA Maxwell", "sass", GENERATION),
    ProcessorRecord::new("sm_60", "NVIDIA Pascal", "sass", GENERATION),
    ProcessorRecord::new("sm_61", "NVIDIA Pascal", "sass", GENERATION),
    ProcessorRecord::new("sm_62", "NVIDIA Pascal", "sass", GENERATION),
    ProcessorRecord::new("sm_70", "NVIDIA Volta", "sass", GENERATION),
    ProcessorRecord::new("sm_72", "NVIDIA Volta", "sass", GENERATION),
    ProcessorRecord::new("sm_75", "NVIDIA Turing", "sass", GENERATION),
    ProcessorRecord::new("sm_80", "NVIDIA Ampere", "sass", GENERATION),
    ProcessorRecord::new("sm_86", "NVIDIA Ampere", "sass", GENERATION),
    ProcessorRecord::new("sm_87", "NVIDIA Ampere", "sass", GENERATION),
    ProcessorRecord::new("sm_88", "NVIDIA Ampere", "sass", GENERATION),
    ProcessorRecord::new("sm_89", "NVIDIA Ada Lovelace", "sass", GENERATION),
    ProcessorRecord::new("sm_90", "NVIDIA Hopper", "sass", GENERATION),
    ProcessorRecord::new("sm_90a", "NVIDIA Hopper", "sass", GENERATION).base("sm_90"),
    ProcessorRecord::new("sm_100", "NVIDIA Blackwell", "sass", GENERATION),
    ProcessorRecord::new("sm_100a", "NVIDIA Blackwell", "sass", GENERATION).base("sm_100"),
    ProcessorRecord::new("sm_100f", "NVIDIA Blackwell", "sass", GENERATION).base("sm_100"),
    ProcessorRecord::new("sm_101", "NVIDIA Blackwell", "sass", GENERATION),
    ProcessorRecord::new("sm_101a", "NVIDIA Blackwell", "sass", GENERATION).base("sm_101"),
    ProcessorRecord::new("sm_101f", "NVIDIA Blackwell", "sass", GENERATION).base("sm_101"),
    ProcessorRecord::new("sm_103", "NVIDIA Blackwell", "sass", GENERATION),
    ProcessorRecord::new("sm_103a", "NVIDIA Blackwell", "sass", GENERATION).base("sm_103"),
    ProcessorRecord::new("sm_103f", "NVIDIA Blackwell", "sass", GENERATION).base("sm_103"),
    ProcessorRecord::new("sm_110", "NVIDIA Blackwell", "sass", GENERATION),
    ProcessorRecord::new("sm_110a", "NVIDIA Blackwell", "sass", GENERATION).base("sm_110"),
    ProcessorRecord::new("sm_110f", "NVIDIA Blackwell", "sass", GENERATION).base("sm_110"),
    ProcessorRecord::new("sm_120", "NVIDIA Blackwell", "sass", GENERATION),
    ProcessorRecord::new("sm_120a", "NVIDIA Blackwell", "sass", GENERATION).base("sm_120"),
    ProcessorRecord::new("sm_120f", "NVIDIA Blackwell", "sass", GENERATION).base("sm_120"),
    ProcessorRecord::new("sm_121", "NVIDIA Blackwell", "sass", GENERATION),
    ProcessorRecord::new("sm_121a", "NVIDIA Blackwell", "sass", GENERATION).base("sm_121"),
    ProcessorRecord::new("sm_121f", "NVIDIA Blackwell", "sass", GENERATION).base("sm_121"),
    // AMD GPU generations, as the AMDGPU ELF flags name them.
    ProcessorRecord::new("r600", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("r630", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("rs880", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("rv670", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("rv710", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("rv730", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("rv770", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("cedar", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("cypress", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("juniper", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("redwood", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("sumo", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("barts", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("caicos", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("cayman", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new("turks", "AMD TeraScale", "r600", GENERATION),
    ProcessorRecord::new(
        "gfx600",
        "AMD GFX6 (Southern Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new(
        "gfx601",
        "AMD GFX6 (Southern Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new("gfx700", "AMD GFX7 (Sea Islands)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx701", "AMD GFX7 (Sea Islands)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx702", "AMD GFX7 (Sea Islands)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx703", "AMD GFX7 (Sea Islands)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx704", "AMD GFX7 (Sea Islands)", "amdgcn", GENERATION),
    ProcessorRecord::new(
        "gfx801",
        "AMD GFX8 (Volcanic Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new(
        "gfx802",
        "AMD GFX8 (Volcanic Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new(
        "gfx803",
        "AMD GFX8 (Volcanic Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new(
        "gfx810",
        "AMD GFX8 (Volcanic Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new("gfx900", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx902", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx904", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx906", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx908", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx909", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx90c", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1010", "AMD GFX10.1 (RDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1011", "AMD GFX10.1 (RDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1012", "AMD GFX10.1 (RDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1030", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1031", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1032", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1033", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new(
        "gfx602",
        "AMD GFX6 (Southern Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new("gfx705", "AMD GFX7 (Sea Islands)", "amdgcn", GENERATION),
    ProcessorRecord::new(
        "gfx805",
        "AMD GFX8 (Volcanic Islands)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new("gfx1035", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1034", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx90a", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1100", "AMD GFX11 (RDNA 3)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1013", "AMD GFX10.1 (RDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1150", "AMD GFX11.5 (RDNA 3.5)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1103", "AMD GFX11 (RDNA 3)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1036", "AMD GFX10.3 (RDNA 2)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1101", "AMD GFX11 (RDNA 3)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1102", "AMD GFX11 (RDNA 3)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1200", "AMD GFX12 (RDNA 4)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1250", "AMD GFX12.5", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1151", "AMD GFX11.5 (RDNA 3.5)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx942", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1201", "AMD GFX12 (RDNA 4)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx950", "AMD GFX9 (Vega, CDNA)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1310", "AMD GFX13", "amdgcn", GENERATION),
    ProcessorRecord::new(
        "gfx9-generic",
        "AMD GFX9 (Vega, CDNA)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new(
        "gfx10-1-generic",
        "AMD GFX10.1 (RDNA)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new(
        "gfx10-3-generic",
        "AMD GFX10.3 (RDNA 2)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new("gfx11-generic", "AMD GFX11 (RDNA 3)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1152", "AMD GFX11.5 (RDNA 3.5)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1154", "AMD GFX11.5 (RDNA 3.5)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1153", "AMD GFX11.5 (RDNA 3.5)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx12-generic", "AMD GFX12 (RDNA 4)", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1251", "AMD GFX12.5", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx12-5-generic", "AMD GFX12.5", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1172", "AMD GFX11.7", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1170", "AMD GFX11.7", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1171", "AMD GFX11.7", "amdgcn", GENERATION),
    ProcessorRecord::new(
        "gfx9-4-generic",
        "AMD GFX9 (Vega, CDNA)",
        "amdgcn",
        GENERATION,
    ),
    ProcessorRecord::new("gfx11-7-generic", "AMD GFX11.7", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx13-generic", "AMD GFX13", "amdgcn", GENERATION),
    ProcessorRecord::new("gfx1250-strict", "AMD GFX12.5", "amdgcn", GENERATION),
];
