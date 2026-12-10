use uast_core::InstructionSet;

/// The registers an instruction set names, so a reader can tell `x0` the register from
/// `x0` a symbol.
///
/// Register names are matched after the syntax's sigil (`%`, `$`) has been removed and
/// after case folding, and with the qualifiers some instruction sets attach to a
/// register stripped: an AArch64 arrangement (`v0.4s`), an SVE predicate mode (`p0/z`),
/// a lane (`v1.s[2]`). The families are written as patterns rather than lists, because
/// `v0`…`v255` is one fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterFile {
    isa: InstructionSet,
}

/// One numbered register family: a prefix followed by a number from `min` to `max`.
type Family = (&'static str, u32, u32);

const X86_NAMED: &[&str] = &[
    "al", "ah", "ax", "eax", "rax", "bl", "bh", "bx", "ebx", "rbx", "cl", "ch", "cx", "ecx", "rcx",
    "dl", "dh", "dx", "edx", "rdx", "si", "sil", "esi", "rsi", "di", "dil", "edi", "rdi", "sp",
    "spl", "esp", "rsp", "bp", "bpl", "ebp", "rbp", "ip", "eip", "rip", "cs", "ds", "es", "fs",
    "gs", "ss", "st", "eflags", "rflags", "flags", "mxcsr", "fpsw", "fpcw",
];
const X86_FAMILIES: &[Family] = &[
    // `r8`…`r31`: the registers below `r8` have names (`rax`…`rdi`).
    ("r", 8, 31),
    ("xmm", 0, 31),
    ("ymm", 0, 31),
    ("zmm", 0, 31),
    ("mm", 0, 7),
    ("st", 0, 7),
    ("k", 0, 7),
    ("cr", 0, 15),
    ("dr", 0, 15),
    ("tmm", 0, 7),
    ("bnd", 0, 3),
];
const AARCH64_NAMED: &[&str] = &[
    "sp", "wsp", "xzr", "wzr", "lr", "fp", "nzcv", "fpcr", "fpsr", "za", "zt0", "ffr",
];
const AARCH64_FAMILIES: &[Family] = &[
    ("x", 0, 30),
    ("w", 0, 30),
    ("v", 0, 31),
    ("q", 0, 31),
    ("d", 0, 31),
    ("s", 0, 31),
    ("h", 0, 31),
    ("b", 0, 31),
    ("z", 0, 31),
    ("p", 0, 15),
    ("pn", 0, 15),
];
const ARM_NAMED: &[&str] = &[
    "sp",
    "lr",
    "pc",
    "fp",
    "ip",
    "sl",
    "sb",
    "apsr",
    "apsr_nzcv",
    "cpsr",
    "spsr",
    "fpscr",
    "fpexc",
    "fpsid",
    "mvfr0",
    "mvfr1",
    "mvfr2",
];
const ARM_FAMILIES: &[Family] = &[
    ("r", 0, 15),
    ("s", 0, 31),
    ("d", 0, 31),
    ("q", 0, 15),
    ("p", 0, 15),
    ("c", 0, 15),
];
const RISCV_NAMED: &[&str] = &["zero", "ra", "sp", "gp", "tp", "fp", "vl", "vtype", "vlenb"];
const RISCV_FAMILIES: &[Family] = &[
    ("x", 0, 31),
    ("f", 0, 31),
    ("v", 0, 31),
    ("t", 0, 6),
    ("s", 0, 11),
    ("a", 0, 7),
    ("ft", 0, 11),
    ("fs", 0, 11),
    ("fa", 0, 7),
];
const MIPS_NAMED: &[&str] = &[
    "zero", "at", "gp", "sp", "fp", "ra", "hi", "lo", "pc", "k0", "k1",
];
const MIPS_FAMILIES: &[Family] = &[
    ("", 0, 31),
    ("v", 0, 1),
    ("a", 0, 7),
    ("t", 0, 9),
    ("s", 0, 8),
    ("f", 0, 31),
    ("w", 0, 31),
    ("ac", 0, 3),
    ("fcc", 0, 7),
];
const POWERPC_NAMED: &[&str] = &[
    "lr", "ctr", "xer", "msr", "fpscr", "vrsave", "sp", "rtoc", "cr", "ca", "vscr",
];
const POWERPC_FAMILIES: &[Family] = &[
    ("r", 0, 31),
    ("f", 0, 31),
    ("v", 0, 31),
    ("vs", 0, 63),
    ("cr", 0, 7),
];
const S390_FAMILIES: &[Family] = &[
    ("r", 0, 15),
    ("f", 0, 15),
    ("a", 0, 15),
    ("c", 0, 15),
    ("v", 0, 31),
];
const SPARC_NAMED: &[&str] = &[
    "sp", "fp", "y", "psr", "wim", "tbr", "pc", "npc", "fsr", "fq", "icc", "xcc", "ccr", "asi",
    "tick", "pil", "cwp", "fprs",
];
const SPARC_FAMILIES: &[Family] = &[
    ("g", 0, 7),
    ("o", 0, 7),
    ("l", 0, 7),
    ("i", 0, 7),
    ("r", 0, 31),
    ("f", 0, 63),
    ("fcc", 0, 3),
];
const LOONGARCH_NAMED: &[&str] = &["zero", "ra", "tp", "sp", "fp", "fcsr"];
const LOONGARCH_FAMILIES: &[Family] = &[
    ("r", 0, 31),
    ("a", 0, 7),
    ("t", 0, 8),
    ("s", 0, 8),
    ("f", 0, 31),
    ("fa", 0, 7),
    ("ft", 0, 15),
    ("fs", 0, 7),
    ("fcc", 0, 7),
    ("vr", 0, 31),
    ("xr", 0, 31),
];
const M68K_NAMED: &[&str] = &[
    "sp", "fp", "pc", "sr", "ccr", "usp", "fpcr", "fpsr", "fpiar",
];
const M68K_FAMILIES: &[Family] = &[("d", 0, 7), ("a", 0, 7), ("fp", 0, 7)];
const AVR_NAMED: &[&str] = &["x", "y", "z", "sp", "sreg"];
const AVR_FAMILIES: &[Family] = &[("r", 0, 31)];
const MSP430_NAMED: &[&str] = &["pc", "sp", "sr", "cg"];
const MSP430_FAMILIES: &[Family] = &[("r", 0, 15)];
const HEXAGON_NAMED: &[&str] = &[
    "sp", "fp", "lr", "pc", "gp", "usr", "ugp", "m0", "m1", "sa0", "sa1", "lc0", "lc1",
];
const HEXAGON_FAMILIES: &[Family] = &[
    ("r", 0, 31),
    ("p", 0, 3),
    ("v", 0, 31),
    ("q", 0, 3),
    ("c", 0, 31),
];
const EBPF_FAMILIES: &[Family] = &[("r", 0, 10), ("w", 0, 10)];
const SH_NAMED: &[&str] = &[
    "pr", "gbr", "vbr", "mach", "macl", "sr", "pc", "fpscr", "fpul",
];
const SH_FAMILIES: &[Family] = &[
    ("r", 0, 15),
    ("fr", 0, 15),
    ("dr", 0, 14),
    ("xd", 0, 14),
    ("fv", 0, 12),
];
const VAX_NAMED: &[&str] = &["ap", "fp", "sp", "pc"];
const VAX_FAMILIES: &[Family] = &[("r", 0, 15)];
/// IA-64's named registers, including the application and control files written by name
/// (`ar.pfs`, `cr.iva`), whose dotted part is kept as a qualifier, and the indirect
/// files indexed by a register (`pkr[r3]`, `cpuid[r2]`).
const IA64_NAMED: &[&str] = &[
    "ip", "pr", "psr", "ar", "cr", "gp", "sp", "tp", "rp", "pkr", "rr", "dbr", "ibr", "pmc", "pmd",
    "cpuid", "msr",
];
const IA64_FAMILIES: &[Family] = &[
    ("r", 0, 127),
    ("f", 0, 127),
    ("p", 0, 63),
    ("b", 0, 7),
    ("ar", 0, 127),
    ("cr", 0, 127),
    ("in", 0, 95),
    ("loc", 0, 95),
    ("out", 0, 95),
];
/// Direct3D's register files: temporaries, inputs, outputs, constant buffers,
/// textures, samplers, unordered access views, thread-group memory and indexable
/// temporaries, and the named system inputs and outputs.
const DXBC_NAMED: &[&str] = &[
    "icb",
    "null",
    "odepth",
    "odepthge",
    "odepthle",
    "omask",
    "ostencilref",
    "vthreadid",
    "vthreadgroupid",
    "vthreadidingroup",
    "vthreadidingroupflattened",
    "vprim",
    "vcoverage",
    "vinnercoverage",
    "vgsinstanceid",
    "vforkinstanceid",
    "vjoininstanceid",
    "voutputcontrolpointid",
    "vdomain",
    "vicp",
    "vocp",
    "vpc",
    "vcyclecounter",
    "this",
];
const DXBC_FAMILIES: &[Family] = &[
    ("r", 0, 4095),
    ("v", 0, 31),
    ("o", 0, 31),
    ("cb", 0, 4095),
    ("t", 0, 4095),
    ("s", 0, 4095),
    ("u", 0, 4095),
    ("g", 0, 4095),
    ("x", 0, 4095),
    ("fb", 0, 4095),
    ("fp", 0, 4095),
];
const XTENSA_NAMED: &[&str] = &["sp", "sar"];
const XTENSA_FAMILIES: &[Family] = &[("a", 0, 15), ("f", 0, 15), ("b", 0, 15)];
const Z80_NAMED: &[&str] = &[
    "a", "b", "c", "d", "e", "h", "l", "f", "i", "r", "af", "bc", "de", "hl", "sp", "ix", "iy",
    "ixh", "ixl", "iyh", "iyl", "pc", "af'",
];
const MOS6502_NAMED: &[&str] = &["a", "x", "y", "s", "p"];
const AMDGCN_NAMED: &[&str] = &[
    "vcc",
    "vcc_lo",
    "vcc_hi",
    "exec",
    "exec_lo",
    "exec_hi",
    "m0",
    "scc",
    "vccz",
    "execz",
    "flat_scratch",
    "flat_scratch_lo",
    "flat_scratch_hi",
    "null",
    "off",
    "src_scc",
    "src_execz",
    "src_vccz",
    "tba",
    "tma",
    "xnack_mask",
];
const AMDGCN_FAMILIES: &[Family] = &[("s", 0, 105), ("v", 0, 255), ("a", 0, 255), ("ttmp", 0, 15)];
/// The 8051's accumulator, B register, data pointer, carry and register bank.
const I8051_NAMED: &[&str] = &["a", "b", "acc", "ab", "c", "dptr", "pc", "sp", "psw"];
const I8051_FAMILIES: &[Family] = &[("r", 0, 7), ("ar", 0, 7)];
/// RISC-V `x0`…`x31` by their calling-convention names.
const RISCV_ABI: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];
/// MIPS `$0`…`$31` by their o32 calling-convention names.
const MIPS_ABI: [&str; 32] = [
    "zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6",
    "t7", "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp", "fp",
    "ra",
];
/// NVIDIA SASS: the zero register, the true predicate, and their uniform
/// counterparts; special registers (`SR_TID.X`) are matched by their prefix.
const SASS_NAMED: &[&str] = &["rz", "pt", "urz", "upt"];
const SASS_FAMILIES: &[Family] = &[
    ("r", 0, 255),
    ("p", 0, 6),
    ("ur", 0, 63),
    ("up", 0, 6),
    ("b", 0, 15),
];
const GENERIC_FAMILIES: &[Family] = &[("r", 0, 63)];

impl RegisterFile {
    /// The registers of `isa`.
    pub const fn of(isa: InstructionSet) -> Self {
        Self { isa }
    }

    /// Whether `name`, written without its syntax's sigil, is a register of this
    /// instruction set.
    pub fn contains(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        if self.special(&name) {
            return true;
        }
        let bare = strip_qualifiers(&name);
        if bare.is_empty() {
            return false;
        }
        let (named, families) = self.tables();
        named.contains(&bare)
            || families
                .iter()
                .any(|&(prefix, min, max)| numbered(bare, prefix, min, max))
    }

    /// The architectural name of register `name` (written without its sigil), so that
    /// two spellings of one register read alike: Arm `ip` is `r12`, MIPS `$2` is `v0`,
    /// RISC-V `x1` is `ra`, AArch64 `fp` is `x29`. The name is lower-cased and any
    /// qualifier (`v0.4s`, `p0/z`) is kept as written. The canonical spelling is the one
    /// LLVM prints, except for MIPS, whose registers LLVM numbers and every other tool
    /// names by the o32 calling convention.
    pub fn canonical(&self, name: &str) -> String {
        let name = name.to_ascii_lowercase();
        let base = strip_qualifiers(&name);
        let qualifier = &name[base.len()..];
        let renamed = match self.isa {
            InstructionSet::ARM | InstructionSet::THUMB => match base {
                "sb" => Some("r9"),
                "sl" => Some("r10"),
                "fp" => Some("r11"),
                "ip" => Some("r12"),
                "r13" => Some("sp"),
                "r14" => Some("lr"),
                "r15" => Some("pc"),
                _ => None,
            },
            InstructionSet::AARCH64 => match base {
                "fp" => Some("x29"),
                "lr" => Some("x30"),
                _ => None,
            },
            InstructionSet::RISCV32 | InstructionSet::RISCV64 | InstructionSet::RISCV128 => {
                match base {
                    "fp" => Some("s0"),
                    _ => base
                        .strip_prefix('x')
                        .and_then(|n| n.parse::<usize>().ok())
                        .and_then(|n| RISCV_ABI.get(n).copied()),
                }
            }
            InstructionSet::MIPS | InstructionSet::MIPS64 => match base {
                "s8" => Some("fp"),
                _ => base
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| MIPS_ABI.get(n).copied()),
            },
            _ => None,
        };
        match renamed {
            Some(renamed) => format!("{renamed}{qualifier}"),
            None => name,
        }
    }

    fn tables(&self) -> (&'static [&'static str], &'static [Family]) {
        match self.isa {
            InstructionSet::X86
            | InstructionSet::X86_64
            | InstructionSet::X86_16
            | InstructionSet::IAMCU => (X86_NAMED, X86_FAMILIES),
            InstructionSet::AARCH64 => (AARCH64_NAMED, AARCH64_FAMILIES),
            InstructionSet::ARM | InstructionSet::THUMB => (ARM_NAMED, ARM_FAMILIES),
            InstructionSet::RISCV32 | InstructionSet::RISCV64 | InstructionSet::RISCV128 => {
                (RISCV_NAMED, RISCV_FAMILIES)
            }
            InstructionSet::MIPS | InstructionSet::MIPS64 => (MIPS_NAMED, MIPS_FAMILIES),
            InstructionSet::POWERPC | InstructionSet::POWERPC64 => {
                (POWERPC_NAMED, POWERPC_FAMILIES)
            }
            InstructionSet::S390 | InstructionSet::S390X => (&[], S390_FAMILIES),
            InstructionSet::SPARC | InstructionSet::SPARCV9 => (SPARC_NAMED, SPARC_FAMILIES),
            InstructionSet::LOONGARCH32 | InstructionSet::LOONGARCH64 => {
                (LOONGARCH_NAMED, LOONGARCH_FAMILIES)
            }
            InstructionSet::M68K | InstructionSet::COLDFIRE => (M68K_NAMED, M68K_FAMILIES),
            InstructionSet::AVR => (AVR_NAMED, AVR_FAMILIES),
            InstructionSet::MSP430 => (MSP430_NAMED, MSP430_FAMILIES),
            InstructionSet::HEXAGON => (HEXAGON_NAMED, HEXAGON_FAMILIES),
            InstructionSet::EBPF => (&[], EBPF_FAMILIES),
            InstructionSet::SH => (SH_NAMED, SH_FAMILIES),
            InstructionSet::XTENSA => (XTENSA_NAMED, XTENSA_FAMILIES),
            InstructionSet::VAX => (VAX_NAMED, VAX_FAMILIES),
            InstructionSet::DXBC => (DXBC_NAMED, DXBC_FAMILIES),
            InstructionSet::IA64 => (IA64_NAMED, IA64_FAMILIES),
            InstructionSet::Z80 | InstructionSet::SM83 => (Z80_NAMED, &[]),
            InstructionSet::MOS6502 | InstructionSet::WDC65816 => (MOS6502_NAMED, &[]),
            InstructionSet::AMDGCN => (AMDGCN_NAMED, AMDGCN_FAMILIES),
            InstructionSet::SASS => (SASS_NAMED, SASS_FAMILIES),
            InstructionSet::I8051 => (I8051_NAMED, I8051_FAMILIES),
            // An instruction set with no table here: `r0`…`r63` is the commonest
            // convention, and a guess the tables above replace one ISA at a time.
            _ => (&[], GENERIC_FAMILIES),
        }
    }

    /// Registers no prefix-and-number pattern describes.
    fn special(&self, name: &str) -> bool {
        match self.isa {
            // `st(3)` is the x87 stack.
            // `st(3)` is the x87 stack; `r8d`, `r8w` and `r8b` are the narrow halves of
            // the registers x86-64 added.
            InstructionSet::X86 | InstructionSet::X86_64 | InstructionSet::X86_16 => {
                name.strip_prefix("st(")
                    .and_then(|rest| rest.strip_suffix(')'))
                    .is_some_and(|n| n.parse::<u8>().is_ok_and(|n| n < 8))
                    || name
                        .strip_suffix(['d', 'w', 'b'])
                        .is_some_and(|wide| numbered(wide, "r", 8, 31))
            }
            // AMDGPU names register tuples as ranges: `s[0:1]`, `v[4:7]`, `ttmp[4:5]`.
            InstructionSet::AMDGCN => ["s[", "v[", "a[", "ttmp["].iter().any(|prefix| {
                name.strip_prefix(prefix)
                    .and_then(|rest| rest.strip_suffix(']'))
                    .and_then(|range| range.split_once(':'))
                    .is_some_and(|(low, high)| {
                        low.parse::<u32>().is_ok() && high.parse::<u32>().is_ok()
                    })
            }),
            // `SR_TID.X`, `SR_LANEID`, `SR_CLOCKLO`: the dot is part of the name.
            InstructionSet::SASS => name.strip_prefix("sr_").is_some_and(|rest| {
                !rest.is_empty()
                    && rest
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
            }),
            _ => false,
        }
    }
}

/// `name` is `prefix` followed by a decimal number from `min` to `max`, written without
/// leading zeros.
fn numbered(name: &str, prefix: &str, min: u32, max: u32) -> bool {
    name.strip_prefix(prefix).is_some_and(|digits| {
        !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && (digits == "0" || !digits.starts_with('0'))
            && digits
                .parse::<u32>()
                .is_ok_and(|n| (min..=max).contains(&n))
    })
}

/// The register name without the qualifiers some instruction sets attach to it: an
/// arrangement or element size after a dot (`v0.4s`, `z1.d`), a predicate mode after a
/// slash (`p0/z`), a lane in brackets (`d0[1]`).
fn strip_qualifiers(name: &str) -> &str {
    let end = name.find(['.', '/', '[']).unwrap_or(name.len());
    &name[..end]
}

#[cfg(test)]
mod tests {
    use super::RegisterFile;
    use uast_core::InstructionSet;

    fn file(isa: &str) -> RegisterFile {
        RegisterFile::of(isa.parse::<InstructionSet>().unwrap())
    }

    #[test]
    fn two_spellings_of_one_register_share_a_canonical_name() {
        for (isa, written, canonical) in [
            ("arm", "ip", "r12"),
            ("thumb", "SB", "r9"),
            ("arm", "r13", "sp"),
            ("aarch64", "fp", "x29"),
            ("aarch64", "v0.4S", "v0.4s"),
            ("riscv64", "x10", "a0"),
            ("riscv64", "fp", "s0"),
            ("mips", "2", "v0"),
            ("mips", "31", "ra"),
            ("mips", "s8", "fp"),
            ("x86-64", "RAX", "rax"),
        ] {
            assert_eq!(file(isa).canonical(written), canonical, "{isa} {written}");
        }
    }

    #[test]
    fn each_instruction_set_knows_its_own_registers() {
        let x86 = file("x86-64");
        for name in [
            "rax", "eax", "al", "r8", "r15d", "r9b", "xmm0", "zmm31", "k1", "rip", "fs", "st(2)",
        ] {
            assert!(x86.contains(name), "{name}");
        }
        for name in ["foo", "xmm32", "r01", "r3d", "st(8)"] {
            assert!(!x86.contains(name), "{name}");
        }

        let a64 = file("aarch64");
        for name in [
            "x0", "w30", "sp", "xzr", "v0.4s", "q31", "z3.d", "p0/z", "nzcv",
        ] {
            assert!(a64.contains(name), "{name}");
        }
        assert!(!a64.contains("x31") && !a64.contains("r0"));

        let riscv = file("riscv64");
        for name in ["a0", "t6", "s11", "zero", "ra", "x31", "ft0", "fa7", "v8"] {
            assert!(riscv.contains(name), "{name}");
        }
        assert!(!riscv.contains("a8") && !riscv.contains("t7"));

        let mips = file("mips");
        for name in ["2", "31", "sp", "ra", "t9", "f30", "zero"] {
            assert!(mips.contains(name), "{name}");
        }
        assert!(!mips.contains("32"));

        assert!(file("s390x").contains("r15") && file("s390x").contains("v31"));
        assert!(file("sparcv9").contains("i1") && file("sparcv9").contains("o7"));
        assert!(file("loongarch64").contains("a2") && file("loongarch64").contains("zero"));
        assert!(file("m68k").contains("d4") && file("m68k").contains("a6"));
        assert!(file("amdgcn").contains("v255") && file("amdgcn").contains("s[0:1]"));
        assert!(file("amdgcn").contains("vcc") && !file("amdgcn").contains("s[0:x]"));
        assert!(file("hexagon").contains("p3") && file("ebpf").contains("r10"));
    }

    #[test]
    fn case_does_not_matter() {
        assert!(file("x86").contains("EAX"));
        assert!(file("arm").contains("R12"));
    }

    #[test]
    fn vax_and_itanium_name_their_registers() {
        let vax = file("vax");
        for name in ["r0", "r11", "ap", "fp", "sp", "pc"] {
            assert!(vax.contains(name), "{name}");
        }
        assert!(!vax.contains("r16") && !vax.contains("x0"));

        let ia64 = file("ia64");
        for name in [
            "r127",
            "f2",
            "p63",
            "b7",
            "ar.pfs",
            "ar.lc",
            "cr.iva",
            "ip",
            "pr",
            "psr.l",
            "in0",
            "loc95",
            "out3",
            "pkr[r3]",
            "cpuid[r2]",
        ] {
            assert!(ia64.contains(name), "{name}");
        }
        for name in ["r128", "p64", "b8", "x1"] {
            assert!(!ia64.contains(name), "{name}");
        }
        assert_eq!(ia64.canonical("AR.PFS"), "ar.pfs");
    }
}
