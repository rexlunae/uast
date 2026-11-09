//! Remote procedure calls and file sharing: ONC RPC with NFS, DCE/RPC,
//! SMB 1, 2 and 3, and NetWare's NCP.

mod dce_reader;
mod dce_rpc;
mod ncp;
mod nfs;
mod onc_rpc;
mod rpc_program;
mod smb;
mod smb1;
mod smb2;
mod xdr;

#[cfg(test)]
mod tests;

pub use dce_rpc::DceRpc;
pub use ncp::Ncp;
pub use onc_rpc::OncRpc;
pub use smb::Smb;

use crate::DissectorTable;

/// Registers the readers for remote calls and file sharing.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(DceRpc);
    table.register(Ncp);
    for reader in OncRpc::all() {
        table.register(reader);
    }
    table.register(Smb);
}
