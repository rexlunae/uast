## What exists

`uast-disk` with `Source`, `DiskError`, `disk_crc32`. Dialect id `18`.

## What VHDX is

A header region of two 64 KiB headers (A and B, one current and one alternate), a
region table naming where the BAT and the metadata live, a metadata region holding
a small structured table (virtual size, block size, logical sector size), a BAT of
block descriptors, and a log that makes the on-disk state crash-consistent. Blocks
may be unallocated, zeroed, or present.

## Two new things for this repository

- **CRC-32C.** VHDX checksums its headers with the Castagnoli polynomial, not the
  IEEE one `disk_crc32` implements. `disk_crc32` gains `crc32c` beside `crc32`,
  with the published check value (`"123456789"` → `0xE3069283`), and the two are
  documented as different polynomials rather than one being "the" CRC.
- **Two copies of the truth.** A and B headers are alternatives: the reader must
  say *which* it used and whether the other disagrees, rather than silently picking
  one. `Header(sequence, current=true, alternates_agree=true)`.

## Proposed shape

```
Image(virtual_bytes, block_bytes, sector_bytes)
  Header(sequence, file_write_guid, data_write_guid, log_guid, checksum_ok, current)
  Region(name=bat|metadata, offset, bytes, required)
  Block(index, state=present|unallocated|zero, begin, end)
```

Closed sets: `VhdxBlockState`, `VhdxRegion` (bat, metadata, unknown).

## Evidence

`qemu-img create -f vhdx probe.vhdx 64M` (already produced: 8 MiB, magic
`vhdxfile` at offset 0), `qemu-img convert` for populated blocks, and
`qemu-img check` for the state a corrupted header is expected to produce.
