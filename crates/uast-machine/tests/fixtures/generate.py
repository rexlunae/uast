"""Regenerates the `*.enc` fixtures: LLVM's encodings of the uast-asm clang fixtures.

Run from the repository root with llvm-mc on PATH:
    python3 crates/uast-machine/tests/fixtures/generate.py crates/uast-asm/tests/fixtures crates/uast-machine/tests/fixtures

Each output line is `hex bytes<TAB>llvm text`; lines whose encoding has a fixup are left out.
"""
import re, subprocess, sys, pathlib
src = pathlib.Path(sys.argv[1]); out = pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
TARGETS = [
    ("x86-64", "x86-64.s", ["-triple=x86_64", "-output-asm-variant=1"]),
    ("aarch64", "aarch64.s", ["-triple=aarch64"]),
    ("arm", "arm.s", ["-triple=armv7"]),
    ("thumb", "thumb.s", ["-triple=thumbv7"]),
    ("riscv64", "riscv64.s", ["-triple=riscv64", "-mattr=+m,+a,+f,+d,+c"]),
    ("mips", "mips.s", ["-triple=mips"]),
    ("powerpc64", "powerpc64.s", ["-triple=powerpc64", "-ppc-asm-full-reg-names"]),
    ("s390x", "s390x.s", ["-triple=s390x"]),
    ("sparcv9", "sparcv9.s", ["-triple=sparcv9"]),
    ("m68k", "m68k.s", ["-triple=m68k", "-mcpu=M68040"]),
]
line_re = re.compile(r"^\s+(.*?)\s*(?:#|//|;|!|\||@)\s*encoding: \[(.*)\]")
for name, file, flags in TARGETS:
    r = subprocess.run(["llvm-mc", "-show-encoding", *flags, str(src / file)], capture_output=True, text=True)
    rows = []
    for line in r.stdout.splitlines():
        m = line_re.match(line)
        if not m:
            continue
        parts = m.group(2).split(",")
        if not all(re.fullmatch(r"0x[0-9a-f]{2}", p) for p in parts):
            continue
        text = re.sub(r"\s+", " ", m.group(1).replace("\t", " ")).strip()
        rows.append(" ".join(p[2:] for p in parts) + "\t" + text)
    (out / f"{name}.enc").write_text("".join(row + "\n" for row in rows))
    print(name, len(rows), file=sys.stderr)
