#!/bin/sh
# Rebuilds the object-file fixtures from sum.c with clang and LLVM's tools.
# Run from this directory.
set -e
CC="clang -Os -fno-asynchronous-unwind-tables -fno-ident"
$CC --target=x86_64-linux-gnu -c sum.c -o x86_64-elf.o
$CC --target=x86_64-linux-gnu -fuse-ld=lld -nostdlib -static -Wl,-e,sum -Wl,--build-id=none sum.c -o x86_64-elf.exe
$CC --target=aarch64-linux-gnu -c sum.c -o aarch64-elf.o
$CC --target=armv7-linux-gnueabihf -c sum.c -o armv7-elf.o
$CC --target=mips-linux-gnu -c sum.c -o mips-elf.o
$CC --target=powerpc64-linux-gnu -c sum.c -o powerpc64-elf.o
$CC --target=riscv64-linux-gnu -c sum.c -o riscv64-elf.o
# GCC records the x86-64 level the code needs in a GNU property note.
gcc -Os -march=x86-64-v3 -mneeded -fno-asynchronous-unwind-tables -fno-ident -c sum.c -o x86_64-v3-elf.o
# An executable stripped of its section table keeps the note only in its segment.
gcc -Os -march=x86-64-v3 -mneeded -fno-asynchronous-unwind-tables -fno-ident -nostdlib -static \
  -Wl,-e,sum sum.c -o x86_64-v3-nosections.exe
llvm-objcopy-18 --strip-sections x86_64-v3-nosections.exe
$CC --target=x86_64-pc-windows-msvc -c sum.c -o x86_64-coff.obj
$CC --target=x86_64-pc-windows-msvc -fuse-ld=lld -nostdlib -Wl,/entry:sum,/subsystem:console sum.c -o x86_64-pe.exe
$CC --target=arm64-apple-macos11 -c sum.c -o arm64-macho.o
$CC --target=x86_64-apple-macos11 -c sum.c -o x86_64-macho.o
# Embedded targets read through the yaxpeax decoders, each with LLVM's listing to
# check instruction boundaries against.
for target in avr msp430 hexagon; do
  $CC --target=$target -c sum.c -o $target-elf.o
  llvm-objdump-18 -d $target-elf.o > $target-elf.objdump
done
llvm-lipo-18 -create arm64-macho.o x86_64-macho.o -output universal-macho.o
llvm-ar rcs libsum.a x86_64-elf.o aarch64-elf.o
rm -f *.lib
$CC --target=x86_64-linux-gnu -fPIC -shared -nostdlib -fuse-ld=lld -Wl,--build-id=none greet.c -o libgreet.so
llvm-strip libgreet.so
# AMDGPU code objects, and the assembly-reader fixtures made from the same kernels.
for gpu in gfx90a gfx1100; do
  clang --target=amdgcn-amd-amdhsa -mcpu=$gpu -O2 -nogpulib -c amdgpu.c -o amdgcn-$gpu.o
done
clang --target=amdgcn-amd-amdhsa -mcpu=gfx90a -O2 -nogpulib -S amdgpu.c -o ../../../uast-asm/tests/fixtures/amdgcn.s
cp amdgcn-gfx1100.o kernels.o
llvm-objdump-18 -d kernels.o > ../../../uast-asm/tests/fixtures/amdgcn-objdump.s
rm kernels.o
