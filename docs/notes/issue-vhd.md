## What exists

`uast-disk` has `Source`, `DiskError`, `disk_crc32` and three landed readers.
`DialectId` has ids `13`–`16` in use; VHD takes `17`.

## What VHD is

Two formats under one name. A **fixed** VHD is a raw disk with a 512-byte footer;
a **dynamic** VHD is a 512-byte copy of that footer, a 1 024-byte header
(`cxsparse`), a block allocation table, then blocks — and the same footer again at
the end. Either way the footer is last, so this needs the length-aware signature
from the "signature at the end of a file" issue.

## Proposed shape

```
Image(kind=dynamic|fixed, virtual_bytes, block_bytes, checksum_ok)
  Footer(cookie="conectix", features, creator, data_offset, checksum)
  Header(cookie="cxsparse", table_offset, max_entries, block_bytes)
  Block(index, begin, end, state=allocated|unallocated|zero)
```

Closed sets: `VhdKind` (fixed, dynamic, differencing) and `VhdBlockState`
(allocated, unallocated, zero) — an unallocated block reads as zeros, the same new
fact qcow2 carries. The footer's own checksum is another claim-and-verdict pair:
keep `checksum` and `checksum_ok` as two attributes.

Differencing disks have a parent, which is a chain like qcow2's — reuse the `level`
idea rather than inventing a reference.

## Evidence

- `qemu-img create -f vpc probe.vhd 64M` (dynamic) and
  `qemu-img convert -O vpc` for a fixed one; `qemu-img info` for the geometry.
- Note from the probe already on this box: a dynamic VHD begins with `conectix`,
  so the prefix check sees it — which is exactly why the acceptance test for the
  trailer issue uses a *fixed* one.
