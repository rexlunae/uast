use super::line_style::LineStyle as Style;
use super::{Line, line_node, text, tokens};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// The command-and-reply protocols written one line at a time: SMTP, LMTP,
/// POP3, IMAP, FTP and NNTP; IRC; the obsolete Gopher, Finger and Ident;
/// Whois; syslog; and the one-line Daytime and Quote of the Day services.
///
/// Each line is a message holding a start line of tokens, with what the
/// protocol's line shape says as facts: a three-digit reply `code` (and
/// whether the reply `continues` on the next line), POP3's `+OK`/`-ERR`
/// `status`, IMAP's `tag`, IRC's `prefix`, syslog's `facility` and
/// `severity`, and otherwise the `command` and its `arguments`. Text that
/// follows a line and ends with a lone `.` — a message after SMTP's `DATA`,
/// an article in an NNTP multi-line reply, a POP3 listing — is that
/// message's body, read as the Internet Message Format where it is one.
/// IMAP's `{n}` literals carry their bytes in the body of their line.
///
/// Some replies open a body only after some commands: POP3's `+OK` and
/// NNTP's `211`. Without the command, such a reply takes the lines up to a
/// lone `.` as its body only when none of them is itself a reply.
pub struct LineProtocol {
    name: GrammarName,
    style: Style,
    /// Commands whose message is followed by a body ending in `.`.
    data_commands: &'static [&'static str],
    /// Reply codes followed by a body ending in `.`.
    multiline_codes: &'static [u16],
    /// Of those, the codes that some commands' replies use without a body.
    ambiguous_codes: &'static [u16],
}

impl LineProtocol {
    /// SMTP.
    pub fn smtp() -> Self {
        Self::coded("smtp", &["DATA"], &[], &[])
    }

    /// LMTP, SMTP's local delivery variant.
    pub fn lmtp() -> Self {
        Self::coded("lmtp", &["DATA"], &[], &[])
    }

    /// FTP's control connection.
    pub fn ftp() -> Self {
        Self::coded("ftp", &[], &[], &[])
    }

    /// NNTP. `211` is GROUP's one-line reply and LISTGROUP's listing.
    pub fn nntp() -> Self {
        Self::coded(
            "nntp",
            &[],
            &[100, 101, 211, 215, 220, 221, 222, 224, 225, 230, 231],
            &[211],
        )
    }

    /// POP3.
    pub fn pop3() -> Self {
        Self::with("pop3", Style::Status)
    }

    /// IMAP.
    pub fn imap() -> Self {
        Self::with("imap", Style::Tagged)
    }

    /// Every line protocol: those above; IRC; syslog, BSD (RFC 3164) and
    /// structured (RFC 5424); Whois; the obsolete Gopher, Finger and Ident;
    /// Daytime (RFC 867) and Quote of the Day (RFC 865).
    pub fn all() -> [Self; 14] {
        [
            Self::smtp(),
            Self::lmtp(),
            Self::ftp(),
            Self::nntp(),
            Self::pop3(),
            Self::imap(),
            Self::with("irc", Style::Prefixed),
            Self::with("syslog", Style::Syslog),
            Self::with("whois", Style::Plain),
            Self::with("gopher", Style::Plain),
            Self::with("finger", Style::Plain),
            Self::with("ident", Style::Plain),
            Self::with("daytime", Style::Plain),
            Self::with("qotd", Style::Plain),
        ]
    }

    fn coded(
        name: &str,
        data_commands: &'static [&'static str],
        multiline_codes: &'static [u16],
        ambiguous_codes: &'static [u16],
    ) -> Self {
        Self {
            name: name.parse().expect("listed"),
            style: Style::Coded,
            data_commands,
            multiline_codes,
            ambiguous_codes,
        }
    }

    fn with(name: &str, style: Style) -> Self {
        Self {
            name: name.parse().expect("listed"),
            style,
            data_commands: &[],
            multiline_codes: &[],
            ambiguous_codes: &[],
        }
    }
}

impl Dissector for LineProtocol {
    fn protocol(&self) -> GrammarName {
        self.name
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let bytes = unit.bytes();
        let mut at = 0;
        while at < bytes.len() {
            // The last line of a datagram, or of a segment cut mid-line, has no end.
            let (line, ended) = match Line::at(bytes, at) {
                Some(line) => (line, true),
                None => (
                    Line {
                        text: at..bytes.len(),
                        next: bytes.len(),
                    },
                    false,
                ),
            };
            let mut facts = self.facts(&bytes[line.text.clone()], at)?;
            let opens_body = self.opens_body(&facts);
            let ambiguous = self.ambiguous(&facts);
            if !ended {
                facts.push(("unterminated", FieldValue::Flag(true)));
            }
            let start_line = line_node(unit, WireNode::StartLine, &line, facts)?;
            let mut children = vec![start_line];
            let mut end = line.next;
            if self.style == Style::Tagged {
                end = literals(unit, &line, &mut children)?;
            } else if opens_body
                && let Some((body, after)) =
                    dotted_body(unit, end, |line| ambiguous && self.is_reply(line))?
            {
                children.push(body);
                end = after;
            }
            let message = unit.node(WireNode::Message, at..end, Vec::new(), &children)?;
            unit.message(message);
            at = end;
        }
        Ok(Handoff::none())
    }
}

impl LineProtocol {
    /// What a line's shape says, by the protocol's style.
    fn facts(&self, line: &[u8], at: usize) -> Result<Vec<(&'static str, FieldValue)>, NetError> {
        let line = text(line);
        let (first, rest) = match line.split_once(' ') {
            Some((first, rest)) => (first, rest),
            None => (line.as_str(), ""),
        };
        let mut facts = Vec::new();
        match self.style {
            Style::Coded => {
                let bytes = line.as_bytes();
                let coded = bytes.len() >= 3
                    && bytes[..3].iter().all(u8::is_ascii_digit)
                    && matches!(bytes.get(3), None | Some(b' ' | b'-'));
                if coded {
                    let code: u16 = line[..3].parse().expect("three digits");
                    facts.push(("code", FieldValue::Unsigned(code.into())));
                    facts.push(("continues", FieldValue::Flag(bytes.get(3) == Some(&b'-'))));
                    let rest = line.get(4..).unwrap_or("");
                    facts.push(("text", FieldValue::Text(rest.to_string())));
                } else {
                    command(&mut facts, first, rest);
                }
            }
            Style::Status if first == "+OK" || first == "-ERR" || first == "+" => {
                facts.push(("status", FieldValue::Text(first.to_string())));
                facts.push(("text", FieldValue::Text(rest.to_string())));
            }
            Style::Tagged => {
                facts.push(("tag", FieldValue::Text(first.to_string())));
                let (verb, arguments) = rest.split_once(' ').unwrap_or((rest, ""));
                command(&mut facts, verb, arguments);
            }
            Style::Prefixed if first.starts_with(':') => {
                facts.push(("prefix", FieldValue::Text(first[1..].to_string())));
                let (verb, arguments) = rest.split_once(' ').unwrap_or((rest, ""));
                command(&mut facts, verb, arguments);
            }
            Style::Syslog => {
                let priority = line
                    .strip_prefix('<')
                    .and_then(|tail| tail.split_once('>'))
                    .and_then(|(digits, _)| digits.parse::<u8>().ok())
                    .filter(|&priority| priority < 192)
                    .ok_or_else(|| {
                        NetError::Malformed(format!("syslog line at {at} has no <priority>"))
                    })?;
                facts.push(("facility", FieldValue::Unsigned((priority >> 3).into())));
                facts.push(("severity", FieldValue::Unsigned((priority & 7).into())));
            }
            Style::Plain => {}
            _ => command(&mut facts, first, rest),
        }
        Ok(facts)
    }

    /// Whether a reply with these facts opens a body only after some commands.
    fn ambiguous(&self, facts: &[(&str, FieldValue)]) -> bool {
        facts.iter().any(|(key, value)| match (*key, value) {
            ("code", FieldValue::Unsigned(code)) => self
                .ambiguous_codes
                .iter()
                .any(|multi| u64::from(*multi) == *code),
            ("status", FieldValue::Text(status)) => status == "+OK",
            _ => false,
        })
    }

    /// Whether a line is a reply of this protocol: a code and a space or
    /// dash, or POP3's `+OK` or `-ERR`.
    fn is_reply(&self, line: &[u8]) -> bool {
        match self.style {
            Style::Coded => {
                line.len() >= 4
                    && line[..3].iter().all(u8::is_ascii_digit)
                    && matches!(line[3], b' ' | b'-')
            }
            Style::Status => line.starts_with(b"+OK") || line.starts_with(b"-ERR"),
            _ => false,
        }
    }

    /// Whether a line with these facts is followed by a body ending in `.`.
    fn opens_body(&self, facts: &[(&str, FieldValue)]) -> bool {
        facts.iter().any(|(key, value)| match (*key, value) {
            ("command", FieldValue::Text(verb)) => self
                .data_commands
                .iter()
                .any(|data| data.eq_ignore_ascii_case(verb)),
            ("code", FieldValue::Unsigned(code)) => self
                .multiline_codes
                .iter()
                .any(|multi| u64::from(*multi) == *code),
            ("status", FieldValue::Text(status)) => status == "+OK",
            _ => false,
        })
    }
}

fn command(facts: &mut Vec<(&'static str, FieldValue)>, verb: &str, arguments: &str) {
    facts.push(("command", FieldValue::Text(verb.to_string())));
    if !arguments.is_empty() {
        facts.push(("arguments", FieldValue::Text(arguments.to_string())));
    }
}

/// The lines from `at` through a line holding only `.` (RFC 5321 §4.5.2), as
/// a body: an Internet Message when it begins with header fields, and its
/// tokens otherwise. A lone `.` at once is an empty body. `None` when no
/// such line follows in these bytes, or a line before it is one `stop` says
/// cannot be in the body.
fn dotted_body(
    unit: &mut UnitWriter<'_>,
    at: usize,
    stop: impl Fn(&[u8]) -> bool,
) -> Result<Option<(NodeId, usize)>, NetError> {
    let bytes = unit.bytes();
    let mut cursor = at;
    let terminator = loop {
        let Some(line) = Line::at(bytes, cursor) else {
            return Ok(None);
        };
        let text = &bytes[line.text.clone()];
        if text == b"." {
            break line;
        }
        if stop(text) {
            return Ok(None);
        }
        cursor = line.next;
    };
    let content = at..terminator.text.start;
    let mark = unit.mark();
    let mut children = match super::imf::message(unit, content.clone()) {
        Ok(message) => vec![message],
        Err(_) => {
            unit.rollback(mark);
            tokens(unit, content)?
        }
    };
    children.extend(tokens(unit, terminator.whole())?);
    let body = unit.node(
        WireNode::Body,
        at..terminator.next,
        vec![("framing", FieldValue::Text("dot".to_string()))],
        &children,
    )?;
    Ok(Some((body, terminator.next)))
}

/// IMAP literals: a line ending in `{n}` is followed by `n` bytes and the
/// rest of the line, as many times as it says so. The literal bytes are a
/// body, and the continuation lines are tokens of the message.
fn literals(
    unit: &mut UnitWriter<'_>,
    line: &Line,
    children: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let bytes = unit.bytes();
    let mut current = line.clone();
    loop {
        let text_bytes = &bytes[current.text.clone()];
        let Some(size) = text_bytes
            .strip_suffix(b"}")
            .and_then(|head| {
                head.iter()
                    .rposition(|&b| b == b'{')
                    .map(|open| &head[open + 1..])
            })
            .map(|digits| text(digits.strip_suffix(b"+").unwrap_or(digits)))
            .and_then(|digits| digits.parse::<usize>().ok())
        else {
            return Ok(current.next);
        };
        let data = current.next..current.next.saturating_add(size);
        if data.end > bytes.len() {
            let cut = unit.make_payload(data.start..bytes.len(), PayloadReason::Truncated, None)?;
            children.push(unit.node(
                WireNode::Body,
                data.start..bytes.len(),
                vec![("framing", FieldValue::Text("literal".to_string()))],
                &[cut],
            )?);
            return Ok(bytes.len());
        }
        let literal = unit.make_payload(data.clone(), PayloadReason::Data, None)?;
        children.push(unit.node(
            WireNode::Body,
            data.clone(),
            vec![("framing", FieldValue::Text("literal".to_string()))],
            &[literal],
        )?);
        let Some(rest) = Line::at(bytes, data.end) else {
            let tail = data.end..bytes.len();
            if !tail.is_empty() {
                children.extend(tokens(unit, tail)?);
            }
            return Ok(bytes.len());
        };
        children.extend(tokens(unit, rest.whole())?);
        current = rest;
    }
}
