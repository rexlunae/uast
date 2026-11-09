//! Object identifiers: their encoding, and the names of the few that the
//! protocols read here use most.

/// The contents of an OBJECT IDENTIFIER in dotted form (X.690 §8.19): the
/// first subidentifier holds the first two arcs.
pub(crate) fn dotted(contents: &[u8]) -> Option<String> {
    if contents.is_empty() || contents.last()? & 0x80 != 0 {
        return None;
    }
    let mut arcs: Vec<u64> = Vec::new();
    let mut value = 0u64;
    for &octet in contents {
        if value > u64::MAX >> 7 {
            return None;
        }
        value = value << 7 | u64::from(octet & 0x7f);
        if octet & 0x80 == 0 {
            if arcs.is_empty() {
                let first = (value / 40).min(2);
                arcs.push(first);
                arcs.push(value - first * 40);
            } else {
                arcs.push(value);
            }
            value = 0;
        }
    }
    Some(
        arcs.iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// The registered name of a well-known object identifier.
pub(crate) fn name(dotted: &str) -> Option<&'static str> {
    Some(match dotted {
        // X.520 attribute types, as RFC 4514 abbreviates them.
        "2.5.4.3" => "CN",
        "2.5.4.4" => "SN",
        "2.5.4.5" => "serialNumber",
        "2.5.4.6" => "C",
        "2.5.4.7" => "L",
        "2.5.4.8" => "ST",
        "2.5.4.9" => "street",
        "2.5.4.10" => "O",
        "2.5.4.11" => "OU",
        "2.5.4.12" => "title",
        "0.9.2342.19200300.100.1.25" => "DC",
        "0.9.2342.19200300.100.1.1" => "UID",
        "1.2.840.113549.1.9.1" => "emailAddress",
        // Public key and signature algorithms.
        "1.2.840.113549.1.1.1" => "rsaEncryption",
        "1.2.840.113549.1.1.4" => "md5WithRSAEncryption",
        "1.2.840.113549.1.1.5" => "sha1WithRSAEncryption",
        "1.2.840.113549.1.1.10" => "rsassa-pss",
        "1.2.840.113549.1.1.11" => "sha256WithRSAEncryption",
        "1.2.840.113549.1.1.12" => "sha384WithRSAEncryption",
        "1.2.840.113549.1.1.13" => "sha512WithRSAEncryption",
        "1.2.840.10045.2.1" => "ecPublicKey",
        "1.2.840.10045.3.1.7" => "prime256v1",
        "1.3.132.0.34" => "secp384r1",
        "1.2.840.10045.4.3.2" => "ecdsa-with-SHA256",
        "1.2.840.10045.4.3.3" => "ecdsa-with-SHA384",
        "1.3.101.112" => "Ed25519",
        // Certificate extensions (RFC 5280 §4.2).
        "2.5.29.14" => "subjectKeyIdentifier",
        "2.5.29.15" => "keyUsage",
        "2.5.29.17" => "subjectAltName",
        "2.5.29.18" => "issuerAltName",
        "2.5.29.19" => "basicConstraints",
        "2.5.29.31" => "cRLDistributionPoints",
        "2.5.29.32" => "certificatePolicies",
        "2.5.29.35" => "authorityKeyIdentifier",
        "2.5.29.37" => "extKeyUsage",
        "1.3.6.1.5.5.7.1.1" => "authorityInfoAccess",
        "1.3.6.1.5.5.7.3.1" => "serverAuth",
        "1.3.6.1.5.5.7.3.2" => "clientAuth",
        // The SNMP system group (RFC 3418).
        "1.3.6.1.2.1.1.1.0" => "sysDescr.0",
        "1.3.6.1.2.1.1.2.0" => "sysObjectID.0",
        "1.3.6.1.2.1.1.3.0" => "sysUpTime.0",
        "1.3.6.1.2.1.1.4.0" => "sysContact.0",
        "1.3.6.1.2.1.1.5.0" => "sysName.0",
        "1.3.6.1.2.1.1.6.0" => "sysLocation.0",
        "1.3.6.1.6.3.1.1.4.1.0" => "snmpTrapOID.0",
        // LDAP extended operations.
        "1.3.6.1.4.1.1466.20037" => "StartTLS",
        "1.3.6.1.4.1.4203.1.11.3" => "WhoAmI",
        _ => return None,
    })
}
