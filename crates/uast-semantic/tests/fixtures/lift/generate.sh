#!/bin/sh
# Regenerates the assembly the lifting tests read, with clang.
set -e
cd "$(dirname "$0")"
for target in x86_64-linux-gnu i386-linux-gnu aarch64-linux-gnu armv7-linux-gnueabi \
    thumbv7-linux-gnueabi riscv64-linux-gnu riscv32-linux-gnu mips-linux-gnu \
    mips64el-linux-gnuabi64; do
    clang --target="$target" -O1 -S -fno-asynchronous-unwind-tables -fno-pic \
        -o "$target.s" lift.c
done
clang --target=x86_64-linux-gnu -O1 -S -masm=intel -fno-asynchronous-unwind-tables \
    -fno-pic -o x86_64-linux-gnu-intel.s lift.c
