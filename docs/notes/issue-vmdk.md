## What exists

`uast-disk` with `Source`, `DiskError`. Dialect id `21` (`19` went to the tokenizer, `20` to VDI).

## What VMDK is

Three shapes in one family. A **descriptor** VMDK is a small *text* file of
`key = "value"` lines naming its extents; a **monolithicSparse** VMDK is a binary
file (magic `KDMV`) with a grain directory, grain tables and a footer. A disk is
usually the pair, and the descriptor is what says which extent files exist.

## What it adds

- **A text structure inside the disk family.** The descriptor is not a binary
  header: it is a key–value format, which makes it the first member of this family
  whose facts live in *text*. Either it gets its own small dialect (a leaf per
  line, a `Member`-like pair) or the reader parses it and emits attributes — worth
  deciding explicitly, because the rest of the family has no text at all.
- **A file that names other files.** The descriptor's `extent description` lines
  point at separate extent files, which is a chain like qcow2's backing file.

## Proposed shape

```
Image(descriptor=true|false, create_type, virtual_bytes, grain_bytes)
  Descriptor(version, encoding, cid, parent_cid, extents)
  Extent(index, kind=SPARSE|FLAT|ZERO, access, sectors, file)
  Grain(index, state=present|unallocated, begin, end)
```

Closed sets: `VmdkExtentKind` (SPARSE, FLAT, ZERO, VMFSSPARSE), `VmdkAccess`
(RW, RDONLY, NOACCESS), `VmdkGrainState`.

## Evidence

`qemu-img create -f vmdk probe.vmdk 64M` writes a monolithicSparse file (the probe
on this box begins `KDMV`); `qemu-img create -f vmdk -o subformat=monolithicFlat`
writes the descriptor pair, which is the shape that exercises the text reader.
