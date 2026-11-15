/// One opcode of the pickle machine, by the byte that writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opcode {
    /// `MARK`.
    Mark,
    /// `STOP`.
    Stop,
    /// `POP`.
    Pop,
    /// `POP_MARK`.
    PopMark,
    /// `DUP`.
    Dup,
    /// `FLOAT`.
    Float,
    /// `INT`.
    Int,
    /// `BININT`.
    BinInt,
    /// `BININT1`.
    BinInt1,
    /// `LONG`.
    Long,
    /// `BININT2`.
    BinInt2,
    /// `NONE`.
    None,
    /// `PERSID`.
    PersId,
    /// `BINPERSID`.
    BinPersId,
    /// `REDUCE`.
    Reduce,
    /// `STRING`.
    String,
    /// `BINSTRING`.
    BinString,
    /// `SHORT_BINSTRING`.
    ShortBinString,
    /// `UNICODE`.
    Unicode,
    /// `BINUNICODE`.
    BinUnicode,
    /// `APPEND`.
    Append,
    /// `BUILD`.
    Build,
    /// `GLOBAL`.
    Global,
    /// `DICT`.
    Dict,
    /// `EMPTY_DICT`.
    EmptyDict,
    /// `APPENDS`.
    Appends,
    /// `GET`.
    Get,
    /// `BINGET`.
    BinGet,
    /// `INST`.
    Inst,
    /// `LONG_BINGET`.
    LongBinGet,
    /// `LIST`.
    List,
    /// `EMPTY_LIST`.
    EmptyList,
    /// `OBJ`.
    Obj,
    /// `PUT`.
    Put,
    /// `BINPUT`.
    BinPut,
    /// `LONG_BINPUT`.
    LongBinPut,
    /// `SETITEM`.
    SetItem,
    /// `TUPLE`.
    Tuple,
    /// `EMPTY_TUPLE`.
    EmptyTuple,
    /// `SETITEMS`.
    SetItems,
    /// `BINFLOAT`.
    BinFloat,
    /// `PROTO`.
    Proto,
    /// `NEWOBJ`.
    NewObj,
    /// `EXT1`.
    Ext1,
    /// `EXT2`.
    Ext2,
    /// `EXT4`.
    Ext4,
    /// `TUPLE1`.
    Tuple1,
    /// `TUPLE2`.
    Tuple2,
    /// `TUPLE3`.
    Tuple3,
    /// `NEWTRUE`.
    NewTrue,
    /// `NEWFALSE`.
    NewFalse,
    /// `LONG1`.
    Long1,
    /// `LONG4`.
    Long4,
    /// `BINBYTES`.
    BinBytes,
    /// `SHORT_BINBYTES`.
    ShortBinBytes,
    /// `SHORT_BINUNICODE`.
    ShortBinUnicode,
    /// `BINUNICODE8`.
    BinUnicode8,
    /// `BINBYTES8`.
    BinBytes8,
    /// `EMPTY_SET`.
    EmptySet,
    /// `ADDITEMS`.
    AddItems,
    /// `FROZENSET`.
    FrozenSet,
    /// `NEWOBJ_EX`.
    NewObjEx,
    /// `STACK_GLOBAL`.
    StackGlobal,
    /// `MEMOIZE`.
    Memoize,
    /// `FRAME`.
    Frame,
    /// `BYTEARRAY8`.
    ByteArray8,
    /// `NEXT_BUFFER`.
    NextBuffer,
    /// `READONLY_BUFFER`.
    ReadOnlyBuffer,
}

impl Opcode {
    /// Every opcode.
    pub const ALL: [Self; 68] = [
        Self::Mark,
        Self::Stop,
        Self::Pop,
        Self::PopMark,
        Self::Dup,
        Self::Float,
        Self::Int,
        Self::BinInt,
        Self::BinInt1,
        Self::Long,
        Self::BinInt2,
        Self::None,
        Self::PersId,
        Self::BinPersId,
        Self::Reduce,
        Self::String,
        Self::BinString,
        Self::ShortBinString,
        Self::Unicode,
        Self::BinUnicode,
        Self::Append,
        Self::Build,
        Self::Global,
        Self::Dict,
        Self::EmptyDict,
        Self::Appends,
        Self::Get,
        Self::BinGet,
        Self::Inst,
        Self::LongBinGet,
        Self::List,
        Self::EmptyList,
        Self::Obj,
        Self::Put,
        Self::BinPut,
        Self::LongBinPut,
        Self::SetItem,
        Self::Tuple,
        Self::EmptyTuple,
        Self::SetItems,
        Self::BinFloat,
        Self::Proto,
        Self::NewObj,
        Self::Ext1,
        Self::Ext2,
        Self::Ext4,
        Self::Tuple1,
        Self::Tuple2,
        Self::Tuple3,
        Self::NewTrue,
        Self::NewFalse,
        Self::Long1,
        Self::Long4,
        Self::BinBytes,
        Self::ShortBinBytes,
        Self::ShortBinUnicode,
        Self::BinUnicode8,
        Self::BinBytes8,
        Self::EmptySet,
        Self::AddItems,
        Self::FrozenSet,
        Self::NewObjEx,
        Self::StackGlobal,
        Self::Memoize,
        Self::Frame,
        Self::ByteArray8,
        Self::NextBuffer,
        Self::ReadOnlyBuffer,
    ];

    /// The byte that writes it.
    pub const fn byte(self) -> u8 {
        match self {
            Self::Mark => 0x28,
            Self::Stop => 0x2e,
            Self::Pop => 0x30,
            Self::PopMark => 0x31,
            Self::Dup => 0x32,
            Self::Float => 0x46,
            Self::Int => 0x49,
            Self::BinInt => 0x4a,
            Self::BinInt1 => 0x4b,
            Self::Long => 0x4c,
            Self::BinInt2 => 0x4d,
            Self::None => 0x4e,
            Self::PersId => 0x50,
            Self::BinPersId => 0x51,
            Self::Reduce => 0x52,
            Self::String => 0x53,
            Self::BinString => 0x54,
            Self::ShortBinString => 0x55,
            Self::Unicode => 0x56,
            Self::BinUnicode => 0x58,
            Self::Append => 0x61,
            Self::Build => 0x62,
            Self::Global => 0x63,
            Self::Dict => 0x64,
            Self::EmptyDict => 0x7d,
            Self::Appends => 0x65,
            Self::Get => 0x67,
            Self::BinGet => 0x68,
            Self::Inst => 0x69,
            Self::LongBinGet => 0x6a,
            Self::List => 0x6c,
            Self::EmptyList => 0x5d,
            Self::Obj => 0x6f,
            Self::Put => 0x70,
            Self::BinPut => 0x71,
            Self::LongBinPut => 0x72,
            Self::SetItem => 0x73,
            Self::Tuple => 0x74,
            Self::EmptyTuple => 0x29,
            Self::SetItems => 0x75,
            Self::BinFloat => 0x47,
            Self::Proto => 0x80,
            Self::NewObj => 0x81,
            Self::Ext1 => 0x82,
            Self::Ext2 => 0x83,
            Self::Ext4 => 0x84,
            Self::Tuple1 => 0x85,
            Self::Tuple2 => 0x86,
            Self::Tuple3 => 0x87,
            Self::NewTrue => 0x88,
            Self::NewFalse => 0x89,
            Self::Long1 => 0x8a,
            Self::Long4 => 0x8b,
            Self::BinBytes => 0x42,
            Self::ShortBinBytes => 0x43,
            Self::ShortBinUnicode => 0x8c,
            Self::BinUnicode8 => 0x8d,
            Self::BinBytes8 => 0x8e,
            Self::EmptySet => 0x8f,
            Self::AddItems => 0x90,
            Self::FrozenSet => 0x91,
            Self::NewObjEx => 0x92,
            Self::StackGlobal => 0x93,
            Self::Memoize => 0x94,
            Self::Frame => 0x95,
            Self::ByteArray8 => 0x96,
            Self::NextBuffer => 0x97,
            Self::ReadOnlyBuffer => 0x98,
        }
    }

    /// Its name in CPython's `pickletools`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mark => "MARK",
            Self::Stop => "STOP",
            Self::Pop => "POP",
            Self::PopMark => "POP_MARK",
            Self::Dup => "DUP",
            Self::Float => "FLOAT",
            Self::Int => "INT",
            Self::BinInt => "BININT",
            Self::BinInt1 => "BININT1",
            Self::Long => "LONG",
            Self::BinInt2 => "BININT2",
            Self::None => "NONE",
            Self::PersId => "PERSID",
            Self::BinPersId => "BINPERSID",
            Self::Reduce => "REDUCE",
            Self::String => "STRING",
            Self::BinString => "BINSTRING",
            Self::ShortBinString => "SHORT_BINSTRING",
            Self::Unicode => "UNICODE",
            Self::BinUnicode => "BINUNICODE",
            Self::Append => "APPEND",
            Self::Build => "BUILD",
            Self::Global => "GLOBAL",
            Self::Dict => "DICT",
            Self::EmptyDict => "EMPTY_DICT",
            Self::Appends => "APPENDS",
            Self::Get => "GET",
            Self::BinGet => "BINGET",
            Self::Inst => "INST",
            Self::LongBinGet => "LONG_BINGET",
            Self::List => "LIST",
            Self::EmptyList => "EMPTY_LIST",
            Self::Obj => "OBJ",
            Self::Put => "PUT",
            Self::BinPut => "BINPUT",
            Self::LongBinPut => "LONG_BINPUT",
            Self::SetItem => "SETITEM",
            Self::Tuple => "TUPLE",
            Self::EmptyTuple => "EMPTY_TUPLE",
            Self::SetItems => "SETITEMS",
            Self::BinFloat => "BINFLOAT",
            Self::Proto => "PROTO",
            Self::NewObj => "NEWOBJ",
            Self::Ext1 => "EXT1",
            Self::Ext2 => "EXT2",
            Self::Ext4 => "EXT4",
            Self::Tuple1 => "TUPLE1",
            Self::Tuple2 => "TUPLE2",
            Self::Tuple3 => "TUPLE3",
            Self::NewTrue => "NEWTRUE",
            Self::NewFalse => "NEWFALSE",
            Self::Long1 => "LONG1",
            Self::Long4 => "LONG4",
            Self::BinBytes => "BINBYTES",
            Self::ShortBinBytes => "SHORT_BINBYTES",
            Self::ShortBinUnicode => "SHORT_BINUNICODE",
            Self::BinUnicode8 => "BINUNICODE8",
            Self::BinBytes8 => "BINBYTES8",
            Self::EmptySet => "EMPTY_SET",
            Self::AddItems => "ADDITEMS",
            Self::FrozenSet => "FROZENSET",
            Self::NewObjEx => "NEWOBJ_EX",
            Self::StackGlobal => "STACK_GLOBAL",
            Self::Memoize => "MEMOIZE",
            Self::Frame => "FRAME",
            Self::ByteArray8 => "BYTEARRAY8",
            Self::NextBuffer => "NEXT_BUFFER",
            Self::ReadOnlyBuffer => "READONLY_BUFFER",
        }
    }

    /// Whether this opcode is one of the binary forms protocol 1 added,
    /// which a pickle naming no protocol uses only if it was written in
    /// protocol 1. (`TUPLE2` is not one: CPython writes it in every
    /// protocol for a reduce's state setter.)
    pub const fn shows_protocol_1(self) -> bool {
        matches!(
            self,
            Self::BinInt
                | Self::BinInt1
                | Self::BinInt2
                | Self::BinString
                | Self::ShortBinString
                | Self::BinUnicode
                | Self::BinFloat
                | Self::EmptyList
                | Self::Appends
                | Self::EmptyDict
                | Self::SetItems
                | Self::EmptyTuple
                | Self::PopMark
                | Self::BinGet
                | Self::LongBinGet
                | Self::BinPut
                | Self::LongBinPut
                | Self::BinPersId
                | Self::Obj
        )
    }

    /// The opcode `byte` writes.
    pub const fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            0x28 => Self::Mark,
            0x2e => Self::Stop,
            0x30 => Self::Pop,
            0x31 => Self::PopMark,
            0x32 => Self::Dup,
            0x46 => Self::Float,
            0x49 => Self::Int,
            0x4a => Self::BinInt,
            0x4b => Self::BinInt1,
            0x4c => Self::Long,
            0x4d => Self::BinInt2,
            0x4e => Self::None,
            0x50 => Self::PersId,
            0x51 => Self::BinPersId,
            0x52 => Self::Reduce,
            0x53 => Self::String,
            0x54 => Self::BinString,
            0x55 => Self::ShortBinString,
            0x56 => Self::Unicode,
            0x58 => Self::BinUnicode,
            0x61 => Self::Append,
            0x62 => Self::Build,
            0x63 => Self::Global,
            0x64 => Self::Dict,
            0x7d => Self::EmptyDict,
            0x65 => Self::Appends,
            0x67 => Self::Get,
            0x68 => Self::BinGet,
            0x69 => Self::Inst,
            0x6a => Self::LongBinGet,
            0x6c => Self::List,
            0x5d => Self::EmptyList,
            0x6f => Self::Obj,
            0x70 => Self::Put,
            0x71 => Self::BinPut,
            0x72 => Self::LongBinPut,
            0x73 => Self::SetItem,
            0x74 => Self::Tuple,
            0x29 => Self::EmptyTuple,
            0x75 => Self::SetItems,
            0x47 => Self::BinFloat,
            0x80 => Self::Proto,
            0x81 => Self::NewObj,
            0x82 => Self::Ext1,
            0x83 => Self::Ext2,
            0x84 => Self::Ext4,
            0x85 => Self::Tuple1,
            0x86 => Self::Tuple2,
            0x87 => Self::Tuple3,
            0x88 => Self::NewTrue,
            0x89 => Self::NewFalse,
            0x8a => Self::Long1,
            0x8b => Self::Long4,
            0x42 => Self::BinBytes,
            0x43 => Self::ShortBinBytes,
            0x8c => Self::ShortBinUnicode,
            0x8d => Self::BinUnicode8,
            0x8e => Self::BinBytes8,
            0x8f => Self::EmptySet,
            0x90 => Self::AddItems,
            0x91 => Self::FrozenSet,
            0x92 => Self::NewObjEx,
            0x93 => Self::StackGlobal,
            0x94 => Self::Memoize,
            0x95 => Self::Frame,
            0x96 => Self::ByteArray8,
            0x97 => Self::NextBuffer,
            0x98 => Self::ReadOnlyBuffer,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Opcode;

    #[test]
    fn opcodes_round_trip_through_their_bytes() {
        for op in Opcode::ALL {
            assert_eq!(Opcode::from_byte(op.byte()), Some(op), "{}", op.name());
        }
        assert_eq!(Opcode::from_byte(0xff), None);
    }
}
