//! The protocol versions SSL, TLS and DTLS write as two bytes, and the
//! registry names of the numbers their handshakes carry.

/// The grammar and version a two-byte protocol version names: `0x0303` is
/// TLS 1.2, `0x0300` SSL 3.0, `0xFEFD` DTLS 1.2.
pub(super) fn grammar_version(value: u16) -> Option<(&'static str, &'static str)> {
    Some(match value {
        0x0002 => ("ssl", "2.0"),
        0x0300 => ("ssl", "3.0"),
        0x0301 => ("tls", "1.0"),
        0x0302 => ("tls", "1.1"),
        0x0303 => ("tls", "1.2"),
        0x0304 => ("tls", "1.3"),
        0xFEFF => ("dtls", "1.0"),
        0xFEFD => ("dtls", "1.2"),
        0xFEFC => ("dtls", "1.3"),
        _ => return None,
    })
}

/// A version as a field holds it: `TLS 1.2`, or the number in hexadecimal
/// for one no specification names (a draft, or a GREASE value).
pub(super) fn version_text(value: u16) -> String {
    match grammar_version(value) {
        Some((grammar, version)) => format!("{} {version}", grammar.to_ascii_uppercase()),
        None => format!("0x{value:04X}"),
    }
}

/// The language a record written in `value` is in: `code:tls@1.2`.
pub(super) fn language(value: u16) -> Option<String> {
    grammar_version(value).map(|(grammar, version)| format!("code:{grammar}@{version}"))
}

/// A handshake message's name (RFC 8446 §4, RFC 6347 §4.3.2).
pub(super) fn handshake_name(kind: u8) -> &'static str {
    match kind {
        0 => "hello_request",
        1 => "client_hello",
        2 => "server_hello",
        3 => "hello_verify_request",
        4 => "new_session_ticket",
        5 => "end_of_early_data",
        6 => "hello_retry_request",
        8 => "encrypted_extensions",
        11 => "certificate",
        12 => "server_key_exchange",
        13 => "certificate_request",
        14 => "server_hello_done",
        15 => "certificate_verify",
        16 => "client_key_exchange",
        20 => "finished",
        21 => "certificate_url",
        22 => "certificate_status",
        24 => "key_update",
        254 => "message_hash",
        _ => "handshake",
    }
}

/// An extension's name (the IANA TLS ExtensionType registry).
pub(super) fn extension_name(kind: u16) -> &'static str {
    match kind {
        0 => "server_name",
        1 => "max_fragment_length",
        5 => "status_request",
        10 => "supported_groups",
        11 => "ec_point_formats",
        13 => "signature_algorithms",
        14 => "use_srtp",
        15 => "heartbeat",
        16 => "application_layer_protocol_negotiation",
        18 => "signed_certificate_timestamp",
        21 => "padding",
        22 => "encrypt_then_mac",
        23 => "extended_master_secret",
        27 => "compress_certificate",
        28 => "record_size_limit",
        35 => "session_ticket",
        41 => "pre_shared_key",
        42 => "early_data",
        43 => "supported_versions",
        44 => "cookie",
        45 => "psk_key_exchange_modes",
        47 => "certificate_authorities",
        49 => "post_handshake_auth",
        50 => "signature_algorithms_cert",
        51 => "key_share",
        57 => "quic_transport_parameters",
        65037 => "encrypted_client_hello",
        65281 => "renegotiation_info",
        _ => "extension",
    }
}
