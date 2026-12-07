//! The methods of open files.

use crate::library::builtins::raise;
use crate::library::bytes_methods::{Handler, handler_named};
use crate::library::error_mode::ErrorMode;
use crate::library::exception_class::ExceptionClass;
use crate::library::file_changes::FileChanges;
use crate::library::file_mode::FileMode;
use crate::library::file_opening::FileOpening;
use crate::library::helpers::{Outcome, arg, fail, integer, method, opt, text};
use crate::library::input_refusal::InputRefusal;
use crate::library::line_endings::LineEndings;
use crate::library::modules::os_error;
use crate::library::py_file::PyFile;
use crate::library::python_host::PythonHost;
use crate::library::unread::Unread;
use crate::library::{Environment, InputWanted};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// A file for standard output (1) or error (2).
pub(crate) fn stream(number: u8) -> Value {
    stream_of(number, false)
}

/// Standard input (0), output (1) or error (2), as text or as the bytes
/// under it (`sys.stdout.buffer`).
fn stream_of(number: u8, binary: bool) -> Value {
    Value::Opaque(Rc::new(PyFile {
        path: match number {
            0 => "<stdin>",
            1 => "<stdout>",
            _ => "<stderr>",
        }
        .into(),
        mode: FileMode::stream(
            if number == 0 {
                FileOpening::Read
            } else {
                FileOpening::Write
            },
            binary,
        ),
        buffer: RefCell::default(),
        closed: RefCell::new(false),
        // The bytes under a standard stream are as they come.
        endings: std::cell::Cell::new(if binary {
            LineEndings::Feed
        } else {
            LineEndings::standard()
        }),
        stream: Some(number),
        made: None,
        errors: RefCell::new(None),
        under: RefCell::new(None),
        encoding: std::cell::Cell::new(crate::library::encoding::Encoding::Utf8),
        encoding_name: RefCell::new("utf-8".into()),
        undecodable: RefCell::new(None),
        contents: RefCell::new(None),
        whole: RefCell::new(None),
        beyond: std::cell::Cell::new(0),
        marked: std::cell::Cell::new(false),
        past_mark: std::cell::Cell::new(false),
        end: std::cell::Cell::new(None),
        exact: std::cell::Cell::new(true),
        origin: std::cell::Cell::new(0),
        place: None,
        written: std::cell::Cell::new(0),
        met: std::cell::Cell::default(),
        seen: std::cell::Cell::new(0),
    }))
}

/// The method `name` of the file `value`, bound to it.
pub(crate) fn member(value: &Value, name: &str) -> Option<Value> {
    if name == "name" {
        return value.opaque::<PyFile>().map(|f| Value::str(&f.path));
    }
    if name == "closed" {
        return value
            .opaque::<PyFile>()
            .map(|f| Value::Bool(*f.closed.borrow()));
    }
    // What a text stream says of itself; text is always UTF-8 here.
    let file = value.opaque::<PyFile>()?;
    match name {
        "encoding" if !file.mode.binary() => {
            return Some(Value::Str(file.encoding_name.borrow().clone()));
        }
        "errors" if !file.mode.binary() => {
            if let Some(given) = &*file.errors.borrow() {
                return Some(Value::Str(given.clone()));
            }
            return Some(Value::str(if file.stream == Some(2) {
                "backslashreplace"
            } else {
                "strict"
            }));
        }
        "line_buffering" if !file.mode.binary() => return Some(Value::Bool(false)),
        "newlines" if !file.mode.binary() => return Some(file.endings_met()),
        "mode" => return Some(Value::str(file.mode.reported())),
        // The bytes under a standard stream.
        "buffer" if !file.mode.binary() => return file.stream.map(|n| file.under_stream(n)),
        _ => {}
    }
    let body: fn(&mut Interpreter, &Value, &PyFile, Arguments) -> Outcome = match name {
        "read" => |i, _, f, a| {
            open(i, f)?;
            readable(i, f)?;
            let size = count_asked(i, opt(&a, 0, "size"))?;
            fill(i, f, size.map_or(InputWanted::All, InputWanted::Bytes))?;
            let taken = {
                let mut buffer = f.buffer.borrow_mut();
                match size {
                    Some(n) => {
                        let end = f.endings.get().characters(buffer.as_str(), n);
                        buffer.take(end)
                    }
                    None => buffer.take_all(),
                }
            };
            Ok(f.read_value(taken))
        },
        "readline" => |i, _, f, a| {
            open(i, f)?;
            readable(i, f)?;
            // A text file's line is asked for by a number only.
            if !f.mode.binary() && matches!(a.get(0, "size"), Some(Value::None)) {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    "'NoneType' object cannot be interpreted as an integer",
                ));
            }
            let size = count_asked(i, opt(&a, 0, "size"))?;
            fill(i, f, InputWanted::Line)?;
            Ok(f.read_value(f.next_line_within(size).unwrap_or_default()))
        },
        // A file is its own iterator: each step is its next line, until
        // there is none.
        "__iter__" => |i, r, f, _| {
            open(i, f)?;
            Ok(r.clone())
        },
        "__next__" => |i, _, f, _| {
            open(i, f)?;
            readable(i, f)?;
            fill(i, f, InputWanted::Line)?;
            match f.next_line() {
                Some(line) => Ok(f.read_value(line)),
                None => Err(raise(i, ExceptionClass::StopIteration, vec![])),
            }
        },
        "readlines" => |i, _, f, a| {
            open(i, f)?;
            readable(i, f)?;
            // No more lines are read once those read hold more than
            // `hint` characters; none, or nothing above zero, reads them
            // all.
            let hint = count_asked(i, opt(&a, 0, "hint"))?.filter(|hint| *hint > 0);
            fill(i, f, InputWanted::All)?;
            let mut out = vec![];
            let mut held = 0;
            while let Some(line) = f.next_line() {
                let line = f.read_value(line);
                held += match &line {
                    Value::Str(line) => line.chars().count(),
                    Value::Bytes(line) => line.len(),
                    _ => 0,
                };
                out.push(line);
                if hint.is_some_and(|hint| held > hint) {
                    break;
                }
            }
            Ok(Value::list(out))
        },
        "write" => |i, _, f, a| {
            open(i, f)?;
            let given = arg(i, &a, 0, "s")?;
            let written = as_written(i, f, &given);
            let v = written.as_ref().unwrap_or(&given);
            let (bytes, count) = payload(i, f, v)?;
            put(i, f, v, &bytes)?;
            f.count_again();
            // The count is of what the program wrote, before its line
            // endings were made the file's.
            let count = match written {
                Some(_) => text(i, &given)?.chars().count(),
                None => count,
            };
            Ok(Value::Int(count as i128))
        },
        "writelines" => |i, _, f, a| {
            open(i, f)?;
            let v = arg(i, &a, 0, "lines")?;
            // Each line is a write of its own, so no lines are no write.
            for line in i.elements(&v)? {
                let line = as_written(i, f, &line).unwrap_or(line);
                let (bytes, _) = payload(i, f, &line)?;
                put(i, f, &line, &bytes)?;
                f.count_again();
            }
            Ok(Value::None)
        },
        "truncate" => |i, _, f, a| {
            open(i, f)?;
            let size = match a.get(0, "size") {
                None | Some(Value::None) => None,
                Some(v) => Some(integer(i, &v.clone())?),
            };
            truncate(i, f, size)
        },
        "flush" => |_, _, _, _| Ok(Value::None),
        "close" | "__exit__" => |i, _, f, _| {
            close(i, f)?;
            // `__exit__` returning false lets an exception through.
            Ok(Value::Bool(false))
        },
        "__enter__" => |_, r, _, _| Ok(r.clone()),
        "isatty" => |_, _, _, _| Ok(Value::Bool(false)),
        "readable" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::Bool(f.mode.readable()))
        },
        "writable" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::Bool(f.mode.writing() || updating(f)))
        },
        "tell" => |i, _, f, _| {
            open(i, f)?;
            if f.place.is_some() && f.mode.writing() && !f.mode.update {
                return Ok(Value::Int(i128::from(f.written.get())));
            }
            let (whole, used) = place(i, f)?;
            let here = here(i, f, &whole, used)? as i128;
            Ok(Value::Int(
                i128::from(f.origin.get()) + here + i128::from(f.beyond.get()),
            ))
        },
        "seek" => |i, _, f, a| {
            open(i, f)?;
            let cookie = arg(i, &a, 0, "cookie")?;
            let offset = integer(i, &cookie)?;
            let whence = match opt(&a, 1, "whence") {
                Some(v) => integer(i, &v)?,
                None => 0,
            };
            seek(i, f, offset, whence)
        },
        "seekable" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::Bool(f.stream.is_none()))
        },
        // A standard stream's bytes, taken from under the text stream,
        // which is then done with.
        "detach" => |i, _, f, _| {
            open(i, f)?;
            match f.stream {
                Some(n) if !f.mode.binary() => {
                    f.closed.replace(true);
                    Ok(f.under_stream(n))
                }
                _ => Err(fail(i, ErrorKind::Unsupported, "detach")),
            }
        },
        // A text stream's encoding, error handling and line endings.
        "reconfigure" => |i, _, f, a| {
            // Text written from here on may be in another encoding than
            // the text the handle holds was written in.
            f.end.set(None);
            if f.mode.binary() {
                let class = f.mode.classes()[0];
                return Err(fail(
                    i,
                    ErrorKind::Attribute,
                    format!("'_io.{class}' object has no attribute 'reconfigure'"),
                ));
            }
            // Where a file nothing has been read from stands, in bytes, which
            // its new way of reading keeps, as CPython's does.
            let here = if f.contents.borrow().is_some() {
                // Only a seek moves it, and seeks need exact places.
                let whole = f.whole.borrow().clone();
                let used = whole
                    .as_ref()
                    .map_or(0, |w| w.len() - f.buffer.borrow().len());
                let within = match &whole {
                    Some(whole) if used > 0 => position(i, f, &whole[..used])? as i128,
                    _ => 0,
                };
                i128::from(f.origin.get()) + within + i128::from(f.beyond.get())
            } else {
                0
            };
            if let Some(encoding) = a.keyword("encoding")
                && !matches!(encoding, Value::None)
            {
                let name = text(i, encoding)?;
                let encoding = crate::library::bytes_methods::encoding_named(i, &name)?;
                f.encoding.set(encoding);
                f.encoding_name.replace(name);
            }
            if let Some(errors) = a.keyword("errors")
                && !matches!(errors, Value::None)
            {
                let errors = text(i, errors)?;
                f.errors.replace(Some(errors));
            }
            // The text the handle holds is as the file has it, so its
            // lines end the new way from here on.
            if let Some(newline) = a.keyword("newline") {
                let named = newline_named(i, newline, "reconfigure")?;
                f.endings.set(endings_named(i, named.as_deref())?);
            }
            // A file nothing has been read from is read its new way.
            decode_contents(i, f);
            f.beyond.set(0);
            if here != 0 {
                decode_from(i, f, here);
            }
            // Read another way, the file has met no line endings yet. An
            // encoding or error handling of None asks for no other; line
            // endings of None are the endings any of the three is.
            let given = |name| a.keyword(name).is_some_and(|v| !matches!(v, Value::None));
            if given("encoding") || given("errors") || a.keyword("newline").is_some() {
                f.count_again();
            }
            Ok(Value::None)
        },
        "fileno" => |_, _, f, _| Ok(Value::Int(i128::from(f.stream.unwrap_or(3)))),
        _ => return None,
    };
    Some(method(name, value, move |i, r, a| {
        let Some(f) = r.opaque::<PyFile>() else {
            unreachable!()
        };
        body(i, r, f, a)
    }))
}

impl PyFile {
    /// The path the file is read and written by: where it was opened,
    /// wherever the program has gone since.
    fn reach(&self) -> &str {
        self.place
            .as_ref()
            .map_or(&self.path, |place| place.reach())
    }

    /// The binary stream under standard stream `n`, made the first time.
    fn under_stream(&self, n: u8) -> Value {
        self.under
            .borrow_mut()
            .get_or_insert_with(|| stream_of(n, true))
            .clone()
    }

    /// For standard input: reads from the environment until what is left
    /// to read holds what `wanted` asks for (characters, for text), or the
    /// input ends. Text is read through the binary stream under it
    /// (`sys.stdin.buffer`), so a read through either takes up where the
    /// other stopped. A text read that cannot decode its bytes uses them
    /// up, and gives the exception to raise.
    pub(crate) fn fill_from(
        &self,
        environment: &mut dyn Environment,
        wanted: InputWanted,
    ) -> Result<(), InputRefusal> {
        match self.stream {
            Some(0) if self.mode.binary() => {
                self.fill_bytes(environment, wanted);
                Ok(())
            }
            Some(0) => self.fill_text(environment, wanted, &self.error_mode()),
            _ => Ok(()),
        }
    }

    /// Whether what is left to read already holds what `wanted` asks
    /// for, whatever comes after it: characters as they are read, a
    /// `\r\n` read as `\n` being one and a `\r` that a `\n` may follow
    /// none yet.
    fn holds(&self, wanted: InputWanted) -> bool {
        let buffer = self.buffer.borrow();
        let endings = self.endings.get();
        match wanted {
            InputWanted::Line => endings.holds_line(buffer.as_str()),
            InputWanted::Bytes(n) => endings.held(buffer.as_str()) >= n,
            InputWanted::All => false,
        }
    }

    /// Reads bytes (one character each) until `wanted` is held; whether
    /// the input ended.
    fn fill_bytes(&self, environment: &mut dyn Environment, wanted: InputWanted) -> bool {
        while !self.holds(wanted) {
            let missing = match wanted {
                InputWanted::Bytes(n) => {
                    InputWanted::Bytes(n - self.buffer.borrow().as_str().chars().count())
                }
                other => other,
            };
            let read = environment.input(missing);
            if read.is_empty() {
                return true;
            }
            self.buffer
                .borrow_mut()
                .extend(read.iter().map(|&b| char::from(b)));
        }
        false
    }

    /// Decodes what the binary stream under standard input reads, as
    /// UTF-8, until `wanted` is held. A character cut off at the end of
    /// a read waits under for the rest of it. Line endings are kept as
    /// they are, to be read as the stream ends its lines.
    fn fill_text(
        &self,
        environment: &mut dyn Environment,
        wanted: InputWanted,
        mode: &Handler,
    ) -> Result<(), InputRefusal> {
        let under = self.under_stream(0);
        let Some(raw) = under.opaque::<PyFile>() else {
            return Ok(());
        };
        while !self.holds(wanted) {
            let waiting = raw.buffer.borrow().as_str().chars().count();
            let more = match wanted {
                InputWanted::Bytes(n) => {
                    let held = self.endings.get().held(self.buffer.borrow().as_str());
                    InputWanted::Bytes(waiting + n - held)
                }
                other => other,
            };
            let ended = raw.fill_bytes(environment, more);
            let bytes: Vec<u8> = raw
                .buffer
                .borrow()
                .as_str()
                .chars()
                .map(|c| c as u32 as u8)
                .collect();
            let (decoded, used) = match decode_input(&bytes, ended, mode) {
                Ok(done) => done,
                Err(message) => {
                    // The failed read's input is used up, as CPython's is,
                    // so the next read goes on past it.
                    raw.buffer.borrow_mut().clear();
                    return Err(message);
                }
            };
            self.buffer.borrow_mut().push_str(&decoded);
            // What was decoded leaves the bytes under, one character each.
            let mut left = raw.buffer.borrow_mut();
            let end = left
                .as_str()
                .char_indices()
                .nth(used)
                .map_or(left.len(), |(b, _)| b);
            left.take(end);
            drop(left);
            if ended {
                break;
            }
        }
        Ok(())
    }

    /// How the text stream handles bytes that are not UTF-8: as it was
    /// configured (`reconfigure(errors=...)`), strictly otherwise.
    /// A name that is no handler is kept, to be refused only when a byte
    /// needs it, as CPython looks a handler up.
    fn error_mode(&self) -> Handler {
        match self.errors.borrow().as_deref() {
            Some(name) => handler_named(name),
            None => Ok(ErrorMode::Strict),
        }
    }

    /// For standard input: everything to its end, what iterating over it
    /// gives. Bytes that are not UTF-8 are handled as the stream says when
    /// that gives text (`ignore`, `replace`, `backslashreplace`), and
    /// replaced otherwise, since iteration cannot raise.
    pub(crate) fn fill_replacing(&self, environment: &mut dyn Environment) {
        match self.stream {
            Some(0) if !self.mode.binary() => {
                let mode = match self.error_mode() {
                    Ok(
                        given @ (ErrorMode::Ignore
                        | ErrorMode::Replace
                        | ErrorMode::BackslashReplace),
                    ) => given,
                    _ => ErrorMode::Replace,
                };
                let _ = self.fill_text(environment, InputWanted::All, &Ok(mode));
            }
            _ => {
                let _ = self.fill_from(environment, InputWanted::All);
            }
        }
    }

    /// Whether the binary stream under a standard text stream has been
    /// closed, which closes the text stream too.
    fn under_closed(&self) -> bool {
        self.under
            .borrow()
            .as_ref()
            .and_then(|u| u.opaque::<PyFile>())
            .is_some_and(|u| *u.closed.borrow())
    }

    /// What was read, as the file gives it: bytes for a binary file, whose
    /// text holds one character per byte, and text otherwise.
    pub(crate) fn read_value(&self, taken: String) -> Value {
        if self.mode.binary() {
            Value::bytes(taken.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>())
        } else {
            self.count_read();
            Value::str(self.endings.get().read(taken))
        }
    }

    /// The line endings met in what was read (`newlines`): none, one,
    /// or those met in the order `\r`, `\n`, `\r\n`, for a file whose
    /// lines any of the three ends.
    fn endings_met(&self) -> Value {
        if !self.endings.get().counted() {
            return Value::None;
        }
        let mut met: Vec<Value> = self.met.get().named().into_iter().map(Value::str).collect();
        match met.len() {
            0 => Value::None,
            1 => met.remove(0),
            _ => Value::tuple(met),
        }
    }

    /// Takes count of the line endings met in reading as far as the
    /// handle has ([`EndingsMet`](crate::library::endings_met::EndingsMet)).
    /// The pieces CPython decodes are of the file's bytes, which the
    /// text held is for a file read as UTF-8; in another encoding they
    /// are taken to be where they are in the text.
    fn count_read(&self) {
        if !self.endings.get().counted() {
            return;
        }
        if let Some(whole) = self.whole.borrow().as_ref() {
            let read = whole.len() - self.buffer.borrow().len();
            self.met.set(self.met.get().read(whole.as_bytes(), read));
        }
    }

    /// Where reading has got in the text held, in bytes of it.
    fn read_so_far(&self) -> usize {
        let held = self.whole.borrow().as_ref().map_or(0, |whole| whole.len());
        held.saturating_sub(self.buffer.borrow().len())
    }

    /// Begins the count of line endings met again from the place
    /// reached: after a write, and when the file is read another way.
    fn count_again(&self) {
        self.met.set(crate::library::endings_met::EndingsMet::begun(
            self.read_so_far(),
        ));
    }

    /// Reads the file again when the program has written it some other
    /// way since this handle last held what it holds (through another
    /// handle, by a call that writes a file whole, or by running a
    /// program), and keeps the place reached: a handle reads what the
    /// file holds when it is read, not what it held when it was opened.
    ///
    /// So it is for a binary file, and for a text file read as UTF-8 that
    /// still holds UTF-8. Any other text file keeps what it held, as does
    /// a file that can no longer be read.
    pub(crate) fn follow(&self, environment: &mut dyn Environment, changes: &FileChanges) {
        let Some(place) = &self.place else {
            return;
        };
        let now = changes.of(place.known());
        if self.seen.replace(now) == now || !self.mode.readable() || *self.closed.borrow() {
            return;
        }
        let Some(at) = self.reached() else {
            return;
        };
        let Ok(bytes) = environment.read(place.reach()) else {
            return;
        };
        let size = bytes.len();
        // The file's text, and where in it the first character at or
        // after the place reached begins.
        let (text, cut) = if self.mode.binary() {
            let text: String = bytes.iter().map(|&b| char::from(b)).collect();
            let cut = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
            (text, cut)
        } else {
            let Ok(text) = String::from_utf8(bytes) else {
                return;
            };
            let mut cut = at.min(text.len());
            while !text.is_char_boundary(cut) {
                cut += 1;
            }
            (text, cut)
        };
        // A file nothing has been read from is read again from these
        // bytes when it is reconfigured.
        if let Some(contents) = &mut *self.contents.borrow_mut() {
            *contents = Rc::from(text.as_bytes());
        }
        self.beyond.set(at.saturating_sub(size) as u64);
        self.end.set(Some(size as u64));
        self.buffer.replace(Unread::new(text[cut..].to_string()));
        self.whole.replace(Some(Rc::new(text)));
    }

    /// How many bytes into the file reading has reached, where the text
    /// held tells it plainly: a binary file's, and that of a text file
    /// read as UTF-8 from its start, with no mark before it.
    fn reached(&self) -> Option<usize> {
        use crate::library::encoding::Encoding;
        let plain =
            self.mode.binary() || (self.encoding.get() == Encoding::Utf8 && !self.marked.get());
        if !plain
            || !self.exact.get()
            || self.origin.get() != 0
            || self.undecodable.borrow().is_some()
        {
            return None;
        }
        let whole = self.whole.borrow();
        let whole = whole.as_ref()?;
        let used = whole.len() - self.buffer.borrow().len();
        let within = if self.mode.binary() {
            whole[..used].chars().count()
        } else {
            used
        };
        Some(within + usize::try_from(self.beyond.get()).ok()?)
    }

    /// Takes the next line, with its ending, from what is left to read.
    pub(crate) fn next_line(&self) -> Option<String> {
        self.next_line_within(None)
    }

    /// Takes the next line from what is left to read, or as much of it
    /// as `size` characters read from it are (`readline(size)`).
    fn next_line_within(&self, size: Option<usize>) -> Option<String> {
        let mut buffer = self.buffer.borrow_mut();
        if buffer.is_empty() || !self.mode.readable() {
            return None;
        }
        let end = self.endings.get().line_within(buffer.as_str(), size);
        Some(buffer.take(end))
    }
}

/// `bytes` decoded as UTF-8, with what `mode` puts in place of bytes that
/// are not; and how many bytes that used. A character cut off at the end
/// is left for the next read, unless the input has `ended`. With strict
/// errors, what CPython's `UnicodeDecodeError` says of the first bad bytes.
fn decode_input(
    bytes: &[u8],
    ended: bool,
    mode: &Handler,
) -> Result<(String, usize), InputRefusal> {
    let mut text = String::new();
    let mut at = 0;
    loop {
        let e = match std::str::from_utf8(&bytes[at..]) {
            Ok(rest) => {
                text.push_str(rest);
                return Ok((text, bytes.len()));
            }
            Err(e) => e,
        };
        let good = at + e.valid_up_to();
        text.push_str(std::str::from_utf8(&bytes[at..good]).unwrap_or_default());
        let length = match e.error_len() {
            None if !ended => return Ok((text, good)),
            None => bytes.len() - good,
            Some(n) => n,
        };
        match mode {
            Ok(ErrorMode::Replace) => text.push('\u{fffd}'),
            Ok(ErrorMode::Ignore) => {}
            Ok(ErrorMode::BackslashReplace) => {
                for byte in &bytes[good..good + length] {
                    text.push_str(&format!("\\x{byte:02x}"));
                }
            }
            Ok(ErrorMode::Strict) => {
                return Err(InputRefusal::Undecodable(undecodable(
                    bytes,
                    good,
                    e.error_len(),
                )));
            }
            // An encoding handler, which cannot stand in for bytes.
            Ok(ErrorMode::XmlCharRefReplace) => return Err(InputRefusal::EncodeOnly),
            // Handlers Python has that are not here: those that would give
            // lone surrogates, which this text cannot hold, refuse the
            // bytes as strict errors do; namereplace only encodes.
            Err(name) => {
                return Err(match &**name {
                    "surrogateescape" | "surrogatepass" => {
                        InputRefusal::Undecodable(undecodable(bytes, good, e.error_len()))
                    }
                    "namereplace" => InputRefusal::EncodeOnly,
                    _ => InputRefusal::UnknownHandler(name.clone()),
                });
            }
        }
        at = good + length;
    }
}

/// What CPython's UTF-8 decoder says of the bytes at `at` in `bytes`:
/// `length` of them cannot begin or continue a character, or (when
/// `None`) the rest of them are a character cut off by the end.
pub(crate) fn undecodable(bytes: &[u8], at: usize, length: Option<usize>) -> String {
    let byte = bytes[at];
    let count = length.unwrap_or(bytes.len() - at);
    let (_, reason) = undecodable_run(bytes, at, length);
    let which = match count {
        1 => format!("byte 0x{byte:02x} in position {at}"),
        _ => format!("bytes in position {at}-{}", at + count - 1),
    };
    format!("'utf-8' codec can't decode {which}: {reason}")
}

/// Where the bytes UTF-8 cannot decode from `at` end, `length` of them or
/// the rest, and why, as CPython says.
pub(crate) fn undecodable_run(
    bytes: &[u8],
    at: usize,
    length: Option<usize>,
) -> (usize, &'static str) {
    let byte = bytes[at];
    let reason = match length {
        None => "unexpected end of data",
        Some(_) if (0x80..0xc2).contains(&byte) || byte > 0xf4 => "invalid start byte",
        Some(_) => "invalid continuation byte",
    };
    (at + length.unwrap_or(bytes.len() - at), reason)
}

/// Decodes a text file's contents, while no read has taken from them, in
/// its encoding and with its error handling: what reads then give, or the
/// error the first read raises, as CPython raises it (not at open).
pub(crate) fn decode_contents(i: &mut Interpreter, f: &PyFile) {
    let Some(bytes) = f.contents.borrow().clone() else {
        return;
    };
    f.end.set(None);
    match decoded(i, f, &bytes) {
        Ok(text) => {
            f.origin.set(0);
            // A file that begins with a big-endian mark goes on in that
            // order, so that its text encodes back to its bytes.
            f.encoding.set(f.encoding.get().as_read(&bytes));
            f.marked.set(starts_marked(f, &bytes));
            let exact = whole_bytes(i, f, &text).is_ok_and(|again| *again == *bytes);
            f.exact.set(exact);
            f.end.set(exact.then_some(bytes.len() as u64));
            f.whole.replace(Some(Rc::new(text.clone())));
            f.buffer.replace(Unread::new(text));
            f.undecodable.replace(None);
        }
        Err(e) => {
            f.origin.set(0);
            f.whole.replace(None);
            f.buffer.borrow_mut().clear();
            f.undecodable.replace(Some(e));
        }
    }
}

/// `bytes` decoded as the text file `f` reads them, with its encoding and
/// its error handling.
fn decoded(i: &mut Interpreter, f: &PyFile, bytes: &[u8]) -> Result<String, Exception> {
    use crate::library::bytes_methods::decode_with;
    use crate::library::encoding::Encoding;
    let encoding = f.encoding.get();
    // A UTF-16 or UTF-32 file must begin with a mark to say its byte
    // order, whatever the error handling, as CPython's file reading has
    // it (decoding bytes does without, as little-endian).
    let (codec, unit) = match encoding {
        Encoding::Utf16 => ("utf-16", 2),
        Encoding::Utf32 => ("utf-32", 4),
        _ => ("", 0),
    };
    if unit > 0 && bytes.len() >= unit && encoding.as_read(bytes) == encoding.unmarked() {
        return Err(raise(
            i,
            ExceptionClass::UnicodeDecodeError,
            vec![Value::str(format!(
                "'{codec}' codec can't decode bytes in position 0-{}: Stream does not start with BOM",
                unit - 1
            ))],
        ));
    }
    let handler = match f.errors.borrow().as_deref() {
        Some(name) => handler_named(name),
        None => Ok(ErrorMode::Strict),
    };
    decode_with(i, bytes, encoding, &handler)
}

/// What is left to read of a text file reconfigured at the byte place
/// `here`, its contents having been decoded again from the start: its
/// bytes from there decoded on their own, as CPython's reads go on after
/// `reconfigure`. An error decoding them is raised by the next read. When
/// that text is not where the whole's decoding puts the place, it is the
/// whole from then on, its places counted from `here`.
fn decode_from(i: &mut Interpreter, f: &PyFile, here: i128) {
    // What the handle holds is read again, its way: a write no longer
    // goes where its last one ended.
    f.end.set(None);
    let Some(bytes) = f.contents.borrow().clone() else {
        return;
    };
    let start = usize::try_from(here).unwrap_or(usize::MAX).min(bytes.len());
    f.beyond
        .set(u64::try_from(here - start as i128).unwrap_or(0));
    let text = match decoded(i, f, &bytes[start..]) {
        Ok(text) => text,
        Err(e) => {
            // Kept so that a reconfigure before reading starts here again.
            f.origin.set(start as u64);
            f.whole.replace(None);
            f.buffer.borrow_mut().clear();
            f.undecodable.replace(Some(e));
            return;
        }
    };
    let whole = f.whole.borrow().clone();
    let in_place = f.undecodable.borrow().is_none()
        && f.exact.get()
        && whole.as_deref().is_some_and(|whole| {
            whole.ends_with(text.as_str())
                && position(i, f, &whole[..whole.len() - text.len()]).ok() == Some(start)
        });
    if !in_place {
        let again = if start == 0 {
            whole_bytes(i, f, &text)
        } else {
            fragment_bytes(i, f, &text)
        };
        let exact = again.is_ok_and(|again| *again == bytes[start..]);
        f.exact.set(exact);
        f.origin.set(start as u64);
        f.whole.replace(Some(Rc::new(text.clone())));
    }
    f.undecodable.replace(None);
    f.buffer.replace(Unread::new(text));
}

/// Standard input's next input, as much as `wanted` asks for; for a text
/// file whose contents could not be decoded, the error that raised.
fn fill(i: &mut Interpreter, f: &PyFile, wanted: InputWanted) -> Result<(), Exception> {
    if let Some(error) = &*f.undecodable.borrow() {
        return Err(error.clone());
    }
    // Reading has begun: reconfigure no longer decodes the file again.
    f.contents.replace(None);
    // A read of something reads the mark first.
    if !matches!(wanted, InputWanted::Bytes(0)) {
        f.past_mark.set(true);
    }
    let filled = match i.host_as::<PythonHost>() {
        Some(host) => f.fill_from(host.environment.as_mut(), wanted),
        None => Ok(()),
    };
    filled.map_err(|refusal| raise(i, refusal.class(), vec![Value::str(refusal.message())]))
}

/// A file's whole contents and how far into them (in bytes of that text)
/// reading has got, for `seek` and `tell`; refused for a file that cannot
/// be gone back over.
fn place(i: &mut Interpreter, f: &PyFile) -> Result<(Rc<String>, usize), Exception> {
    if f.mode.writing() && !updating(f) {
        return Err(fail(
            i,
            ErrorKind::Unsupported,
            "seek on a file open only to write, and seek and tell on a stream",
        ));
    }
    if !f.exact.get() {
        return Err(fail(
            i,
            ErrorKind::Unsupported,
            "seek and tell on a text file whose decoding replaced or dropped bytes",
        ));
    }
    match &*f.whole.borrow() {
        // What is left to read is always the end of the whole.
        Some(whole) => Ok((whole.clone(), whole.len() - f.buffer.borrow().len())),
        None => Err(fail(i, ErrorKind::Os, "underlying stream is not seekable")),
    }
}

/// Where in the file `before` ends: a count of bytes, a binary file's
/// text holding one character per byte and a text file's text being
/// encoded as the file is. (CPython's text `tell` gives an opaque cookie,
/// which for a file read from the start is this count.)
fn position(i: &mut Interpreter, f: &PyFile, before: &str) -> Result<usize, Exception> {
    if before.is_empty() {
        return Ok(0);
    }
    Ok(lead(f) + span(i, f, before)?)
}

/// Where in the file the place `used` bytes into its text `whole` is: at
/// its start, before the mark until a read or write has gone past it.
fn here(i: &mut Interpreter, f: &PyFile, whole: &str, used: usize) -> Result<usize, Exception> {
    if used == 0 {
        Ok(if f.past_mark.get() { lead(f) } else { 0 })
    } else {
        position(i, f, &whole[..used])
    }
}

/// How many bytes of the file come before its first character: its
/// byte-order mark, for a text file whose text begins the file.
fn lead(f: &PyFile) -> usize {
    if f.mode.binary() || f.origin.get() != 0 || !f.marked.get() {
        0
    } else {
        f.encoding.get().mark().len()
    }
}

/// Whether `bytes`, a text file's, begin with its encoding's mark.
fn starts_marked(f: &PyFile, bytes: &[u8]) -> bool {
    let mark = f.encoding.get().mark();
    !f.mode.binary() && !mark.is_empty() && bytes.starts_with(mark)
}

/// How many bytes `s` takes in the file after its start: a binary file's
/// text holding one character per byte, a text file's text in its
/// encoding without the byte-order mark, which only the start has.
fn span(i: &mut Interpreter, f: &PyFile, s: &str) -> Result<usize, Exception> {
    if f.mode.binary() {
        Ok(s.chars().count())
    } else if f.encoding.get() == crate::library::encoding::Encoding::Utf8 {
        Ok(s.len())
    } else {
        Ok(fragment_bytes(i, f, s)?.len())
    }
}

/// `seek(offset, whence)`: what is left to read starts again `offset`
/// bytes from the start (0), the place reached (1) or the end (2). A text
/// file seeks only to a place `tell` gave or, from the place reached or
/// the end, by nothing, as CPython's text files do.
fn seek(i: &mut Interpreter, f: &PyFile, offset: i128, whence: i128) -> Outcome {
    let (whole, used) = place(i, f)?;
    let origin = i128::from(f.origin.get());
    // A file with no text ends after its mark, if it has one.
    let end = origin + position(i, f, &whole)?.max(lead(f)) as i128;
    let here = origin + here(i, f, &whole, used)? as i128 + i128::from(f.beyond.get());
    if !matches!(whence, 0..=2) {
        return Err(fail(
            i,
            ErrorKind::Value,
            format!("invalid whence ({whence}, should be 0, 1 or 2)"),
        ));
    }
    let target = if f.mode.binary() {
        // A file offset is 64 bits, as CPython's is.
        if i64::try_from(offset).is_err() {
            return Err(fail(
                i,
                ErrorKind::Value,
                "cannot fit 'int' into an offset-sized integer",
            ));
        }
        match offset.checked_add([0, here, end][whence as usize]) {
            Some(target) if (0..=i128::from(i64::MAX)).contains(&target) => target,
            _ => return Err(fail(i, ErrorKind::Os, "[Errno 22] Invalid argument")),
        }
    } else {
        match whence {
            0 if offset < 0 => {
                return Err(fail(
                    i,
                    ErrorKind::Value,
                    format!("negative seek position {offset}"),
                ));
            }
            0 => offset,
            _ if offset != 0 => {
                let which = if whence == 1 { "cur" } else { "end" };
                return Err(fail(
                    i,
                    ErrorKind::Os,
                    format!("can't do nonzero {which}-relative seeks"),
                ));
            }
            1 => here,
            _ => end,
        }
    };
    if target < origin {
        return Err(fail(
            i,
            ErrorKind::Unsupported,
            "seek before the place a text file was reconfigured at",
        ));
    }
    // The first character that starts at or past the target.
    let mut at = whole.len();
    let mut counted = f.origin.get() as usize + lead(f);
    for (byte, c) in whole.char_indices() {
        if counted as i128 >= target {
            at = byte;
            break;
        }
        let mut one = [0u8; 4];
        counted += span(i, f, c.encode_utf8(&mut one))?;
    }
    f.buffer.replace(Unread::new(whole[at..].to_string()));
    f.beyond.set(u64::try_from(target - end).unwrap_or(0));
    f.past_mark.set(target > origin);
    // A seek to the start or the end begins the count of line endings
    // met again, as CPython's does; one elsewhere keeps it.
    if target == 0 || whence == 2 {
        f.count_again();
    } else {
        f.met.set(f.met.get().sought(at));
    }
    Ok(Value::Int(target))
}

/// What every method of a file begins with: a closed file is refused,
/// and an open one holds what its file holds now
/// ([`PyFile::follow`]).
fn open(i: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    if *f.closed.borrow() || f.under_closed() {
        return Err(fail(i, ErrorKind::Value, "I/O operation on closed file."));
    }
    if f.place.is_some()
        && let Some(host) = i.host_as::<PythonHost>()
    {
        f.follow(host.environment.as_mut(), &host.changes);
    }
    Ok(())
}

/// Refuses to read a file that was not opened to read, in CPython's
/// words, which are a text file's or a binary one's.
fn readable(i: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    if f.mode.readable() {
        return Ok(());
    }
    let words = if f.mode.binary() {
        "read"
    } else {
        "not readable"
    };
    Err(unsupported(i, words))
}

/// `io.UnsupportedOperation`, which a file raises for what it was not
/// opened to do.
fn unsupported(i: &mut Interpreter, words: &str) -> Exception {
    let made = i
        .import("io")
        .and_then(|io| i.member(&io, "UnsupportedOperation"))
        .and_then(|class| i.call(&class, Arguments::new(vec![Value::str(words)])));
    match made {
        Ok(value) => Exception::raised(value),
        Err(e) => e,
    }
}

/// Counts a write this handle made to its file, for the other handles
/// on it; this one holds what it wrote.
fn wrote(i: &mut Interpreter, f: &PyFile) {
    if let (Some(place), Some(host)) = (&f.place, i.host_as::<PythonHost>()) {
        host.changes.wrote(place.known());
        f.seen.set(host.changes.of(place.known()));
    }
}

/// How many characters a read is asked for (`read`, `readline`,
/// `readlines`): none for no count or one below zero, which ask for all
/// there is.
fn count_asked(i: &mut Interpreter, asked: Option<Value>) -> Result<Option<usize>, Exception> {
    match asked {
        None => Ok(None),
        Some(count) => Ok(usize::try_from(integer(i, &count)?).ok()),
    }
}

/// The text `value` is, when it is text: a `str`, or an object of a
/// class deriving from it.
fn as_text(i: &mut Interpreter, value: &Value) -> Option<Rc<str>> {
    match value {
        Value::Str(text) => Some(text.clone()),
        Value::Object(_) => match i.host().unwrap(value) {
            Some(Value::Str(text)) => Some(text),
            _ => None,
        },
        _ => None,
    }
}

/// What `newline` names, given to `function` (`open`, `reconfigure`):
/// nothing for None, or its text; anything else is refused.
pub(crate) fn newline_named(
    i: &mut Interpreter,
    newline: &Value,
    function: &str,
) -> Result<Option<Rc<str>>, Exception> {
    if matches!(newline, Value::None) {
        return Ok(None);
    }
    match as_text(i, newline) {
        Some(named) => Ok(Some(named)),
        None => {
            let kind = crate::library::sys_module::class_name(i, newline);
            Err(fail(
                i,
                ErrorKind::Type,
                format!("{function}() argument 'newline' must be str or None, not {kind}"),
            ))
        }
    }
}

/// The line endings `named` asks for, refused when it is not one of the
/// five ways a file's lines end.
pub(crate) fn endings_named(
    i: &mut Interpreter,
    named: Option<&str>,
) -> Result<LineEndings, Exception> {
    match LineEndings::named(named) {
        Some(endings) => Ok(endings),
        None => Err(fail(
            i,
            ErrorKind::Value,
            format!("illegal newline value: {}", named.unwrap_or_default()),
        )),
    }
}

/// `value` as the text file `f` writes it, where that is not `value`
/// itself: text with each `\n` made the ending the file writes.
fn as_written(i: &mut Interpreter, f: &PyFile, value: &Value) -> Option<Value> {
    if f.mode.binary() {
        return None;
    }
    let text = as_text(i, value)?;
    f.endings.get().written(&text).map(Value::str)
}

/// What writing `v` to `f` writes, and the count `write` gives back:
/// bytes to a binary file, text to any other.
fn payload(i: &mut Interpreter, f: &PyFile, v: &Value) -> Result<(Vec<u8>, usize), Exception> {
    use crate::library::sys_module::class_name;
    if !f.mode.binary() {
        // Text, or that of a class deriving from `str`.
        return match as_text(i, v) {
            Some(s) => Ok((written_text(i, f, &s)?, s.chars().count())),
            None => {
                let class = match v {
                    Value::None => "None".to_string(),
                    other => class_name(i, other),
                };
                Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("write() argument must be str, not {class}"),
                ))
            }
        };
    }
    // Bytes, those an object of a class deriving from `bytes` keeps, or
    // what a bytearray, a memoryview or an array holds now.
    let held = crate::library::bytes_methods::bytes_required(i, v)?;
    Ok((held.to_vec(), held.len()))
}

/// `s` as text that is not at the start of the file: in the text file's
/// encoding without its byte-order mark, with its error handling.
fn fragment_bytes(i: &mut Interpreter, f: &PyFile, s: &str) -> Result<Vec<u8>, Exception> {
    use crate::library::bytes_methods::{encode_with, handler_named};
    use crate::library::error_mode::ErrorMode;
    let errors = match &*f.errors.borrow() {
        Some(name) => handler_named(name),
        None => Ok(ErrorMode::Strict),
    };
    encode_with(i, s, f.encoding.get().unmarked(), &errors)
}

/// `s` in the text file's encoding, with its error handling: as the
/// whole of a file, after the byte-order mark the encoding begins with.
fn text_bytes(i: &mut Interpreter, f: &PyFile, s: &str) -> Result<Vec<u8>, Exception> {
    use crate::library::bytes_methods::{encode_with, handler_named};
    use crate::library::error_mode::ErrorMode;
    let errors = match &*f.errors.borrow() {
        Some(name) => handler_named(name),
        None => Ok(ErrorMode::Strict),
    };
    encode_with(i, s, f.encoding.get(), &errors)
}

/// `s` as a write appends it to the text file: in its encoding, with the
/// byte-order mark only at the start of the file, as CPython writes it
/// once (and not when appending to a file that holds something).
fn written_text(i: &mut Interpreter, f: &PyFile, s: &str) -> Result<Vec<u8>, Exception> {
    let mut bytes = text_bytes(i, f, s)?;
    let mark = f.encoding.get().mark();
    if !mark.is_empty() && bytes.starts_with(mark) {
        let started = match (f.stream, i.host_as::<PythonHost>()) {
            (Some(_), _) | (None, None) => true,
            (None, Some(host)) => host.environment.status(f.reach()).is_ok_and(|s| s.size > 0),
        };
        if started {
            bytes.drain(..mark.len());
        }
    }
    Ok(bytes)
}

/// Whether the file was opened with `+` (`r+`, `w+`, `a+`, `x+`): read
/// from where it is, and written over in place (`a+` at its end).
fn updating(f: &PyFile) -> bool {
    f.mode.update && f.stream.is_none()
}

/// The place reached in an `a+` file put at its end, where it starts and
/// where each write goes, as `O_APPEND` puts it.
pub(crate) fn to_end(i: &mut Interpreter, f: &PyFile) {
    decode_contents(i, f);
    if f.undecodable.borrow().is_some() {
        return;
    }
    f.contents.replace(None);
    f.buffer.borrow_mut().clear();
    f.beyond.set(0);
    // At the end, past a mark the file holds even with no text after it.
    f.past_mark.set(true);
    f.count_again();
}

/// An `a+` file read again after a write appended to it, with the place
/// reached at its new end: the file as it is, with what other handles
/// appended too.
fn reread_to_end(i: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    f.end.set(None);
    let read = match i.host_as::<PythonHost>() {
        Some(host) => host.environment.read(f.reach()),
        None => return Err(fail(i, ErrorKind::Os, "no file system")),
    };
    let bytes = read.map_err(|e| os_error(i, &e, &f.path))?;
    if f.mode.binary() {
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        f.whole.replace(Some(Rc::new(text)));
        f.exact.set(true);
        f.origin.set(0);
    } else {
        f.contents.replace(Some(Rc::from(bytes)));
    }
    to_end(i, f);
    Ok(())
}

/// The text of a file open to update and where reading has reached in it, for a
/// write or truncate there.
fn update_place(i: &mut Interpreter, f: &PyFile) -> Result<(Rc<String>, usize), Exception> {
    // The text is as it was decoded when the file was opened, or
    // reconfigured, or read again: decoding it here would put the place
    // back at its start.
    if let Some(e) = f.undecodable.borrow().clone() {
        return Err(e);
    }
    let (whole, used) = place(i, f)?;
    if f.origin.get() != 0 || f.beyond.get() != 0 {
        return Err(fail(
            i,
            ErrorKind::Unsupported,
            "writing to a file past its end or after it was reconfigured",
        ));
    }
    Ok((whole, used))
}

/// The file's text as its bytes: one byte per character of a binary
/// file, a text file's text in its encoding, after the byte-order mark
/// when the file has one (even with no text after it).
fn whole_bytes(i: &mut Interpreter, f: &PyFile, text: &str) -> Result<Vec<u8>, Exception> {
    if f.mode.binary() {
        return Ok(text.chars().map(|c| c as u32 as u8).collect());
    }
    let mut bytes = if f.marked.get() {
        f.encoding.get().mark().to_vec()
    } else {
        Vec::new()
    };
    bytes.extend(fragment_bytes(i, f, text)?);
    Ok(bytes)
}

/// The bytes of text that follows other text in the file: as
/// [`whole_bytes`], but without the byte-order mark.
fn rest_bytes(i: &mut Interpreter, f: &PyFile, text: &str) -> Result<Vec<u8>, Exception> {
    if f.mode.binary() {
        Ok(text.chars().map(|c| c as u32 as u8).collect())
    } else {
        fragment_bytes(i, f, text)
    }
}

/// Puts `bytes` in the file, as all of it, with reading to go on from
/// byte `at`. What reads give from then on is those bytes decoded, so
/// that the handle reads what the file holds (a character an error
/// handler replaced as it was written, say); bytes a cut left at the end
/// that are not a whole character are not read, and seek and tell are
/// then refused, as for any text that does not encode back to its bytes.
fn store(i: &mut Interpreter, f: &PyFile, bytes: &[u8], at: usize) -> Result<(), Exception> {
    let written = match i.host_as::<PythonHost>() {
        // A file this open made (`x+`) is written only while it is that
        // file, never through a link or another file put in its place.
        Some(host) if f.mode.opening == FileOpening::Create => {
            host.environment.write_own(f.reach(), bytes, false, f.made)
        }
        Some(host) => host.environment.write(f.reach(), bytes, false),
        None => return Err(fail(i, ErrorKind::Os, "no file system")),
    };
    written.map_err(|e| os_error(i, &e, &f.path))?;
    wrote(i, f);
    // What reads give: the bytes decoded, or, when a cut left the end
    // inside a character or an escape, the longest beginning that decodes
    // (the empty one always does), so the handle follows the file whatever
    // the encoding.
    let (text, readable) = if f.mode.binary() {
        (
            bytes.iter().map(|&b| char::from(b)).collect::<String>(),
            bytes.len(),
        )
    } else {
        let mut readable = bytes.len();
        loop {
            match decoded(i, f, &bytes[..readable]) {
                Ok(t) => break (t, readable),
                Err(e) if readable == 0 => return Err(e),
                Err(_) => readable -= 1,
            }
        }
    };
    f.marked.set(starts_marked(f, bytes));
    f.past_mark.set(at > 0);
    f.end.set(Some(bytes.len() as u64));
    let exact =
        readable == bytes.len() && whole_bytes(i, f, &text).is_ok_and(|again| again == bytes);
    // The first character boundary at or after byte `at`.
    let mut cut = text.len();
    let mut counted = lead(f);
    for (byte, c) in text.char_indices() {
        if counted >= at {
            cut = byte;
            break;
        }
        let mut one = [0u8; 4];
        counted += span(i, f, c.encode_utf8(&mut one))?;
    }
    // The contents read at open are no longer the file's: a reconfigure
    // does not go back to them, nor does the next write.
    f.contents.replace(None);
    f.exact.set(exact);
    f.buffer.replace(Unread::new(text[cut..].to_string()));
    f.whole.replace(Some(Rc::new(text)));
    Ok(())
}

/// A write to an `r+` file: `text` goes over what follows the place
/// reached, as many bytes as it takes, and reading goes on after it.
fn write_over(i: &mut Interpreter, f: &PyFile, text: &str) -> Result<(), Exception> {
    let (whole, used) = update_place(i, f)?;
    let mut over = span(i, f, text)?;
    // Skip as many of the file's bytes after the place as the text takes.
    let mut rest = used;
    for (byte, c) in whole[used..].char_indices() {
        if over == 0 {
            rest = used + byte;
            break;
        }
        let mut one = [0u8; 4];
        let size = span(i, f, c.encode_utf8(&mut one))?;
        if size > over {
            return Err(fail(
                i,
                ErrorKind::Unsupported,
                "a write that ends inside a character of a text file",
            ));
        }
        over -= size;
        rest = used + byte + c.len_utf8();
    }
    // A write at the start begins the file with the mark, even when it
    // writes nothing else, as CPython's does.
    let before = if used == 0 && !f.mode.binary() {
        text_bytes(i, f, text)?
    } else {
        whole_bytes(i, f, &format!("{}{text}", &whole[..used]))?
    };
    let after = rest_bytes(i, f, &whole[rest..])?;
    let at = before.len();
    let mut bytes = before;
    bytes.extend_from_slice(&after);
    store(i, f, &bytes, at)
}

/// `truncate(size=None)`: a file open to update cut to `size` bytes, or to the
/// place reached; the place stays where it was.
fn truncate(i: &mut Interpreter, f: &PyFile, size: Option<i128>) -> Outcome {
    // A file opened only to read is not cut, as CPython refuses it.
    if !f.mode.writing() && !f.mode.update {
        return Err(unsupported(i, "truncate"));
    }
    if !updating(f) {
        return Err(fail(i, ErrorKind::Unsupported, "truncate"));
    }
    let (whole, used) = update_place(i, f)?;
    let here = here(i, f, &whole, used)?;
    let size = match size {
        None => here,
        Some(n) if n < 0 => {
            return Err(fail(i, ErrorKind::Os, "[Errno 22] Invalid argument"));
        }
        Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
    };
    // A cut is of bytes, even inside a character of a text file.
    let mut bytes = whole_bytes(i, f, &whole)?;
    if size > bytes.len() {
        return Err(fail(
            i,
            ErrorKind::Unsupported,
            "truncating a file to more than it holds",
        ));
    }
    bytes.truncate(size);
    if size < here {
        f.beyond.set((here - size) as u64);
    }
    store(i, f, &bytes, here.min(size))?;
    Ok(Value::Int(size as i128))
}

/// Writes `bytes` to `f` as a program that was given the file writes
/// them: under the handle, which neither encodes them nor changes their
/// line endings.
pub(crate) fn write_under(i: &mut Interpreter, f: &PyFile, bytes: &[u8]) -> Result<(), Exception> {
    open(i, f)?;
    // A text file open to update holds its text, which these bytes are
    // read into as the file's own are.
    let value = if f.mode.binary() {
        Value::bytes(bytes)
    } else {
        Value::str(String::from_utf8_lossy(bytes))
    };
    put(i, f, &value, bytes)
}

/// A write of `value`, whose bytes are `bytes`: over the file in place
/// for `r+` and `w+`, at its end otherwise (`a+` going there first).
fn put(i: &mut Interpreter, f: &PyFile, value: &Value, bytes: &[u8]) -> Result<(), Exception> {
    if !updating(f) {
        return write(i, f, bytes);
    }
    // `a+` appends as the system does, whatever else has been appended
    // since it was opened, and whatever the file held could be decoded.
    if f.mode.opening == FileOpening::Append {
        write(i, f, bytes)?;
        return reread_to_end(i, f);
    }
    let text: String = if f.mode.binary() {
        bytes.iter().map(|&b| char::from(b)).collect()
    } else {
        text(i, value)?.to_string()
    };
    if added_at_end(i, f, &text, bytes)? {
        return Ok(());
    }
    write_over(i, f, &text)
}

/// A write of `text`, whose bytes are `bytes`, at the end of a file open
/// to update, as this handle knows it: the bytes go into the file where
/// the handle read or wrote its end and the text onto what the handle holds
/// of it, where each is, so that writing a file out piece by piece takes
/// time by what is written and not by what the file already holds.
/// Whether it was such a write; any other (one in the middle, one whose
/// bytes would not read back as its text, one after the handle's text
/// was read again or reconfigured) is left to [`write_over`].
fn added_at_end(
    i: &mut Interpreter,
    f: &PyFile,
    text: &str,
    bytes: &[u8],
) -> Result<bool, Exception> {
    use crate::library::encoding::Encoding;
    // The handle holds the file's text, and its place is at its end.
    let at_end = f.undecodable.borrow().is_none()
        && f.exact.get()
        && f.origin.get() == 0
        && f.beyond.get() == 0
        && f.buffer.borrow().is_empty();
    // The bytes read back as the text: a binary file's always do, and a
    // UTF-8 file's when they are the text's own. (The text is as it is
    // written, with the file's line endings, which is how the handle
    // holds it.)
    let plain = f.mode.binary() || (f.encoding.get() == Encoding::Utf8 && bytes == text.as_bytes());
    let (Some(at), true, true) = (f.end.get(), at_end, plain) else {
        return Ok(false);
    };
    let mut whole = f.whole.borrow_mut();
    let Some(held) = whole.as_mut().and_then(Rc::get_mut) else {
        return Ok(false);
    };
    // At the place the handle reached, whatever another handle has put
    // in the file since, as the system writes it.
    let written = match i.host_as::<PythonHost>() {
        Some(host) if f.mode.opening == FileOpening::Create => {
            host.environment.write_own_at(f.reach(), at, bytes, f.made)
        }
        Some(host) => host.environment.write_at(f.reach(), at, bytes),
        None => return Err(fail(i, ErrorKind::Os, "no file system")),
    };
    written.map_err(|e| os_error(i, &e, &f.path))?;
    // The contents read at open are no longer the file's: a reconfigure
    // does not go back to them.
    f.contents.replace(None);
    held.push_str(text);
    drop(whole);
    wrote(i, f);
    f.end.set(Some(at + bytes.len() as u64));
    f.past_mark.set(true);
    Ok(true)
}

fn write(i: &mut Interpreter, f: &PyFile, s: &[u8]) -> Result<(), Exception> {
    if !f.mode.writing() {
        let words = if f.mode.binary() {
            "write"
        } else {
            "not writable"
        };
        return Err(unsupported(i, words));
    }
    match f.stream {
        Some(n) => {
            if let Some(host) = i.host_as::<PythonHost>() {
                // Text is written as its encoding made it (cp1252 after
                // reconfigure, say), not as UTF-8.
                host.environment.output_bytes(n == 2, s);
            }
        }
        None => {
            let written = match i.host_as::<PythonHost>() {
                Some(host) if f.mode.opening == FileOpening::Create => {
                    host.environment.write_own(f.reach(), s, true, f.made)
                }
                Some(host) => host.environment.write(f.reach(), s, true),
                None => return Err(fail(i, ErrorKind::Os, "no file system")),
            };
            written.map_err(|e| os_error(i, &e, &f.path))?;
            // Where the handle has got: past what it wrote, which went to
            // the end of a file open to append, wherever that was.
            let end = match i.host_as::<PythonHost>() {
                Some(host) if f.mode.opening == FileOpening::Append && !f.mode.update => {
                    host.environment.status(f.reach()).ok()
                }
                _ => None,
            };
            f.written.set(match end {
                Some(status) => status.size,
                None => f.written.get() + s.len() as u64,
            });
            wrote(i, f);
        }
    }
    Ok(())
}

fn close(_: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    f.closed.replace(true);
    // Closing a text stream closes the bytes under it (detach does not).
    if let Some(under) = f.under.borrow().as_ref().and_then(|u| u.opaque::<PyFile>()) {
        under.closed.replace(true);
    }
    Ok(())
}
