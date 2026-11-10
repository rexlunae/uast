//! Messaging protocols: MQTT and AMQP brokers' wire protocols and CoAP,
//! the web's request and response model for constrained devices.

mod amqp;
mod coap;
mod mqtt;
mod mqtt_properties;

#[cfg(test)]
mod tests;

pub use amqp::Amqp;
pub use coap::Coap;
pub use mqtt::Mqtt;

use crate::DissectorTable;

/// Registers the messaging protocols' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Amqp);
    table.register(Coap);
    table.register(Mqtt);
}
