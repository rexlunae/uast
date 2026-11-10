#!/bin/sh
# Regenerates the assembly the data-section tests read, with clang.
set -e
cd "$(dirname "$0")"
for target in x86_64-linux-gnu i386-linux-gnu aarch64-linux-gnu armv7-linux-gnueabi \
    riscv64-linux-gnu riscv32-linux-gnu mips-linux-gnu mips64el-linux-gnuabi64; do
    clang --target="$target" -O1 -S -fno-asynchronous-unwind-tables -fno-pic \
        -o "$target.s" data.c
done
# A thumbv7 target still emits A32 code unless told to emit T32.
clang --target=thumbv7-linux-gnueabi -mthumb -O1 -S -fno-asynchronous-unwind-tables \
    -fno-pic -o thumbv7-linux-gnueabi.s data.c
clang --target=x86_64-linux-gnu -O1 -S -masm=intel -fno-asynchronous-unwind-tables \
    -fno-pic -o x86_64-linux-gnu-intel.s data.c
