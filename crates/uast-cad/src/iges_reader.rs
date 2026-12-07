//! Reads an IGES file's lines into the cad dialect.

use std::collections::HashMap;

use uast_core::{AttributeValue, CadNode, Decimal, LengthUnit, NodeId, TokenKind};

use crate::iges_line::IgesLine;
use crate::iges_parameters::global_parameters;
use crate::iges_pending_entry::PendingEntry;
use crate::plan::{Plan, integer, text};
use crate::{CadError, CadIssue, IgesDocument, IgesEntry, IgesGlobal, IgesSection, IgesVersion};

/// The unit a units flag names; flag 3 says to read the units name.
fn flag_unit(flag: i64) -> Option<LengthUnit> {
    Some(match flag {
        1 => LengthUnit::Inch,
        2 => LengthUnit::Millimetre,
        4 => LengthUnit::Foot,
        5 => LengthUnit::Mile,
        6 => LengthUnit::Metre,
        7 => LengthUnit::Kilometre,
        // A mil is a thousandth of an inch.
        8 => LengthUnit::Mil,
        9 => LengthUnit::Micron,
        10 => LengthUnit::Centimetre,
        11 => LengthUnit::MicroInch,
        _ => return None,
    })
}

/// The unit a units name names.
fn name_unit(name: &str) -> Option<LengthUnit> {
    Some(match name.trim().to_ascii_uppercase().as_str() {
        "IN" | "INCH" => LengthUnit::Inch,
        "MM" => LengthUnit::Millimetre,
        "FT" => LengthUnit::Foot,
        "MI" => LengthUnit::Mile,
        "M" => LengthUnit::Metre,
        "KM" => LengthUnit::Kilometre,
        "MIL" => LengthUnit::Mil,
        "UM" => LengthUnit::Micron,
        "CM" => LengthUnit::Centimetre,
        "UIN" => LengthUnit::MicroInch,
        _ => return None,
    })
}

/// The state of one read.
pub(crate) struct IgesReader<'a> {
    source: &'a [u8],
    plan: Plan,
    issues: Vec<CadIssue>,
    start: Vec<String>,
    global: Vec<u8>,
    global_offset: usize,
    /// The planned `Entry` node of each directory entry, with its fields.
    entries: Vec<(usize, PendingEntry)>,
    /// The directory pointer of each parameter line, by its sequence number.
    back_pointers: HashMap<u64, Option<i64>>,
    /// The number of lines read in each section.
    counts: [u64; 5],
    /// The sequence number of the last line read in each section.
    last_sequence: [u64; 5],
    /// Whether each section has a line.
    seen: [bool; 5],
    /// Where the first line after the Start section begins.
    after_start: Option<usize>,
    terminate: Option<IgesLine>,
}

impl<'a> IgesReader<'a> {
    pub(crate) fn new(source: &'a [u8]) -> Self {
        Self {
            source,
            plan: Plan::new(),
            issues: Vec::new(),
            start: Vec::new(),
            global: Vec::new(),
            global_offset: 0,
            entries: Vec::new(),
            back_pointers: HashMap::new(),
            counts: [0; 5],
            last_sequence: [0; 5],
            seen: [false; 5],
            terminate: None,
            after_start: None,
        }
    }

    fn issue(&mut self, issue: CadIssue) {
        self.issues.push(issue);
    }

    /// Reads the whole file.
    pub(crate) fn read(mut self) -> Result<IgesDocument, CadError> {
        let lines = IgesLine::split(self.source);
        let first = lines
            .iter()
            .find(|line| line.width() > 0)
            .ok_or(CadError::NotIges)?;
        match first.letter(self.source) {
            Some(b'S' | b'G') => {}
            Some(b'C' | b'B' | b'F') => {
                return Err(CadError::UnsupportedIges {
                    offset: first.start + 72,
                });
            }
            _ => return Err(CadError::NotIges),
        }
        let mut section: Option<IgesSection> = None;
        let mut in_entry = false;
        for line in lines {
            if line.width() == 0 {
                // A blank line, such as one after the terminate line, is kept
                // as trivia.
                self.plan
                    .token(TokenKind::Whitespace, line.start, line.end, Vec::new());
                continue;
            }
            let letter = line.letter(self.source);
            let found = letter.and_then(IgesSection::from_letter);
            if matches!(letter, Some(b'C' | b'B')) {
                return Err(CadError::UnsupportedIges {
                    offset: line.start + 72,
                });
            }
            let next = match (found, section) {
                (Some(found), Some(current)) if found < current => {
                    self.issue(CadIssue::SectionOrder {
                        offset: line.start as u64,
                    });
                    current
                }
                (Some(found), _) => found,
                (None, Some(current)) => {
                    self.issue(CadIssue::SectionOrder {
                        offset: line.start as u64,
                    });
                    current
                }
                (None, None) => return Err(CadError::NotIges),
            };
            if section != Some(next) {
                if in_entry {
                    self.end_entry();
                    in_entry = false;
                }
                if section.is_some() {
                    self.plan.close();
                }
                self.plan.open(
                    CadNode::Section,
                    vec![text("keyword", char::from(next.letter()).to_string())],
                );
                section = Some(next);
            }
            if next == IgesSection::Directory && !in_entry {
                self.plan.open(CadNode::Entry, Vec::new());
                self.entries.push((
                    0,
                    PendingEntry {
                        offset: line.start,
                        sequence: 0,
                        fields: Vec::new(),
                        label: None,
                    },
                ));
                in_entry = true;
            } else if next == IgesSection::Directory {
                in_entry = false;
            }
            self.line(line, next);
            if next == IgesSection::Directory && !in_entry {
                self.end_entry();
            }
        }
        if in_entry {
            self.end_entry();
        }
        self.finish()
    }

    /// Closes a directory entry, giving its node the entry's fields.
    fn end_entry(&mut self) {
        let (_, entry) = self.entries.last_mut().expect("an entry is open");
        if entry.fields.len() < 18 {
            let offset = entry.offset as u64;
            self.issue(CadIssue::InvalidValue { offset });
        }
        let (_, entry) = self.entries.last().expect("an entry is open");
        let field = |index: usize| entry.fields.get(index).copied().unwrap_or(0);
        let (entity_type, form) = (field(0), field(13));
        self.plan.attribute(integer("entity_type", entity_type));
        self.plan.attribute(integer("form", form));
        let index = self.plan.close();
        self.entries.last_mut().expect("an entry is open").0 = index;
    }

    /// One line: a `Line` node with its data, letter, sequence number and
    /// line end as tokens.
    fn line(&mut self, line: IgesLine, section: IgesSection) {
        let source = self.source;
        let slot = section as usize;
        let expected = self.last_sequence[slot] + 1;
        self.counts[slot] += 1;
        self.seen[slot] = true;
        if section != IgesSection::Start && self.after_start.is_none() {
            self.after_start = Some(line.start);
        }
        if line.width() < 80 {
            self.issue(CadIssue::ShortLine {
                offset: line.start as u64,
            });
        }
        let digits = std::str::from_utf8(line.columns(source, 73, 80))
            .ok()
            .map(str::trim)
            .and_then(|text| text.parse::<u64>().ok());
        let mut attributes = Vec::new();
        match digits {
            Some(found) => {
                attributes.push(integer("sequence", found as i64));
                if found != expected {
                    self.issue(CadIssue::SequenceGap {
                        offset: (line.start + 73) as u64,
                        section,
                        expected,
                        found,
                    });
                }
            }
            None if line.width() > 73 => self.issue(CadIssue::InvalidValue {
                offset: (line.start + 73) as u64,
            }),
            None => {}
        }
        // A line's own number wins over the one it should have, so a gap
        // reports once and pointers to the lines after it still resolve.
        let sequence = digits.unwrap_or(expected);
        self.last_sequence[slot] = sequence;
        self.plan.open(CadNode::Line, attributes);
        let data_end = (line.start + 72).min(line.content_end);
        if data_end > line.start {
            let blank = source[line.start..data_end].iter().all(|&b| b == b' ');
            let kind = if blank {
                TokenKind::Whitespace
            } else {
                TokenKind::Other
            };
            self.plan.token(kind, line.start, data_end, Vec::new());
        }
        if line.width() > 72 {
            self.plan.token(
                TokenKind::Word,
                line.start + 72,
                line.start + 73,
                Vec::new(),
            );
        }
        if line.width() > 73 {
            let field = line.start + 73;
            let spaces = source[field..line.content_end]
                .iter()
                .take_while(|&&b| b == b' ')
                .count();
            if spaces > 0 {
                self.plan
                    .token(TokenKind::Whitespace, field, field + spaces, Vec::new());
            }
            if field + spaces < line.content_end {
                let kind = if digits.is_some() {
                    TokenKind::Number
                } else {
                    TokenKind::Other
                };
                self.plan
                    .token(kind, field + spaces, line.content_end, Vec::new());
            }
        }
        if line.end > line.content_end {
            self.plan.token(
                TokenKind::Whitespace,
                line.content_end,
                line.end,
                Vec::new(),
            );
        }
        self.plan.close();

        let data = line.columns(source, 0, 72);
        match section {
            IgesSection::Start => {
                let text = String::from_utf8_lossy(data).trim_end().to_string();
                self.start.push(text);
            }
            IgesSection::Global => {
                if self.global.is_empty() {
                    self.global_offset = line.start;
                }
                self.global.extend_from_slice(data);
                // A short line still holds its place in the run of columns.
                self.global
                    .extend(std::iter::repeat_n(b' ', 72 - data.len()));
            }
            IgesSection::Directory => {
                let mut fields = Vec::new();
                let mut invalid = false;
                for column in (0..72).step_by(8) {
                    let raw = line.columns(source, column, column + 8);
                    let trimmed = String::from_utf8_lossy(raw).trim().to_string();
                    let value = if trimmed.is_empty() {
                        0
                    } else if !matches!(column, 56 | 64) {
                        // Columns 57–72 hold a label and its subscript on the
                        // second line, and display flags on the first: not numbers.
                        trimmed.parse::<i64>().unwrap_or_else(|_| {
                            invalid = true;
                            0
                        })
                    } else {
                        0
                    };
                    fields.push(value);
                }
                let label = String::from_utf8_lossy(line.columns(source, 56, 64))
                    .trim()
                    .to_string();
                let second = !self
                    .entries
                    .last()
                    .is_some_and(|(_, entry)| entry.fields.is_empty());
                let entry = &mut self.entries.last_mut().expect("an entry is open").1;
                if !second {
                    entry.sequence = sequence;
                }
                entry.fields.extend(fields);
                if second && !label.is_empty() {
                    entry.label = Some(label);
                }
                if invalid {
                    self.issue(CadIssue::InvalidValue {
                        offset: line.start as u64,
                    });
                }
            }
            IgesSection::Parameter => {
                let pointer = String::from_utf8_lossy(line.columns(source, 64, 72))
                    .trim()
                    .parse::<i64>()
                    .ok();
                self.back_pointers.insert(sequence, pointer);
            }
            IgesSection::Terminate => self.terminate = Some(line),
        }
    }

    fn finish(mut self) -> Result<IgesDocument, CadError> {
        let global = self.read_global();
        let entries = self.check_entries();
        self.check_counts();
        self.check_sections();
        self.issues.sort_by_key(CadIssue::offset);
        let language = match global.version {
            Some(version) => format!("code:iges@{}", version.name()),
            None => "code:iges".to_string(),
        };
        let tree = self.plan.finish(self.source.len(), language)?;
        Ok(IgesDocument {
            tree,
            start: self.start,
            global,
            entries,
            issues: self.issues,
        })
    }

    fn read_global(&mut self) -> IgesGlobal {
        let mut global = IgesGlobal::default();
        let offset = self.global_offset as u64;
        let Some((parameter, record, values)) = global_parameters(&self.global) else {
            if !self.global.is_empty() {
                self.issue(CadIssue::InvalidValue { offset });
            }
            return global;
        };
        global.parameter_delimiter = char::from(parameter);
        global.record_delimiter = char::from(record);
        let mut invalid = false;
        let value = |number: usize| values.get(number - 1).cloned().flatten();
        let mut decimal = |number: usize| -> Option<Decimal> {
            let text = value(number)?.replace(['D', 'd'], "E");
            text.parse().map_err(|_| invalid = true).ok()
        };
        global.model_scale = decimal(13);
        global.resolution = decimal(19);
        global.max_coordinate = decimal(20);
        let mut whole = |number: usize| -> Option<i64> {
            value(number)?.parse().map_err(|_| invalid = true).ok()
        };
        let flag = whole(14);
        let version = whole(23);
        global.sender_product = value(3);
        global.file_name = value(4);
        global.native_system = value(5);
        global.preprocessor = value(6);
        global.receiver_product = value(12);
        global.unit_name = value(15);
        global.created = value(18);
        global.author = value(21);
        global.organization = value(22);
        global.modified = value(25);
        global.application_protocol = value(26);
        let length = match flag {
            Some(3) | None => global.unit_name.as_deref().and_then(name_unit),
            Some(flag) => flag_unit(flag),
        };
        global.unit = length.map(LengthUnit::unit);
        global.version = version.and_then(IgesVersion::from_flag);
        if invalid || flag.is_some_and(|flag| flag != 3 && flag_unit(flag).is_none()) {
            self.issue(CadIssue::InvalidValue { offset });
        }
        global
    }

    /// Checks each directory entry's parameter pointer, sets its node's
    /// `pointer_ok`, and lists the entries.
    fn check_entries(&mut self) -> Vec<IgesEntry> {
        let mut entries = Vec::new();
        for (index, entry) in std::mem::take(&mut self.entries) {
            let field = |index: usize| entry.fields.get(index).copied().unwrap_or(0);
            let (parameter, lines) = (field(1), field(12));
            let last = parameter.checked_add(lines).map(|end| end - 1);
            let ok = parameter >= 1
                && lines >= 1
                && last.is_some_and(|last| {
                    (parameter..=last).all(|sequence| {
                        self.back_pointers.get(&(sequence as u64))
                            == Some(&Some(entry.sequence as i64))
                    })
                });
            self.plan
                .set(index, ("pointer_ok".to_string(), AttributeValue::Flag(ok)));
            if !ok {
                self.issues.push(CadIssue::BadPointer {
                    offset: entry.offset as u64,
                    sequence: entry.sequence,
                });
            }
            entries.push(IgesEntry {
                offset: entry.offset as u64,
                sequence: entry.sequence,
                entity_type: field(0),
                form: field(13),
                parameter,
                parameter_lines: lines,
                label: entry.label,
                node: NodeId::new(index as u32),
            });
        }
        entries
    }

    /// Reports a Global or Terminate section the file does not have.
    fn check_sections(&mut self) {
        let end = self.source.len();
        let missing = [
            (IgesSection::Global, self.after_start.unwrap_or(end)),
            (IgesSection::Terminate, end),
        ];
        for (section, offset) in missing {
            if !self.seen[section as usize] {
                self.issues.push(CadIssue::MissingSection {
                    offset: offset as u64,
                    section,
                });
            }
        }
    }

    /// Checks the terminate line's counts against the lines read.
    fn check_counts(&mut self) {
        let Some(line) = self.terminate else {
            return;
        };
        for column in (0..32).step_by(8) {
            let field = line.columns(self.source, column, column + 8);
            let Some((&letter, digits)) = field.split_first() else {
                continue;
            };
            let section = IgesSection::from_letter(letter);
            let declared = std::str::from_utf8(digits)
                .ok()
                .and_then(|d| d.trim().parse::<u64>().ok());
            match (section, declared) {
                (Some(section), Some(declared)) => {
                    let found = self.counts[section as usize];
                    if declared != found {
                        self.issues.push(CadIssue::CountMismatch {
                            offset: (line.start + column) as u64,
                            section,
                            declared,
                            found,
                        });
                    }
                }
                _ => self.issues.push(CadIssue::InvalidValue {
                    offset: (line.start + column) as u64,
                }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{flag_unit, name_unit};
    use uast_core::{LengthUnit, Unit};

    #[test]
    fn every_units_flag_names_a_unit() {
        for flag in (1..=11).filter(|&flag| flag != 3) {
            let length = flag_unit(flag).unwrap();
            assert!(!length.unit().is_one(), "{length}");
        }
        assert_eq!(flag_unit(3), None);
        let inch = Unit::from_ucum("[in_i]").unwrap();
        for (length, factor) in [
            (LengthUnit::Mil, "0.001"),
            (LengthUnit::MicroInch, "0.000001"),
        ] {
            assert_eq!(length.unit().factor_to(&inch).unwrap().to_string(), factor);
        }
        assert_eq!(name_unit(" inch "), Some(LengthUnit::Inch));
        assert_eq!(name_unit("furlong"), None);
    }
}
