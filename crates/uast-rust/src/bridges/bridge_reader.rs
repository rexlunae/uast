use crate::Error;
use crate::bridges::bridge_block::BridgeBlock;
use crate::bridges::item_attributes::{ItemAttributes, both, inside, path_of};
use crate::source_tree::SourceTree;
use uast_core::NodeId;
use uast_semantic::bridge::{
    Bridge, BridgeEnumeration, BridgeField, BridgeFunction, BridgeInclude, BridgeItem, BridgeName,
    BridgeOpaque, BridgeParameter, BridgeReceiver, BridgeRecord, BridgeSide, BridgeType,
    BridgeVariant,
};

/// Reads the bridges of one parsed Rust file.
pub(crate) struct BridgeReader<'a> {
    pub t: SourceTree<'a>,
}

impl BridgeReader<'_> {
    /// Adds to `found` every bridge among the items of `parent` (a file
    /// or a module's body) and inside the modules there, which `scope`
    /// names from the outermost.
    pub fn bridges_in(
        &self,
        parent: NodeId,
        scope: &mut Vec<String>,
        inherited_condition: Option<String>,
        found: &mut Vec<Bridge>,
    ) -> Result<(), Error> {
        for (attributes, item) in self.items(parent) {
            if self.t.kind(item) != "mod_item" {
                continue;
            }
            let attributes = ItemAttributes::read(&self.t, &attributes)?;
            if attributes.bridge.is_some() {
                found.push(self.bridge(item, attributes, scope, inherited_condition.clone())?);
            } else if let Some(body) = self.t.field(item, "body") {
                scope
                    .push(rust_identifier(self.t.text(self.t.required(item, "name")?)).to_string());
                self.bridges_in(
                    body,
                    scope,
                    both(inherited_condition.clone(), attributes.condition),
                    found,
                )?;
                scope.pop();
            }
        }
        Ok(())
    }

    /// The items of `parent`, each with the attributes written before it.
    fn items(&self, parent: NodeId) -> Vec<(Vec<NodeId>, NodeId)> {
        let mut items = Vec::new();
        let mut attributes = Vec::new();
        for child in self.t.children(parent) {
            match self.t.kind(child) {
                "attribute_item" => attributes.push(child),
                "inner_attribute_item" | "empty_statement" => {}
                _ => items.push((std::mem::take(&mut attributes), child)),
            }
        }
        items
    }

    /// The bridge the module `module` declares.
    fn bridge(
        &self,
        module: NodeId,
        attributes: ItemAttributes,
        scope: &[String],
        inherited_condition: Option<String>,
    ) -> Result<Bridge, Error> {
        let body = self.t.field(module, "body").ok_or_else(|| {
            self.t
                .error(module, "a bridge's module is written where it is declared")
        })?;
        let mut bridge = Bridge {
            name: rust_identifier(self.t.text(self.t.required(module, "name")?)).to_string(),
            scope: scope.to_vec(),
            namespace: attributes.bridge.unwrap_or_default(),
            includes: Vec::new(),
            items: Vec::new(),
            condition: both(inherited_condition, attributes.condition),
            span: self.t.span(module),
        };
        for (attributes, item) in self.items(body) {
            let attributes = ItemAttributes::read(&self.t, &attributes)?;
            match self.t.kind(item) {
                "struct_item" => {
                    let record = self.record(item, attributes, &bridge)?;
                    bridge.items.push(BridgeItem::Record(record));
                }
                "enum_item" => {
                    let enumeration = self.enumeration(item, attributes, &bridge)?;
                    bridge.items.push(BridgeItem::Enumeration(enumeration));
                }
                "foreign_mod_item" => self.block(item, attributes, &mut bridge)?,
                // `impl UniquePtr<T> {}` asks the glue for a template's
                // instance; there is no glue here to ask.
                "impl_item" => {}
                kind => {
                    return Err(self
                        .t
                        .error(item, &format!("a bridge does not declare a {kind}")));
                }
            }
        }
        Ok(bridge)
    }

    /// The names of an item written as `written`.
    fn name(written: &str, attributes: &ItemAttributes, namespace: &[String]) -> BridgeName {
        BridgeName {
            declaring: attributes
                .rust_name
                .clone()
                .unwrap_or_else(|| rust_identifier(written).to_string()),
            foreign: attributes
                .cxx_name
                .clone()
                .unwrap_or_else(|| rust_identifier(written).to_string()),
            namespace: attributes
                .namespace
                .clone()
                .unwrap_or_else(|| namespace.to_vec()),
        }
    }

    fn record(
        &self,
        item: NodeId,
        attributes: ItemAttributes,
        bridge: &Bridge,
    ) -> Result<BridgeRecord, Error> {
        let written = self.t.text(self.t.required(item, "name")?);
        let body = self.t.field(item, "body").ok_or_else(|| {
            self.t
                .error(item, "a bridge's record names its fields in braces")
        })?;
        if self.t.kind(body) != "field_declaration_list" {
            return Err(self
                .t
                .error(item, "a bridge's record names its fields in braces"));
        }
        let condition = both(bridge.condition.clone(), attributes.condition.clone());
        let alignment = repr_alignment(attributes.repr.as_deref())
            .map_err(|message| self.t.error(item, message))?;
        let mut fields = Vec::new();
        for (field_attributes, field) in self.items(body) {
            let field_attributes = ItemAttributes::read(&self.t, &field_attributes)?;
            let name = Self::name(
                self.t.text(self.t.required(field, "name")?),
                &field_attributes,
                &[],
            );
            fields.push(BridgeField {
                name: name.declaring,
                foreign: name.foreign,
                value_type: self.value_type(self.t.required(field, "type")?)?,
                condition: both(condition.clone(), field_attributes.condition),
            });
        }
        Ok(BridgeRecord {
            name: Self::name(written, &attributes, &bridge.namespace),
            fields,
            alignment,
            derives: attributes.derives,
            condition,
            span: self.t.span(item),
        })
    }

    fn enumeration(
        &self,
        item: NodeId,
        attributes: ItemAttributes,
        bridge: &Bridge,
    ) -> Result<BridgeEnumeration, Error> {
        let written = self.t.text(self.t.required(item, "name")?);
        let body = self.t.required(item, "body")?;
        let held_as = |name: &str| match Self::number_type(name) {
            Some(repr @ (BridgeType::Integer { .. } | BridgeType::Size { .. })) => Ok(repr),
            _ => Err(self.t.error(
                item,
                &format!("an enumeration is held as an integer, not as `{name}`"),
            )),
        };
        let mut repr = attributes.repr.as_deref().map(held_as).transpose()?;
        let mut variants = Vec::new();
        let mut next = 0i128;
        let mut needs_explicit_after_cfg = false;
        for (variant_attributes, variant) in self.items(body) {
            let variant_attributes = ItemAttributes::read(&self.t, &variant_attributes)?;
            if self.t.kind(variant) != "enum_variant" || self.t.children(variant).len() > 2 {
                return Err(self.t.error(
                    variant,
                    "a bridge's enumeration has variants without fields",
                ));
            }
            let explicit = self.t.field(variant, "value");
            if explicit.is_none() && needs_explicit_after_cfg {
                return Err(self.t.error(
                    variant,
                    "a variant after a cfg-gated variant must write its value explicitly",
                ));
            }
            let value = match explicit {
                None => next,
                Some(value) => {
                    let written = self.t.text(value);
                    // A value written with its type (`4u16`) says what
                    // the enumeration is held as, when nothing else does.
                    if let (None, Some(at)) = (&repr, written.find(['u', 'i'])) {
                        repr = Some(held_as(&written[at..])?);
                    }
                    Self::integer(written).ok_or_else(|| {
                        self.t
                            .error(value, "a variant's value is written as an integer")
                    })?
                }
            };
            next = value + 1;
            needs_explicit_after_cfg = variant_attributes.condition.is_some();
            let name = Self::name(
                self.t.text(self.t.required(variant, "name")?),
                &variant_attributes,
                &[],
            );
            variants.push(BridgeVariant {
                name: name.declaring,
                foreign: name.foreign,
                value,
                condition: both(
                    both(bridge.condition.clone(), attributes.condition.clone()),
                    variant_attributes.condition,
                ),
            });
        }
        let repr = match repr {
            Some(repr) => repr,
            None => {
                Self::narrowest(variants.iter().map(|variant| variant.value)).ok_or_else(|| {
                    self.t
                        .error(item, "no integer type holds all of these variants")
                })?
            }
        };
        Ok(BridgeEnumeration {
            name: Self::name(written, &attributes, &bridge.namespace),
            repr,
            variants,
            derives: attributes.derives,
            condition: both(bridge.condition.clone(), attributes.condition),
            span: self.t.span(item),
        })
    }

    /// The integer type an enumeration with `values` is held as when its
    /// declaration names none: the first of `u8`, `i8`, `u16`, `i16`,
    /// `u32`, `i32`, `u64`, `i64` that holds them all (`u8` for none).
    fn narrowest(values: impl Iterator<Item = i128>) -> Option<BridgeType> {
        let (least, most) = values.fold((0, 0), |(least, most): (i128, i128), value| {
            (least.min(value), most.max(value))
        });
        [8u16, 16, 32, 64]
            .into_iter()
            .flat_map(|bits| [(bits, false), (bits, true)])
            .find(|&(bits, signed)| {
                let (low, high) = match signed {
                    false => (0, (1i128 << bits) - 1),
                    true => (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1),
                };
                low <= least && most <= high
            })
            .map(|(bits, signed)| BridgeType::Integer { bits, signed })
    }

    /// An integer as Rust writes one (`4`, `-1`, `0x1F`, `1_000u32`).
    fn integer(text: &str) -> Option<i128> {
        let text = text.trim().replace('_', "");
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, text.as_str()),
        };
        let (radix, digits) = match digits.get(..2) {
            Some("0x") => (16, &digits[2..]),
            Some("0o") => (8, &digits[2..]),
            Some("0b") => (2, &digits[2..]),
            _ => (10, digits),
        };
        // A suffix names the type (`u8`, `isize`); no digit is `u` or `i`.
        let digits = digits.split(['u', 'i']).next()?;
        let value = i128::from_str_radix(digits, radix).ok()?;
        Some(if negative { -value } else { value })
    }

    /// An `extern "Rust"` or `extern "C++"` block: what one side defines.
    fn block(
        &self,
        item: NodeId,
        attributes: ItemAttributes,
        bridge: &mut Bridge,
    ) -> Result<(), Error> {
        let abi = self
            .t
            .children(item)
            .into_iter()
            .find(|&c| self.t.kind(c) == "extern_modifier")
            .map(|modifier| self.t.text(modifier).trim_start_matches("extern").trim())
            .unwrap_or("");
        let side = match abi {
            "\"Rust\"" => BridgeSide::Declaring,
            "\"C++\"" | "\"C++-unwind\"" => BridgeSide::Foreign,
            _ => {
                return Err(self.t.error(
                    item,
                    "a bridge's block is `extern \"Rust\"` or `extern \"C++\"`",
                ));
            }
        };
        let body = self.t.required(item, "body")?;
        let items = self.items(body);
        let mut types = Vec::new();
        for (type_attributes, declared) in &items {
            if matches!(self.t.kind(*declared), "associated_type" | "type_item") {
                let type_attributes = ItemAttributes::read(&self.t, type_attributes)?;
                let written = self.t.text(self.t.required(*declared, "name")?);
                types.push(Self::name(written, &type_attributes, &[]).declaring);
            }
        }
        let block = BridgeBlock {
            side,
            namespace: attributes
                .namespace
                .unwrap_or_else(|| bridge.namespace.clone()),
            condition: both(bridge.condition.clone(), attributes.condition),
            sole_type: (types.len() == 1).then(|| types.remove(0)),
        };
        for (attributes, declared) in items {
            let attributes = ItemAttributes::read(&self.t, &attributes)?;
            match self.t.kind(declared) {
                "associated_type" | "type_item" => {
                    let written = self.t.text(self.t.required(declared, "name")?);
                    let alias_of = self
                        .t
                        .field(declared, "type")
                        .map(|aliased| path_of(self.t.text(aliased)));
                    bridge.items.push(BridgeItem::Opaque(BridgeOpaque {
                        name: Self::name(written, &attributes, &block.namespace),
                        defined_by: block.side,
                        alias_of,
                        condition: both(block.condition.clone(), attributes.condition),
                        span: self.t.span(declared),
                    }));
                }
                "function_signature_item" => {
                    let function = self.function(declared, attributes, &block)?;
                    bridge.items.push(BridgeItem::Function(function));
                }
                "macro_invocation" => bridge.includes.push(self.include(
                    declared,
                    both(block.condition.clone(), attributes.condition),
                )?),
                kind => {
                    return Err(self.t.error(
                        declared,
                        &format!("a bridge's block does not declare a {kind}"),
                    ));
                }
            }
        }
        Ok(())
    }

    /// `include!("a/b.h")` or `include!(<memory>)`.
    fn include(
        &self,
        invocation: NodeId,
        condition: Option<String>,
    ) -> Result<BridgeInclude, Error> {
        let named = |name: &str| {
            self.t
                .field(invocation, "macro")
                .is_some_and(|m| self.t.text(m) == name)
        };
        let arguments = self
            .t
            .children(invocation)
            .into_iter()
            .find(|&c| self.t.kind(c) == "token_tree")
            .filter(|_| named("include"))
            .ok_or_else(|| {
                self.t.error(
                    invocation,
                    "the one macro of a bridge's block is `include!`",
                )
            })?;
        let written = inside(self.t.text(arguments));
        let quoted = if is_string_literal(written) {
            syn::parse_str::<syn::LitStr>(written)
                .ok()
                .map(|literal| literal.value())
        } else {
            None
        };
        let angled = written
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'));
        match (quoted, angled) {
            (Some(file), _) => Ok(BridgeInclude {
                file,
                system: false,
                condition,
            }),
            (_, Some(file)) => Ok(BridgeInclude {
                file: file.split_whitespace().collect(),
                system: true,
                condition,
            }),
            _ => Err(self
                .t
                .error(invocation, "`include!` names a file in quotes or in `<>`")),
        }
    }

    fn function(
        &self,
        item: NodeId,
        attributes: ItemAttributes,
        block: &BridgeBlock,
    ) -> Result<BridgeFunction, Error> {
        let written = self.t.text(self.t.required(item, "name")?);
        let is_unsafe = self.t.all_children(item).into_iter().any(|c| {
            self.t.kind(c) == "function_modifiers"
                && self
                    .t
                    .text(c)
                    .split_whitespace()
                    .any(|word| word == "unsafe")
        });
        let mut receiver = None;
        let mut parameters = Vec::new();
        for parameter in self.items(self.t.required(item, "parameters")?) {
            let parameter = parameter.1;
            match self.t.kind(parameter) {
                "self_parameter" => {
                    if !self.t.text(parameter).starts_with('&') {
                        return Err(self
                            .t
                            .error(parameter, "a bridge's method takes its object by reference"));
                    }
                    let type_name = block.sole_type.clone().ok_or_else(|| {
                        self.t.error(
                            parameter,
                            "`self` without a type needs a block that declares exactly one type",
                        )
                    })?;
                    receiver = Some(BridgeReceiver {
                        type_name,
                        mutable: self.has(parameter, "mutable_specifier"),
                        pinned: false,
                    });
                }
                "parameter" => {
                    let pattern = self.t.required(parameter, "pattern")?;
                    let value_type = self.value_type(self.t.required(parameter, "type")?)?;
                    if self.t.kind(pattern) != "self" {
                        // A parameter written `_` is named by its place.
                        let name = match self.t.text(pattern) {
                            "_" => format!("arg{}", parameters.len()),
                            name => name.to_string(),
                        };
                        parameters.push(BridgeParameter { name, value_type });
                        continue;
                    }
                    receiver = Some(match value_type {
                        BridgeType::Reference {
                            to,
                            mutable,
                            pinned,
                        } if matches!(*to, BridgeType::Named(_)) => {
                            let BridgeType::Named(mut type_name) = *to else {
                                unreachable!("matched as a named type")
                            };
                            if type_name == "Self" {
                                type_name = block.sole_type.clone().ok_or_else(|| {
                                    self.t.error(
                                        parameter,
                                        "`Self` needs a block that declares exactly one type",
                                    )
                                })?;
                            }
                            BridgeReceiver {
                                type_name,
                                mutable,
                                pinned,
                            }
                        }
                        _ => {
                            return Err(self.t.error(
                                parameter,
                                "a bridge's method takes its object by reference to a named type",
                            ));
                        }
                    });
                }
                kind => {
                    return Err(self
                        .t
                        .error(parameter, &format!("a bridge's function takes no {kind}")));
                }
            }
        }
        let (returns, fallible) = match self.t.field(item, "return_type") {
            None => (None, false),
            Some(returned) => self.returned(returned)?,
        };
        Ok(BridgeFunction {
            name: Self::name(written, &attributes, &block.namespace),
            defined_by: block.side,
            receiver,
            of_type: attributes.of_type,
            parameters,
            returns,
            fallible,
            is_unsafe,
            condition: both(block.condition.clone(), attributes.condition),
            span: self.t.span(item),
        })
    }

    fn has(&self, node: NodeId, kind: &str) -> bool {
        self.t
            .all_children(node)
            .into_iter()
            .any(|c| self.t.kind(c) == kind)
    }

    /// What a function gives back, and whether it may fail instead
    /// (`Result<T>`).
    fn returned(&self, node: NodeId) -> Result<(Option<BridgeType>, bool), Error> {
        if self.t.kind(node) == "generic_type"
            && self.t.text(self.t.required(node, "type")?) == "Result"
        {
            let arguments = self.type_arguments(node)?;
            let Some(&given) = arguments.first() else {
                return Err(self.t.error(node, "`Result` of nothing"));
            };
            return Ok((self.given(given)?, true));
        }
        Ok((self.given(node)?, false))
    }

    /// A type in a result's place, where `()` is nothing.
    fn given(&self, node: NodeId) -> Result<Option<BridgeType>, Error> {
        if self.t.kind(node) == "unit_type" {
            return Ok(None);
        }
        self.value_type(node).map(Some)
    }

    /// The types between a generic type's `<>`, without lifetimes.
    fn type_arguments(&self, generic: NodeId) -> Result<Vec<NodeId>, Error> {
        Ok(self
            .t
            .children(self.t.required(generic, "type_arguments")?)
            .into_iter()
            .filter(|&argument| self.t.kind(argument) != "lifetime")
            .collect())
    }

    /// `bool`, an integer or a floating-point number, by Rust's name.
    fn number_type(name: &str) -> Option<BridgeType> {
        use crate::primitive::Primitive;
        let integer = |bits, signed| BridgeType::Integer { bits, signed };
        Some(match Primitive::from_name(name)? {
            Primitive::Bool => BridgeType::Boolean,
            Primitive::U8 => integer(8, false),
            Primitive::U16 => integer(16, false),
            Primitive::U32 => integer(32, false),
            Primitive::U64 => integer(64, false),
            Primitive::I8 => integer(8, true),
            Primitive::I16 => integer(16, true),
            Primitive::I32 => integer(32, true),
            Primitive::I64 => integer(64, true),
            Primitive::Usize => BridgeType::Size { signed: false },
            Primitive::Isize => BridgeType::Size { signed: true },
            Primitive::F32 => BridgeType::Float { bits: 32 },
            Primitive::F64 => BridgeType::Float { bits: 64 },
            Primitive::U128 | Primitive::I128 | Primitive::Char | Primitive::Str => return None,
        })
    }

    /// The type a bridge's declaration writes at `node`.
    fn value_type(&self, node: NodeId) -> Result<BridgeType, Error> {
        let unknown = || {
            self.t.error(
                node,
                &format!(
                    "`{}` is not a type that crosses a bridge",
                    self.t.text(node)
                ),
            )
        };
        let boxed = |node: NodeId| self.value_type(node).map(Box::new);
        Ok(match self.t.kind(node) {
            "primitive_type" => Self::number_type(self.t.text(node)).ok_or_else(unknown)?,
            "type_identifier" => match rust_identifier(self.t.text(node)) {
                "String" => BridgeType::Text { owned: true },
                "CxxString" => BridgeType::ForeignText,
                "c_char" => BridgeType::CChar,
                name => BridgeType::Named(name.to_string()),
            },
            "reference_type" => {
                let mutable = self.has(node, "mutable_specifier");
                let to = self.t.required(node, "type")?;
                match self.t.kind(to) {
                    "primitive_type" if self.t.text(to) == "str" && !mutable => {
                        BridgeType::Text { owned: false }
                    }
                    "array_type" if self.t.field(to, "length").is_none() => BridgeType::Slice {
                        of: boxed(self.t.required(to, "element")?)?,
                        mutable,
                    },
                    _ => BridgeType::Reference {
                        to: boxed(to)?,
                        mutable,
                        pinned: false,
                    },
                }
            }
            "pointer_type" => BridgeType::Pointer {
                to: boxed(self.t.required(node, "type")?)?,
                mutable: self.has(node, "mutable_specifier"),
            },
            "array_type" => {
                let length = self.t.field(node, "length").ok_or_else(unknown)?;
                BridgeType::Array {
                    of: boxed(self.t.required(node, "element")?)?,
                    length: Self::integer(self.t.text(length))
                        .and_then(|length| u64::try_from(length).ok())
                        .ok_or_else(|| {
                            self.t
                                .error(length, "an array's length is written as an integer")
                        })?,
                }
            }
            "generic_type" => {
                let arguments = self.type_arguments(node)?;
                let one = || match arguments[..] {
                    [argument] => boxed(argument),
                    _ => Err(unknown()),
                };
                match self.t.text(self.t.required(node, "type")?) {
                    "Box" => BridgeType::Owned(one()?),
                    "UniquePtr" => BridgeType::ForeignOwned(one()?),
                    "SharedPtr" => BridgeType::Shared(one()?),
                    "WeakPtr" => BridgeType::Weak(one()?),
                    "Vec" => BridgeType::List(one()?),
                    "CxxVector" => BridgeType::ForeignList(one()?),
                    "Pin" => match *one()? {
                        BridgeType::Reference { to, mutable, .. } => BridgeType::Reference {
                            to,
                            mutable,
                            pinned: true,
                        },
                        _ => return Err(unknown()),
                    },
                    // A type of the program's with lifetimes only
                    // (`Reader<'a>`).
                    name if arguments.is_empty() => {
                        BridgeType::Named(rust_identifier(name).to_string())
                    }
                    _ => return Err(unknown()),
                }
            }
            "function_type" => {
                let mut parameters = Vec::new();
                for parameter in self.t.children(self.t.required(node, "parameters")?) {
                    parameters.push(match self.t.kind(parameter) {
                        "parameter" => self.value_type(self.t.required(parameter, "type")?)?,
                        _ => self.value_type(parameter)?,
                    });
                }
                let returns = match self.t.field(node, "return_type") {
                    None => None,
                    Some(returned) => self.given(returned)?.map(Box::new),
                };
                BridgeType::Function {
                    parameters,
                    returns,
                    is_unsafe: self.t.all_children(node).into_iter().any(|child| {
                        self.t.kind(child) == "function_modifiers"
                            && self
                                .t
                                .text(child)
                                .split_whitespace()
                                .any(|word| word == "unsafe")
                    }),
                }
            }
            _ => return Err(unknown()),
        })
    }
}

fn rust_identifier(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}

fn is_string_literal(text: &str) -> bool {
    text.starts_with('"')
        || (text.starts_with('r') && text[1..].trim_start_matches('#').starts_with('"'))
}

fn repr_alignment(repr: Option<&str>) -> Result<Option<u64>, &'static str> {
    let Some(repr) = repr else {
        return Ok(None);
    };
    let Some(start) = repr.find("align(") else {
        return Ok(None);
    };
    let value = repr[start + "align(".len()..]
        .split(')')
        .next()
        .and_then(|digits| digits.trim().parse::<u64>().ok())
        .filter(|alignment| *alignment != 0 && alignment.is_power_of_two())
        .ok_or("`repr(align(N))` requires a positive power-of-two alignment")?;
    Ok(Some(value))
}
