## Problem

The ISO 9660 reader in `uast-disk` reads the volume descriptors and **one**
directory: the root. A disc's contents are a tree, and today a caller learns the
volume's name and the root's entries and nothing else. `Iso9660Image::read_directory`
exists, so the walk is possible — but nothing does it, and nothing turns a disc into
the type this repository already has for a namespace:

- `Archive` holds `Directory` and `FileEntry` children.
- `FileEntry` already holds `metadata` (`EntryMetadata`, which carries
  `file_system: Option<FileSystemKind>`) and `content` (`FileContent::Text(Uast)` or
  `Binary`).

So the gap is not a new type. It is a *projection*: a filesystem tree becomes an
`Archive`, and a file's content becomes a `Uast` when it is text.

## Proposed shape

```rust
impl Iso9660Image {
    /// Every entry, depth first, with the path that found it.
    pub fn walk(&self, reader: impl Read + Seek) -> Result<Vec<IsoEntryPath>, DiskError>;
}

/// A dialect tree and the namespace it implies, from one image.
pub fn archive(image: &Iso9660Image, walk: &[IsoEntryPath]) -> Archive;
```

`walk` needs a depth cap and a visited-extent set, because a directory record may
name an extent that contains itself; a walk that trusts the image walks forever.

## What this settles for the rest of the family

- Which node carries a path: the `Entry` node as an attribute, or the nesting?
  Proposed: nesting, because a path is the walk that found it — and a `path`
  attribute would be a second representation of the same fact.
- Whether text content is parsed into a `Uast`: proposed yes, through the existing
  text dialect, and the file records which dialect answered.
- Whether `EntryMetadata.file_system` is filled: proposed yes, `FileSystemKind::Iso9660`
  is not in the enum — that is a small addition this issue owns.

## Acceptance

- A disc with a nested directory walks to the leaf, and the walk visits each extent
  once even when two records name it.
- `archive()` produces `Directory` children in path order with `file_system` set.
- A directory record pointing at `..` or at its own extent terminates rather than
  looping.
