//! Industrial control protocols: Modbus and DNP3, which SCADA systems use
//! to read and command field devices.

mod dnp3;
mod modbus;

#[cfg(test)]
mod tests;

pub use dnp3::Dnp3;
pub use modbus::Modbus;

use crate::DissectorTable;

/// Registers the industrial protocols' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Dnp3);
    table.register(Modbus);
}
