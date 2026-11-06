## What exists

`uast-disk` with `Source`, `DiskError`. Dialect id `23` (ids moved up one when the tokenizer took `19`). `mkfs.ext4` and `mke2fs`
are installed. `FileSystemKind::Ext` already names the filesystem in
`EntryMetadata`.

## What ext4 is

A superblock 1 024 bytes into the volume (magic `0xEF53`), a table of block group
descriptors, a block bitmap, an inode bitmap and an inode table per group, inode
records holding either block pointers or an **extent tree**, directories that are
either linear records or an **htree** index, and `metadata_csum` checksums over
most of it.

This is the first format where reading one file means **following a tree**: inode →
extent tree → block map → data. Everything before this reads a table.

## What it adds

- **A tree inside a tree.** An extent tree has a depth, interior nodes and leaves;
  its shape is the point, not an implementation detail. `ExtentNode` must be able to
  say "depth 2, three interior nodes, 41 leaves" because that *is* the file's layout.
- **Redundancy again, with a name.** `metadata_csum` is a CRC-32C over the
  superblock, the group descriptors, the inode and the extent blocks — the
  claim-and-verdict pair, at four levels.
- **A feature set.** `FeatureCompat`, `FeatureIncompat`, `FeatureRoCompat` are three
  closed sets of bits (`extents`, `64bit`, `metadata_csum`, `flex_bg`, …), with
  `Other(u32)` for bits newer than this table.

## Proposed shape

```
Volume(uuid, block_bytes, inodes, blocks, features)
  Superblock(revision, mount_count, state, checksum_ok, log_block)
  Group(index, inode_table, free_blocks, free_inodes, checksum_ok)
  Inode(number, kind, mode, size, links, blocks[])
  Extent(depth, logical, physical, length, initialised)
```

## Evidence

`mke2fs -t ext4 -d <dir> probe.img 64M` builds an image with a known tree;
`dumpe2fs -h` and `debugfs -R "stat /file"` give the values to assert against;
`e2fsck -fn` gives the verdict on a corrupted image. Acceptance: the superblock
matches `dumpe2fs`, an inode's extent list resolves to the bytes written, and a
flipped inode checksum is reported rather than believed.
