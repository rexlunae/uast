//! What the Content MathML and OpenMath readers share: names, numbers and
//! symbols read back from the XML their writers produce.

use uast_core::{MathVariant, NodeId, Rational};
use uast_xml::XmlDocument;

use crate::variant_annotation::VariantAnnotation;
use crate::{ContentDictionary, MathExpression, MathExpressionKind, MathSymbol, Variable};

/// A variable from the name it is written with, its style folded back out of
/// styled letters (`𝐱` is `x` in bold), the inverse of the writers' naming.
pub(crate) fn variable(name: &str) -> Variable {
    let name = name.trim();
    let mut variant: Option<MathVariant> = None;
    let mut plain = String::with_capacity(name.len());
    for character in name.chars() {
        match MathVariant::fold(character) {
            Some((base, style)) if variant.is_none_or(|known| known == style) => {
                variant = Some(style);
                plain.push(base);
            }
            // Letters in two styles are not one styled name: keep it whole.
            Some(_) => return Variable::new(name),
            None => plain.push(character),
        }
    }
    match variant {
        Some(variant) => Variable::styled(plain, Some(variant)),
        None => Variable::new(name),
    }
}

/// A variable written with a `uast1.mathvariant` annotation: its name exactly
/// as written, with the style the annotation names, or none for `none`.
pub(crate) fn annotated(name: &str, label: &str) -> Option<Variable> {
    Some(match VariantAnnotation::from_label(label)? {
        VariantAnnotation::Unstyled => Variable::new(name),
        VariantAnnotation::Styled(variant) => Variable::styled(name, Some(variant)),
    })
}

/// A decimal number (`-12`, `0.25`) as an exact rational.
pub(crate) fn number(text: &str) -> Option<Rational> {
    let text = text.trim();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty() && fraction.is_empty()
        || !whole
            .chars()
            .chain(fraction.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    // Zeroes that change nothing are dropped first, so `1.000…` with many
    // of them is still one.
    let fraction = fraction.trim_end_matches('0');
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0');
    // The sign is parsed with the digits, so the least integer reads too.
    let numerator: i128 = if digits.is_empty() {
        0
    } else if negative {
        format!("-{digits}").parse().ok()?
    } else {
        digits.parse().ok()?
    };
    let denominator = 10_i128.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    Rational::new(numerator, denominator)
}

/// The symbol a content dictionary and name stand for, or an error naming it.
pub(crate) fn symbol(dictionary: &str, name: &str) -> MathExpression {
    match MathSymbol::from_openmath(dictionary.trim(), name.trim()) {
        Some(symbol) => MathExpression::symbol(symbol),
        None => MathExpression::error(format!("an unknown symbol {dictionary}.{name}")),
    }
}

/// Whether a content dictionary and name are `nums1.rational`, which the
/// writers apply to a rational's numerator and denominator.
pub(crate) fn is_rational(dictionary: &str, name: &str) -> bool {
    ContentDictionary::from_name(dictionary.trim()) == Some(ContentDictionary::Nums1)
        && name.trim() == "rational"
}

/// `nums1.rational` applied to two whole numbers: the number they make.
pub(crate) fn rational(arguments: &[MathExpression]) -> MathExpression {
    if let [numerator, denominator] = arguments
        && let (MathExpressionKind::Number(numerator), MathExpressionKind::Number(denominator)) =
            (numerator.kind(), denominator.kind())
        && numerator.is_integer()
        && denominator.is_integer()
        && let Some(value) = Rational::new(numerator.numerator(), denominator.numerator())
    {
        return MathExpression::number(value);
    }
    MathExpression::error("nums1.rational takes two whole numbers, the second not zero")
}

/// The child elements of `element`, or an error when text other than white
/// space sits between them.
pub(crate) fn elements(document: &XmlDocument<'_>, element: NodeId) -> Result<Vec<NodeId>, String> {
    if !document.text(element).trim().is_empty() {
        let name = document.local_name(element).unwrap_or("");
        return Err(format!("text inside {name}"));
    }
    Ok(document.child_elements(element))
}
