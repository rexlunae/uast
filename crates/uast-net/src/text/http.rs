use super::framing::Framing;
use super::{Line, header_fields, line_node, text, tokens};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// HTTP/0.9, 1.0 and 1.1 (RFC 9112), and the two protocols written in its
/// shape: RTSP (RFC 7826) and SIP (RFC 3261).
///
/// A unit holds every message its bytes begin, pipelined or not: a start
/// line — a request's method, target and version, or a response's version,
/// status and reason — header fields, and a body framed as the headers say:
/// by `Content-Length`, by chunks, or by the connection's close. A request
/// line with no version is HTTP/0.9, which has no headers. The message
/// names its version as its `language` (`code:http@1.1`). An HTTP/0.9
/// response has no start line: text that opens an HTTP stream without one
/// is that response's body, framed by close. Other bytes that are not a
/// message of the protocol are refused; a message cut short is truncated.
pub struct Http {
    name: GrammarName,
    /// What a version begins with: `HTTP/`, `RTSP/`, `SIP/`.
    prefix: &'static str,
    /// Whether this is HTTP itself, whose requests may omit their version
    /// (HTTP/0.9), whose responses may be framed by close, and some of whose
    /// statuses never have a body.
    http: bool,
    /// Whether this is SIP, which has a compact `l` header for its length
    /// and no chunked bodies.
    sip: bool,
}

impl Http {
    /// HTTP/0.9 to 1.1.
    pub fn hypertext() -> Self {
        Self::new("http", "HTTP/", true, false)
    }

    /// The Real Time Streaming Protocol.
    pub fn rtsp() -> Self {
        Self::new("rtsp", "RTSP/", false, false)
    }

    /// The Session Initiation Protocol.
    pub fn sip() -> Self {
        Self::new("sip", "SIP/", false, true)
    }

    fn new(name: &str, prefix: &'static str, http: bool, sip: bool) -> Self {
        Self {
            name: name.parse().expect("listed"),
            prefix,
            http,
            sip,
        }
    }
}

impl Dissector for Http {
    fn protocol(&self) -> GrammarName {
        self.name
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        while at < unit.len() {
            let (message, next) = self.message(unit, at)?;
            unit.message(message);
            at = next;
        }
        Ok(Handoff::none())
    }
}

impl Http {
    /// One message from `at`; returns it and where the next begins.
    fn message(&self, unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
        let bytes = unit.bytes();
        let mut children = Vec::new();
        // Blank lines before a request are allowed and ignored (RFC 9112 §2.2).
        // HTTP/0.9 served hypertext; binary bytes on the port are not one.
        let hypertext = !bytes
            .iter()
            .any(|&b| b.is_ascii_control() && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C));
        if self.http && at == 0 && hypertext && !self.opens_message(bytes) {
            return self.simple_response(unit);
        }
        let mut start = at;
        while let Some(line) = Line::at(bytes, start)
            && line.is_blank()
        {
            children.extend(tokens(unit, line.whole())?);
            start = line.next;
        }
        let line = Line::at(bytes, start).ok_or(NetError::Truncated {
            offset: start,
            needed: 1,
            available: bytes.len() - start,
        })?;
        let words: Vec<&[u8]> = bytes[line.text.clone()].splitn(3, |&b| b == b' ').collect();
        let mut facts = Vec::new();
        let version;
        let response = words[0].starts_with(self.prefix.as_bytes());
        let mut status = 0;
        if response {
            version = self.version(words[0])?;
            status = words
                .get(1)
                .filter(|code| code.len() == 3)
                .and_then(|code| text(code).parse::<u16>().ok())
                .ok_or_else(|| {
                    NetError::Malformed(format!("{} status line at {start}", self.name))
                })?;
            facts.push(("version", FieldValue::Text(version.clone())));
            facts.push(("status", FieldValue::Unsigned(status.into())));
            facts.push((
                "reason",
                FieldValue::Text(text(words.get(2).unwrap_or(&&b""[..]))),
            ));
        } else {
            let method = text(words[0]);
            let is_token = !method.is_empty()
                && method
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
            if !is_token || words.len() < 2 {
                return Err(NetError::Malformed(format!(
                    "{} request line at {start}",
                    self.name
                )));
            }
            version = match words.get(2) {
                Some(word) => self.version(word)?,
                None if self.http && method == "GET" => "0.9".to_string(),
                None => {
                    return Err(NetError::Malformed(format!(
                        "{} request line at {start} has no version",
                        self.name
                    )));
                }
            };
            facts.push(("method", FieldValue::Text(method)));
            facts.push(("target", FieldValue::Text(text(words[1]))));
            facts.push(("version", FieldValue::Text(version.clone())));
        }
        children.push(line_node(unit, WireNode::StartLine, &line, facts)?);
        let language = format!("code:{}@{version}", self.name);
        if version == "0.9" {
            let message = unit.node(
                WireNode::Message,
                at..line.next,
                vec![("language", FieldValue::Text(language))],
                &children,
            )?;
            return Ok((message, line.next));
        }

        let block = header_fields(unit, line.next)?;
        children.extend(block.nodes);
        let headers = block.fields;
        let body_start = block.end;
        let header = |name: &str| {
            headers
                .iter()
                .rev()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str())
        };
        let chunked = header("transfer-encoding")
            .is_some_and(|value| value.to_ascii_lowercase().trim_end().ends_with("chunked"));
        let length = header("content-length")
            .or_else(|| self.sip.then(|| header("l")).flatten())
            .map(|value| {
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| NetError::Malformed(format!("Content-Length {value:?}")))
            })
            .transpose()?;
        let bodiless = status < 200 || status == 204 || status == 304;
        let framing = if response && self.http && bodiless {
            Framing::None
        } else if chunked && !self.sip {
            Framing::Chunked
        } else if let Some(length) = length {
            Framing::Length(length)
        } else if response && self.http {
            Framing::Close
        } else {
            Framing::None
        };
        let media = header("content-type").map(str::to_string);
        let (body, end) = self.body(unit, body_start, framing, media)?;
        children.extend(body);
        let message = unit.node(
            WireNode::Message,
            at..end,
            vec![("language", FieldValue::Text(language))],
            &children,
        )?;
        Ok((message, end))
    }

    /// Whether `bytes` begin with a request or response line, after any
    /// blank lines; a line not yet ended counts when it could still become
    /// one.
    fn opens_message(&self, bytes: &[u8]) -> bool {
        let mut start = 0;
        while let Some(line) = Line::at(bytes, start)
            && line.is_blank()
        {
            start = line.next;
        }
        let (text, ended) = match Line::at(bytes, start) {
            Some(line) => (&bytes[line.text], true),
            None => (&bytes[start..], false),
        };
        let prefix = self.prefix.as_bytes();
        if text.starts_with(prefix) || (!ended && prefix.starts_with(text)) {
            return true;
        }
        let words: Vec<&[u8]> = text.splitn(3, |&b| b == b' ').collect();
        let method = words[0];
        let is_token = !method.is_empty()
            && method
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(b));
        match words.len() {
            _ if !is_token => false,
            1 => !ended && method.iter().all(u8::is_ascii_uppercase),
            2 => !ended || method == b"GET",
            _ => {
                let version = words[2];
                version.starts_with(prefix) || (!ended && prefix.starts_with(version))
            }
        }
    }

    /// An HTTP/0.9 response: no start line or headers, only a body that runs
    /// to the connection's close.
    fn simple_response(&self, unit: &mut UnitWriter<'_>) -> Result<(NodeId, usize), NetError> {
        let (body, end) = self.body(unit, 0, Framing::Close, None)?;
        let message = unit.node(
            WireNode::Message,
            0..end,
            vec![(
                "language",
                FieldValue::Text(format!("code:{}@0.9", self.name)),
            )],
            &body.into_iter().collect::<Vec<_>>(),
        )?;
        Ok((message, end))
    }

    /// The version after the prefix, which is digits and a dot.
    fn version(&self, word: &[u8]) -> Result<String, NetError> {
        let rest = &word[self.prefix.len().min(word.len())..];
        let valid = word.starts_with(self.prefix.as_bytes())
            && !rest.is_empty()
            && rest.iter().all(|b| b.is_ascii_digit() || *b == b'.');
        if !valid {
            return Err(NetError::Malformed(format!(
                "{} version {:?}",
                self.name,
                text(word)
            )));
        }
        Ok(text(rest))
    }

    /// The body from `at`, framed as `framing` says; returns its node, if it
    /// has one, and where the message ends.
    fn body(
        &self,
        unit: &mut UnitWriter<'_>,
        at: usize,
        framing: Framing,
        media: Option<String>,
    ) -> Result<(Option<NodeId>, usize), NetError> {
        let bytes = unit.bytes();
        let mut facts = Vec::new();
        if let Some(media) = media {
            facts.push(("media_type", FieldValue::Text(media)));
        }
        let (children, end, name) = match framing {
            Framing::None => return Ok((None, at)),
            Framing::Length(0) => return Ok((None, at)),
            Framing::Length(length) => {
                let end = at.saturating_add(length).min(bytes.len());
                let reason = if at.saturating_add(length) > bytes.len() {
                    PayloadReason::Truncated
                } else {
                    PayloadReason::Data
                };
                (
                    vec![unit.make_payload(at..end, reason, None)?],
                    end,
                    "length",
                )
            }
            Framing::Close => {
                if at == bytes.len() {
                    return Ok((None, at));
                }
                let data = unit.make_payload(at..bytes.len(), PayloadReason::Data, None)?;
                (vec![data], bytes.len(), "close")
            }
            Framing::Chunked => {
                let (children, end) = chunks(unit, at)?;
                (children, end, "chunked")
            }
        };
        facts.insert(0, ("framing", FieldValue::Text(name.to_string())));
        Ok((
            Some(unit.node(WireNode::Body, at..end, facts, &children)?),
            end,
        ))
    }
}

/// A chunked body (RFC 9112 §7.1): chunks, each a hexadecimal size line and
/// that many bytes and an end of line, then a chunk of size zero and trailer
/// fields to a blank line.
fn chunks(unit: &mut UnitWriter<'_>, mut at: usize) -> Result<(Vec<NodeId>, usize), NetError> {
    let bytes = unit.bytes();
    let mut children = Vec::new();
    loop {
        let line = Line::at(bytes, at).ok_or(NetError::Truncated {
            offset: at,
            needed: 1,
            available: bytes.len() - at,
        })?;
        let digits = text(&bytes[line.text.clone()]);
        let digits = digits.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(digits, 16)
            .map_err(|_| NetError::Malformed(format!("chunk size {digits:?} at {at}")))?;
        children.extend(tokens(unit, line.whole())?);
        if size == 0 {
            let trailer = header_fields(unit, line.next)?;
            children.extend(trailer.nodes);
            return Ok((children, trailer.end));
        }
        let data = line.next..line.next.saturating_add(size);
        if data.end > bytes.len() {
            children.push(unit.make_payload(
                data.start..bytes.len(),
                PayloadReason::Truncated,
                None,
            )?);
            return Ok((children, bytes.len()));
        }
        children.push(unit.make_payload(data.clone(), PayloadReason::Data, None)?);
        let after = Line::at(bytes, data.end)
            .filter(Line::is_blank)
            .ok_or_else(|| NetError::Malformed(format!("chunk at {at} does not end its line")))?;
        children.extend(tokens(unit, after.whole())?);
        at = after.next;
    }
}
