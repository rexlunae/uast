use std::collections::HashMap;

use wasmparser::{KnownCustom, Name, Parser, Payload, TypeRef};

use crate::MachineCodeError;
use crate::wasm_reader::decoder;

/// What a WebAssembly module says about its functions, gathered before its code is
/// read, since the name section comes after the code: how many functions it imports,
/// the name of each function the name section names, and whether a memory or table is
/// 64-bit.
pub(crate) struct ModuleSurvey {
    pub(crate) imported_functions: u32,
    pub(crate) names: HashMap<u32, String>,
    pub(crate) wide: bool,
}

impl ModuleSurvey {
    /// The imported functions, the function names and the memory width of `bytes`.
    pub(crate) fn of(bytes: &[u8]) -> Result<Self, MachineCodeError> {
        let mut module = Self {
            imported_functions: 0,
            names: HashMap::new(),
            wide: false,
        };
        for payload in Parser::new(0).parse_all(bytes) {
            match payload.map_err(decoder)? {
                Payload::ImportSection(reader) => {
                    for import in reader.into_imports() {
                        match import.map_err(decoder)?.ty {
                            TypeRef::Func(_) | TypeRef::FuncExact(_) => {
                                module.imported_functions += 1;
                            }
                            TypeRef::Memory(memory) => module.wide |= memory.memory64,
                            TypeRef::Table(table) => module.wide |= table.table64,
                            _ => {}
                        }
                    }
                }
                Payload::MemorySection(reader) => {
                    for memory in reader {
                        module.wide |= memory.map_err(decoder)?.memory64;
                    }
                }
                Payload::TableSection(reader) => {
                    for table in reader {
                        module.wide |= table.map_err(decoder)?.ty.table64;
                    }
                }
                Payload::CustomSection(custom) => {
                    if let KnownCustom::Name(names) = custom.as_known() {
                        // A malformed name section names nothing; the code still reads.
                        for name in names.into_iter().flatten() {
                            if let Name::Function(map) = name {
                                for naming in map.into_iter().flatten() {
                                    module.names.insert(naming.index, naming.name.to_string());
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(module)
    }
}
