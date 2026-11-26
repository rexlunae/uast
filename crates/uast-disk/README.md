# uast-disk

Disks rather than files: the partition tables that declare a disk's layout,
the filesystems an image carries, and the image formats that map a virtual disk
onto a file. Each format is read into typed structs (one per structure the
format defines) and from there into a UAST spine tree under a root that names
its dialect.

There is no text in a disk, so every node carries an empty span and every fact
is an attribute: addresses, lengths, types, flags. Where a format states a
claim about itself and a way to check it (a checksum, a number written twice,
a redundant copy of a table), the reader keeps the claim and the verdict side
by side rather than silently trusting either. Where a format sets a feature
that changes what its structures mean and this reader does not interpret it,
the image is refused with `DiskError::Unsupported` rather than described with
offsets that would be wrong.

Every reader takes any `R: Read + Seek`, asks the image's length first, and
checks every read against it; a declared count or table past a fixed bound is
`DiskError::Oversized` before anything is allocated. The node vocabularies
(`GptNode`, `MbrNode`, `Iso9660Node`, `Qcow2Node`, `VhdNode`, `VhdxNode`,
`VdiNode`, `VmdkNode`, `SquashfsNode`, `Ext4Node`, `FatNode`, dialect ids 13
to 18 and 20 to 24) live in [uast-core](https://crates.io/crates/uast-core),
and the filesystems also project into its `Archive` type.

## Coverage

Partition tables:

- **GPT** (`GptTable`): the header at LBA 1 and its entry array, partition
  types by GUID (EFI system, BIOS boot, Microsoft, Linux, Apple, FreeBSD, ZFS,
  or `Other(Guid)`), names and attributes. The header's and the array's CRC-32
  are each checked and kept as `header_intact` and `entries_intact`. The
  backup header's location is recorded but not read.
- **MBR** (`MbrRecord`): the disk id and the four primary records, with their
  type byte as `MbrPartitionType` and whether one is the GPT protective entry.
  The `0x55AA` signature is required. Cylinder-head-sector addresses are not
  modelled, and logical partitions inside an extended partition are not
  followed.

Filesystems (each read from a volume's own bytes, not a whole disk; a partition
table gives the offset):

- **ISO 9660** (`Iso9660Image`): the volume descriptors from sector 16, the
  primary volume's directories, and a walk of the tree that reads each
  directory extent once, so a cycle ends. Every number the format writes
  twice (little- and big-endian) must agree, or the image is refused. Joliet
  and Rock Ridge names are not interpreted.
- **squashfs 4** (`SquashfsImage`): the superblock, then the inode, directory,
  fragment and id tables. Deflate (`gzip`) is decoded through `miniz_oxide`;
  an image written with another compressor reads to its superblock and says
  `decoded = false`, and tables stored uncompressed read whatever the
  compressor. Data blocks are located (and marked compressed or sparse) in the
  tree, and `read_file` decompresses them.
- **ext2, ext3 and ext4** (`Ext4Volume`): the superblock, group descriptors,
  and every inode a walk from the root reaches. Extent trees are kept as their
  `ExtentIndex` and `Extent` nodes, and ext2/ext3 block maps are read into the
  same extents; an inode's `layout` says which of five ways (extents, blocks,
  inline, fast symlink, none) it maps its data. With `metadata_csum`, the
  CRC-32C of the superblock, each group descriptor, each inode and each extent
  block is checked. A volume that sets an incompat feature outside the set
  this reader interprets is refused, and so are an inline directory that
  continues into extended attributes and a read of a file whose data is
  inline.
- **FAT12, FAT16 and FAT32** (`FatVolume`): the boot sector, the allocation
  table and the directory tree. The width follows from the cluster count as
  the format defines it, with the boot sector's type string kept as a claim
  (`fs_type_ok`); the table's copies are compared (`fats_agree`). Each entry
  keeps its chain as runs of consecutive clusters with a `chain_ok` verdict,
  and its 8.3 name beside its long name, with `long_name_ok` checking the long
  name's checksum of the short one. exFAT is refused.

The four filesystems have `lookup(path)`, `read_file` and `archive`, which
builds a `uast_core::Archive` of the namespace: text files as text, others as
bytes, with the metadata the filesystem records (Unix permissions, owners and
times on ext and squashfs). An archive refuses a file over 16 MiB or a volume
over 256 MiB of files rather than loading it.

Virtual disk images:

- **qcow2 versions 2 and 3** (`Qcow2Image`): the header (backing file name,
  snapshot count, feature bits, zlib or zstd compression) and both levels of the
  mapping, with each cluster's state: stored in this file, compressed in it
  (where its stream begins; the table does not say where it ends), explicitly
  zero, or left to the backing chain. `read_cluster` returns an uncompressed
  cluster's bytes. External data files and extended L2 entries are refused.
- **VHD** (`VhdImage`): the 512-byte footer at the end of the file, with its
  checksum checked and kept; fixed, dynamic and differencing kinds; a dynamic
  image's header, block allocation table and per-block sector bitmaps.
  `read_block` and `read_bytes` read the virtual disk; a differencing image's
  parent data is refused rather than returned as zeros.
- **VHDX** (`VhdxImage`): both headers with their sequence numbers and CRC-32C,
  which one is current, both region tables, the metadata (disk and block
  sizes) and the block allocation table's six block states. A required region
  of an unknown kind, a log that would have to be replayed (an interrupted
  write) and a differencing image are refused.
- **VDI version 1** (`VdiImage`): the creator line, the header and the block
  map, which puts blocks stored in write order back in disk order; dynamic,
  fixed, undo and differencing kinds; never-written and discarded blocks told
  apart; the header's allocated-block count checked (`allocated_ok`).
  Per-block metadata is refused.
- **VMDK** (`VmdkImage`): a text descriptor (create type, extents, the
  `ddb.*` keys) or a hosted sparse extent (`KDMV`) with its embedded
  descriptor, grain directory and grain tables. The redundant grain tables
  (`redundant_ok`) and the capacity stated twice (`capacity_ok`) are checked.
  One file is read at a time: following a descriptor's extent files is the
  caller's step, and reading a compressed grain is refused.

## Usage

```toml
[dependencies]
uast-disk = "0.1"
uast-core = "0.1"
```

A master boot record, built in memory:

```rust
use uast_core::{DialectId, LanguageBearing, Uast};
use uast_disk::{MbrPartitionType, MbrRecord};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut sector = [0u8; 512];
let record = &mut sector[446..462];
record[0] = 0x80; // bootable
record[4] = 0x83; // a Linux filesystem
record[8..12].copy_from_slice(&2048u32.to_le_bytes());
record[12..16].copy_from_slice(&204_800u32.to_le_bytes());
sector[510..].copy_from_slice(&[0x55, 0xAA]);

let mbr = MbrRecord::from_sector(&sector)?;
let partition = mbr.partitions[0];
assert_eq!(partition.partition_type, MbrPartitionType::LinuxFilesystem);
assert_eq!(partition.bytes(512), 100 << 20);
assert!(!mbr.carries_gpt());

let Uast::Tree(tree) = mbr.to_uast()? else { unreachable!() };
assert_eq!(tree.grammar()?, Some(DialectId::MBR));
# Ok(())
# }
```

A filesystem image, walked into an archive:

```rust,no_run
use std::fs::File;
use uast_disk::FatVolume;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let image = File::open("efi-partition.img")?;
let volume = FatVolume::read(&image)?;
println!("{} with {} free clusters", volume.kind.name(), volume.free_clusters);
assert_eq!(volume.fats_agree, Some(true));

let archive = volume.archive(&image)?;
assert!(archive.entry("EFI/BOOT").is_some());
# Ok(())
# }
```

## Through `uast-grammar`

The `disk` feature of [uast-grammar](https://crates.io/crates/uast-grammar) is
on by default and re-exports every public type of this crate at the root
(`uast_grammar::GptTable`, `uast_grammar::Ext4Volume`,
`uast_grammar::Qcow2Image`, `uast_grammar::DiskError`, and so on). The node
vocabularies come from `uast-core`; the facade re-exports all of them except
`VhdxNode`, which is reached as `uast_core::VhdxNode`.

## License

MIT. See [LICENSE](LICENSE).
