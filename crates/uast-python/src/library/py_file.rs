use crate::library::file_mode::FileMode;
use crate::library::unread::Unread;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An open file. A file read whole when opened, and again when the program
/// has written it some other way since; what is written to one goes to the
/// environment as it is written, so nothing is lost if the program never
/// closes it.
pub(crate) struct PyFile {
    pub path: String,
    /// The mode it was opened in. A binary file's text left to read holds
    /// one character per byte.
    pub mode: FileMode,
    /// What is left to read.
    pub buffer: RefCell<Unread>,
    pub closed: RefCell<bool>,
    /// Standard output (1) or error (2), which write straight through.
    pub stream: Option<u8>,
    /// Which file this open made (mode `x`), as device and inode, where
    /// that is known. A file made by this open is written only while it is
    /// still the file at its path, never through a link or another file
    /// put there since.
    pub made: Option<(u64, u64)>,
    /// How a text file's lines end (`open(newline=)`, and
    /// `reconfigure(newline=)` after it). Its text is held as the file has
    /// it, and is given these endings as it is read and written. A binary
    /// file's lines end at `\n` and nothing in them is changed.
    pub endings: Cell<crate::library::line_endings::LineEndings>,
    /// The error handling a text stream was given (`reconfigure(errors=)`),
    /// over the one it starts with.
    pub errors: RefCell<Option<Rc<str>>>,
    /// The binary stream under a standard text stream (`buffer`), made
    /// once so every access, and `detach`, gives the same one.
    pub under: RefCell<Option<uast_eval::Value>>,
    /// What a text file's text is read and written in, and its name as
    /// the program gave it (`encoding`); `reconfigure` changes both.
    pub encoding: Cell<crate::library::encoding::Encoding>,
    pub encoding_name: RefCell<Rc<str>>,
    /// The error decoding a text file's contents raised, raised again by
    /// each read rather than by `open`, as CPython raises it.
    pub undecodable: RefCell<Option<uast_eval::Exception>>,
    /// A text file's contents as read, kept until a read takes from them,
    /// so that `reconfigure` before then decodes them again its way.
    pub contents: RefCell<Option<Rc<[u8]>>>,
    /// Everything a file opened to read holds, as `buffer` held it before
    /// any read, so that `seek` can go back to any place in it; none for a
    /// stream or pipe, which cannot be gone back over. A write at the end
    /// of a file open to update adds to it where it is.
    pub whole: RefCell<Option<Rc<String>>>,
    /// How far past the end of `whole` a seek put the place reached, in
    /// bytes: reads there give nothing, and `tell` counts them.
    pub beyond: Cell<u64>,
    /// Whether a text file's decoded text encodes back to exactly the
    /// bytes it was read from, so that byte counts of the text are places
    /// in the file; not so when decoding replaced or dropped bytes.
    pub exact: Cell<bool>,
    /// How many of the file's bytes come before `whole`: none, but for a
    /// file reconfigured at a place, whose text from there is decoded on
    /// its own.
    pub origin: Cell<u64>,
    /// Whether a text file's bytes, as last read or written, begin with
    /// the byte-order mark of its encoding: a file that holds only a mark
    /// has one, though it has no text.
    pub marked: Cell<bool>,
    /// Whether a read or write has gone past a text file's byte-order
    /// mark since it was opened or sought to its start: its place is then
    /// after the mark, even with no text before it.
    pub past_mark: Cell<bool>,
    /// How many bytes the file held as this handle last knew all of it:
    /// when it was opened and read, or when the handle last wrote all of
    /// it, with what it has added at its end since. It is where a write
    /// at the end goes. None when the handle's text is not the file's
    /// bytes from its start: text that did not decode exactly, or that
    /// was read again in another encoding.
    pub end: Cell<Option<u64>>,
    /// How many bytes into its file a handle open only to write has got
    /// (`tell`): past what it has written to a file it emptied or made,
    /// or, opened to append, at the end of the file as it was when the
    /// handle was opened or last wrote, where its writes go.
    pub written: Cell<u64>,
    /// The line endings met in what was read of a text file
    /// (`newlines`), and how far it has been decoded to read that.
    pub met: Cell<crate::library::endings_met::EndingsMet>,
    /// Where the file is: the path it is read and written by, and what it
    /// is known by for telling when the program writes it some other way
    /// than through this handle. None for a stream or a pipe, which is no
    /// file.
    pub place: Option<crate::library::file_place::FilePlace>,
    /// How often the file had been written
    /// ([`FileChanges::of`](crate::library::file_changes::FileChanges::of))
    /// when this handle last held what the file holds.
    pub seen: Cell<u64>,
}
