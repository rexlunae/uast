//! Vectors: `[T; N]` arrays whose operators act on each lane.
//!
//! An operation binds its operands once. Where the SIMD library the crate is
//! built for ([`crate::SimdBackend`]) has the vector's shape (8 to 64-bit lanes,
//! 128 to 512 bits in all), the operation is the library's, which the target's
//! SIMD instructions carry out (SSE and AVX on x86, NEON on AArch64, simd128 on
//! wasm), on a stable toolchain. With `wide`, `a + b` on four 32-bit lanes becomes
//! `{ let a: [u32; 4] = …; let b: [u32; 4] = …; let lanes: [u32; 4] =
//! (::wide::u32x4::from(a) + ::wide::u32x4::from(b)).to_array(); lanes }`; with
//! `fearless_simd`, the vectors are made with `simd_from(uast_simd, a)` from the
//! level the function was entered at (see [`dispatched`]), and turned back with
//! `into()`. Other shapes, and shifts by a vector of amounts, are built lane by
//! lane with `core::array::from_fn`.

#[allow(unused_imports)]
use super::*;

/// The names an operation binds its operands to. A nested operation's names are
/// bound inside its own block, so they never meet the outer ones.
const LEFT: &str = "vector_a";
const RIGHT: &str = "vector_b";
const RESULT: &str = "vector_lanes";
const BYTES: &str = "vector_bytes";
const TARGET: &str = "vector_target";
const LANE: &str = "lane";
const BYTE: &str = "byte";

/// `let name: ty = value;`
fn bind(name: &str, ty: S, value: S) -> S {
    S::node(
        "let_declaration",
        vec![
            tok("let"),
            S::leaf("identifier", name).at("pattern"),
            tok(":"),
            ty.at("type"),
            tok("="),
            value.at("value"),
            tok(";"),
        ],
    )
}

/// `{ statements; result }`
fn block_of(statements: Vec<S>, result: S) -> S {
    let mut children = vec![tok("{")];
    children.extend(statements);
    children.push(result);
    children.push(tok("}"));
    S::node("block", children)
}

/// `::core::array::from_fn(|parameter| body)`
fn from_fn(parameter: &str, body: S) -> S {
    let closure = S::node(
        "closure_expression",
        vec![
            S::node(
                "closure_parameters",
                vec![tok("|"), S::leaf("identifier", parameter), tok("|")],
            )
            .at("parameters"),
            body.at("body"),
        ],
    );
    call(
        S::node(
            "scoped_identifier",
            vec![
                S::node(
                    "scoped_identifier",
                    vec![
                        S::node(
                            "scoped_identifier",
                            vec![tok("::"), S::leaf("identifier", "core").at("name")],
                        )
                        .at("path"),
                        tok("::"),
                        S::leaf("identifier", "array").at("name"),
                    ],
                )
                .at("path"),
                tok("::"),
                S::leaf("identifier", "from_fn").at("name"),
            ],
        ),
        vec![closure],
    )
}

/// `name[index]`
fn element(name: &str, index: S) -> S {
    S::node(
        "index_expression",
        vec![S::leaf("identifier", name), tok("["), index, tok("]")],
    )
}

fn lane(name: &str) -> S {
    element(name, S::leaf("identifier", LANE))
}

/// The SIMD level a function using `fearless_simd` is entered at, and its type.
const LEVEL: &str = "uast_simd";
const LEVEL_TYPE: &str = "UastSimd";

/// `::name`, a path from the crate root of the extern crate `name`.
fn extern_crate(name: &str) -> S {
    S::node(
        "scoped_identifier",
        vec![tok("::"), S::leaf("identifier", name).at("name")],
    )
}

/// `path::name`.
fn path_to(path: S, name: &str) -> S {
    S::node(
        "scoped_identifier",
        vec![
            path.at("path"),
            tok("::"),
            S::leaf("identifier", name).at("name"),
        ],
    )
}

/// `use ::fearless_simd::prelude::*;`: the traits whose methods its vectors'
/// operations are.
pub(crate) fn prelude_import() -> S {
    S::node(
        "use_declaration",
        vec![
            tok("use"),
            S::node(
                "use_wildcard",
                vec![
                    path_to(extern_crate("fearless_simd"), "prelude"),
                    tok("::"),
                    tok("*"),
                ],
            )
            .at("argument"),
            tok(";"),
        ],
    )
}

/// The items of a function that operates on vectors through `fearless_simd`:
/// `item`, renamed `inner`, private, always inlined, generic over the SIMD level
/// and taking it first; and, under the function's own name and signature, a
/// function that finds the processor's level and enters `inner` at it.
pub(crate) fn dispatched(
    f: &Function,
    names: &super::aggregates::Names,
    mut item: S,
    inner: &str,
    unsafe_function: bool,
) -> Result<Vec<S>> {
    let wrapper = item.clone();
    // The body, generic over the level.
    item.children.retain(|c| c.kind != "visibility_modifier");
    let at_name = item
        .children
        .iter()
        .position(|c| c.field.as_deref() == Some("name"))
        .context("a function item has a name")?;
    item.children[at_name] = S::leaf("identifier", inner).at("name");
    let bound = S::node(
        "scoped_type_identifier",
        vec![
            extern_crate("fearless_simd").at("path"),
            tok("::"),
            S::leaf("type_identifier", "Simd").at("name"),
        ],
    );
    let generics = S::node(
        "type_parameters",
        vec![
            tok("<"),
            S::node(
                "type_parameter",
                vec![
                    S::leaf("type_identifier", LEVEL_TYPE).at("name"),
                    S::node("trait_bounds", vec![tok(":"), bound]).at("bounds"),
                ],
            ),
            tok(">"),
        ],
    )
    .at("type_parameters");
    item.children.insert(at_name + 1, generics);
    let parameters = item
        .children
        .iter_mut()
        .find(|c| c.field.as_deref() == Some("parameters"))
        .context("a function item has parameters")?;
    let level = S::node(
        "parameter",
        vec![
            S::leaf("identifier", LEVEL).at("pattern"),
            tok(":"),
            S::leaf("type_identifier", LEVEL_TYPE).at("type"),
        ],
    );
    if f.parameters.is_empty() {
        parameters.children.insert(1, level);
    } else {
        parameters.children.insert(1, tok(","));
        parameters.children.insert(1, level);
    }
    // The wrapper: `dispatch!(Level::new(), uast_simd => inner(uast_simd, …))`,
    // inside `unsafe` when the function is, which covers the call the macro
    // makes in a closure.
    let mut tokens = vec![
        tok("("),
        tok("::"),
        S::leaf("identifier", "fearless_simd"),
        tok("::"),
        S::leaf("identifier", "Level"),
        tok("::"),
        S::leaf("identifier", "new"),
        S::node("token_tree", vec![tok("("), tok(")")]),
        tok(","),
        S::leaf("identifier", LEVEL),
        tok("=>"),
        S::leaf("identifier", inner),
    ];
    let mut arguments = vec![tok("("), S::leaf("identifier", LEVEL)];
    for p in &f.parameters {
        arguments.push(tok(","));
        arguments.push(S::leaf("identifier", names.identifier(&p.name)?));
    }
    arguments.push(tok(")"));
    tokens.push(S::node("token_tree", arguments));
    tokens.push(tok(")"));
    let mut call = S::node(
        "macro_invocation",
        vec![
            path_to(extern_crate("fearless_simd"), "dispatch").at("macro"),
            tok("!"),
            S::node("token_tree", tokens),
        ],
    );
    if unsafe_function {
        call = unsafe_block(call);
    }
    let mut wrapper = wrapper;
    let body = wrapper
        .children
        .iter_mut()
        .find(|c| c.field.as_deref() == Some("body"))
        .context("a function item has a body")?;
    *body = block(vec![statement(S::node(
        "return_expression",
        vec![tok("return"), call],
    ))])
    .at("body");
    Ok(vec![
        super::aggregates::attribute_item("inline", &["always"]),
        item,
        wrapper,
    ])
}

impl Lowerer<'_> {
    /// The SIMD library's type for a vector of this shape, as a path
    /// (`::wide::u32x4`, `::fearless_simd::u32x4`). Both libraries have every
    /// integer vector of 8 to 64-bit lanes and 128, 256 or 512 bits.
    fn library_type(&self, ty: ValueType) -> Option<S> {
        let (lanes, bits, signedness) = shape(ty).ok()?;
        let total = u32::from(lanes) * u32::from(bits);
        if !matches!(bits, 8 | 16 | 32 | 64) || !matches!(total, 128 | 256 | 512) {
            return None;
        }
        let sign = match signedness {
            Signedness::Signed => "i",
            Signedness::Unsigned => "u",
        };
        Some(path_to(
            extern_crate(self.simd.crate_name()),
            &format!("{sign}{bits}x{lanes}"),
        ))
    }

    /// The array bound to `name` as the library's vector: `T::from(name)`, or
    /// `T::simd_from(uast_simd, name)` at the function's level.
    fn library_of(&self, library: &S, name: &str) -> S {
        match self.simd {
            crate::SimdBackend::Wide => call(
                path_to(library.clone(), "from"),
                vec![S::leaf("identifier", name)],
            ),
            crate::SimdBackend::FearlessSimd => call(
                path_to(library.clone(), "simd_from"),
                vec![S::leaf("identifier", LEVEL), S::leaf("identifier", name)],
            ),
        }
    }

    /// The library's vector with every lane `value`.
    fn library_splat(&self, library: &S, value: S) -> S {
        let mut arguments = vec![];
        if self.simd == crate::SimdBackend::FearlessSimd {
            arguments.push(S::leaf("identifier", LEVEL));
        }
        arguments.push(value);
        call(path_to(library.clone(), "splat"), arguments)
    }

    /// A comparison's result as lanes of all ones where it holds: `wide` gives
    /// them so; `fearless_simd` gives a mask, which selects them.
    fn library_mask(&self, library: &S, mask: S) -> S {
        match self.simd {
            crate::SimdBackend::Wide => mask,
            crate::SimdBackend::FearlessSimd => method(
                mask,
                "select",
                vec![
                    self.library_splat(
                        library,
                        S::node(
                            "unary_expression",
                            vec![tok("!"), S::leaf("integer_literal", "0")],
                        ),
                    ),
                    self.library_splat(library, S::leaf("integer_literal", "0")),
                ],
            ),
        }
    }

    /// The library's vector `value` as the array it stands for.
    fn library_result(&self, value: S) -> S {
        match self.simd {
            crate::SimdBackend::Wide => method(paren(value), "to_array", vec![]),
            crate::SimdBackend::FearlessSimd => method(paren(value), "into", vec![]),
        }
    }

    /// Notes that an operation went through the library.
    fn library_used(&self) {
        self.uses_simd.set(true);
        if self.simd == crate::SimdBackend::FearlessSimd {
            self.needs_simd_level.set(true);
        }
    }
}

/// The lane count, lane width and signedness of a vector type.
fn shape(ty: ValueType) -> Result<(u16, u16, Signedness)> {
    match ty {
        ValueType::Vector {
            lanes,
            bits,
            signedness,
        } => Ok((lanes, bits, signedness)),
        other => bail!("{other:?} is not a vector"),
    }
}

/// `[T; N]`, the Rust type of a vector.
pub(crate) fn vector_type(ty: ValueType) -> Result<S> {
    let (lanes, bits, signedness) = shape(ty)?;
    if holder(bits)? != bits {
        bail!("a vector of {bits}-bit lanes has no Rust form");
    }
    Ok(array_of(
        S::leaf("primitive_type", primitive(bits, signedness)?),
        u64::from(lanes),
    ))
}

fn array_of(element: S, length: u64) -> S {
    S::node(
        "array_type",
        vec![
            tok("["),
            element.at("element"),
            tok(";"),
            S::leaf("integer_literal", length.to_string()).at("length"),
            tok("]"),
        ],
    )
}

/// How many bytes a `Fixed` integer or a vector holds.
fn width_in_bytes(ty: ValueType) -> Result<u64> {
    Ok(match ty {
        ValueType::Fixed { bits, .. } if holder(bits)? == bits => u64::from(bits) / 8,
        ValueType::Vector { lanes, bits, .. } if holder(bits)? == bits => {
            u64::from(lanes) * u64::from(bits) / 8
        }
        other => bail!("{other:?} has no whole-byte Rust form"),
    })
}

/// The bytes of the vector bound to `name`, lowest lane first and each lane's
/// lowest byte first: `from_fn(|byte| name[byte / per].to_le_bytes()[byte % per])`.
fn bytes_of_lanes(ty: ValueType, name: &str) -> Result<S> {
    let (_, bits, _) = shape(ty)?;
    let per = u64::from(bits / 8).to_string();
    let byte = S::leaf("identifier", BYTE);
    let index = binary_node(byte.clone(), "/", integer(&per, "usize"));
    let offset = binary_node(byte, "%", integer(&per, "usize"));
    Ok(from_fn(
        BYTE,
        S::node(
            "index_expression",
            vec![
                method(element(name, index), "to_le_bytes", vec![]),
                tok("["),
                offset,
                tok("]"),
            ],
        ),
    ))
}

/// The vector of type `ty` whose bytes, in the order [`bytes_of_lanes`] gives
/// them, are bound to `BYTES`.
fn lanes_from_bytes(ty: ValueType) -> Result<S> {
    let (_, bits, signedness) = shape(ty)?;
    let per = u64::from(bits / 8).to_string();
    let at = binary_node(
        binary_node(S::leaf("identifier", LANE), "*", integer(&per, "usize")),
        "+",
        S::leaf("identifier", BYTE),
    );
    let lane_bytes = from_fn(BYTE, element(BYTES, at));
    let holder = primitive(bits, signedness)?;
    Ok(from_fn(
        LANE,
        call(scoped(&[&holder, "from_le_bytes"]), vec![lane_bytes]),
    ))
}

impl Lowerer<'_> {
    /// A lane-wise unary operation.
    pub(crate) fn vector_unary(&self, op: UnaryOp, operand: &Expression) -> Result<S> {
        let ty = self.type_of(operand)?;
        let rust = vector_type(ty)?;
        if let Some(library) = self.library_type(ty) {
            let x = self.library_of(&library, LEFT);
            let result = match op {
                // Zero minus the lane is its wrapping negation, signed or not.
                UnaryOp::Negate => binary_node(
                    self.library_splat(&library, S::leaf("integer_literal", "0")),
                    "-",
                    x,
                ),
                UnaryOp::BitNot => S::node("unary_expression", vec![tok("!"), x]),
                UnaryOp::Not => bail!("`not` is not defined for vectors"),
            };
            self.library_used();
            return Ok(block_of(
                vec![
                    bind(LEFT, rust.clone(), self.expression(operand)?),
                    bind(RESULT, rust, self.library_result(result)),
                ],
                S::leaf("identifier", RESULT),
            ));
        }
        let body = match op {
            UnaryOp::Negate => method(lane(LEFT), "wrapping_neg", vec![]),
            UnaryOp::BitNot => S::node("unary_expression", vec![tok("!"), lane(LEFT)]),
            UnaryOp::Not => bail!("`not` is not defined for vectors"),
        };
        Ok(block_of(
            vec![
                bind(LEFT, rust.clone(), self.expression(operand)?),
                bind(RESULT, rust, from_fn(LANE, body)),
            ],
            S::leaf("identifier", RESULT),
        ))
    }

    /// A lane-wise binary operation; a comparison gives each lane all ones where it
    /// holds. A shift by a `Fixed` amount shifts every lane by it.
    pub(crate) fn vector_binary(
        &self,
        op: BinaryOp,
        left: &Expression,
        right: &Expression,
    ) -> Result<S> {
        let ty = self.type_of(left)?;
        let right_ty = self.type_of(right)?;
        let rust = vector_type(ty)?;
        let (_, bits, signedness) = shape(ty)?;
        let holder_type = S::leaf("primitive_type", primitive(bits, signedness)?);
        let b = match right_ty {
            ValueType::Vector { .. } => lane(RIGHT),
            _ => S::leaf("identifier", RIGHT),
        };
        // The left operand is bound before the right is computed, under a name the
        // right, as Rust, does not use: a source name can be renamed on the way
        // (a global to `vector_a_`, say), so the Rust is what is checked.
        let left_rust = self.expression(left)?;
        let right_lowered = self.expression(right)?;
        let left_name = fresh_against(LEFT, &[&right_lowered]);
        let a = lane(&left_name);
        let right_rust = match right_ty {
            ValueType::Vector { .. } => vector_type(right_ty)?,
            _ => self.ty(right_ty)?,
        };
        let vector_right = matches!(right_ty, ValueType::Vector { .. });
        if let Some(library) = self.library_type(ty)
            && (vector_right || matches!(op, BinaryOp::ShiftLeft | BinaryOp::ShiftRight))
        {
            let x = self.library_of(&library, &left_name);
            let y = || self.library_of(&library, RIGHT);
            let mask =
                |compare: &str, x: S| self.library_mask(&library, method(x, compare, vec![y()]));
            // A shift moves every lane by one amount, below the lane width.
            let amount = || {
                paren(cast(
                    S::leaf("identifier", RIGHT),
                    S::leaf("primitive_type", "u32"),
                ))
            };
            let result = match op {
                BinaryOp::Add => Some(binary_node(x, "+", y())),
                BinaryOp::Subtract => Some(binary_node(x, "-", y())),
                BinaryOp::Multiply => Some(binary_node(x, "*", y())),
                BinaryOp::BitAnd => Some(binary_node(x, "&", y())),
                BinaryOp::BitOr => Some(binary_node(x, "|", y())),
                BinaryOp::BitXor => Some(binary_node(x, "^", y())),
                BinaryOp::ShiftLeft if !vector_right => Some(binary_node(x, "<<", amount())),
                BinaryOp::ShiftRight if !vector_right => Some(binary_node(x, ">>", amount())),
                BinaryOp::Equal => Some(mask("simd_eq", x)),
                BinaryOp::NotEqual => Some(mask("simd_ne", x)),
                BinaryOp::Less => Some(mask("simd_lt", x)),
                BinaryOp::LessEqual => Some(mask("simd_le", x)),
                BinaryOp::Greater => Some(mask("simd_gt", x)),
                BinaryOp::GreaterEqual => Some(mask("simd_ge", x)),
                _ => None,
            };
            if let Some(result) = result {
                self.library_used();
                return Ok(block_of(
                    vec![
                        bind(&left_name, rust.clone(), left_rust),
                        bind(RIGHT, right_rust, right_lowered),
                        bind(RESULT, rust, self.library_result(result)),
                    ],
                    S::leaf("identifier", RESULT),
                ));
            }
        }
        let compare = |spelling: &str| {
            method(
                paren(cast(
                    paren(binary_node(a.clone(), spelling, b.clone())),
                    holder_type.clone(),
                )),
                "wrapping_neg",
                vec![],
            )
        };
        let body = match op {
            BinaryOp::Add => method(a, "wrapping_add", vec![b]),
            BinaryOp::Subtract => method(a, "wrapping_sub", vec![b]),
            BinaryOp::Multiply => method(a, "wrapping_mul", vec![b]),
            BinaryOp::BitAnd => binary_node(a, "&", b),
            BinaryOp::BitOr => binary_node(a, "|", b),
            BinaryOp::BitXor => binary_node(a, "^", b),
            BinaryOp::ShiftLeft => binary_node(a, "<<", b),
            BinaryOp::ShiftRight => binary_node(a, ">>", b),
            BinaryOp::Equal => compare("=="),
            BinaryOp::NotEqual => compare("!="),
            BinaryOp::Less => compare("<"),
            BinaryOp::LessEqual => compare("<="),
            BinaryOp::Greater => compare(">"),
            BinaryOp::GreaterEqual => compare(">="),
            other => bail!("{other:?} is not defined for vectors"),
        };
        Ok(block_of(
            vec![
                bind(&left_name, rust.clone(), left_rust),
                bind(RIGHT, right_rust, right_lowered),
                bind(RESULT, rust, from_fn(LANE, body)),
            ],
            S::leaf("identifier", RESULT),
        ))
    }

    /// `value`, of type `from`, as `to`: a vector or `Fixed` integer of the same
    /// width, every bit where it was. Lane 0 is the lowest.
    pub(crate) fn vector_convert(&self, value: S, from: ValueType, to: ValueType) -> Result<S> {
        let size = width_in_bytes(from)?;
        if size != width_in_bytes(to)? {
            bail!("{from:?} and {to:?} differ in width");
        }
        let bytes_type = array_of(S::leaf("primitive_type", "u8"), size);
        let from_rust = match from {
            ValueType::Vector { .. } => vector_type(from)?,
            _ => self.ty(from)?,
        };
        // The bytes of the value, lowest first.
        let bytes = match from {
            ValueType::Vector { .. } => bytes_of_lanes(from, LEFT)?,
            _ => method(S::leaf("identifier", LEFT), "to_le_bytes", vec![]),
        };
        let result = match to {
            ValueType::Vector { .. } => lanes_from_bytes(to)?,
            _ => call(
                scoped(&[&primitive_of(to)?, "from_le_bytes"]),
                vec![S::leaf("identifier", BYTES)],
            ),
        };
        let to_rust = match to {
            ValueType::Vector { .. } => vector_type(to)?,
            _ => self.ty(to)?,
        };
        Ok(block_of(
            vec![
                bind(LEFT, from_rust, value),
                bind(BYTES, bytes_type, bytes),
                bind(RESULT, to_rust, result),
            ],
            S::leaf("identifier", RESULT),
        ))
    }

    /// The vector of type `ty` at `address`, its lanes in little-endian order
    /// whatever the target's own order.
    pub(crate) fn vector_load(&self, address: &Expression, ty: ValueType) -> Result<S> {
        let size = width_in_bytes(ty)?;
        let bytes_type = array_of(S::leaf("primitive_type", "u8"), size);
        let source = super::aggregates::cast_pointer(self.expression(address)?, bytes_type.clone());
        Ok(block_of(
            vec![
                bind(
                    BYTES,
                    bytes_type,
                    unsafe_block(method(source, "read_unaligned", vec![])),
                ),
                bind(RESULT, vector_type(ty)?, lanes_from_bytes(ty)?),
            ],
            S::leaf("identifier", RESULT),
        ))
    }

    /// Stores the vector `value` at `address`, its lanes in little-endian order
    /// whatever the target's own order. The address is worked out first, as for
    /// other stores, and the names bound here are ones neither side mentions.
    pub(crate) fn vector_store(&self, address: &Expression, value: &Expression) -> Result<S> {
        let ty = self.type_of(value)?;
        let size = width_in_bytes(ty)?;
        let bytes_type = array_of(S::leaf("primitive_type", "u8"), size);
        // The names bound here are ones neither side uses as Rust.
        let target = super::aggregates::cast_pointer(self.expression(address)?, bytes_type.clone());
        let value_rust = self.expression(value)?;
        let fresh = |base: &str| fresh_against(base, &[&target, &value_rust]);
        let (target_name, value_name, bytes_name) = (fresh(TARGET), fresh(LEFT), fresh(BYTES));
        let pointer_type = S::node(
            "pointer_type",
            vec![
                tok("*"),
                S::leaf("mutable_specifier", "mut"),
                bytes_type.clone().at("type"),
            ],
        );
        Ok(block_of(
            vec![
                bind(&target_name, pointer_type, target),
                bind(&value_name, vector_type(ty)?, value_rust),
                bind(&bytes_name, bytes_type, bytes_of_lanes(ty, &value_name)?),
                statement(unsafe_block(method(
                    S::leaf("identifier", target_name),
                    "write_unaligned",
                    vec![S::leaf("identifier", bytes_name)],
                ))),
            ],
            S::node("unit_expression", vec![tok("("), tok(")")]),
        ))
    }

    /// The initial value of a vector global, which a `static` must be able to
    /// compute: zero, a vector of constant lanes, or an integer constant of any
    /// width converted. Other constant expressions are refused by name.
    pub(crate) fn vector_constant(&self, value: &Expression, ty: ValueType) -> Result<S> {
        let (lanes, bits, signedness) = shape(ty)?;
        let mut values = vec![0u128; usize::from(lanes)];
        let literal = |expression: &Expression| -> Option<Vec<u64>> {
            match &expression.kind {
                K::Literal(Literal::Fixed {
                    value, bits: width, ..
                }) => literal_bits(value, *width),
                _ => None,
            }
        };
        match &value.kind {
            K::Convert { value: inner, .. } if literal(inner).is_some() => {
                let whole = literal(inner).unwrap_or_default();
                for (index, lane) in values.iter_mut().enumerate() {
                    *lane = bit_field(&whole, index as u64 * u64::from(bits), bits);
                }
            }
            K::Zero(_) | K::Text { .. } => {}
            K::Array { elements, .. } => {
                for (index, element) in elements {
                    let Some(lane) = usize::try_from(*index)
                        .ok()
                        .and_then(|index| values.get_mut(index))
                    else {
                        bail!("lane {index} is outside a vector of {lanes}");
                    };
                    let Some(lane_bits) = literal(element) else {
                        bail!("a vector global starts from constant lanes");
                    };
                    *lane = bit_field(&lane_bits, 0, bits);
                }
            }
            _ => bail!("a vector global starts from constant lanes"),
        }
        let unsigned = primitive(bits, Signedness::Unsigned)?;
        let holder = primitive(bits, signedness)?;
        let mut children = vec![tok("[")];
        for (index, lane) in values.iter().enumerate() {
            if index > 0 {
                children.push(tok(","));
            }
            let literal = integer(&lane.to_string(), &unsigned);
            children.push(if holder == unsigned {
                literal
            } else {
                paren(cast(literal, S::leaf("primitive_type", holder.clone())))
            });
        }
        children.push(tok("]"));
        Ok(S::node("array_expression", children))
    }

    /// `[0; N]`, a vector of zeros.
    pub(crate) fn vector_zero(&self, ty: ValueType) -> Result<S> {
        let (lanes, bits, signedness) = shape(ty)?;
        Ok(S::node(
            "array_expression",
            vec![
                tok("["),
                integer("0", &primitive(bits, signedness)?),
                tok(";"),
                S::leaf("integer_literal", lanes.to_string()).at("length"),
                tok("]"),
            ],
        ))
    }
}

fn primitive_of(ty: ValueType) -> Result<String> {
    match ty {
        ValueType::Fixed { bits, signedness } => primitive(bits, signedness),
        other => bail!("{other:?} is not a fixed integer"),
    }
}

/// The bits of the decimal literal `text` at `width` bits, 64 to a word, lowest
/// word first: a negative literal as its two's complement at that width. Any
/// width is read.
fn literal_bits(text: &str, width: u16) -> Option<Vec<u64>> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|d| d.is_ascii_digit()) {
        return None;
    }
    let words = usize::from(width).div_ceil(64).max(1);
    let mut value = vec![0u64; words];
    for digit in digits.bytes() {
        // value = value * 10 + digit, cut to the width's words.
        let mut carry = u128::from(digit - b'0');
        for word in value.iter_mut() {
            let product = u128::from(*word) * 10 + carry;
            *word = product as u64;
            carry = product >> 64;
        }
    }
    if negative {
        // -value is !value + 1.
        let mut carry = 1u128;
        for word in value.iter_mut() {
            let sum = u128::from(!*word) + carry;
            *word = sum as u64;
            carry = sum >> 64;
        }
    }
    // Clear the bits above the width.
    let spare = words as u32 * 64 - u32::from(width);
    if spare > 0
        && spare < 64
        && let Some(top) = value.last_mut()
    {
        *top &= u64::MAX >> spare;
    }
    Some(value)
}

/// The `width` bits of `words` (lowest word first) from bit `offset` up, for a
/// width of at most 128 (the widest lane); bits past the words are zero.
fn bit_field(words: &[u64], offset: u64, width: u16) -> u128 {
    let low = u128::from(word_field(words, offset, width.min(64)));
    if width > 64 {
        low | u128::from(word_field(words, offset + 64, width - 64)) << 64
    } else {
        low
    }
}

/// The `width` bits of `words` (lowest word first) from bit `offset` up, for a
/// width of at most 64; bits past the words are zero.
fn word_field(words: &[u64], offset: u64, width: u16) -> u64 {
    let word = |index: u64| {
        usize::try_from(index)
            .ok()
            .and_then(|i| words.get(i))
            .copied()
            .unwrap_or(0)
    };
    let (index, shift) = (offset / 64, (offset % 64) as u32);
    let low = word(index) >> shift;
    let high = if shift == 0 {
        0
    } else {
        word(index + 1) << (64 - shift)
    };
    let field = low | high;
    if width >= 64 {
        field
    } else {
        field & ((1u64 << width) - 1)
    }
}

/// Whether `name` is one the vector lowering binds for itself: one of its
/// temporaries, with any number of `_` added, which no global may be named.
pub(crate) fn is_temporary(name: &str) -> bool {
    [LEFT, RIGHT, RESULT, BYTES, TARGET, LANE, BYTE, LEVEL].contains(&name.trim_end_matches('_'))
}

/// `base`, with `_` added until no identifier in `uses` is spelled so.
pub(crate) fn fresh_against(base: &str, uses: &[&S]) -> String {
    let mut name = base.to_string();
    while uses.iter().any(|tree| uses_identifier(tree, &name)) {
        name.push('_');
    }
    name
}

/// Whether the Rust `tree` holds the identifier `name` anywhere.
fn uses_identifier(tree: &S, name: &str) -> bool {
    (tree.kind == "identifier" && tree.text.as_deref() == Some(name))
        || tree
            .children
            .iter()
            .any(|child| uses_identifier(child, name))
}

#[cfg(test)]
mod tests {
    use super::{bit_field, literal_bits};

    #[test]
    fn literals_of_any_width_split_into_lanes() {
        // 2^200 + 3 at 256 bits: lane 0 of 64 bits is 3, lane 3 holds bit 200.
        let big = "1606938044258990275541962092341162602522202993782792835301379";
        let words = literal_bits(big, 256).unwrap();
        assert_eq!(bit_field(&words, 0, 64), 3);
        assert_eq!(bit_field(&words, 192, 64), 1 << 8);
        assert_eq!(bit_field(&words, 128, 64), 0);
        // -2 at 128 bits is all ones but the lowest bit, in every lane.
        let words = literal_bits("-2", 128).unwrap();
        assert_eq!(bit_field(&words, 0, 16), 0xfffe);
        assert_eq!(bit_field(&words, 112, 16), 0xffff);
        assert_eq!(bit_field(&words, 120, 16), 0xff);
        // A field across two words.
        assert_eq!(bit_field(&[u64::MAX << 60, 0b101], 60, 8), 0b0101_1111);
        // A lane wider than a word keeps its high half.
        let words = literal_bits("18446744073709551623", 128).unwrap();
        assert_eq!(bit_field(&words, 0, 128), (1 << 64) + 7);
        assert_eq!(bit_field(&[1, 2, 3], 64, 128), 2 | 3 << 64);
        assert_eq!(literal_bits("1x", 8), None);
    }
}
