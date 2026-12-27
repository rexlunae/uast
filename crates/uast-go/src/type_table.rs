use crate::{GoType, InterfaceSlot, PackageIndex, SyncType};
use std::collections::{BTreeMap, HashMap};
use uast_core::Span;
use uast_semantic::{
    CaptureKind, Field as SemanticField, Hold, InterfaceMethod, Parameter, Signedness,
    TypeDefinition, TypeId, ValueType,
};

/// Maps Go types onto `uast-semantic` value types, registering the
/// aggregates they need in a deterministic order so that every unit of a
/// package agrees on the type ids of the package's named types.
#[derive(Debug, Clone, Default)]
pub struct TypeTable {
    pub types: Vec<TypeDefinition>,
    struct_ids: BTreeMap<String, TypeId>,
    interfaces: BTreeMap<String, InterfaceSlot>,
    interface_ids: BTreeMap<String, TypeId>,
    aliases: BTreeMap<String, GoType>,
    cache: HashMap<GoType, ValueType>,
    access: HashMap<(ValueType, Hold, bool), TypeId>,
    channels: HashMap<ValueType, TypeId>,
    tuples: HashMap<Vec<ValueType>, TypeId>,
    optionals: HashMap<ValueType, TypeId>,
    functions: HashMap<(Vec<ValueType>, ValueType, CaptureKind), TypeId>,
}

impl TypeTable {
    /// Builds the type table for `package`, reserving and filling every
    /// named type and signature type in a deterministic order.
    pub fn new(package: &PackageIndex) -> Result<Self, String> {
        let mut table = Self {
            aliases: package.aliases.clone(),
            ..Self::default()
        };
        for sync_type in SyncType::all() {
            let id = TypeId(table.types.len() as u32);
            table.types.push(TypeDefinition::Record {
                name: sync_type.record_name().to_string(),
                fields: Vec::new(),
                overlapping: false,
                span: Span::EMPTY,
            });
            table
                .struct_ids
                .insert(sync_type.record_name().to_string(), id);
        }
        let mut names: Vec<&String> = package
            .structs
            .keys()
            .chain(package.interfaces.keys())
            .collect();
        names.sort();
        for name in names {
            let id = TypeId(table.types.len() as u32);
            if package.structs.contains_key(name) {
                table.types.push(TypeDefinition::Record {
                    name: name.clone(),
                    fields: Vec::new(),
                    overlapping: false,
                    span: Span::EMPTY,
                });
                table.struct_ids.insert(name.clone(), id);
            } else {
                table.types.push(TypeDefinition::Interface {
                    name: name.clone(),
                    methods: Vec::new(),
                    span: Span::EMPTY,
                });
                table.interface_ids.insert(name.clone(), id);
            }
        }
        let struct_names: Vec<String> = package.structs.keys().cloned().collect();
        for name in struct_names {
            let definition = package.structs[&name].clone();
            let mut fields = Vec::new();
            for field in definition.fields {
                let value_type = table.value_type(&field.value_type)?;
                fields.push(SemanticField {
                    name: field.name,
                    value_type,
                });
            }
            let id = table.struct_ids[&name];
            table.types[id.0 as usize] = TypeDefinition::Record {
                name,
                fields,
                overlapping: false,
                span: Span::EMPTY,
            };
        }
        let interface_names: Vec<String> = package.interfaces.keys().cloned().collect();
        for name in interface_names {
            table.fill_interface(package, &name)?;
        }
        table.warm_signatures(package)?;
        Ok(table)
    }

    fn warm_signatures(&mut self, package: &PackageIndex) -> Result<(), String> {
        for (receiver, methods) in &package.methods {
            for method in methods.values() {
                let receiver_ty = GoType::Named(receiver.clone());
                self.borrow_value_type(&receiver_ty, method.receiver_pointer)?;
                self.signature_types(&method.signature)?;
            }
        }
        for signature in package.functions.values() {
            self.signature_types(signature)?;
        }
        for info in package.variables.values() {
            let _ = self.value_type(&info.value_type);
        }
        for info in package.constants.values() {
            let _ = self.value_type(&info.value_type);
        }
        Ok(())
    }

    fn fill_interface(&mut self, package: &PackageIndex, name: &str) -> Result<(), String> {
        let definition = package.interfaces[name].clone();
        let id = self
            .interface_id(name)
            .ok_or_else(|| format!("unknown interface {name}"))?;
        let mut mutable = false;
        for method in &definition.methods {
            let has_pointer = package.methods.values().any(|methods| {
                methods
                    .get(&method.name)
                    .is_some_and(|implementation| implementation.receiver_pointer)
            });
            if has_pointer {
                mutable = true;
            }
        }
        let receiver = self.access_ref(ValueType::Aggregate(id), Hold::Borrowed { mutable }, false);
        self.interfaces
            .insert(name.to_string(), InterfaceSlot { id, receiver });
        let mut methods = Vec::new();
        for method in &definition.methods {
            let mut parameters = vec![Parameter::new("self", receiver, Span::EMPTY)];
            for (parameter_name, ty) in &method.signature.parameters {
                parameters.push(Parameter::new(
                    parameter_name.clone(),
                    self.value_type(ty)?,
                    Span::EMPTY,
                ));
            }
            let results: Vec<GoType> = method
                .signature
                .results
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect();
            let return_type = self.result_value_type(&results)?;
            methods.push(InterfaceMethod {
                name: method.name.clone(),
                function: format!("__uast_iface_{name}__{}", method.name),
                parameters,
                return_type,
            });
        }
        self.types[id.0 as usize] = TypeDefinition::Interface {
            name: name.to_string(),
            methods,
            span: Span::EMPTY,
        };
        Ok(())
    }
}

impl TypeTable {
    /// The type id of a named struct, if `name` is one.
    pub fn struct_id(&self, name: &str) -> Option<TypeId> {
        self.struct_ids.get(name).copied()
    }

    /// The type id of a named interface, if `name` is one.
    pub fn interface_id(&self, name: &str) -> Option<TypeId> {
        self.interface_ids.get(name).copied()
    }

    /// The receiver reference type of a named interface.
    pub fn interface_receiver(&self, name: &str) -> Option<ValueType> {
        self.interfaces.get(name).map(|slot| slot.receiver)
    }

    /// The definition of `id`.
    pub fn definition(&self, id: TypeId) -> Option<&TypeDefinition> {
        self.types.get(id.0 as usize)
    }

    /// Whether `name` is a package alias of an underlying non-record type.
    pub fn alias(&self, name: &str) -> Option<&GoType> {
        self.aliases.get(name)
    }

    /// The value type of a reference to `target` held as `hold`, nullable
    /// when `nullable`.
    pub fn access_ref(&mut self, target: ValueType, hold: Hold, nullable: bool) -> ValueType {
        if let Some(&id) = self.access.get(&(target, hold, nullable)) {
            return ValueType::Reference(id);
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(TypeDefinition::Access {
            target,
            hold,
            nullable,
        });
        self.access.insert((target, hold, nullable), id);
        ValueType::Reference(id)
    }

    /// The borrow type of a receiver or parameter of record type `ty`.
    pub fn borrow_value_type(&mut self, ty: &GoType, mutable: bool) -> Result<ValueType, String> {
        let target = self.value_type(ty)?;
        let target = match self.definition_of(&target) {
            Some(TypeDefinition::Access { target, .. }) => *target,
            _ => target,
        };
        Ok(self.access_ref(target, Hold::Borrowed { mutable }, false))
    }

    fn definition_of(&self, ty: &ValueType) -> Option<&TypeDefinition> {
        match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => self.definition(*id),
            _ => None,
        }
    }

    /// The value type of one Go type.
    pub fn value_type(&mut self, ty: &GoType) -> Result<ValueType, String> {
        if let Some(&mapped) = self.cache.get(ty) {
            return Ok(mapped);
        }
        let mapped = self.compute_value_type(ty, &mut Vec::new())?;
        self.cache.insert(ty.clone(), mapped);
        Ok(mapped)
    }

    fn compute_value_type(
        &mut self,
        ty: &GoType,
        resolving: &mut Vec<String>,
    ) -> Result<ValueType, String> {
        Ok(match ty {
            GoType::Bool => ValueType::Boolean,
            GoType::String | GoType::Error => ValueType::String,
            GoType::Int8 => fixed(8, Signedness::Signed),
            GoType::Int16 => fixed(16, Signedness::Signed),
            GoType::Int32 => fixed(32, Signedness::Signed),
            GoType::Int64 => fixed(64, Signedness::Signed),
            GoType::Uint8 => fixed(8, Signedness::Unsigned),
            GoType::Uint16 => fixed(16, Signedness::Unsigned),
            GoType::Uint32 => fixed(32, Signedness::Unsigned),
            GoType::Uint64 | GoType::Uintptr => fixed(64, Signedness::Unsigned),
            GoType::Float32 => ValueType::Float32,
            GoType::Float64 => ValueType::Float,
            GoType::Void => ValueType::Unit,
            GoType::Slice(element) => {
                let element = self.value_type(element)?;
                let id = TypeId(self.types.len() as u32);
                self.types.push(TypeDefinition::List { element });
                ValueType::Reference(id)
            }
            GoType::Map(key, value) => {
                let key = self.value_type(key)?;
                let value = self.value_type(value)?;
                let id = TypeId(self.types.len() as u32);
                self.types.push(TypeDefinition::Mapping {
                    key,
                    value,
                    ordered: false,
                });
                ValueType::Aggregate(id)
            }
            GoType::Array(element, length) => {
                let element = self.value_type(element)?;
                let id = TypeId(self.types.len() as u32);
                self.types.push(TypeDefinition::Array {
                    element,
                    length: *length,
                });
                ValueType::Aggregate(id)
            }
            GoType::Chan(element) => {
                let element = self.value_type(element)?;
                let base = if let Some(&id) = self.channels.get(&element) {
                    id
                } else {
                    let id = TypeId(self.types.len() as u32);
                    self.types.push(TypeDefinition::Channel {
                        element,
                        capacity: None,
                    });
                    self.channels.insert(element, id);
                    id
                };
                self.access_ref(
                    ValueType::Aggregate(base),
                    Hold::Shared { atomic: true },
                    false,
                )
            }
            GoType::Pointer(inner) => {
                let inner = self.value_type(inner)?;
                self.access_ref(inner, Hold::Borrowed { mutable: true }, true)
            }
            GoType::Func {
                parameters,
                results,
            } => {
                let mut mapped = Vec::new();
                for parameter in parameters {
                    mapped.push(self.value_type(parameter)?);
                }
                let results: Vec<GoType> = results.clone();
                let result = self.result_value_type(&results)?;
                self.function_value_type(mapped, result, CaptureKind::None)
            }
            GoType::Tuple(elements) => {
                let mut mapped = Vec::new();
                for element in elements {
                    mapped.push(self.value_type(element)?);
                }
                self.tuple_value_type(mapped)
            }
            GoType::Named(name) => {
                if let Some(sync_type) = SyncType::from_go_name(name) {
                    ValueType::Aggregate(self.struct_ids[sync_type.record_name()])
                } else if let Some(id) = self.struct_ids.get(name) {
                    ValueType::Aggregate(*id)
                } else if let Some(slot) = self.interfaces.get(name) {
                    slot.receiver
                } else if let Some(alias) = self.aliases.get(name).cloned() {
                    if resolving.contains(name) {
                        return Err(format!("recursive type alias {name:?}"));
                    }
                    resolving.push(name.clone());
                    let result = self.compute_value_type(&alias, resolving);
                    resolving.pop();
                    result?
                } else {
                    return Err(format!("unknown Go type {name:?}"));
                }
            }
            GoType::Nil => return Err("nil has no type without context".into()),
            GoType::Unknown => return Err("unknown Go type".into()),
        })
    }
}

fn fixed(bits: u16, sign: Signedness) -> ValueType {
    ValueType::Fixed {
        bits,
        signedness: sign,
    }
}

impl TypeTable {
    /// The value type of a Go result list: `Unit` for none, the single
    /// type for one, and an aggregate `Tuple` for several.
    pub fn result_value_type(&mut self, results: &[GoType]) -> Result<ValueType, String> {
        if results.is_empty() {
            return Ok(ValueType::Unit);
        }
        let mut mapped = Vec::with_capacity(results.len());
        for result in results {
            mapped.push(self.value_type(result)?);
        }
        if mapped.len() == 1 {
            return Ok(mapped[0]);
        }
        Ok(self.tuple_value_type(mapped))
    }

    /// The value type of a typed tuple of `elements`.
    pub fn tuple_value_type(&mut self, elements: Vec<ValueType>) -> ValueType {
        if let Some(&id) = self.tuples.get(&elements) {
            return ValueType::Aggregate(id);
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(TypeDefinition::Tuple {
            elements: elements.clone(),
        });
        self.tuples.insert(elements, id);
        ValueType::Aggregate(id)
    }

    /// The value type of a function signature with the given capture kind.
    pub fn function_value_type(
        &mut self,
        parameters: Vec<ValueType>,
        result: ValueType,
        capture: CaptureKind,
    ) -> ValueType {
        let key = (parameters.clone(), result, capture);
        if let Some(&id) = self.functions.get(&key) {
            return ValueType::Aggregate(id);
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(TypeDefinition::Function {
            parameters: parameters.clone(),
            return_type: result,
            capture,
            calling_convention: Default::default(),
            variadic: false,
        });
        self.functions.insert(key, id);
        ValueType::Aggregate(id)
    }

    /// The value types of each parameter and the result of a Go signature.
    pub fn signature_types(
        &mut self,
        signature: &crate::FunctionSignature,
    ) -> Result<(Vec<ValueType>, ValueType), String> {
        let mut parameters = Vec::with_capacity(signature.parameters.len());
        for (_, ty) in &signature.parameters {
            parameters.push(self.value_type(ty)?);
        }
        let results: Vec<GoType> = signature.results.iter().map(|(_, ty)| ty.clone()).collect();
        let result = self.result_value_type(&results)?;
        Ok((parameters, result))
    }

    /// The channel element type, when `ty` is a channel reference or
    /// channel aggregate.
    pub fn channel_element(&self, ty: ValueType) -> Option<ValueType> {
        let id = match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => id,
            _ => return None,
        };
        match self.definition(id)? {
            TypeDefinition::Channel { element, .. } => Some(*element),
            TypeDefinition::Access { target, .. } => self.channel_element(*target),
            _ => None,
        }
    }
}

impl TypeTable {
    /// The value type of an `Optional<T>` aggregate.
    pub fn optional_value_type(&mut self, inner: ValueType) -> ValueType {
        if let Some(&id) = self.optionals.get(&inner) {
            return ValueType::Aggregate(id);
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(TypeDefinition::Optional { value: inner });
        self.optionals.insert(inner, id);
        ValueType::Aggregate(id)
    }

    /// The base `Channel` aggregate type for `element`, and the shared
    /// reference type mapped for a Go channel of that element.
    pub fn channel_types(&mut self, element: ValueType) -> (ValueType, ValueType) {
        let base = if let Some(&id) = self.channels.get(&element) {
            id
        } else {
            let id = TypeId(self.types.len() as u32);
            self.types.push(TypeDefinition::Channel {
                element,
                capacity: None,
            });
            self.channels.insert(element, id);
            id
        };
        let reference = self.access_ref(
            ValueType::Aggregate(base),
            Hold::Shared { atomic: true },
            false,
        );
        (ValueType::Aggregate(base), reference)
    }

    /// The base channel aggregate behind a channel reference.
    pub fn channel_base_of(&self, ty: ValueType) -> Option<ValueType> {
        let ValueType::Reference(id) = ty else {
            return None;
        };
        match self.definition(id)? {
            TypeDefinition::Access { target, .. } => {
                if self.channel_element(*target).is_some() {
                    Some(*target)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl TypeTable {
    /// The value type of a `ThreadHandle<T>` aggregate.
    pub fn thread_handle_value_type(&mut self, result: ValueType) -> ValueType {
        let id = TypeId(self.types.len() as u32);
        self.types.push(TypeDefinition::ThreadHandle { result });
        ValueType::Aggregate(id)
    }
}
