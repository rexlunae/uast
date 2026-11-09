/// The core rules of RFC 5234's Appendix B, which every rule list may use
/// without defining.
const CORE_RULES: [&str; 16] = [
    "ALPHA", "BIT", "CHAR", "CR", "CRLF", "CTL", "DIGIT", "DQUOTE", "HEXDIG", "HTAB", "LF", "LWSP",
    "OCTET", "SP", "VCHAR", "WSP",
];

/// Whether `name` is a core rule; rule names are case-insensitive.
pub(super) fn is_core(name: &str) -> bool {
    CORE_RULES
        .iter()
        .any(|core| core.eq_ignore_ascii_case(name))
}
