/// Which grammar an ONC RPC reader is registered for: RPC itself (port
/// 111 and wherever a call is found) or NFS (port 2049), whose calls and
/// replies are RPC messages that carry NFS's procedures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RpcProgram {
    Rpc,
    Nfs,
}

impl RpcProgram {
    /// The grammar's name.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Rpc => "onc-rpc",
            Self::Nfs => "nfs",
        }
    }
}
