## What exists

`uast-disk` with `Source`, `DiskError`. Dialect id `20` (`19` went to the tokenizer).

## What VDI is

A 64-byte comment line, then a header whose magic is `0x7F 0x10 0xDA 0xBE` at
**offset 0x40** — not at offset 0, which is why the format-model note on prefixes
matters here. Then a block map of 32-bit entries pointing at 1 MiB blocks, and for
a dynamic image those blocks may be absent.

## What it adds

- **A signature that is not at offset 0.** `of_magic` already copes (it reads a
  prefix), but the *doc comment* promises "what the file opens with", and this is
  the first format where that sentence is wrong. Fix the sentence in this issue.
- **A comment line before the structure.** The first 64 bytes are text
  (`<<< QEMU VM Virtual Disk Image >>>`); they are not part of the format's
  structure and are worth recording as a `creator` attribute, since they say which
  tool wrote the image.

## Proposed shape

```
Image(version, kind=dynamic|fixed, block_bytes, virtual_bytes, comment)
  Header(signature, version, offset_blocks, offset_data, geometry, checksum_ok)
  Block(index, state=allocated|unallocated, begin, end)
```

Closed set: `VdiBlockState`; `VdiKind` (dynamic, fixed, undo).

## Evidence

`qemu-img create -f vdi probe.vdi 64M` (already produced: 1 024 bytes, magic at
0x40), `qemu-img convert` for allocated blocks, `qemu-img info` for the geometry.
