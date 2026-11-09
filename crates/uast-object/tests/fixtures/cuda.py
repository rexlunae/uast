#!/usr/bin/env python3
"""Writes the CUDA fixtures, sm70.cubin and kernels.fatbin, byte by byte.

No NVIDIA tool is needed: the cubin is a minimal ELF64 for EM_CUDA (190) with two
kernels of Volta SASS, and the fatbin holds that cubin, a PTX text and a compressed
entry, laid out as `cuobjdump` reads them. Run from this directory.
"""

import struct

# Volta words as nvdisasm prints them, low half first.
MOV = (0x00000A0000017A02, 0x000FC40000000F00)  # MOV R1, c[0x0][0x28]
EXIT = (0x000000000000794D, 0x000FEA0003800000)  # EXIT
BRA = (0xFFFFFFF000007947, 0x000FC0000383FFFF)  # BRA to itself
NOP = (0x0000000000007918, 0x000FC00000000000)  # NOP


def words(*instructions):
    return b"".join(struct.pack("<QQ", low, high) for low, high in instructions)


def strings(names):
    table = b"\0"
    offsets = {}
    for name in names:
        offsets[name] = len(table)
        table += name.encode() + b"\0"
    return table, offsets


def cubin():
    kernels = [
        ("_Z3sumPfS_S_", words(MOV, EXIT, BRA, NOP)),
        ("_Z5scalePff", words(MOV, EXIT, BRA)),
    ]
    text_names = [".text." + name for name, _ in kernels]
    shstrtab, shnames = strings([".shstrtab", ".strtab", ".symtab"] + text_names)
    strtab, symnames = strings([name for name, _ in kernels])

    # Symbols: the null one, then each kernel, global functions marked as entries.
    symtab = b"\0" * 24
    for index, (name, code) in enumerate(kernels):
        info = (1 << 4) | 2  # STB_GLOBAL, STT_FUNC
        other = 0x10  # STO_CUDA_ENTRY
        symtab += struct.pack("<IBBHQQ", symnames[name], info, other, 4 + index, 0, len(code))

    body = b""
    placed = []
    for blob, align in [(shstrtab, 1), (strtab, 1), (symtab, 8)] + [
        (code, 128) for _, code in kernels
    ]:
        offset = 64 + len(body)
        padding = (-offset) % align
        body += b"\0" * padding
        placed.append(64 + len(body))
        body += blob
    shoff = 64 + len(body)
    shoff_padding = (-shoff) % 8
    body += b"\0" * shoff_padding
    shoff += shoff_padding

    sections = [struct.pack("<IIQQQQIIQQ", 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)]
    sections.append(
        struct.pack("<IIQQQQIIQQ", shnames[".shstrtab"], 3, 0, 0, placed[0], len(shstrtab), 0, 0, 1, 0)
    )
    sections.append(
        struct.pack("<IIQQQQIIQQ", shnames[".strtab"], 3, 0, 0, placed[1], len(strtab), 0, 0, 1, 0)
    )
    sections.append(
        struct.pack("<IIQQQQIIQQ", shnames[".symtab"], 2, 0, 0, placed[2], len(symtab), 2, 1, 8, 24)
    )
    for index, (name, code) in enumerate(kernels):
        flags = 0x6  # SHF_ALLOC | SHF_EXECINSTR
        sections.append(
            struct.pack(
                "<IIQQQQIIQQ",
                shnames[".text." + name], 1, flags, 0, placed[3 + index], len(code), 0, 1 + index, 128, 0,
            )
        )

    ident = b"\x7fELF" + bytes([2, 1, 1, 51, 7]) + b"\0" * 7  # ELFOSABI_CUDA, ABI version 7
    # EF_CUDA_SM70 | TEXMODE_UNIFIED | 64BIT_ADDRESS | VIRTUAL_SM(SM70)
    flags = 0x00460546
    header = ident + struct.pack(
        "<HHIQQQIHHHHHH", 2, 190, 1, 0, 0, shoff, flags, 64, 56, 0, 64, len(sections), 1
    )
    return header + body + b"".join(sections)


PTX = b"""//
.version 7.0
.target sm_70
.address_size 64

.visible .entry _Z3sumPfS_S_(
\t.param .u64 _Z3sumPfS_S__param_0
)
{
\tret;
}
"""


def entry(kind, payload, arch, flags, compressed_size=0, decompressed_size=0, version=(0, 0)):
    padded = payload + b"\0" * ((-len(payload)) % 8)
    minor, major = version
    header = struct.pack(
        "<HHIQIIHHIIIQQQ",
        kind, 0x0101, 64, len(padded), compressed_size, 0, minor, major, arch, 0, 0, flags, 0,
        decompressed_size,
    )
    return header + padded


def fatbin(cubin_bytes):
    entries = entry(2, cubin_bytes, 70, 0x11)
    entries += entry(1, PTX + b"\0", 70, 0x11, version=(0, 7))
    squeezed = bytes(range(24))
    entries += entry(2, squeezed, 80, 0x2011, compressed_size=len(squeezed), decompressed_size=4096)
    return struct.pack("<IHHQ", 0xBA55ED50, 1, 16, len(entries)) + entries


if __name__ == "__main__":
    code = cubin()
    with open("sm70.cubin", "wb") as out:
        out.write(code)
    with open("kernels.fatbin", "wb") as out:
        out.write(fatbin(code))
