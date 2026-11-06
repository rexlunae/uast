## What exists

`uast-disk` with `Source`, `DiskError`. Dialect id `24` (ids moved up one when the tokenizer took `19`). `mkfs.vfat` is installed.
`FileSystemKind::Fat` and `Exfat` already name the filesystem in
`EntryMetadata`.

## What FAT is

A boot parameter block (jump, OEM name, bytes per sector, sectors per cluster,
reserved sectors, FAT count, root entry count, total sectors, and for FAT32 the
root cluster and the FSInfo sector), a FAT table whose entries chain clusters, a
fixed root directory (FAT12/16) or a root cluster (FAT32), and 8.3 directory
records with optional long-file-name entries.

It is the cheapest real filesystem, and deliberately so: that makes it the right
first **namespace**, where a file is a chain rather than a tree.

## What it adds

- **A chain, not an address.** A file's data is a linked list of clusters ending in
  an end-of-chain marker; `Cluster(chain_index, begin, end)` says it, and the chain
  order is the containment order. A file with three fragments is three nodes, which
  is the fact a single "file occupies bytes X..Y" cannot carry.
- **A namespace with two names per entry.** An 8.3 name and an optional long name
  are the same fact twice on purpose; the tree should keep both and say they agree,
  rather than choosing one.
- **A closed set of attribute bits.** The directory record's attribute byte (read
  only, hidden, system, volume label, directory, archive) is a bit set with
  meanings from a table someone else owns.

## Proposed shape

```
Volume(kind=fat12|fat16|fat32, bytes_per_sector, sectors_per_cluster, cluster_count)
  BootSector(oem, serial, volume_label, fs_type, fat_offset, root_cluster)
  Entry(path, short_name, long_name, attributes, bytes, first_cluster)
    Cluster(chain_index, begin, end)
```

## Evidence

`mkfs.vfat -F 32 probe.img` then `mcopy`/`mmd` (mtools) or a loopback mount to
create a fragmented file; `fsck.vfat -n` for the verdict on a corrupted chain.
Acceptance: the geometry matches `fsck.vfat -v`, a fragmented file's chain lists
its clusters in order, and a FAT loop is refused as a cycle rather than walked
forever.
