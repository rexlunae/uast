use crate::Transport;

/// Which transports a table row applies to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum On {
    Tcp,
    Udp,
    Both,
}

impl On {
    pub(crate) fn covers(self, transport: Transport) -> bool {
        match self {
            Self::Both => matches!(transport, Transport::Tcp | Transport::Udp),
            Self::Tcp => transport == Transport::Tcp,
            Self::Udp => matches!(transport, Transport::Udp),
        }
    }
}
