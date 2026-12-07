use uast_core::InstructionSet;

/// One stretch of a code section that decodes one way: as instructions of one
/// instruction set, or as data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CodeRun {
    /// Offset of the run from the start of its section.
    pub(crate) start: u64,
    /// Offset one past its end.
    pub(crate) end: u64,
    /// The instruction set it is code of, or `None` for data.
    pub(crate) isa: Option<InstructionSet>,
}

/// How the Arm ELF ABI marks what follows an address: the mapping symbols `$a` (Arm
/// code), `$t` (Thumb code), `$x` (AArch64 code) and `$d` (data), each optionally
/// followed by `.` and anything.
fn mapping(isa: InstructionSet, name: &str) -> Option<Option<InstructionSet>> {
    let kind = name.strip_prefix('$')?;
    let kind = kind.split_once('.').map_or(kind, |(kind, _)| kind);
    match (isa, kind) {
        (InstructionSet::ARM | InstructionSet::THUMB, "a") => Some(Some(InstructionSet::ARM)),
        (InstructionSet::ARM | InstructionSet::THUMB, "t") => Some(Some(InstructionSet::THUMB)),
        (InstructionSet::AARCH64, "x") => Some(Some(InstructionSet::AARCH64)),
        (InstructionSet::ARM | InstructionSet::THUMB | InstructionSet::AARCH64, "d") => Some(None),
        _ => None,
    }
}

/// Whether `name` is a mapping symbol of `isa`, which marks code and data rather than
/// naming anything.
pub(crate) fn is_mapping_symbol(isa: InstructionSet, name: &str) -> bool {
    mapping(isa, name).is_some()
}

/// The runs of a code section `size` bytes long, of instruction set `isa`, given the
/// symbols at `offsets` within it. Without mapping symbols the whole section is one
/// run of `isa`.
pub(crate) fn runs(isa: InstructionSet, size: u64, symbols: &[(u64, &str)]) -> Vec<CodeRun> {
    let mut marks: Vec<(u64, Option<InstructionSet>)> = symbols
        .iter()
        .filter(|(offset, _)| *offset < size)
        .filter_map(|&(offset, name)| mapping(isa, name).map(|kind| (offset, kind)))
        .collect();
    marks.sort_by_key(|(offset, _)| *offset);
    marks.dedup_by_key(|(offset, _)| *offset);
    if marks.first().is_none_or(|(offset, _)| *offset != 0) {
        marks.insert(0, (0, Some(isa)));
    }
    let mut runs: Vec<CodeRun> = Vec::new();
    for (index, &(start, kind)) in marks.iter().enumerate() {
        let end = marks.get(index + 1).map_or(size, |(next, _)| *next);
        if let Some(last) = runs.last_mut()
            && last.isa == kind
        {
            last.end = end;
            continue;
        }
        if start < end {
            runs.push(CodeRun {
                start,
                end,
                isa: kind,
            });
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::{CodeRun, runs};
    use uast_core::InstructionSet;

    #[test]
    fn mapping_symbols_split_a_section_into_code_and_data() {
        let symbols = [
            (0, "$a"),
            (8, "$d.1"),
            (12, "$t"),
            (16, "twice"),
            (20, "$t.2"),
        ];
        assert_eq!(
            runs(InstructionSet::ARM, 24, &symbols),
            [
                CodeRun {
                    start: 0,
                    end: 8,
                    isa: Some(InstructionSet::ARM)
                },
                CodeRun {
                    start: 8,
                    end: 12,
                    isa: None
                },
                CodeRun {
                    start: 12,
                    end: 24,
                    isa: Some(InstructionSet::THUMB)
                },
            ]
        );
    }

    #[test]
    fn without_mapping_symbols_a_section_is_one_run() {
        assert_eq!(
            runs(InstructionSet::X86_64, 10, &[(0, "sum"), (4, "$d")]),
            [CodeRun {
                start: 0,
                end: 10,
                isa: Some(InstructionSet::X86_64)
            }]
        );
    }
}
