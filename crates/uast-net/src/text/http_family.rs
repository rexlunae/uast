use uast_core::GrammarName;

/// The protocols written in HTTP's shape, which differ in their version's
/// prefix and in how their messages are framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HttpFamily {
    /// HTTP itself: its requests may omit their version (HTTP/0.9), its
    /// responses may be framed by close, and some statuses have no body.
    Http,
    /// The Real Time Streaming Protocol.
    Rtsp,
    /// The Session Initiation Protocol, which has a compact `l` header for
    /// its length and no chunked bodies.
    Sip,
}

impl HttpFamily {
    /// The protocol's grammar.
    pub(crate) fn name(self) -> GrammarName {
        match self {
            Self::Http => "http",
            Self::Rtsp => "rtsp",
            Self::Sip => "sip",
        }
        .parse()
        .expect("listed")
    }

    /// What a version begins with: `HTTP/`, `RTSP/`, `SIP/`.
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            Self::Http => "HTTP/",
            Self::Rtsp => "RTSP/",
            Self::Sip => "SIP/",
        }
    }
}
