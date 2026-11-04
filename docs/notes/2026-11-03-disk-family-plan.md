# Reading disks: the plan

`uast-disk` (PR #24) landed three dialects — `13` gpt, `14` mbr, `15` iso9660 —
with a shared `Source`, one `DiskError`, and three closed sets typed
(`GptPartitionType`, `Guid`, `MbrPartitionType`). This is the rest of the family,
one issue each, ordered so that every step is testable against a real artifact.

Generators available on this box: `qemu-img` (qcow2, vpc, vhdx, vdi, vmdk),
`mkfs.ext4`/`mke2fs`, `mkfs.vfat`, `mksquashfs`, `xorriso`. Real artifacts already
present: two GPT disks, three boot sectors, two ISO 9660 images.

## What each format adds that the model has never carried

Every earlier dialect had one representation per fact. These do not, and that is
the interesting part of the work rather than an obstacle to it:

| Format | The new fact | Why the current model cannot say it |
|---|---|---|
| qcow2 | a region **not in the file** | `begin`/`end` assume the bytes are present; a sparse cluster reads as zeros |
| qcow2, squashfs | a region **compressed** | compression is a family of whole files here, never a property of a region |
| qcow2, VMDK | a region that resolves **through another file** | a shard set nests; a backing chain *inherits* at the same addresses |
| VHD, VHDX | the format **repeats** a fact | GPT and ISO already keep claim-and-verdict; these add a footer and a log |
| qcow2, VHDX | **state history** | nothing here has versions |
| ext4, FAT | the namespace **is** the structure | the tree currently stops at descriptors; here a file is a walk |

## The shape every issue takes

1. a node vocabulary in `uast-core` (one enum per dialect, ids `0x01…`, `name()`,
   `from_name()`, `node_type()`, `from_type()`, round-trip tests);
2. a struct per structure in `uast-disk` (one definition per file), with a
   `read` that takes `R: Read + Seek` through `Source`, and a `to_uast`;
3. the closed sets as types, `Other(…)` for the tail, never a bare integer;
4. addresses in attributes, spans empty — there is no text in a disk;
5. a test against a generated artifact, and an ignored test against whatever real
   artifact exists, because field widths and padding only fail on real bytes.

## Order

1. #26 `16` qcow2 — the richest, and the one that needs a new *addressing* idea.
2. #27 A signature at the end of a file — prerequisite for VHD, and `of_magic`
   structurally cannot see one today.
3. #28 `17` VHD, #29 `18` VHDX, #30 `19` VDI, #31 `20` VMDK.
4. #32 `21` squashfs.
5. #33 `22` ext4, #34 `23` FAT12/16/32 — the first real filesystems.
6. #35 Walking a whole filesystem and projecting it into `Archive`.
7. #36 The two survey gaps left over from the checkpoints — not disk work, and
   still open: safetensors shard sets, and the tokenizer stated twice.

Each format issue carries the same definition of done: node vocabulary in
`uast-core` with round-trip tests, a reader through `Source`, closed sets as types
with `Other(…)`, addresses in attributes, a test against a generated artifact, an
ignored test against a real one, and `cargo fmt`/`clippy -D warnings`/`test` green.

