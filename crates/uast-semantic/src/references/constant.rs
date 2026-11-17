use crate::{Claims, ExpressionKind as K, Literal, Program, Statement, TypeDefinition, ValueType};

/// A global the program does not write that holds elements of 8 bits, the
/// last of them zero: constant text, which a string literal is in C.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Constant {
    pub(crate) name: String,
    /// The elements before the last, as bytes.
    pub(crate) bytes: Vec<u8>,
    pub(crate) element: ValueType,
}

impl Constant {
    /// The globals `claims` says the language lets no program write that
    /// are text: an array of 8-bit integers, each a literal, the last
    /// zero, which no statement of the program sets or assigns.
    pub(crate) fn all(program: &Program, claims: &Claims) -> Vec<Constant> {
        let mut written = std::collections::HashSet::new();
        let mut note = |statement: &Statement| match statement {
            Statement::Set { place, .. } => {
                written.insert(place.root.clone());
            }
            Statement::Assign { name, .. } => {
                written.insert(name.clone());
            }
            _ => {}
        };
        for function in &program.functions {
            crate::names::each_statement(&function.body, &mut note);
        }
        crate::names::each_statement(&program.body, &mut note);
        program
            .globals
            .iter()
            .filter(|global| {
                claims.constants.contains(&global.name) && !written.contains(&global.name)
            })
            .filter_map(|global| {
                let ValueType::Aggregate(id) = global.value_type else {
                    return None;
                };
                let Some(TypeDefinition::Array { element, length }) = program.definition(id) else {
                    return None;
                };
                if !matches!(element, ValueType::Fixed { bits: 8, .. }) {
                    return None;
                }
                let K::Array { elements, .. } = &global.value.kind else {
                    return None;
                };
                let mut bytes = vec![0u8; usize::try_from(*length).ok()?];
                for (at, value) in elements {
                    let K::Literal(Literal::Fixed { value, bits: 8, .. }) = &value.kind else {
                        return None;
                    };
                    let value: i128 = value.parse().ok()?;
                    *bytes.get_mut(usize::try_from(*at).ok()?)? = value.rem_euclid(256) as u8;
                }
                (bytes.pop()? == 0).then(|| Constant {
                    name: global.name.clone(),
                    bytes,
                    element: *element,
                })
            })
            .collect()
    }

    /// Whether it ends at its first zero: no element before the last is
    /// zero.
    pub(crate) fn terminated(&self) -> bool {
        !self.bytes.contains(&0)
    }
}
