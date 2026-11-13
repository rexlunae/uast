use crate::library::formatted::Formatted;

/// A parsed format specification.
pub(crate) struct Spec {
    pub fill: char,
    pub align: Option<char>,
    /// The sign option, when one is given: `+`, `-` or a space.
    pub sign: Option<char>,
    /// `z`: a zero that is negative only by its sign, or only once it is
    /// rounded, is shown as zero.
    pub no_negative_zero: bool,
    pub alternate: bool,
    pub width: usize,
    pub grouping: Option<char>,
    pub precision: Option<usize>,
    pub kind: Option<char>,
}

const BOTH_SEPARATORS: &str = "Cannot specify both ',' and '_'.";

impl Spec {
    /// The specification `text`, read for a value of the kind `formatted`
    /// whose class is named `class`. What is wrong with it is said in
    /// CPython's words, which a `ValueError` carries.
    pub(crate) fn parse(text: &str, formatted: Formatted, class: &str) -> Result<Spec, String> {
        let chars: Vec<char> = text.chars().collect();
        let aligns = |c: &char| "<>^=".contains(*c);
        let mut at = 0;
        let mut fill = None;
        let mut align = None;
        if chars.get(1).is_some_and(aligns) {
            fill = Some(chars[0]);
            align = Some(chars[1]);
            at = 2;
        } else if chars.first().is_some_and(aligns) {
            align = Some(chars[0]);
            at = 1;
        }
        let sign = chars.get(at).copied().filter(|c| "+- ".contains(*c));
        at += usize::from(sign.is_some());
        let no_negative_zero = chars.get(at) == Some(&'z');
        at += usize::from(no_negative_zero);
        let alternate = chars.get(at) == Some(&'#');
        at += usize::from(alternate);
        // A leading zero fills with zeros, and a number has them after its
        // sign.
        if fill.is_none() && chars.get(at) == Some(&'0') {
            fill = Some('0');
            if align.is_none() && formatted != Formatted::Text {
                align = Some('=');
            }
            at += 1;
        }
        let width = digits(&chars, &mut at)?.unwrap_or(0);
        let mut grouping = None;
        if chars.get(at) == Some(&',') {
            grouping = Some(',');
            at += 1;
        }
        if chars.get(at) == Some(&'_') {
            if grouping.is_some() {
                return Err(BOTH_SEPARATORS.into());
            }
            grouping = Some('_');
            at += 1;
        }
        if chars.get(at) == Some(&',') && grouping == Some('_') {
            return Err(BOTH_SEPARATORS.into());
        }
        let mut precision = None;
        if chars.get(at) == Some(&'.') {
            at += 1;
            let given = digits(&chars, &mut at)?;
            precision = Some(given.ok_or("Format specifier missing precision")?);
        }
        if chars.len() - at > 1 {
            return Err(format!(
                "Invalid format specifier '{text}' for object of type '{class}'"
            ));
        }
        let kind = chars.get(at).copied();
        // Digits are grouped in threes with either separator, and in fours
        // with an underscore where the base is a power of two.
        if let (Some(separator), Some(presented)) = (grouping, kind.or(formatted.presentation())) {
            let grouped = match presented {
                'd' | 'e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%' => true,
                'b' | 'o' | 'x' | 'X' => separator == '_',
                _ => false,
            };
            if !grouped {
                return Err(format!("Cannot specify '{separator}' with '{presented}'."));
            }
        }
        Ok(Spec {
            fill: fill.unwrap_or(' '),
            align,
            sign,
            no_negative_zero,
            alternate,
            width,
            grouping,
            precision,
            kind,
        })
    }

    /// Why a value of the kind `formatted`, whose class is named `class`,
    /// does not take this specification: again in CPython's words for a
    /// `ValueError`.
    pub(crate) fn refusal(&self, formatted: Formatted, class: &str) -> Option<String> {
        match (formatted, self.kind) {
            (Formatted::Text, None | Some('s')) => {
                let part = match (self.sign, self.no_negative_zero, self.alternate, self.align) {
                    (Some(' '), ..) => "Space",
                    (Some(_), ..) => "Sign",
                    (None, true, ..) => "Negative zero coercion (z)",
                    (None, false, true, _) => "Alternate form (#)",
                    (None, false, false, Some('=')) => "'=' alignment",
                    (None, false, false, _) => return None,
                };
                Some(format!("{part} not allowed in string format specifier"))
            }
            (Formatted::Integer, None | Some('b' | 'c' | 'd' | 'o' | 'x' | 'X' | 'n')) => {
                let character = self.kind == Some('c');
                let message = if self.precision.is_some() {
                    "Precision not allowed in integer format specifier"
                } else if self.no_negative_zero {
                    "Negative zero coercion (z) not allowed in integer format specifier"
                } else if character && self.sign.is_some() {
                    "Sign not allowed with integer format specifier 'c'"
                } else if character && self.alternate {
                    "Alternate form (#) not allowed with integer format specifier 'c'"
                } else {
                    return None;
                };
                Some(message.into())
            }
            // An integer is shown as the float it equals.
            (Formatted::Integer, Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%')) => None,
            (Formatted::Float, None | Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | 'n' | '%')) => None,
            (_, Some(kind)) => Some(format!(
                "Unknown format code '{kind}' for object of type '{class}'"
            )),
        }
    }
}

/// The number written at `at`, which is left after it; `None` where no
/// digit is.
fn digits(chars: &[char], at: &mut usize) -> Result<Option<usize>, String> {
    let start = *at;
    while chars.get(*at).is_some_and(char::is_ascii_digit) {
        *at += 1;
    }
    if start == *at {
        return Ok(None);
    }
    let written: String = chars[start..*at].iter().collect();
    match written.parse() {
        Ok(number) => Ok(Some(number)),
        Err(_) => Err("Too many decimal digits in format string".into()),
    }
}
