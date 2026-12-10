/// The C++ version a `-std=` flag names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CxxVersion {
    /// `98` or `03`.
    Cxx98,
    /// `11` or `0x`.
    Cxx11,
    /// `14` or `1y`.
    Cxx14,
    /// `17` or `1z`.
    Cxx17,
    /// `20` or `2a`.
    Cxx20,
    /// `23` or `2b`.
    Cxx23,
    /// `26` or `2c`.
    Cxx26,
    /// What this reader does not know, as it was written: read as the
    /// baseline the profile is taken against, as an unknown `-std=` is.
    Other(String),
}

impl CxxVersion {
    /// The version a spelling after `c++` names (`17`, `1z`).
    pub fn from_name(name: &str) -> CxxVersion {
        match name {
            "98" | "03" => CxxVersion::Cxx98,
            "11" | "0x" => CxxVersion::Cxx11,
            "14" | "1y" => CxxVersion::Cxx14,
            "17" | "1z" => CxxVersion::Cxx17,
            "20" | "2a" => CxxVersion::Cxx20,
            "23" | "2b" => CxxVersion::Cxx23,
            "26" | "2c" => CxxVersion::Cxx26,
            other => CxxVersion::Other(other.to_string()),
        }
    }

    /// The canonical spelling after `c++`.
    pub fn as_str(&self) -> &str {
        match self {
            CxxVersion::Cxx98 => "98",
            CxxVersion::Cxx11 => "11",
            CxxVersion::Cxx14 => "14",
            CxxVersion::Cxx17 => "17",
            CxxVersion::Cxx20 => "20",
            CxxVersion::Cxx23 => "23",
            CxxVersion::Cxx26 => "26",
            CxxVersion::Other(s) => s,
        }
    }
}
