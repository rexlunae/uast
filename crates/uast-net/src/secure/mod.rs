//! Secured protocols, read up to the point of encryption: SSL 2.0 and 3.0,
//! TLS 1.0 to 1.3, DTLS, SSH 1 and 2, and IKE.
//!
//! Everything sent in the clear is read — hellos and their extensions,
//! certificate chains as X.509, key exchange offers, identification lines —
//! and what is sealed stays a payload whose reason is `encrypted`.
//! Decrypting with keys is not attempted.

mod dtls;
mod extensions;
mod handshake;
mod ike;
mod ike_payloads;
mod side;
mod ssh;
mod ssh_messages;
mod ssl2;
mod tls;
mod versions;
mod wire;

#[cfg(test)]
mod tests;

pub use dtls::Dtls;
pub use ike::Ike;
pub use ssh::Ssh;
pub use tls::Tls;

use crate::DissectorTable;

/// Registers the secured protocols' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    for reader in Tls::all() {
        table.register(reader);
    }
    table.register(Dtls);
    table.register(Ssh);
    table.register(Ike);
}
