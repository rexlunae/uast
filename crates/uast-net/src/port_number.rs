use crate::Transport;
use crate::ether_type::lookup;
use crate::port_transports::On;
use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::Grammar;

/// A TCP, UDP, SCTP or DCCP port number.
///
/// A well-known port is a **hint**, not a proof: anything can run on 443. A
/// reader that reaches a protocol by port may find the bytes are not that
/// protocol and refuse, and the payload then stays undecoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PortNumber(pub u16);

impl PortNumber {
    /// The IANA well-known and registered ports this repository names a protocol for.
    const PROTOCOLS: &'static [(u16, On, &'static str)] = &[
        (7, On::Both, "echo"),
        (9, On::Both, "discard"),
        (13, On::Both, "daytime"),
        (17, On::Both, "qotd"),
        (19, On::Both, "chargen"),
        (20, On::Tcp, "ftp"),
        (21, On::Tcp, "ftp"),
        (22, On::Tcp, "ssh"),
        (23, On::Tcp, "telnet"),
        (25, On::Tcp, "smtp"),
        (37, On::Both, "time"),
        (43, On::Tcp, "whois"),
        (49, On::Tcp, "tacacs+"),
        (53, On::Both, "dns"),
        (67, On::Udp, "dhcp"),
        (68, On::Udp, "dhcp"),
        (69, On::Udp, "tftp"),
        (70, On::Tcp, "gopher"),
        (79, On::Tcp, "finger"),
        (80, On::Tcp, "http"),
        (88, On::Both, "kerberos"),
        (110, On::Tcp, "pop3"),
        (111, On::Both, "onc-rpc"),
        (113, On::Tcp, "ident"),
        (119, On::Tcp, "nntp"),
        (123, On::Udp, "ntp"),
        (135, On::Both, "dce-rpc"),
        (137, On::Udp, "netbios"),
        (138, On::Udp, "netbios"),
        (139, On::Tcp, "netbios"),
        (143, On::Tcp, "imap"),
        (161, On::Udp, "snmp"),
        (162, On::Udp, "snmp"),
        (177, On::Udp, "x11"),
        (179, On::Tcp, "bgp"),
        (194, On::Tcp, "irc"),
        (210, On::Tcp, "wais"),
        (389, On::Both, "ldap"),
        (443, On::Tcp, "tls"),
        (443, On::Udp, "quic"),
        (445, On::Tcp, "smb"),
        (465, On::Tcp, "tls"),
        (500, On::Udp, "ike"),
        (502, On::Tcp, "modbus"),
        (512, On::Tcp, "rexec"),
        (513, On::Tcp, "rlogin"),
        (514, On::Tcp, "rsh"),
        (514, On::Udp, "syslog"),
        (515, On::Tcp, "lpd"),
        (520, On::Udp, "rip"),
        (521, On::Udp, "ripng"),
        (524, On::Both, "ncp"),
        (540, On::Tcp, "uucp"),
        (546, On::Udp, "dhcpv6"),
        (547, On::Udp, "dhcpv6"),
        (548, On::Tcp, "afp"),
        (554, On::Both, "rtsp"),
        (563, On::Tcp, "tls"),
        (636, On::Tcp, "tls"),
        (853, On::Tcp, "tls"),
        (990, On::Tcp, "tls"),
        (992, On::Tcp, "tls"),
        (993, On::Tcp, "tls"),
        (994, On::Tcp, "tls"),
        (995, On::Tcp, "tls"),
        (1080, On::Tcp, "socks"),
        (1194, On::Both, "openvpn"),
        (1701, On::Udp, "l2tp"),
        (1723, On::Tcp, "pptp"),
        (1812, On::Udp, "radius"),
        (1813, On::Udp, "radius"),
        (1883, On::Tcp, "mqtt"),
        (2049, On::Both, "nfs"),
        (3389, On::Tcp, "rdp"),
        (3478, On::Both, "stun"),
        (3868, On::Tcp, "diameter"),
        (4500, On::Udp, "ike"),
        (4789, On::Udp, "vxlan"),
        (5060, On::Both, "sip"),
        (5061, On::Tcp, "tls"),
        (5222, On::Tcp, "xmpp"),
        (5353, On::Udp, "mdns"),
        (5355, On::Both, "llmnr"),
        (5672, On::Tcp, "amqp"),
        (5683, On::Udp, "coap"),
        (5684, On::Udp, "dtls"),
        (5900, On::Tcp, "rfb"),
        (6000, On::Tcp, "x11"),
        (6379, On::Tcp, "resp"),
        (6667, On::Tcp, "irc"),
        (6881, On::Tcp, "bittorrent"),
        (11211, On::Both, "memcached"),
        (20000, On::Both, "dnp3"),
        (51820, On::Udp, "wireguard"),
        (61613, On::Tcp, "stomp"),
    ];

    /// The protocol registered on this port for a transport, when there is one.
    pub fn protocol(self, transport: Transport) -> Option<Grammar> {
        let rows: Vec<(u16, &str)> = Self::PROTOCOLS
            .iter()
            .filter(|(_, on, _)| on.covers(transport))
            .map(|(port, _, name)| (*port, *name))
            .collect();
        lookup(&rows, self.0)
    }

    /// The protocol a conversation between two ports is most likely written in:
    /// the lower port's when both are registered, since servers listen on the
    /// low, registered one and clients pick a high one.
    pub fn conversation(a: Self, b: Self, transport: Transport) -> Option<Grammar> {
        let (low, high) = if a.0 <= b.0 { (a, b) } else { (b, a) };
        low.protocol(transport).or_else(|| high.protocol(transport))
    }
}

impl fmt::Display for PortNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::PortNumber;
    use crate::Transport;
    use crate::port_transports::On;

    #[test]
    fn every_registered_port_names_a_catalogued_protocol() {
        for (port, on, name) in PortNumber::PROTOCOLS {
            let transport = if *on == On::Udp {
                Transport::Udp
            } else {
                Transport::Tcp
            };
            let grammar = PortNumber(*port)
                .protocol(transport)
                .unwrap_or_else(|| panic!("{port} {name}"));
            assert!(grammar.name.protocol().is_some(), "{name}");
        }
    }

    #[test]
    fn the_transport_and_the_lower_port_decide() {
        let name = |port: u16, transport| {
            PortNumber(port)
                .protocol(transport)
                .map(|grammar| grammar.name.as_str())
        };
        assert_eq!(name(514, Transport::Tcp), Some("rsh"));
        assert_eq!(name(514, Transport::Udp), Some("syslog"));
        assert_eq!(name(443, Transport::Udp), Some("quic"));
        assert_eq!(name(80, Transport::Udp), None);
        let http = PortNumber::conversation(PortNumber(51234), PortNumber(80), Transport::Tcp);
        assert_eq!(http.unwrap().name.as_str(), "http");
        assert_eq!(
            PortNumber::conversation(PortNumber(40000), PortNumber(40001), Transport::Tcp),
            None
        );
    }
}
