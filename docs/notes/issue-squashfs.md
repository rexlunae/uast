## What exists

`uast-disk` with `Source`, `DiskError`. Dialect id `22` (`19`–`21` went to the tokenizer, VDI and VMDK). `mksquashfs` is installed.

## What squashfs is

A superblock (`hsqs`), a compression vocabulary, a table of compressed **metadata
blocks** (inode table and directory table), an inode table, a fragment table for
small tails, and a lookup/id table. Everything except the superblock is compressed,
so this is the first format where *reading the structure itself* means
decompressing.

## What it adds

- **Compression as a typed vocabulary.** `CompressionMethod` (gzip, lzo, lz4, xz,
  zstd, `Other(u16)`) with `name()`, plus the flags word (uncompressed inodes,
  fragments, always-fragments) as a bit set rather than raw bits.
- **A structure that must be decompressed before it can be read.** The blocks are
  at offsets the index names; a reader must decompress each before parsing it. The
  decompressors are not in this workspace yet, so the issue should decide: a
  dependency per algorithm, or a reader that reports `Compressed { method }` for
  methods it cannot decode and still gives the *layout*.

## Proposed shape

```
Image(version, compression, block_bytes, flags, inodes, fragments)
  Superblock(magic, inode_count, mkfs_time, block_log, flags)
  Inode(index, kind=file|directory|symlink, bytes, fragment?, blocks[])
  Fragment(index, begin, bytes, size)
```

## Evidence

`mksquashfs <dir> probe.squashfs -comp gzip` and one per other compressor, over a
directory tree with a known file, a nested directory, a symlink and a file smaller
than a block (which is what lands in a fragment). Acceptance: the inode count
matches `unsquashfs -s`, and every inode's block list resolves to a byte range.
