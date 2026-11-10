#!/usr/bin/env python3
"""Writes the AMDGPU decoding tables and the corpora that check them.

AMD publishes its instruction sets as machine-readable XML, which this container
cannot fetch, so the tables come from LLVM's disassembler instead: each encoding
family below is a word pattern and the fields that hold its opcode, and every opcode
of every family is put to `llvm-mc --disassemble` to learn the mnemonic LLVM prints
and how many dwords the instruction takes.

Writes:
  ../../src/amdgpu_tables.rs      the families and opcodes, per generation
  amdgpu-<processor>.corpus       random instructions of the known opcodes, then
                                  random dwords, each that LLVM decodes, one per line:
                                  hex dwords, the dwords LLVM read, its mnemonic

Run from this directory with llvm-mc 18 on the path as `llvm-mc-18`.
"""

import concurrent.futures
import random
import re
import subprocess

# A field is (dword, shift, bits).
# A family is a dict:
#   name      the encoding's name
#   mask, value   the first dword matches when dword & mask == value
#   key       the fields whose bits, low field first, make the opcode key
#   dwords    dwords before any literal or extension
#   sources   source fields where 255 may call for a 32-bit literal after the
#             instruction; which of them do is probed for each opcode, since an
#             operand that takes no literal (s_getpc_b64's, v_nop's) leaves it out
#   extensions  values of the first source field that add a dword after the
#               instruction (SDWA, DPP16, DPP8); each opcode is probed with each, as
#               LLVM names the extended form apart
#   clear     fields set to zero when probing (a bit that would change the length)
#   nsa       a flag field and the fields that, when it is set, decide the length: an
#             image instruction's non-sequential addresses (NSA) follow it in as many
#             dwords as its opcode, dimension and 16-bit addressing need, so each
#             combination is probed as the variant 0x100 | the fields' bits


def f(dword, shift, bits):
    return (dword, shift, bits)


SALU = [
    dict(name="sop1", mask=0xFF800000, value=0xBE800000, key=[f(0, 8, 8)], dwords=1,
         sources=[f(0, 0, 8)]),
    dict(name="sopc", mask=0xFF800000, value=0xBF000000, key=[f(0, 16, 7)], dwords=1,
         sources=[f(0, 0, 8), f(0, 8, 8)]),
    dict(name="sopp", mask=0xFF800000, value=0xBF800000, key=[f(0, 16, 7)], dwords=1),
    dict(name="sopk", mask=0xF0000000, value=0xB0000000, key=[f(0, 23, 5)], dwords=1),
    dict(name="sop2", mask=0xC0000000, value=0x80000000, key=[f(0, 23, 7)], dwords=1,
         sources=[f(0, 0, 8), f(0, 8, 8)]),
]

GFX9_VOP_EXT = [0xF9, 0xFA]
GFX11_VOP_EXT = [0xFA, 0xE9, 0xEA]


def vop(ext):
    return [
        dict(name="vopc", mask=0xFE000000, value=0x7C000000, key=[f(0, 17, 8)], dwords=1,
             sources=[f(0, 0, 9)], extensions=ext),
        dict(name="vop1", mask=0xFE000000, value=0x7E000000, key=[f(0, 9, 8)], dwords=1,
             sources=[f(0, 0, 9)], extensions=ext),
        dict(name="vop2", mask=0x80000000, value=0x00000000, key=[f(0, 25, 6)], dwords=1,
             sources=[f(0, 0, 9)], extensions=ext),
    ]


VOP3_SOURCES = [f(1, 0, 9), f(1, 9, 9), f(1, 18, 9)]
# A buffer instruction's scalar offset.
SOFFSET = f(1, 24, 8)

GFX9 = SALU + [
    dict(name="smem", mask=0xFC000000, value=0xC0000000, key=[f(0, 18, 8)], dwords=2),
    dict(name="exp", mask=0xFC000000, value=0xC4000000, key=[], dwords=2),
    dict(name="vop3", mask=0xFC000000, value=0xD0000000, key=[f(0, 16, 10)], dwords=2,
         sources=VOP3_SOURCES),
    dict(name="vintrp", mask=0xFC000000, value=0xD4000000, key=[f(0, 16, 2)], dwords=1),
    dict(name="ds", mask=0xFC000000, value=0xD8000000, key=[f(0, 17, 8)], dwords=2),
    dict(name="flat", mask=0xFC000000, value=0xDC000000, key=[f(0, 18, 7), f(0, 14, 2)],
         dwords=2),
    dict(name="mubuf", mask=0xFC000000, value=0xE0000000, key=[f(0, 18, 7)], dwords=2,
         sources=[SOFFSET]),
    dict(name="mtbuf", mask=0xFC000000, value=0xE8000000, key=[f(0, 15, 4)], dwords=2,
         sources=[SOFFSET]),
    dict(name="mimg", mask=0xFC000000, value=0xF0000000, key=[f(0, 18, 7)], dwords=2),
] + vop(GFX9_VOP_EXT)

GFX11 = SALU + [
    dict(name="smem", mask=0xFC000000, value=0xF4000000, key=[f(0, 18, 8)], dwords=2),
    dict(name="exp", mask=0xFC000000, value=0xF8000000, key=[], dwords=2),
    dict(name="vop3p", mask=0xFF000000, value=0xCC000000, key=[f(0, 16, 7)], dwords=2,
         sources=VOP3_SOURCES, extensions=GFX11_VOP_EXT),
    dict(name="vinterp", mask=0xFF000000, value=0xCD000000, key=[f(0, 16, 7)], dwords=2,
         sources=VOP3_SOURCES),
    dict(name="ldsdir", mask=0xFF000000, value=0xCE000000, key=[f(0, 20, 2)], dwords=1),
    dict(name="vopd", mask=0xFC000000, value=0xC8000000, key=[f(0, 22, 4), f(0, 17, 5)],
         dwords=2, sources=[f(0, 0, 9), f(1, 0, 9)]),
    dict(name="vop3", mask=0xFC000000, value=0xD4000000, key=[f(0, 16, 10)], dwords=2,
         sources=VOP3_SOURCES, extensions=GFX11_VOP_EXT),
    dict(name="ds", mask=0xFC000000, value=0xD8000000, key=[f(0, 18, 8)], dwords=2),
    dict(name="flat", mask=0xFC000000, value=0xDC000000, key=[f(0, 18, 7), f(0, 16, 2)],
         dwords=2),
    dict(name="mubuf", mask=0xFC000000, value=0xE0000000, key=[f(0, 18, 8)], dwords=2,
         sources=[SOFFSET]),
    dict(name="mtbuf", mask=0xFC000000, value=0xE8000000, key=[f(0, 15, 4)], dwords=2,
         sources=[SOFFSET]),
    dict(name="mimg", mask=0xFC000000, value=0xF0000000, key=[f(0, 18, 8)], dwords=2,
         clear=[f(0, 0, 1)], nsa=[f(0, 0, 1), f(0, 2, 3), f(0, 16, 1)]),
] + vop(GFX11_VOP_EXT)

GENERATIONS = [("GFX9", "gfx90a", GFX9), ("GFX11", "gfx1100", GFX11)]



# A dword neither generation decodes, put after an instruction to see where it ends.
MARKER = 0xFFFFFFFF


def disassemble(processor, dwords, first=1):
    """What LLVM makes of `dwords`: (mnemonic, dwords read) for its first instruction,
    or None.

    The dwords LLVM reads are found, not taken from the encoding it prints (which it
    re-encodes, so a literal it folded or an inline constant it widened would change
    it): the first n dwords are given with a marker after them, one dword per line,
    and n is the instruction's length when LLVM prints that one instruction and then
    finds the marker invalid. Lengths are tried from `first`.
    """
    for n in list(range(first, len(dwords) + 1)) + list(range(1, first)):
        lines = [
            ",".join(f"0x{b:02x}" for b in word.to_bytes(4, "little"))
            for word in dwords[:n] + [MARKER]
        ]
        out = subprocess.run(
            ["llvm-mc-18", "--disassemble", "-triple=amdgcn", f"-mcpu={processor}"],
            input="\n".join(lines) + "\n", capture_output=True, text=True,
        )
        warnings = re.findall(r"<stdin>:(\d+):1: warning", out.stderr)
        if not warnings or warnings[0] == "1":
            # The first dword does not decode, or the marker was read as part of it.
            if warnings and warnings[0] == "1":
                return None
            continue
        printed = [line.strip() for line in out.stdout.splitlines()
                   if line.startswith("\t") and not line.strip().startswith(".")]
        if warnings[0] == str(n + 1) and len(printed) == 1:
            return mnemonic(printed[0]), n
    return None


def mnemonic(text):
    if " :: " in text:
        first, second = text.split(" :: ", 1)
        return f"{first.split()[0]} :: {second.split()[0]}"
    return text.split()[0]


def put(dwords, field, value):
    dword, shift, bits = field
    mask = ((1 << bits) - 1) << shift
    dwords[dword] = (dwords[dword] & ~mask) | ((value << shift) & mask)


def get(dwords, field):
    dword, shift, bits = field
    return (dwords[dword] >> shift) & ((1 << bits) - 1)


def key_fields_width(family):
    return sum(bits for _, _, bits in family["key"])


def with_key(family, words, key):
    for field in family["key"]:
        put(words, field, key & ((1 << field[2]) - 1))
        key >>= field[2]


def probe(processor, family, key, settings, rng):
    """The mnemonic and dwords of opcode `key` of `family`, with each (field, value) of
    `settings` set, trying a word of zero fields and then words of random ones, other
    sources kept off the literal and the extensions."""
    sources = family.get("sources", [])
    for attempt in range(8):
        words = [0] * (family["dwords"] + 3)
        if attempt:
            words = [rng.getrandbits(32) for _ in words]
        words[0] = (words[0] & ~family["mask"]) | family["value"]
        with_key(family, words, key)
        for field in sources:
            if attempt == 0 or get(words, field) in SPECIAL:
                put(words, field, 0)
        for field in family.get("clear", []):
            put(words, field, 0)
        for field, value in settings:
            put(words, field, value)
        if (words[0] & family["mask"]) != family["value"]:
            continue
        found = disassemble(processor, words, family["dwords"])
        if found:
            return found + (words,)
    return None


def literal_sources(processor, family, found, skip_first):
    """A mask of the sources of the instruction `found` (its mnemonic, length and
    dwords) where 255 makes LLVM read a literal after it."""
    name, length, words = found
    mask = 0
    for index, field in enumerate(family.get("sources", [])):
        if skip_first and index == 0:
            continue
        probe_words = list(words) + [0x3F800000]
        put(probe_words, field, 255)
        widened = disassemble(processor, probe_words, length + 1)
        if widened and widened[1] == length + 1:
            mask |= 1 << index
    return mask


def variants(family):
    """Each probe an opcode of `family` needs beyond its plain form: (code, settings,
    dwords the variant adds by itself)."""
    out = []
    sources = family.get("sources", [])
    for value in family.get("extensions", []):
        out.append((value, [(sources[0], value)], 1))
    nsa = family.get("nsa")
    if nsa:
        flag, *fields = nsa
        widths = [bits for _, _, bits in fields]
        for bits in range(1 << sum(widths)):
            settings = [(flag, 1)]
            rest = bits
            for field, width in zip(fields, widths):
                settings.append((field, rest & ((1 << width) - 1)))
                rest >>= width
            out.append((0x100 | bits, settings, 0))
    return out


SPECIAL = (255, 0xF9, 0xFA, 0xE9, 0xEA)


def first_family(families, word):
    for family in families:
        if word & family["mask"] == family["value"]:
            return family
    return None


def table(processor, families):
    rng = random.Random(processor)
    jobs = []
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        for family in families:
            for key in range(1 << key_fields_width(family)):
                words = [family["value"], 0]
                with_key(family, words, key)
                # A key whose word another family matches first is not this family's.
                if first_family(families, words[0]) is not family:
                    continue
                for code, settings, adds in [(0, [], 0)] + variants(family):
                    seed = rng.getrandbits(64)
                    jobs.append((family, key, code, adds, pool.submit(
                        probe, processor, family, key, settings, random.Random(seed))))
        found_rows = []
        for family, key, code, adds, job in jobs:
            found = job.result()
            if found:
                name, length, _ = found
                extra = length - family["dwords"] - adds
                # An opcode with no source (v_nop) reads no extension; the decoder
                # falls back to its plain form.
                if extra < 0:
                    continue
                found_rows.append((family, key, code, name, extra, pool.submit(
                    literal_sources, processor, family, found, code != 0)))
        rows = [(family["name"], key, code, name, extra, mask.result())
                for family, key, code, name, extra, mask in found_rows]
    return rows


def corpus(processor, families, rows, count):
    """Random instructions of the known opcodes, as LLVM reads them."""
    rng = random.Random(processor + "corpus")
    by_family = {}
    for family_name, key, code, _, _, _ in rows:
        if code:
            continue
        by_family.setdefault(family_name, []).append(key)
    named = {family["name"]: family for family in families}
    samples = []
    for _ in range(count):
        family_name = rng.choice(sorted(by_family))
        family = named[family_name]
        words = [rng.getrandbits(32) for _ in range(family["dwords"] + 3)]
        words[0] = (words[0] & ~family["mask"]) | family["value"]
        with_key(family, words, rng.choice(by_family[family_name]))
        sources = family.get("sources", [])
        # Lean sources toward the values that change the length.
        if sources and rng.random() < 0.5:
            special = [255] + list(family.get("extensions", []))
            put(words, rng.choice(sources), rng.choice(special))
        samples.append(words)
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        results = list(pool.map(
            lambda words: disassemble(processor, words, named_first(families, words)),
            samples))
    lines = []
    for words, found in zip(samples, results):
        if found:
            name, length = found
            hex_words = " ".join(f"{word:08x}" for word in words)
            lines.append(f"{hex_words} | {length} | {name}")
    return lines


def named_first(families, words):
    family = first_family(families, words[0])
    return family["dwords"] if family else 1


def random_corpus(processor, count):
    """Dwords drawn at random, not from the tables, as LLVM reads them: what the
    tables miss shows here."""
    rng = random.Random(processor + "random")
    samples = [[rng.getrandbits(32) for _ in range(5)] for _ in range(count)]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        results = list(pool.map(lambda words: disassemble(processor, words), samples))
    return [
        " ".join(f"{word:08x}" for word in words) + f" | {found[1]} | {found[0]}"
        for words, found in zip(samples, results)
        if found
    ]


def rust(generations):
    out = [
        "//! AMDGPU encoding families and opcodes, written by",
        "//! `tests/fixtures/amdgpu.py` from LLVM 18's disassembler. Do not edit.",
        "",
        "use crate::amdgpu_family::AmdgpuFamily;",
        "use crate::amdgpu_field::AmdgpuField as Field;",
        "",
    ]
    for constant, processor, families, rows in generations:
        out.append(f"/// The encoding families of {constant} ({processor}), most specific first.")
        out.append(f"pub(crate) static {constant}_FAMILIES: &[AmdgpuFamily] = &[")
        for family in families:
            def fields(items):
                return "&[" + ", ".join(f"Field::new({d}, {s}, {b})" for d, s, b in items) + "]"
            extensions = "&[" + ", ".join(
                f"{value:#x}" for value in family.get("extensions", [])
            ) + "]"
            out.append("    AmdgpuFamily {")
            out.append(f'        name: "{family["name"]}",')
            out.append(f"        mask: {family['mask']:#010x},")
            out.append(f"        value: {family['value']:#010x},")
            out.append(f"        key: {fields(family['key'])},")
            out.append(f"        dwords: {family['dwords']},")
            out.append(f"        sources: {fields(family.get('sources', []))},")
            out.append(f"        extensions: {extensions},")
            out.append(f"        nsa: {fields(family.get('nsa', []))},")
            out.append("    },")
        out.append("];")
        out.append("")
        out.append(f"/// The opcodes of {constant} ({processor}): family, key, variant (0 for the")
        out.append("/// plain form, an extension's value of the first source, or 0x100 | the bits of")
        out.append("/// an image instruction's NSA fields), mnemonic, and the dwords the opcode adds")
        out.append("/// in that form (a literal it always carries, its NSA addresses), and a mask of")
        out.append("/// the family's sources where 255 calls for a literal.")
        out.append(f"pub(crate) static {constant}_OPCODES: &[(&str, u16, u16, &str, u8, u8)] = &[")
        for family_name, key, code, name, extra, mask in sorted(rows):
            out.append(f'    ("{family_name}", {key}, {code:#x}, "{name}", {extra}, {mask:#05b}),')
        out.append("];")
        out.append("")
    return "\n".join(out)


def main():
    generations = []
    for constant, processor, families in GENERATIONS:
        rows = table(processor, families)
        generations.append((constant, processor, families, rows))
        lines = corpus(processor, families, rows, 4000)
        lines += random_corpus(processor, 4000)
        with open(f"amdgpu-{processor}.corpus", "w") as out:
            out.write("\n".join(lines) + "\n")
        print(processor, len(rows), "opcodes,", len(lines), "corpus lines")
    with open("../../src/amdgpu_tables.rs", "w") as out:
        out.write(rust(generations))


if __name__ == "__main__":
    main()
