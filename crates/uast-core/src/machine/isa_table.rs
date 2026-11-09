//! The instruction-set registry, sorted by name.
//!
//! Seeded from the ELF `e_machine` registry (every machine `elf.h` names), the PE/COFF
//! `Machine` field and the Mach-O `cputype` field, plus the instruction sets those
//! formats have no code for: the GPU instruction sets and the virtual ones (PTX,
//! SPIR-V, DXIL, WebAssembly). A property left unset is one this registry does not
//! record, not one the machine lacks.
//!
//! Two rows may share an ELF code only when they differ in word size, because the ELF
//! class (32- or 64-bit) is then what tells them apart: `riscv32` and `riscv64` are
//! both machine 243.

use super::{IsaKind, IsaRecord};
use crate::ByteOrder;

/// Every registered instruction set, in name order.
pub(crate) static ISAS: &[IsaRecord] = &[
    IsaRecord::new("78kor", "Renesas 78KOR", IsaKind::Cpu).elf(&[199]),
    IsaRecord::new("8051", "Intel 8051 (MCS-51)", IsaKind::Cpu)
        .aliases(&["mcs51"])
        .bits(8)
        .orders(&[ByteOrder::Big])
        .variable(1, 3)
        .elf(&[165]),
    IsaRecord::new("aarch64", "Arm A64 (AArch64)", IsaKind::Cpu)
        .aliases(&["arm64", "a64"])
        .bits(64)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .fixed(4)
        .elf(&[183])
        .pe(&[0xaa64, 0xa641, 0xa64e])
        .macho(&[0x0100000c, 0x0200000c]),
    IsaRecord::new("adreno", "Qualcomm Adreno (ir3)", IsaKind::Gpu)
        .aliases(&["ir3"])
        .orders(&[ByteOrder::Little])
        .fixed(8),
    IsaRecord::new("agx", "Apple GPU (AGX)", IsaKind::Gpu)
        .aliases(&["apple-gpu"])
        .orders(&[ByteOrder::Little])
        .variable(2, 12),
    IsaRecord::new("air", "Apple Metal AIR", IsaKind::Virtual)
        .aliases(&["metal-air"])
        .orders(&[ByteOrder::Little]),
    IsaRecord::new("alpha", "DEC Alpha", IsaKind::Cpu)
        .bits(64)
        .orders(&[ByteOrder::Little])
        .fixed(4)
        .elf(&[41, 36902])
        .pe(&[0x0184, 0x0284]),
    IsaRecord::new("amdgcn", "AMD GCN, CDNA and RDNA", IsaKind::Gpu)
        .aliases(&["amdgpu", "gcn", "rdna", "cdna"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .stepped(4, 12, 4)
        .elf(&[224]),
    IsaRecord::new("arc", "ARC (Argonaut RISC Core)", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(2, 8, 2)
        .elf(&[45]),
    IsaRecord::new("arca", "Arca RISC", IsaKind::Cpu).elf(&[109]),
    IsaRecord::new("arcompact", "ARC ARCompact", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(2, 8, 2)
        .elf(&[93]),
    IsaRecord::new("arcv2", "Synopsys ARCv2", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(2, 8, 2)
        .elf(&[195]),
    IsaRecord::new("arm", "Arm A32", IsaKind::Cpu)
        .aliases(&["a32", "arm32"])
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .fixed(4)
        .elf(&[40])
        .pe(&[0x01c0])
        .macho(&[0x0000000c]),
    IsaRecord::new("avr", "Atmel / Microchip AVR", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[83]),
    IsaRecord::new("avr32", "Atmel AVR32", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big])
        .elf(&[185]),
    IsaRecord::new("ba1", "Beyond BA1", IsaKind::Cpu).elf(&[201]),
    IsaRecord::new("ba2", "Beyond BA2", IsaKind::Cpu).elf(&[202]),
    IsaRecord::new("bifrost", "Arm Mali Bifrost", IsaKind::Gpu).orders(&[ByteOrder::Little]),
    IsaRecord::new("blackfin", "Analog Devices Blackfin DSP", IsaKind::Dsp)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .stepped(2, 8, 2)
        .elf(&[106]),
    IsaRecord::new("c166", "Infineon C16x/XC16x", IsaKind::Cpu).elf(&[116]),
    IsaRecord::new("cdp", "Paneve CDP", IsaKind::Cpu).elf(&[215]),
    IsaRecord::new("ce", "Freescale Communication Engine RISC", IsaKind::Cpu).elf(&[119]),
    IsaRecord::new("cloudshield", "CloudShield", IsaKind::Cpu).elf(&[192]),
    IsaRecord::new("coge", "Cognitive Smart Memory Processor", IsaKind::Cpu).elf(&[216]),
    IsaRecord::new("coldfire", "Motorola Coldfire", IsaKind::Cpu).elf(&[52]),
    IsaRecord::new("compactrisc", "National Semi. CompactRISC", IsaKind::Cpu).elf(&[103]),
    IsaRecord::new("cool", "Bluechip CoolEngine", IsaKind::Cpu).elf(&[217]),
    IsaRecord::new("corea-1st", "KIPO-KAIST Core-A 1st gen.", IsaKind::Cpu).elf(&[193]),
    IsaRecord::new("corea-2nd", "KIPO-KAIST Core-A 2nd gen.", IsaKind::Cpu).elf(&[194]),
    IsaRecord::new("cr16", "National Semi. CompactRISC CR16", IsaKind::Cpu).elf(&[177]),
    IsaRecord::new("craynv2", "Cray NV2 vector architecture", IsaKind::Cpu).elf(&[172]),
    IsaRecord::new("cris", "Axis Communications 32-bit emb.proc", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .elf(&[76]),
    IsaRecord::new("crx", "National Semi. CompactRISC CRX", IsaKind::Cpu).elf(&[114]),
    IsaRecord::new("csky", "C-SKY", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[252]),
    IsaRecord::new("cypress-m8c", "Cypress M8C", IsaKind::Cpu).elf(&[161]),
    IsaRecord::new("d10v", "Mitsubishi D10V", IsaKind::Cpu).elf(&[85]),
    IsaRecord::new("d30v", "Mitsubishi D30V", IsaKind::Cpu).elf(&[86]),
    IsaRecord::new("dsp24", "New Japan Radio (NJR) 24-bit DSP", IsaKind::Dsp).elf(&[136]),
    IsaRecord::new("dsp56800ex", "Freescale 56800EX DSC", IsaKind::Dsp)
        .bits(16)
        .elf(&[200]),
    IsaRecord::new("dspic30f", "Microchip Technology dsPIC30F", IsaKind::Cpu).elf(&[118]),
    IsaRecord::new(
        "dxbc",
        "Microsoft DirectX bytecode (Shader Model 4–5.1)",
        IsaKind::Virtual,
    )
    .orders(&[ByteOrder::Little]),
    IsaRecord::new(
        "dxil",
        "Microsoft DirectX Intermediate Language",
        IsaKind::Virtual,
    )
    .orders(&[ByteOrder::Little]),
    IsaRecord::new("dxp", "Icera Semi. Deep Execution Processor", IsaKind::Cpu).elf(&[112]),
    IsaRecord::new("ebc", "EFI Byte Code", IsaKind::Virtual)
        .bits(64)
        .orders(&[ByteOrder::Little])
        .variable(2, 18)
        .pe(&[0x0ebc]),
    IsaRecord::new("ebpf", "Linux eBPF", IsaKind::Virtual)
        .aliases(&["bpf"])
        .bits(64)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(8, 16, 8)
        .elf(&[247]),
    IsaRecord::new("ecog16", "Cyan Technology eCOG16", IsaKind::Cpu).elf(&[176]),
    IsaRecord::new("ecog1x", "Cyan Technology eCOG1X", IsaKind::Cpu).elf(&[168]),
    IsaRecord::new("ecog2", "Cyan Technology eCOG2", IsaKind::Cpu).elf(&[134]),
    IsaRecord::new("elbrus", "MCST Elbrus (E2K)", IsaKind::Cpu)
        .aliases(&["e2k"])
        .bits(64)
        .orders(&[ByteOrder::Little])
        .elf(&[175]),
    IsaRecord::new("emx16", "KM211 KMX16", IsaKind::Cpu).elf(&[212]),
    IsaRecord::new("emx8", "KM211 KMX8", IsaKind::Cpu).elf(&[213]),
    IsaRecord::new(
        "etpu",
        "Freescale Extended Time Processing Unit",
        IsaKind::Cpu,
    )
    .elf(&[178]),
    IsaRecord::new("evm", "Ethereum Virtual Machine", IsaKind::Virtual)
        .bits(256)
        .orders(&[ByteOrder::Big])
        .variable(1, 33),
    IsaRecord::new("excess", "eXcess configurable cpu", IsaKind::Cpu).elf(&[111]),
    IsaRecord::new("f2mc16", "Fujitsu F2MC16", IsaKind::Cpu).elf(&[104]),
    IsaRecord::new("firepath", "Element 14 64-bit DSP Processor", IsaKind::Dsp).elf(&[78]),
    IsaRecord::new("fr20", "Fujitsu FR20", IsaKind::Cpu).elf(&[37]),
    IsaRecord::new("fr30", "Fujitsu FR30", IsaKind::Cpu).elf(&[84]),
    IsaRecord::new("ft32", "FTDI Chip FT32", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .fixed(4)
        .elf(&[222]),
    IsaRecord::new("fx66", "Siemens FX66 microcontroller", IsaKind::Cpu).elf(&[66]),
    IsaRecord::new("h8-300", "Hitachi H8/300", IsaKind::Cpu).elf(&[46]),
    IsaRecord::new("h8-300h", "Hitachi H8/300H", IsaKind::Cpu).elf(&[47]),
    IsaRecord::new("h8-500", "Hitachi H8/500", IsaKind::Cpu).elf(&[49]),
    IsaRecord::new("h8s", "Hitachi H8S", IsaKind::Cpu).elf(&[48]),
    IsaRecord::new("hexagon", "Qualcomm Hexagon", IsaKind::Dsp)
        .aliases(&["qdsp6"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .fixed(4)
        .elf(&[164]),
    IsaRecord::new(
        "huany",
        "Harvard University machine-independent object files",
        IsaKind::Cpu,
    )
    .elf(&[81]),
    IsaRecord::new("i860", "Intel i860", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .fixed(4)
        .elf(&[7])
        .macho(&[0x0000000f]),
    IsaRecord::new("i960", "Intel 80960", IsaKind::Cpu).elf(&[19]),
    IsaRecord::new("ia64", "Intel Itanium (IA-64)", IsaKind::Cpu)
        .aliases(&["itanium"])
        .bits(64)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .bundle(16, 3)
        .elf(&[50])
        .pe(&[0x0200]),
    IsaRecord::new("iamcu", "Intel MCU", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .variable(1, 15)
        .elf(&[6]),
    IsaRecord::new(
        "intel-gt",
        "Intel Graphics Technology (Gen and Xe)",
        IsaKind::Gpu,
    )
    .aliases(&["intel-gpu", "xe"])
    .orders(&[ByteOrder::Little])
    .stepped(8, 16, 8)
    .elf(&[205]),
    IsaRecord::new("ip2k", "Ubicom IP2xxx", IsaKind::Cpu).elf(&[101]),
    IsaRecord::new(
        "javelin",
        "Infineon Technologies 32-bit emb.proc",
        IsaKind::Cpu,
    )
    .elf(&[77]),
    IsaRecord::new("k1om", "Intel K10M", IsaKind::Cpu).elf(&[181]),
    IsaRecord::new("kalimba", "CSR Kalimba", IsaKind::Dsp).elf(&[219]),
    IsaRecord::new("km32", "KM211 KM32", IsaKind::Cpu).elf(&[210]),
    IsaRecord::new("kmx32", "KM211 KMX32", IsaKind::Cpu).elf(&[211]),
    IsaRecord::new("kvarc", "KM211 KVARC", IsaKind::Cpu).elf(&[214]),
    IsaRecord::new("l1om", "Intel L10M", IsaKind::Cpu).elf(&[180]),
    IsaRecord::new("lm32", "RISC for Lattice FPGA", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[138]),
    IsaRecord::new("loongarch32", "LoongArch (32-bit)", IsaKind::Cpu)
        .aliases(&["la32"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .fixed(4)
        .elf(&[258])
        .pe(&[0x6232]),
    IsaRecord::new("loongarch64", "LoongArch (64-bit)", IsaKind::Cpu)
        .aliases(&["la64"])
        .bits(64)
        .orders(&[ByteOrder::Little])
        .fixed(4)
        .elf(&[258])
        .pe(&[0x6264]),
    IsaRecord::new("m16c", "Renesas M16C", IsaKind::Cpu)
        .bits(16)
        .orders(&[ByteOrder::Little])
        .elf(&[117]),
    IsaRecord::new("m32", "AT&T WE 32100", IsaKind::Cpu).elf(&[1]),
    IsaRecord::new("m32c", "Renesas M32C", IsaKind::Cpu).elf(&[120]),
    IsaRecord::new("m32r", "Mitsubishi M32R", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .elf(&[88])
        .pe(&[0x9041]),
    IsaRecord::new("m6809", "Motorola 6809", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Big])
        .variable(1, 5),
    IsaRecord::new("m68hc05", "Motorola MC68HC05 microcontroller", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Big])
        .variable(1, 3)
        .elf(&[72]),
    IsaRecord::new("m68hc08", "Motorola MC68HC08 microcontroller", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Big])
        .variable(1, 4)
        .elf(&[71]),
    IsaRecord::new("m68hc11", "Motorola MC68HC11 microcontroller", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Big])
        .variable(1, 5)
        .elf(&[70]),
    IsaRecord::new("m68hc12", "Motorola M68HC12", IsaKind::Cpu)
        .bits(16)
        .orders(&[ByteOrder::Big])
        .variable(1, 6)
        .elf(&[53]),
    IsaRecord::new("m68hc16", "Motorola MC68HC16 microcontroller", IsaKind::Cpu).elf(&[69]),
    IsaRecord::new("m68k", "Motorola 68000 family", IsaKind::Cpu)
        .aliases(&["68k", "m680x0"])
        .bits(32)
        .orders(&[ByteOrder::Big])
        .stepped(2, 22, 2)
        .elf(&[4])
        .macho(&[0x00000006]),
    IsaRecord::new("m88k", "Motorola 88000", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[5])
        .macho(&[0x0000000d]),
    IsaRecord::new("manik", "M2000 Reconfigurable RISC", IsaKind::Cpu).elf(&[171]),
    IsaRecord::new("max", "MAX processor", IsaKind::Cpu).elf(&[102]),
    IsaRecord::new("maxq30", "Dallas Semi. MAXQ30 mc", IsaKind::Cpu).elf(&[169]),
    IsaRecord::new("me16", "Toyota ME16 processor", IsaKind::Cpu).elf(&[59]),
    IsaRecord::new("metag", "Imagination Tech. META", IsaKind::Cpu).elf(&[174]),
    IsaRecord::new("microblaze", "Xilinx MicroBlaze", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .fixed(4)
        .elf(&[189]),
    IsaRecord::new("midgard", "Arm Mali Midgard", IsaKind::Gpu).orders(&[ByteOrder::Little]),
    IsaRecord::new("mips", "MIPS (32-bit)", IsaKind::Cpu)
        .aliases(&["mips32", "mipsel"])
        .bits(32)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[8, 10])
        .pe(&[0x0162, 0x0166, 0x0168, 0x0169, 0x0266, 0x0366, 0x0466]),
    IsaRecord::new("mips-x", "Stanford MIPS-X", IsaKind::Cpu).elf(&[51]),
    IsaRecord::new("mips64", "MIPS64", IsaKind::Cpu)
        .aliases(&["mips64el"])
        .bits(64)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[8]),
    IsaRecord::new("mma", "Fujitsu MMA Multimedia Accelerator", IsaKind::Cpu).elf(&[54]),
    IsaRecord::new(
        "mmdsp-plus",
        "STMicroelectronics 64bit VLIW DSP",
        IsaKind::Dsp,
    )
    .elf(&[160]),
    IsaRecord::new(
        "mmix",
        "Donald Knuth's educational 64-bit proc",
        IsaKind::Cpu,
    )
    .bits(64)
    .orders(&[ByteOrder::Big])
    .fixed(4)
    .elf(&[80]),
    IsaRecord::new("mn10200", "Matsushita MN10200", IsaKind::Cpu).elf(&[90]),
    IsaRecord::new("mn10300", "Matsushita MN10300", IsaKind::Cpu)
        .aliases(&["am33"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .elf(&[89])
        .pe(&[0x01d3]),
    IsaRecord::new("mos6502", "MOS Technology 6502", IsaKind::Cpu)
        .aliases(&["6502"])
        .bits(8)
        .orders(&[ByteOrder::Little])
        .variable(1, 3),
    IsaRecord::new("moxie", "Moxie processor", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .stepped(2, 6, 2)
        .elf(&[223]),
    IsaRecord::new("msp430", "Texas Instruments MSP430", IsaKind::Cpu)
        .bits(16)
        .orders(&[ByteOrder::Little])
        .stepped(2, 6, 2)
        .elf(&[105]),
    IsaRecord::new("ncpu", "Sony nCPU embedded RISC", IsaKind::Cpu).elf(&[56]),
    IsaRecord::new("ndr1", "Denso NDR1 microprocessor", IsaKind::Cpu).elf(&[57]),
    IsaRecord::new("nds32", "Andes Tech. compact code emb. RISC", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(2, 4, 2)
        .elf(&[167]),
    IsaRecord::new("nios2", "Altera Nios II", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .fixed(4)
        .elf(&[113]),
    IsaRecord::new("norc", "Nanoradio Optimized RISC", IsaKind::Cpu).elf(&[218]),
    IsaRecord::new("ns32k", "National Semi. 32000", IsaKind::Cpu).elf(&[97]),
    IsaRecord::new("open8", "Open8 RISC", IsaKind::Cpu).elf(&[196]),
    IsaRecord::new("openrisc", "OpenRISC 1000", IsaKind::Cpu)
        .aliases(&["or1k"])
        .bits(32)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[92]),
    IsaRecord::new("pa-risc", "HP PA-RISC", IsaKind::Cpu)
        .aliases(&["hppa"])
        .bits(32)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[15])
        .macho(&[0x0000000b]),
    IsaRecord::new("pcp", "Siemens PCP", IsaKind::Cpu).elf(&[55]),
    IsaRecord::new("pdp10", "Digital PDP-10", IsaKind::Cpu).elf(&[64]),
    IsaRecord::new("pdp11", "DEC PDP-11", IsaKind::Cpu)
        .bits(16)
        .orders(&[ByteOrder::Little])
        .stepped(2, 6, 2)
        .elf(&[65]),
    IsaRecord::new("pdsp", "Sony DSP Processor", IsaKind::Dsp).elf(&[63]),
    IsaRecord::new("pic", "Microchip 8-bit PIC", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Little])
        .elf(&[204]),
    IsaRecord::new("pj", "picoJava", IsaKind::Cpu).elf(&[91]),
    IsaRecord::new("powerpc", "Power ISA (32-bit PowerPC)", IsaKind::Cpu)
        .aliases(&["ppc", "ppc32", "ppcle"])
        .bits(32)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .fixed(4)
        .elf(&[20])
        .pe(&[0x01f0, 0x01f1])
        .macho(&[0x00000012]),
    IsaRecord::new("powerpc64", "Power ISA (64-bit)", IsaKind::Cpu)
        .aliases(&["ppc64", "ppc64le"])
        .bits(64)
        .orders(&[ByteOrder::Big, ByteOrder::Little])
        .stepped(4, 8, 4)
        .elf(&[21])
        .macho(&[0x01000012]),
    IsaRecord::new(
        "powervr",
        "Imagination PowerVR (Rogue and later)",
        IsaKind::Gpu,
    )
    .aliases(&["rogue"])
    .orders(&[ByteOrder::Little]),
    IsaRecord::new("prism", "SiTera Prism", IsaKind::Cpu).elf(&[82]),
    IsaRecord::new("ptx", "NVIDIA PTX", IsaKind::Virtual).aliases(&["nvptx", "nvptx64"]),
    IsaRecord::new("r32c", "Renesas R32C", IsaKind::Cpu).elf(&[162]),
    IsaRecord::new(
        "r600",
        "AMD TeraScale (R600 to Northern Islands)",
        IsaKind::Gpu,
    )
    .aliases(&["terascale"])
    .orders(&[ByteOrder::Little]),
    IsaRecord::new("rce", "Motorola RCE", IsaKind::Cpu).elf(&[39]),
    IsaRecord::new("rh32", "TRW RH-32", IsaKind::Cpu).elf(&[38]),
    IsaRecord::new("riscv128", "RISC-V RV128", IsaKind::Cpu)
        .aliases(&["rv128"])
        .bits(128)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .pe(&[0x5128]),
    IsaRecord::new("riscv32", "RISC-V RV32", IsaKind::Cpu)
        .aliases(&["rv32"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[243])
        .pe(&[0x5032]),
    IsaRecord::new("riscv64", "RISC-V RV64", IsaKind::Cpu)
        .aliases(&["rv64"])
        .bits(64)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[243])
        .pe(&[0x5064]),
    IsaRecord::new("rl78", "Renesas RL78", IsaKind::Cpu)
        .bits(16)
        .orders(&[ByteOrder::Little])
        .elf(&[197]),
    IsaRecord::new("rs08", "Freescale RS08", IsaKind::Cpu).elf(&[132]),
    IsaRecord::new("rx", "Renesas RX", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .variable(1, 8)
        .elf(&[173]),
    IsaRecord::new("s1c17", "Seiko Epson C17", IsaKind::Cpu).elf(&[139]),
    IsaRecord::new("s1c33", "Seiko Epson S1C33 family", IsaKind::Cpu).elf(&[107]),
    IsaRecord::new("s370", "IBM System/370", IsaKind::Cpu).elf(&[9]),
    IsaRecord::new("s390", "IBM ESA/390", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big])
        .stepped(2, 6, 2)
        .elf(&[22]),
    IsaRecord::new("s390x", "IBM z/Architecture", IsaKind::Cpu)
        .aliases(&["systemz"])
        .bits(64)
        .orders(&[ByteOrder::Big])
        .stepped(2, 6, 2)
        .elf(&[22]),
    IsaRecord::new("sass", "NVIDIA SASS (CUDA machine code)", IsaKind::Gpu)
        .aliases(&["cubin"])
        .orders(&[ByteOrder::Little])
        .elf(&[190]),
    IsaRecord::new("score7", "Sunplus S+core7 RISC", IsaKind::Cpu).elf(&[135]),
    IsaRecord::new("sep", "Sharp embedded microprocessor", IsaKind::Cpu).elf(&[108]),
    IsaRecord::new("sh", "Hitachi / Renesas SuperH", IsaKind::Cpu)
        .aliases(&["superh"])
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(2, 4, 2)
        .elf(&[42])
        .pe(&[0x01a2, 0x01a3, 0x01a4, 0x01a6, 0x01a8]),
    IsaRecord::new("sharc", "Analog Devices SHARC family", IsaKind::Dsp)
        .bits(32)
        .elf(&[133]),
    IsaRecord::new("sle9x", "Infineon Tech. SLE9X", IsaKind::Cpu).elf(&[179]),
    IsaRecord::new("sm83", "Sharp SM83 (Game Boy)", IsaKind::Cpu)
        .aliases(&["lr35902", "gbz80"])
        .bits(8)
        .orders(&[ByteOrder::Little])
        .variable(1, 3),
    IsaRecord::new("snp1k", "Trebia SNP 1000", IsaKind::Cpu).elf(&[99]),
    IsaRecord::new("sparc", "SPARC V8", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[2, 18])
        .macho(&[0x0000000e]),
    IsaRecord::new("sparcv9", "SPARC V9", IsaKind::Cpu)
        .aliases(&["sparc64"])
        .bits(64)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[43]),
    IsaRecord::new("spirv", "Khronos SPIR-V", IsaKind::Virtual)
        .aliases(&["spir-v"])
        .orders(&[ByteOrder::Little])
        .stepped(4, 262_140, 4),
    IsaRecord::new("spu", "IBM SPU/SPC", IsaKind::Cpu)
        .bits(128)
        .orders(&[ByteOrder::Big])
        .fixed(4)
        .elf(&[23]),
    IsaRecord::new("st100", "STMicroelectronic ST100 processor", IsaKind::Cpu).elf(&[60]),
    IsaRecord::new("st19", "STMicroelectronics ST19 8 bit mc", IsaKind::Cpu).elf(&[74]),
    IsaRecord::new("st200", "STMicroelectronics ST200", IsaKind::Cpu).elf(&[100]),
    IsaRecord::new("st7", "STmicroelectronics ST7 8 bit mc", IsaKind::Cpu).elf(&[68]),
    IsaRecord::new("st9plus", "STMicroelectronics ST9+ 8/16 mc", IsaKind::Cpu).elf(&[67]),
    IsaRecord::new("starcore", "Motorola Start*Core processor", IsaKind::Dsp).elf(&[58]),
    IsaRecord::new("stm8", "STMicroelectronics STM8", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Big])
        .elf(&[186]),
    IsaRecord::new("stxp7x", "STMicroelectronics STxP7x", IsaKind::Cpu).elf(&[166]),
    IsaRecord::new("svx", "Silicon Graphics SVx", IsaKind::Cpu).elf(&[73]),
    IsaRecord::new("thumb", "Arm T32 (Thumb and Thumb-2)", IsaKind::Cpu)
        .aliases(&["t32"])
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .stepped(2, 4, 2)
        .pe(&[0x01c2, 0x01c4]),
    IsaRecord::new(
        "ti-arp32",
        "Texas Instruments App. Specific RISC",
        IsaKind::Cpu,
    )
    .elf(&[143]),
    IsaRecord::new(
        "ti-pru",
        "Texas Instruments Prog. Realtime Unit",
        IsaKind::Cpu,
    )
    .elf(&[144]),
    IsaRecord::new("tile-gx", "Tilera TILE-Gx", IsaKind::Cpu)
        .bits(64)
        .orders(&[ByteOrder::Little])
        .fixed(8)
        .elf(&[191]),
    IsaRecord::new("tile64", "Tilera TILE64", IsaKind::Cpu).elf(&[187]),
    IsaRecord::new("tilepro", "Tilera TILEPro", IsaKind::Cpu).elf(&[188]),
    IsaRecord::new("tinyj", "Advanced Logic Corp. Tinyj emb.fam", IsaKind::Cpu).elf(&[61]),
    IsaRecord::new(
        "tmm-gpp",
        "Thompson Multimedia General Purpose Proc",
        IsaKind::Cpu,
    )
    .elf(&[96]),
    IsaRecord::new(
        "tms320c2000",
        "Texas Instruments TMS320C2000 DSP",
        IsaKind::Dsp,
    )
    .bits(32)
    .orders(&[ByteOrder::Little])
    .elf(&[141]),
    IsaRecord::new(
        "tms320c55x",
        "Texas Instruments TMS320C55x DSP",
        IsaKind::Dsp,
    )
    .bits(16)
    .orders(&[ByteOrder::Big])
    .elf(&[142]),
    IsaRecord::new("tms320c6000", "Texas Instruments TMS320C6000", IsaKind::Dsp)
        .aliases(&["tms320c64x", "c6x"])
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .fixed(4)
        .elf(&[140]),
    IsaRecord::new("tpc", "Tenor Network TPC", IsaKind::Cpu).elf(&[98]),
    IsaRecord::new("tricore", "Infineon TriCore", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[44]),
    IsaRecord::new("trimedia", "NXP Semi. TriMedia", IsaKind::Cpu).elf(&[163]),
    IsaRecord::new("tsk3000", "Altium TSK3000", IsaKind::Cpu).elf(&[131]),
    IsaRecord::new(
        "unicore",
        "PKU-Unity & MPRC Peking Uni. mc series",
        IsaKind::Cpu,
    )
    .elf(&[110]),
    IsaRecord::new("v800", "NEC V800 series", IsaKind::Cpu).elf(&[36]),
    IsaRecord::new("v850", "NEC v850", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .elf(&[87]),
    IsaRecord::new("valhall", "Arm Mali Valhall", IsaKind::Gpu)
        .orders(&[ByteOrder::Little])
        .fixed(8),
    IsaRecord::new("vax", "DEC VAX", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .variable(1, 56)
        .elf(&[75])
        .macho(&[0x00000001]),
    IsaRecord::new("videocore", "Alphamosaic VideoCore", IsaKind::Gpu).elf(&[95]),
    IsaRecord::new("videocore3", "Broadcom VideoCore III", IsaKind::Gpu).elf(&[137]),
    IsaRecord::new("videocore5", "Broadcom VideoCore V", IsaKind::Gpu).elf(&[198]),
    IsaRecord::new(
        "visium",
        "Controls and Data Services VISIUMcore",
        IsaKind::Cpu,
    )
    .elf(&[221]),
    IsaRecord::new("vpp500", "Fujitsu VPP500", IsaKind::Cpu).elf(&[17]),
    IsaRecord::new("wasm32", "WebAssembly (32-bit memory)", IsaKind::Virtual)
        .aliases(&["wasm"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .unbounded(1, 1),
    IsaRecord::new("wasm64", "WebAssembly (64-bit memory)", IsaKind::Virtual)
        .bits(64)
        .orders(&[ByteOrder::Little])
        .unbounded(1, 1),
    IsaRecord::new("wdc65816", "WDC 65C816", IsaKind::Cpu)
        .aliases(&["65816"])
        .bits(16)
        .orders(&[ByteOrder::Little])
        .variable(1, 4),
    IsaRecord::new("x86", "Intel x86 (IA-32)", IsaKind::Cpu)
        .aliases(&["i386", "i486", "i586", "i686", "ia32"])
        .bits(32)
        .orders(&[ByteOrder::Little])
        .variable(1, 15)
        .elf(&[3])
        .pe(&[0x014c])
        .macho(&[0x00000007]),
    IsaRecord::new("x86-16", "Intel 8086 real mode", IsaKind::Cpu)
        .aliases(&["i8086", "8086"])
        .bits(16)
        .orders(&[ByteOrder::Little])
        .variable(1, 15),
    IsaRecord::new("x86-64", "AMD64 / Intel 64", IsaKind::Cpu)
        .aliases(&["amd64", "x64", "x86_64", "intel64"])
        .bits(64)
        .orders(&[ByteOrder::Little])
        .variable(1, 15)
        .elf(&[62])
        .pe(&[0x8664])
        .macho(&[0x01000007]),
    IsaRecord::new("xcore", "XMOS xCORE", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little])
        .stepped(2, 4, 2)
        .elf(&[203]),
    IsaRecord::new("xgate", "Motorola XGATE", IsaKind::Cpu).elf(&[115]),
    IsaRecord::new("ximo16", "New Japan Radio (NJR) 16-bit DSP", IsaKind::Dsp).elf(&[170]),
    IsaRecord::new("xtensa", "Cadence Tensilica Xtensa", IsaKind::Cpu)
        .bits(32)
        .orders(&[ByteOrder::Little, ByteOrder::Big])
        .variable(2, 3)
        .elf(&[94]),
    IsaRecord::new("z80", "Zilog Z80", IsaKind::Cpu)
        .bits(8)
        .orders(&[ByteOrder::Little])
        .variable(1, 4)
        .elf(&[220]),
    IsaRecord::new("zsp", "LSI Logic 16-bit DSP Processor", IsaKind::Dsp).elf(&[79]),
];
