## What exists

`uast-disk` has `Source` (seekable, every read checked against the length),
`DiskError`, `disk_crc32`, and the three landed readers. `DialectId::QCOW2` (`16`)
and `Qcow2Node` (`Image`, `Header`, `Region`, `Cluster`) are already reserved, and
`FileFormat::Qcow2` already detects the magic `QFI\xfb`.

## What qcow2 adds that nothing here can say

- **A region that is not in the file.** An unallocated cluster reads as zeros; the
  model's `begin`/`end` assume bytes are present.
- **A region compressed.** A compressed cluster holds a zlib stream, so its length
  in the file is not its length on the disk.
- **A region that resolves through another file.** A backing file supplies the
  clusters this image never wrote — at the *same* virtual addresses, so the chain
  inherits rather than nests.

## Proposed shape

```
Image(version, cluster_bits, virtual_bytes, backing="base.qcow2")
  Header(magic, l1_offset, l1_entries, refcount_offset, snapshots, features)
  Region(virtual_lba, entries=512, table_offset)          ← one level-1 entry
    Cluster(virtual_lba, state=host, begin, end)           ← present in this file
    Cluster(virtual_lba, state=zero)                       ← sparse, reads as zeros
    Cluster(virtual_lba, state=compressed, bytes, method)  ← a stream, not a range
    Cluster(virtual_lba, state=inherited, level=1)         ← lives in the backing file
```

`level` is an integer into the ordered chain (which is the containment order), so
"where do these bytes come from" needs no `NodeRef` — the same resolution as the
sharded-GGUF set, for the same reason.

`ClusterState` and `CompressionMethod` are the two new closed sets, with `Other`.

## Evidence

- `qemu-img create -f qcow2 probe.qcow2 64M` for the header and an empty mapping;
  `qemu-img convert -O qcow2` from a raw file with known content for real clusters;
  a compressed cluster via `qemu-img convert -c`; a backing chain via
  `qemu-img create -f qcow2 -b base.qcow2 child.qcow2`.
- Cross-check the header against `qemu-img info --output=json`.
- Acceptance: every `Cluster` with a host offset resolves to the byte pattern
  written; a sparse cluster is reported `zero`, not as a range; the chain reports
  `level=1` for the ranges the child never wrote; a corrupted L1 offset is refused
  by `Source`'s bounds rather than read.
