#[allow(unused_imports)]
use super::*;

#[derive(Default)]
pub(crate) struct Unit {
    pub(crate) typedefs: HashMap<String, CType>,
    pub(crate) signatures: BTreeMap<String, Signature>,
    /// Where each function was first declared: file index and span.
    pub(crate) declared_at: HashMap<String, (usize, Span)>,
    pub(crate) defined: HashSet<String>,
    /// The text of each function definition and constant definition, leaf
    /// by leaf and with its namespace, and the file it was first seen in. Headers
    /// read into several translation units repeat them word for word; a
    /// repeat in a later file is the same definition, kept once.
    pub(crate) definition_texts: HashMap<String, usize>,
    /// Repeated definitions skipped, by file and where they start.
    pub(crate) repeated: HashSet<(usize, u64)>,
    pub(crate) exported: HashSet<String>,
    /// Functions declared `static` so far in each source file: a later
    /// declaration or definition in that file inherits their internal
    /// linkage (C11 6.2.2p4-p5), and one file's `static` does not reach
    /// another.
    pub(crate) static_functions: HashMap<usize, HashSet<String>>,
    /// What each pointer variable a function declares is declared to point
    /// at, by the function's C name and the variable's.
    pub(crate) local_targets: BTreeMap<String, BTreeMap<String, ValueType>>,
    pub(crate) called: BTreeMap<String, (usize, Span)>,
    pub(crate) functions: Vec<Function>,
    pub(crate) entry: Option<String>,
    pub(crate) next_file: usize,
    /// The semantic types, by `TypeId`; a record is a placeholder until its
    /// C definition is seen.
    pub(crate) types: Vec<TypeDefinition>,
    /// Size and alignment of each type, once complete.
    pub(crate) layouts: Vec<Option<Layout>>,
    /// The C view of each record type, by `TypeId`.
    pub(crate) records: HashMap<TypeId, CRecord>,
    /// Struct and union tags.
    pub(crate) tags: HashMap<String, TypeId>,
    /// Array types, by element and length.
    pub(crate) arrays: HashMap<(ValueType, u64), TypeId>,
    /// Records with no tag, by file and where their definition starts.
    pub(crate) anonymous_records: HashMap<(usize, u64), TypeId>,
    /// Global variables by name: their C type, and whether a declaration
    /// defines them.
    pub(crate) global_types: HashMap<String, CType>,
    pub(crate) globals: Vec<Global>,
    /// Index of each global in `globals`.
    pub(crate) global_index: HashMap<String, usize>,
    /// Globals a definition gives an initializer.
    pub(crate) initialized: HashSet<String>,
    /// Globals whose address is taken: every access goes through memory.
    pub(crate) memory_globals: HashSet<String>,
    /// Globals the program reads or writes, and where first.
    pub(crate) used_globals: BTreeMap<String, (usize, Span)>,
    /// File-scope variables with external linkage (not `static` and not in
    /// an unnamed namespace).
    pub(crate) external_globals: HashSet<String>,
    /// Whether the input is a unit of a program lowered in parts and
    /// merged, so a global it declares `extern` and no file here defines
    /// is another unit's rather than an error.
    pub(crate) separate_units: bool,
    /// String literals' globals, by contents.
    pub(crate) strings: HashMap<Vec<u8>, String>,
    /// C++ namespaces seen, by kept name.
    pub(crate) namespaces: HashSet<String>,
    /// Whether a function the input calls but declares nowhere is taken as
    /// one from a header the input does not have, typed from its uses.
    pub(crate) externs_from_use: bool,
    /// Those functions, by name.
    pub(crate) externs: BTreeMap<String, ExternUse>,
    /// Values the input uses but declares nowhere: the system's constants,
    /// by name, with the type they are read as and where first.
    pub(crate) extern_constants: BTreeMap<String, (CType, (usize, Span))>,
    /// The input's kept constants defined so far, by the macro's name: each
    /// value it has in the program ([`CConstant`]).
    pub(crate) constants: HashMap<String, Vec<NamedConstant>>,
    /// Whether a pass over the definitions changed what `externs` says,
    /// so that every call is lowered again with the same signature.
    pub(crate) externs_changed: bool,
}

impl Unit {
    /// Size and alignment of a complete C type that memory holds.
    pub(crate) fn layout(&self, ty: &CType) -> Option<Layout> {
        let scalar = |size| Some(Layout { size, align: size });
        match ty {
            CType::Int { bits, .. } => scalar(u64::from(*bits) / 8),
            CType::Bool => scalar(1),
            CType::Truth => scalar(4),
            CType::Pointer(_) => scalar(8),
            CType::Void | CType::Unsized(_) => None,
            CType::Record(id) | CType::Array { id, .. } => {
                self.layouts.get(id.0 as usize).copied().flatten()
            }
        }
    }

    /// Adds a type, returning its id.
    pub(crate) fn add_type(
        &mut self,
        definition: TypeDefinition,
        layout: Option<Layout>,
    ) -> TypeId {
        let id = TypeId(self.types.len() as u32);
        self.types.push(definition);
        self.layouts.push(layout);
        id
    }

    /// Adds or replaces a global.
    pub(crate) fn set_global(&mut self, global: Global) {
        match self.global_index.get(&global.name) {
            Some(&index) => self.globals[index] = global,
            None => {
                self.global_index
                    .insert(global.name.clone(), self.globals.len());
                self.globals.push(global);
            }
        }
    }
}
