//! Checked descriptions of the C ABI types ctypes passes to libffi.
use libffi::middle::Type;
use uast_eval::Value;

#[derive(Clone)]
pub(crate) enum FfiType {
    Void,
    Signed(usize),
    Unsigned(usize),
    Float(usize),
    Pointer,
    Record(Vec<FfiType>),
}

impl FfiType {
    pub fn parse(value: &Value) -> Result<Self, String> {
        match value {
            Value::Str(name) => Ok(match &**name {
                "void" => Self::Void,
                "i8" => Self::Signed(1),
                "i16" => Self::Signed(2),
                "i32" => Self::Signed(4),
                "i64" => Self::Signed(8),
                "u8" => Self::Unsigned(1),
                "u16" => Self::Unsigned(2),
                "u32" => Self::Unsigned(4),
                "u64" => Self::Unsigned(8),
                "f32" => Self::Float(4),
                "f64" => Self::Float(8),
                "pointer" => Self::Pointer,
                _ => return Err(format!("unsupported ctypes ABI type {name}")),
            }),
            Value::Tuple(fields) => {
                if fields.is_empty() {
                    return Err("empty C records cannot be passed by value".into());
                }
                Ok(Self::Record(
                    fields.iter().map(Self::parse).collect::<Result<_, _>>()?,
                ))
            }
            _ => Err("invalid ctypes ABI description".into()),
        }
    }

    pub fn abi(&self) -> Type {
        match self {
            Self::Void => Type::void(),
            Self::Signed(1) => Type::i8(),
            Self::Signed(2) => Type::i16(),
            Self::Signed(4) => Type::i32(),
            Self::Signed(_) => Type::i64(),
            Self::Unsigned(1) => Type::u8(),
            Self::Unsigned(2) => Type::u16(),
            Self::Unsigned(4) => Type::u32(),
            Self::Unsigned(_) => Type::u64(),
            Self::Float(4) => Type::f32(),
            Self::Float(_) => Type::f64(),
            Self::Pointer => Type::pointer(),
            Self::Record(fields) => Type::structure(fields.iter().map(Self::abi)),
        }
    }

    pub fn layout(&self) -> Result<(usize, usize), String> {
        match self {
            Self::Void => Ok((0, 1)),
            Self::Signed(n) | Self::Unsigned(n) | Self::Float(n) => Ok((*n, *n)),
            Self::Pointer => Ok((std::mem::size_of::<usize>(), std::mem::align_of::<usize>())),
            Self::Record(fields) => {
                let mut size = 0usize;
                let mut align = 1;
                for f in fields {
                    let (n, a) = f.layout()?;
                    align = align.max(a);
                    size = Self::align(size, a)?
                        .checked_add(n)
                        .ok_or("ctypes type is too large")?;
                }
                Ok((Self::align(size, align)?, align))
            }
        }
    }

    fn align(size: usize, align: usize) -> Result<usize, String> {
        size.checked_add(align - 1)
            .map(|n| n & !(align - 1))
            .ok_or("ctypes type is too large".into())
    }
}
