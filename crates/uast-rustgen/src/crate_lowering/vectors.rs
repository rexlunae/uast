//! Vectors: `[T; N]` arrays whose operators act on each lane.
//!
//! An operation binds its operands once and builds the result lane by lane with
//! `core::array::from_fn`, so `a + b` on four 32-bit lanes becomes
//! `{ let a: [u32; 4] = …; let b: [u32; 4] = …; let lanes: [u32; 4] =
//! ::core::array::from_fn(|i| a[i].wrapping_add(b[i])); lanes }`.

#[allow(unused_imports)]
use super::*;

/// The names an operation binds its operands to. A nested operation's names are
/// bound inside its own block, so they never meet the outer ones.
const LEFT: &str = "vector_a";
const RIGHT: &str = "vector_b";
const RESULT: &str = "vector_lanes";
const BYTES: &str = "vector_bytes";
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

impl Lowerer<'_> {
    /// A lane-wise unary operation.
    pub(crate) fn vector_unary(&self, op: UnaryOp, operand: &Expression) -> Result<S> {
        let ty = self.type_of(operand)?;
        let rust = vector_type(ty)?;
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
        // right does not use.
        let mut left_name = LEFT.to_string();
        while super::aggregates::mentions(right, &left_name) {
            left_name.push('_');
        }
        let a = lane(&left_name);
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
        let right_rust = match right_ty {
            ValueType::Vector { .. } => vector_type(right_ty)?,
            _ => self.ty(right_ty)?,
        };
        Ok(block_of(
            vec![
                bind(&left_name, rust.clone(), self.expression(left)?),
                bind(RIGHT, right_rust, self.expression(right)?),
                bind(RESULT, rust, from_fn(LANE, body)),
            ],
            S::leaf("identifier", RESULT),
        ))
    }

    /// `value`, of type `from`, as `to`: a vector or `Fixed` integer of the same
    /// width, every bit where it was. Lane 0 is the lowest.
    pub(crate) fn vector_convert(
        &self,
        value: &Expression,
        from: ValueType,
        to: ValueType,
    ) -> Result<S> {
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
            ValueType::Vector { bits, .. } => {
                let per = u64::from(bits / 8).to_string();
                let byte = S::leaf("identifier", BYTE);
                let index = binary_node(byte.clone(), "/", integer(&per, "usize"));
                let offset = binary_node(byte, "%", integer(&per, "usize"));
                from_fn(
                    BYTE,
                    S::node(
                        "index_expression",
                        vec![
                            method(element(LEFT, index), "to_le_bytes", vec![]),
                            tok("["),
                            offset,
                            tok("]"),
                        ],
                    ),
                )
            }
            _ => method(S::leaf("identifier", LEFT), "to_le_bytes", vec![]),
        };
        let result = match to {
            ValueType::Vector {
                bits, signedness, ..
            } => {
                let per = u64::from(bits / 8).to_string();
                let at = binary_node(
                    binary_node(S::leaf("identifier", LANE), "*", integer(&per, "usize")),
                    "+",
                    S::leaf("identifier", BYTE),
                );
                let lane_bytes = from_fn(BYTE, element(BYTES, at));
                let holder = primitive(bits, signedness)?;
                from_fn(
                    LANE,
                    call(scoped(&[&holder, "from_le_bytes"]), vec![lane_bytes]),
                )
            }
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
                bind(LEFT, from_rust, self.expression(value)?),
                bind(BYTES, bytes_type, bytes),
                bind(RESULT, to_rust, result),
            ],
            S::leaf("identifier", RESULT),
        ))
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
