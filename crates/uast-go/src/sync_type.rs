/// The `sync` package types the frontend models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SyncType {
    Mutex,
    RwMutex,
    WaitGroup,
}

impl SyncType {
    pub(crate) fn from_go_name(name: &str) -> Option<Self> {
        match name {
            "sync.Mutex" => Some(Self::Mutex),
            "sync.RWMutex" => Some(Self::RwMutex),
            "sync.WaitGroup" => Some(Self::WaitGroup),
            _ => None,
        }
    }

    pub(crate) fn record_name(self) -> &'static str {
        match self {
            Self::Mutex => "__go_sync_Mutex",
            Self::RwMutex => "__go_sync_RwMutex",
            Self::WaitGroup => "__go_sync_WaitGroup",
        }
    }

    pub(crate) fn all() -> [Self; 3] {
        [Self::Mutex, Self::RwMutex, Self::WaitGroup]
    }
}
