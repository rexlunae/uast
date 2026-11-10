/// What a line protocol's lines say, by their shape.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineStyle {
    /// Commands, and replies that begin with a three-digit code (SMTP, FTP, NNTP).
    Coded,
    /// Commands, and replies that begin `+OK` or `-ERR` (POP3).
    Status,
    /// Every line begins with a tag (IMAP).
    Tagged,
    /// A line may begin with `:` and its origin (IRC).
    Prefixed,
    /// A line begins with `<priority>` (syslog).
    Syslog,
    /// Lines are text with no shape of their own.
    Plain,
}
