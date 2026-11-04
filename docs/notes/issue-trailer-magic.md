## Problem

`FileFormat::of_magic(bytes)` is given a prefix and nothing else, so it can only
recognise a format by what the format writes at the *start*. VHD writes its footer
(`conectix`) as the **last 512 bytes** of the file; a fixed VHD has no other copy.
A prefix sniffer structurally cannot identify one.

This also constrains what the doc comment can promise: the new disk formats already
state how much of a prefix they need (a GUID header is at byte 512, a disc's first
descriptor at 32 768), and the honest next step is a signature that says *which end*
it lives at.

## Proposed shape

```rust
pub enum Signature {
    Head(&'static [u8]),
    Tail(&'static [u8]),
    HeadAndTail { head: &'static [u8], tail: &'static [u8] },
}

impl FileFormat {
    /// The signature the format writes, if it has one.
    pub fn signature(&self) -> Option<Signature>;
    /// The format this head and tail name.
    pub fn of_signature(head: &[u8], tail: &[u8]) -> Option<Self>;
    /// A prefix-only form kept for callers that hold no tail.
    pub fn of_magic(bytes: &[u8]) -> Option<Self>;  // delegates with an empty tail
}
```

`of_magic` stays as the prefix form so nothing breaks; the new entry point takes
both ends, and VHD registers `HeadAndTail { head: b"conectix", tail: b"conectix" }`
because a dynamic VHD carries a copy at each end while a fixed one carries only the
tail.

## Acceptance

- A fixed VHD is identified by `of_signature(head, tail)` and *not* by `of_magic`.
- A dynamic VHD is identified by both.
- A file with `conectix` in neither place is claimed by neither — including one
  that merely mentions it in the middle.
- The doc comment on `of_magic` states that it is a prefix check and points at the
  length-aware form.
