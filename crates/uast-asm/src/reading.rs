use std::ops::Range;

use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, InstructionSet, MachineNode, MemoryRole, NodeId,
    NodeType, Span, TreeBuilder,
};

use crate::constant::constant;
use crate::statement::Statement;
use crate::{AsmError, Lexicon, Quoting, RegisterFile};

/// The x86 instruction prefixes an assembler accepts as words before a mnemonic.
const X86_PREFIXES: &[&str] = &[
    "lock", "rep", "repe", "repz", "repne", "repnz", "data16", "data32", "addr16", "addr32",
    "notrack", "bnd", "xacquire", "xrelease", "rex", "rex64", "rex.w", "cs", "ds", "es", "fs",
    "gs", "ss",
];

/// Words that qualify an operand rather than name something: x86 operand sizes and
/// distances, Arm shifts and extends.
const OPERAND_MODIFIERS: &[&str] = &[
    "ptr", "byte", "word", "dword", "qword", "tbyte", "tword", "fword", "oword", "xmmword",
    "ymmword", "zmmword", "real4", "real8", "real10", "short", "near", "far", "offset", "rel",
    "abs", "lsl", "lsr", "asr", "ror", "rrx", "msl", "uxtb", "uxth", "uxtw", "uxtx", "sxtb",
    "sxth", "sxtw", "sxtx", "mul", "vl",
];

/// NASM and MASM directives, which are written without a leading dot.
const BARE_DIRECTIVES: &[&str] = &[
    "section",
    "segment",
    "global",
    "globl",
    "extern",
    "externdef",
    "public",
    "bits",
    "use16",
    "use32",
    "use64",
    "default",
    "align",
    "alignb",
    "org",
    "cpu",
    "struc",
    "endstruc",
    "istruc",
    "iend",
    "at",
    "times",
    "incbin",
    "include",
    "includelib",
    "%define",
    "%macro",
    "%endmacro",
    "%include",
    "%if",
    "%ifdef",
    "%else",
    "%endif",
    "%assign",
    "end",
    "model",
    "option",
    "assume",
    "title",
    "invoke",
    "proto",
    "label",
];

/// Directives that follow a name: `msg db "hi"`, `main PROC`, `x equ 5`.
const NAMED_DIRECTIVES: &[&str] = &[
    "db", "dw", "dd", "dq", "dt", "do", "dy", "dz", "resb", "resw", "resd", "resq", "rest", "reso",
    "resy", "resz", "equ", "byte", "word", "dword", "qword", "sbyte", "sword", "sdword", "real4",
    "real8", "proc", "endp", "segment", "ends", "struct", "macro", "endm", "textequ",
];

/// The shapes a WebAssembly vector constant is written in (`v128.const i32x4 1 2 3 4`).
const VECTOR_SHAPES: &[&str] = &["i8x16", "i16x8", "i32x4", "i64x2", "f32x4", "f64x2"];

/// Directives that switch the section the following statements go into.
const SECTION_DIRECTIVES: &[&str] = &[
    ".text", ".data", ".bss", ".rodata", ".section", ".code", ".const", ".data?", "section",
    "segment",
];

/// One read in progress: the source, its rules, and the tree being built.
///
/// A *detached* read builds nodes for text that is not the tree's source — the text a
/// disassembler printed for bytes — so its nodes carry the empty span, and each leaf
/// carries the `text` it was read from instead, since no span can point at it.
pub(crate) struct Reading<'a, 'b> {
    pub(crate) source: &'a str,
    pub(crate) isa: InstructionSet,
    pub(crate) lexicon: &'a Lexicon,
    pub(crate) registers: RegisterFile,
    pub(crate) builder: &'b mut TreeBuilder,
    pub(crate) detached: bool,
    /// How many PTX blocks (`{` … `}`) are open.
    pub(crate) depth: usize,
    /// Attributes for the next instruction read from the source, which its comments
    /// gave (a SASS instruction's address and encoding).
    pub(crate) pending: Vec<(String, AttributeValue)>,
    /// The mnemonic, lower-cased, of the operation whose operands are being read.
    pub(crate) operation: String,
    /// The syntax a directive switched to (`.intel_syntax noprefix` in an AT&T file),
    /// when it is not the program's, stated on each instruction read in it.
    pub(crate) switched: Option<AssemblySyntax>,
}

impl<'a> Reading<'a, '_> {
    fn span(range: &Range<usize>) -> Span {
        Span {
            start: range.start as u64,
            end: range.end as u64,
        }
    }

    fn text(&self, range: &Range<usize>) -> &'a str {
        &self.source[range.clone()]
    }

    /// The span a node over `range` gets: the range itself, or the empty span when the
    /// text is not the tree's source.
    fn placed(&self, range: &Range<usize>) -> Span {
        if self.detached {
            Span::EMPTY
        } else {
            Self::span(range)
        }
    }

    pub(crate) fn leaf(
        &mut self,
        kind: MachineNode,
        range: &Range<usize>,
        mut attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, AsmError> {
        if self.detached {
            let text = self.text(range).to_string();
            attributes.push(("text".to_string(), AttributeValue::Text(text)));
        }
        let span = self.placed(range);
        Ok(self.builder.push_leaf(kind.node_type(), span, attributes)?)
    }

    pub(crate) fn node(
        &mut self,
        kind: MachineNode,
        range: &Range<usize>,
        attributes: Vec<(String, AttributeValue)>,
        children: &[NodeId],
    ) -> Result<NodeId, AsmError> {
        let span = self.placed(range);
        Ok(self
            .builder
            .push(kind.node_type(), span, attributes, children)?)
    }

    /// Reads one statement: its labels, then a directive or an instruction. A statement
    /// whose brackets or quotes do not balance becomes one `Error` node.
    pub(crate) fn statement(&mut self, range: Range<usize>) -> Result<Statement, AsmError> {
        if self.lexicon.ptx && matches!(self.text(&range), "{" | "}") {
            let brace = self.text(&range).to_string();
            let closes = brace == "}";
            if closes {
                self.depth = self.depth.saturating_sub(1);
            } else {
                self.depth += 1;
            }
            let attributes = vec![("name".to_string(), AttributeValue::Text(brace))];
            let node = self.leaf(MachineNode::Directive, &range, attributes)?;
            return Ok(Statement {
                nodes: vec![node],
                section: None,
                // The `}` that closes a function's body closes its section.
                ends_section: closes && self.depth == 0,
                syntax: None,
            });
        }

        // An objdump listing's framing lines name files and symbols, which may hold
        // brackets of their own (`kernel[old.o:  file format elf64-amdgpu`).
        if self.isa == InstructionSet::AMDGCN
            && let Some(statement) = self.objdump_frame(&range)?
        {
            return Ok(statement);
        }

        let mut nodes = Vec::new();
        if !balanced(self.text(&range), self.lexicon.quoting) {
            let mut attributes = Vec::new();
            if self.detached {
                let text = self.text(&range).to_string();
                attributes.push(("text".to_string(), AttributeValue::Text(text)));
            }
            let span = self.placed(&range);
            let error = self.builder.push_leaf(NodeType::ERROR, span, attributes)?;
            return Ok(Statement::of(vec![error]));
        }

        let mut rest = range.clone();
        while let Some((label, after)) = self.label_at(&rest) {
            let name = self
                .text(&(label.start..label.end - 1))
                .trim_end_matches(':');
            let attributes = vec![("name".to_string(), AttributeValue::Text(name.to_string()))];
            nodes.push(self.leaf(MachineNode::Label, &label, attributes)?);
            rest = after;
        }
        if rest.is_empty() {
            return Ok(Statement::of(nodes));
        }

        if self.lexicon.s_expressions {
            let groups = split_top_level(self.source, &rest, ' ', self.lexicon.quoting);
            if groups.iter().all(|group| self.grouped(group)) {
                // `(local $t i64)`, `(param i32) (result i32)`: declarations, each a
                // directive named by its first word.
                for group in groups {
                    let inner = self.trimmed(group.start + 1..group.end - 1);
                    let Some(word) = words(self.source, &inner).next() else {
                        nodes.push(self.node(MachineNode::Directive, &group, Vec::new(), &[])?);
                        continue;
                    };
                    let name = self.text(&word).to_ascii_lowercase();
                    let arguments = self.trimmed(word.end..inner.end);
                    let (directive, _) = self.directive_over(&group, &arguments, &name)?;
                    nodes.push(directive);
                }
                return Ok(Statement::of(nodes));
            }
        }

        let words: Vec<Range<usize>> = words(self.source, &rest).take(2).collect();
        let first = self.text(&words[0]).to_ascii_lowercase();
        // `ps_4_0`, `cs_5_1`: the shader stage and model an `fxc` listing opens with.
        if self.lexicon.fxc && words.len() == 1 && is_shader_model(&first) {
            let attributes = vec![("name".to_string(), AttributeValue::Text(first))];
            nodes.push(self.leaf(MachineNode::Directive, &rest, attributes)?);
            return Ok(Statement::of(nodes));
        }
        let second = words
            .get(1)
            .map(|word| self.text(word).to_ascii_lowercase());

        if first.starts_with('.')
            || (self.lexicon.bare_directives && BARE_DIRECTIVES.contains(&first.as_str()))
        {
            let (directive, section) = self.directive(&rest, &words[0], &first)?;
            nodes.push(directive);
            let section = if self.lexicon.ptx {
                // A function opens a section, as does `.section` (DWARF); `.const` and
                // `.global` declare variables in a state space.
                self.ptx_function(&rest)
                    .or(section.filter(|_| first == ".section"))
            } else {
                section
            };
            // `.intel_syntax` and `.att_syntax` switch how the statements after them
            // are written, with or without a label before them.
            let syntax = match first.as_str() {
                ".intel_syntax" => Some(AssemblySyntax::Intel),
                ".att_syntax" => Some(AssemblySyntax::Gnu),
                _ => None,
            };
            return Ok(Statement {
                nodes,
                section,
                ends_section: false,
                syntax,
            });
        }
        if self.lexicon.bare_directives
            && let Some(second) = second.filter(|word| NAMED_DIRECTIVES.contains(&word.as_str()))
        {
            // `msg db "hi"`: the first word names what the directive defines.
            let name = self.text(&words[0]).to_string();
            let attributes = vec![("name".to_string(), AttributeValue::Text(name))];
            nodes.push(self.leaf(MachineNode::Label, &words[0], attributes)?);
            let rest = words[1].start..rest.end;
            let (directive, section) = self.directive(&rest, &words[1].clone(), &second)?;
            nodes.push(directive);
            // MASM names a segment before the keyword: `_TEXT SEGMENT` opens the section
            // `_TEXT` and `_TEXT ENDS` closes it.
            let section = match second.as_str() {
                "segment" => Some(self.text(&words[0]).to_string()),
                _ => section,
            };
            return Ok(Statement {
                nodes,
                section,
                ends_section: second == "ends",
                syntax: None,
            });
        }

        nodes.push(self.instruction(&rest)?);
        Ok(Statement::of(nodes))
    }

    /// A label at the front of `range`: a name and a colon (`main:`, `.LBB0_1:`, `1:`,
    /// MASM's `name::`), followed by the rest of the statement, with or without space.
    fn label_at(&self, range: &Range<usize>) -> Option<(Range<usize>, Range<usize>)> {
        let text = self.text(range);
        let name_len = text
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | '@' | '?')))
            .unwrap_or(text.len());
        if name_len == 0 || !text[name_len..].starts_with(':') {
            return None;
        }
        let mut colon_end = name_len + 1;
        if text[colon_end..].starts_with(':') {
            colon_end += 1;
        }
        let after = &text[colon_end..];
        // `foo:nop` is a label and an instruction; `a:=` and `x:[y]` are not labels.
        if after.starts_with(['=', '[', '(', ':']) {
            return None;
        }
        let label = range.start..range.start + colon_end;
        let skipped = after.len() - after.trim_start().len();
        Some((label, range.start + colon_end + skipped..range.end))
    }

    /// A directive spanning `range`, whose name is the word `word`; its arguments are
    /// operands. Returns the node and, if it switches sections, the section's name.
    fn directive(
        &mut self,
        range: &Range<usize>,
        word: &Range<usize>,
        name: &str,
    ) -> Result<(NodeId, Option<String>), AsmError> {
        let arguments = self.trimmed(word.end..range.end);
        self.directive_over(range, &arguments, name)
    }

    /// A directive spanning `range`, named `name`, whose operands are `arguments`.
    fn directive_over(
        &mut self,
        range: &Range<usize>,
        arguments: &Range<usize>,
        name: &str,
    ) -> Result<(NodeId, Option<String>), AsmError> {
        let mut children = Vec::new();
        let mut first_argument = None;
        if !arguments.is_empty() {
            let separator = self.lexicon.operand_separator;
            for argument in split_top_level(self.source, arguments, separator, self.lexicon.quoting)
            {
                if first_argument.is_none() {
                    first_argument = Some(self.text(&argument).to_string());
                }
                children.push(self.operand(&argument)?);
            }
        }
        let section = SECTION_DIRECTIVES.contains(&name).then(|| match name {
            ".section" | "section" | "segment" => first_argument.unwrap_or_default(),
            _ => name.to_string(),
        });
        let attributes = vec![("name".to_string(), AttributeValue::Text(name.to_string()))];
        let node = self.node(MachineNode::Directive, range, attributes, &children)?;
        Ok((node, section))
    }

    /// An instruction spanning `range`: prefixes, a mnemonic with its modifiers, and
    /// comma-separated operands.
    pub(crate) fn instruction(&mut self, range: &Range<usize>) -> Result<NodeId, AsmError> {
        let attributes = std::mem::take(&mut self.pending);
        self.instruction_with(range, attributes, None)
    }

    /// An instruction with attributes of its own (a disassembler's address), and a span
    /// of its own when the text is not the tree's source (the bytes it was decoded from).
    pub(crate) fn instruction_with(
        &mut self,
        range: &Range<usize>,
        attributes: Vec<(String, AttributeValue)>,
        span: Option<Span>,
    ) -> Result<NodeId, AsmError> {
        let span = span.unwrap_or_else(|| self.placed(range));
        let mut attributes = attributes;
        if let Some(syntax) = self.switched {
            attributes.push((
                "syntax".to_string(),
                AttributeValue::Text(syntax.name().to_string()),
            ));
        }
        let x86 = self.isa.is_x86();
        let mut children = Vec::new();
        let mut cursor = range.clone();
        // `%5 = OpLoad …`: the id the instruction defines, an operand marked `result`.
        if self.lexicon.result_ids {
            let mut leading = words(self.source, &cursor);
            if let (Some(id), Some(equals)) = (leading.next(), leading.next())
                && self.text(&id).starts_with('%')
                && self.text(&equals) == "="
            {
                let address = self.leaf(MachineNode::Address, &id, Vec::new())?;
                let result = vec![("result".to_string(), AttributeValue::Flag(true))];
                children.push(self.node(MachineNode::Operand, &id, result, &[address])?);
                cursor = self.trimmed(equals.end..cursor.end);
            }
        }
        // `@%p1 bra …`, `@!%p1 …`, SASS `@!P0 …`: the predicate that guards the
        // instruction.
        if (self.lexicon.ptx || self.lexicon.sass)
            && let Some(word) = words(self.source, &cursor).next()
            && self.text(&word).starts_with('@')
        {
            let negated = self.text(&word).starts_with("@!");
            let register = word.start + if negated { 2 } else { 1 }..word.end;
            let mut guard = Vec::new();
            if let Some(name) = self.register_name(self.text(&register)) {
                let named = vec![("name".to_string(), AttributeValue::Text(name))];
                guard.push(self.leaf(MachineNode::Register, &register, named)?);
            } else {
                guard.push(self.term(&register)?);
            }
            let attributes = if negated {
                vec![("negated".to_string(), AttributeValue::Flag(true))]
            } else {
                Vec::new()
            };
            children.push(self.node(MachineNode::Predicate, &word, attributes, &guard)?);
            cursor = self.trimmed(word.end..cursor.end);
        }
        // IA-64 `(p6) br.cond …`: the qualifying predicate, in parentheses.
        if self.isa == InstructionSet::IA64
            && let Some(word) = words(self.source, &cursor).next()
            && self.grouped(&word)
            && let Some(name) = self.register_name(self.text(&(word.start + 1..word.end - 1)))
        {
            let register = word.start + 1..word.end - 1;
            let named = vec![("name".to_string(), AttributeValue::Text(name))];
            let guard = self.leaf(MachineNode::Register, &register, named)?;
            children.push(self.node(MachineNode::Predicate, &word, Vec::new(), &[guard])?);
            cursor = self.trimmed(word.end..cursor.end);
        }
        loop {
            let Some(word) = words(self.source, &cursor).next() else {
                break;
            };
            let text = self.text(&word).to_ascii_lowercase();
            let is_prefix = x86
                && ((X86_PREFIXES.contains(&text.as_str())
                    && words(self.source, &cursor).nth(1).is_some())
                    || (text.starts_with('{') && text.ends_with('}')));
            if !is_prefix {
                break;
            }
            children.push(self.leaf(MachineNode::Prefix, &word, Vec::new())?);
            cursor = self.trimmed(word.end..cursor.end);
        }

        // An AMDGPU dual-issue instruction, `v_dual_mov_b32 v0, 0 :: v_dual_mov_b32 v1,
        // s4`, carries two operations, each a mnemonic and its operands.
        // The `::` is found outside brackets and quotes, with any space around it.
        let split = (self.isa == InstructionSet::AMDGCN)
            .then(|| top_level_separator(self.text(&cursor), "::", self.lexicon.quoting))
            .flatten()
            .map(|at| {
                (
                    self.trimmed(cursor.start..cursor.start + at),
                    self.trimmed(cursor.start + at + 2..cursor.end),
                )
            })
            .filter(|(first, second)| !first.is_empty() && !second.is_empty());
        let halves = match split {
            Some((first, second)) => vec![first, second],
            None => vec![cursor],
        };
        for half in halves {
            self.operation(&half, &mut children)?;
        }
        let node_type = MachineNode::Instruction.node_type();
        Ok(self.builder.push(node_type, span, attributes, &children)?)
    }

    /// One operation of an instruction over `cursor`: its mnemonic, the modifiers
    /// written on it, and its operands, appended to `children`.
    fn operation(
        &mut self,
        cursor: &Range<usize>,
        children: &mut Vec<NodeId>,
    ) -> Result<(), AsmError> {
        let Some(mut mnemonic) = words(self.source, cursor).next() else {
            return Ok(());
        };
        if let Some(prefix) = self.lexicon.mnemonic_prefix
            && let Some(rest) = self.text(&mnemonic).get(prefix.len()..)
            && self.text(&mnemonic)[..prefix.len()].eq_ignore_ascii_case(prefix)
            && !rest.is_empty()
        {
            let mark = prefix.trim_end_matches('.').len();
            children.push(self.leaf(
                MachineNode::Prefix,
                &(mnemonic.start..mnemonic.start + mark),
                Vec::new(),
            )?);
            mnemonic = mnemonic.start + prefix.len()..mnemonic.end;
        }
        let text = self.text(&mnemonic);
        if self.lexicon.fxc {
            return self.fxc_operation(&mnemonic, cursor, children);
        }
        let split = if self.lexicon.dotted_modifiers {
            text.find('.').filter(|&dot| dot > 0)
        } else {
            None
        };
        let base_end = mnemonic.start + split.unwrap_or(text.len());
        let name = self.text(&(mnemonic.start..base_end));
        let name = if self.lexicon.result_ids {
            name.to_string()
        } else {
            name.to_ascii_lowercase()
        };
        self.operation = name.to_ascii_lowercase();
        let named = vec![("name".to_string(), AttributeValue::Text(name))];
        children.push(self.leaf(MachineNode::Mnemonic, &(mnemonic.start..base_end), named)?);
        if split.is_some() {
            let mut start = base_end;
            while start < mnemonic.end {
                let end = self.source[start + 1..mnemonic.end]
                    .find('.')
                    .map_or(mnemonic.end, |dot| start + 1 + dot);
                children.push(self.leaf(MachineNode::Modifier, &(start..end), Vec::new())?);
                start = end;
            }
        }

        let operands = self.trimmed(mnemonic.end..cursor.end);
        // IA-64 writes the operands an instruction sets before an `=` and those it reads
        // after (`cmp.eq p6, p7 = r0, r1`); the ones before are marked `result`.
        let mut groups = vec![(operands.clone(), false)];
        if self.isa == InstructionSet::IA64
            && let Some(at) = top_level_separator(self.text(&operands), "=", self.lexicon.quoting)
        {
            groups = vec![
                (self.trimmed(operands.start..operands.start + at), true),
                (self.trimmed(operands.start + at + 1..operands.end), false),
            ];
        }
        for (operands, result) in groups {
            if operands.is_empty() {
                continue;
            }
            let attributes = if result {
                vec![("result".to_string(), AttributeValue::Flag(true))]
            } else {
                Vec::new()
            };
            let arm = matches!(
                self.isa,
                InstructionSet::ARM | InstructionSet::THUMB | InstructionSet::AARCH64
            );
            let separator = self.lexicon.operand_separator;
            let pieces = split_top_level(self.source, &operands, separator, self.lexicon.quoting);
            let mut index = 0;
            while index < pieces.len() {
                let piece = &pieces[index];
                let text = self.text(piece);
                // Arm post-indexed addressing, `[x1], #8`: the offset after the bracket
                // belongs to the memory operand, which writes the sum back.
                if arm
                    && text.starts_with('[')
                    && text.ends_with(']')
                    && let Some(offset) = pieces.get(index + 1)
                {
                    let whole = piece.start..offset.end;
                    let memory = self.post_indexed_memory(piece, offset)?;
                    children.push(self.node(
                        MachineNode::Operand,
                        &whole,
                        attributes.clone(),
                        &[memory],
                    )?);
                    index += 2;
                    continue;
                }
                children.push(self.operand_with(piece, attributes.clone())?);
                index += 1;
            }
        }
        // The mnemonic qualifies only its own operands, never a later directive's.
        self.operation.clear();
        Ok(())
    }

    /// An `fxc` operation: its mnemonic, whose `_sat` suffix and parenthesised
    /// qualifiers (`sample_indexable(texture2d)(float,float,float,float)`) are
    /// modifiers, and its operands.
    fn fxc_operation(
        &mut self,
        mnemonic: &Range<usize>,
        cursor: &Range<usize>,
        children: &mut Vec<NodeId>,
    ) -> Result<(), AsmError> {
        let text = self.text(mnemonic);
        let open = text.find('(').unwrap_or(text.len());
        let saturated = text[..open].ends_with("_sat") && open > 4;
        let base_end = mnemonic.start + open - if saturated { 4 } else { 0 };
        let name = self.text(&(mnemonic.start..base_end)).to_ascii_lowercase();
        self.operation = name.clone();
        let named = vec![("name".to_string(), AttributeValue::Text(name))];
        children.push(self.leaf(MachineNode::Mnemonic, &(mnemonic.start..base_end), named)?);
        if saturated {
            children.push(self.leaf(
                MachineNode::Modifier,
                &(base_end..base_end + 4),
                Vec::new(),
            )?);
        }
        let mut start = mnemonic.start + open;
        while start < mnemonic.end {
            let end = self.source[start..mnemonic.end]
                .find(')')
                .map_or(mnemonic.end, |close| start + close + 1);
            children.push(self.leaf(MachineNode::Modifier, &(start..end), Vec::new())?);
            start = end;
        }
        let operands = self.trimmed(mnemonic.end..cursor.end);
        if !operands.is_empty() {
            let pieces = split_top_level(self.source, &operands, ',', self.lexicon.quoting);
            for piece in pieces {
                children.push(self.operand(&piece)?);
            }
        }
        self.operation.clear();
        Ok(())
    }

    /// One operand: its whitespace-separated parts, each a register, an immediate, a
    /// memory reference, an address or a modifier.
    pub(crate) fn operand(&mut self, range: &Range<usize>) -> Result<NodeId, AsmError> {
        self.operand_with(range, Vec::new())
    }

    /// One operand, carrying `attributes` of its own.
    fn operand_with(
        &mut self,
        range: &Range<usize>,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, AsmError> {
        let mut children = Vec::new();
        let text = self.text(range);
        let unmarked = text
            .strip_prefix(|c| self.lexicon.immediate_marks.contains(&c))
            .unwrap_or(text);
        let value = constant(unmarked, self.lexicon.precedence);
        // In AT&T syntax a constant without `$` is an absolute address: `movl 4096+4,
        // %eax` reads memory there. A branch's is where it goes.
        if value.is_some() && unmarked.len() == text.len() && self.att_operand() {
            let displacement = self.memory_part(range, Some(MemoryRole::Displacement))?;
            let memory = self.node(MachineNode::Memory, range, Vec::new(), &displacement)?;
            return self.node(MachineNode::Operand, range, attributes, &[memory]);
        }
        // A constant expression spaced out (`$288 + 0 + 32`) is one part, where operands
        // are separated by commas and spaces never separate constants.
        if self.lexicon.operand_separator == ','
            && !self.lexicon.s_expressions
            && text.contains(char::is_whitespace)
            && value.is_some()
        {
            children.extend(self.part(range)?);
            return self.node(MachineNode::Operand, range, attributes, &children);
        }
        for part in split_top_level(self.source, range, ' ', self.lexicon.quoting) {
            children.extend(self.part(&part)?);
        }
        self.node(MachineNode::Operand, range, attributes, &children)
    }

    /// Whether an operand being read is an x86 AT&T instruction's, outside a branch,
    /// where a bare constant addresses memory.
    fn att_operand(&self) -> bool {
        let x86 = self.isa.is_x86();
        let op = self.operation.as_str();
        let branch = op.starts_with('j')
            || op.starts_with("call")
            || op.starts_with("loop")
            || op.starts_with("xbegin")
            || op.starts_with("lcall")
            || op.starts_with("ljmp");
        x86 && self.lexicon.immediate_marks.contains(&'$') && !op.is_empty() && !branch
    }

    /// One part of an operand, which may be several nodes (`fs:[rax]` is a segment
    /// register and a memory reference).
    fn part(&mut self, range: &Range<usize>) -> Result<Vec<NodeId>, AsmError> {
        let text = self.text(range);
        if self.lexicon.sass
            && let Some(nodes) = self.sass_part(range, Vec::new())?
        {
            return Ok(nodes);
        }
        if self.lexicon.fxc
            && let Some(nodes) = self.fxc_part(range)?
        {
            return Ok(nodes);
        }
        if self.lexicon.ptx && self.grouped(range) {
            let inner = self.trimmed(range.start + 1..range.end - 1);
            // `(.param .b32 r)`: a declaration's parameters, qualifying it.
            if self.text(&inner).starts_with('.') {
                return Ok(vec![self.leaf(MachineNode::Modifier, range, Vec::new())?]);
            }
            // `call (%r1), f, (%r2, %r3)`: the registers a call returns into or passes.
            let mut nodes = Vec::new();
            for term in split_top_level(self.source, &inner, ',', self.lexicon.quoting) {
                if !term.is_empty() {
                    nodes.extend(self.part(&term)?);
                }
            }
            return Ok(nodes);
        }
        if self.lexicon.s_expressions {
            // `(result i32)`, `(type 0)`: a block type, which qualifies the instruction.
            if self.grouped(range) {
                return Ok(vec![self.leaf(MachineNode::Modifier, range, Vec::new())?]);
            }
            // `offset=8`: the key qualifies the constant after it.
            if let Some(equals) = text.find('=')
                && equals > 0
                && equals + 1 < text.len()
                && text[..equals].bytes().all(|b| b.is_ascii_alphabetic())
            {
                let key = range.start..range.start + equals;
                let value = range.start + equals + 1..range.end;
                return Ok(vec![
                    self.leaf(MachineNode::Modifier, &key, Vec::new())?,
                    self.term(&value)?,
                ]);
            }
        }
        if let Some(register) = self.register(range)? {
            return Ok(vec![register]);
        }
        if self.isa == InstructionSet::VAX
            && let Some(memory) = self.vax_memory(range)?
        {
            return Ok(vec![memory]);
        }
        // Z80 parentheses, and the SM83's brackets as yaxpeax prints them, mean memory:
        // `(hl)`, `(ix+5)`, `(0x1234)`, `[hl+]`.
        if matches!(self.isa, InstructionSet::Z80 | InstructionSet::SM83)
            && (self.grouped(range) || (text.starts_with('[') && text.ends_with(']')))
        {
            return Ok(vec![self.z80_operand(range)?]);
        }
        // An 8051 bit operand complemented, `/0x21`: the bit, marked `negated`.
        if self.isa == InstructionSet::I8051
            && let Some(bit) = text.strip_prefix('/')
            && !bit.is_empty()
        {
            let negated = vec![("negated".to_string(), AttributeValue::Flag(true))];
            return Ok(vec![
                self.term_with(&(range.start + 1..range.end), negated)?,
            ]);
        }
        // An AVX-512 register with its mask and zeroing attached, `zmm0{k1}{z}`, or the
        // brace groups alone, `{k1}{z}`: each group is read on its own.
        if let Some(open) = text.find('{')
            && text.ends_with('}')
            && if open == 0 {
                text.contains("}{")
            } else {
                self.register_name(&text[..open]).is_some()
            }
        {
            let mut nodes = Vec::new();
            if open > 0 {
                nodes.extend(self.part(&(range.start..range.start + open))?);
            }
            let mut start = range.start + open;
            while start < range.end {
                let end = self.source[start..range.end]
                    .find('}')
                    .map_or(range.end, |close| start + close + 1);
                nodes.extend(self.braced(&(start..end))?);
                start = end;
            }
            return Ok(nodes);
        }
        // A register range without braces (`%d2-%d4`, `r4-r7`).
        if let Some(dash) = text.find('-').filter(|&dash| dash > 0)
            && let (Some(first), Some(last)) = (
                self.register_name(&text[..dash]),
                self.register_name(&text[dash + 1..]),
            )
        {
            let attributes = vec![
                ("name".to_string(), AttributeValue::Text(first)),
                ("through".to_string(), AttributeValue::Text(last)),
            ];
            return Ok(vec![self.leaf(MachineNode::Register, range, attributes)?]);
        }
        if let Some(open) = text.find('[') {
            let mut nodes = Vec::new();
            let prefix = self.trimmed(range.start..range.start + open);
            if !prefix.is_empty() {
                // `fs:[rax]`: a segment override, written against the bracket.
                let segment =
                    prefix.start..prefix.end - usize::from(self.text(&prefix).ends_with(':'));
                nodes.extend(self.part(&segment)?);
            }
            nodes.push(self.bracketed_memory(&(range.start + open..range.end))?);
            return Ok(nodes);
        }
        if text.starts_with('{') && text.ends_with('}') {
            return self.braced(range);
        }
        if let Some(memory) = self.parenthesized_memory(range)? {
            return Ok(vec![memory]);
        }
        if let Some(memory) = self.pointer_register(range)? {
            return Ok(vec![memory]);
        }
        Ok(vec![self.term(range)?])
    }

    /// The canonical name of `text` as a register of this instruction set, or `None`.
    ///
    /// Where the syntax marks registers with a sigil, a bare number is never a register:
    /// MIPS `$2` is a register and `2` an immediate.
    fn register_name(&self, text: &str) -> Option<String> {
        // PTX declares its virtual registers, so every `%name` is one (`%r15`, `%rd7`,
        // `%tid.x`, the range `%r<36>`) and keeps its case.
        if self.lexicon.ptx {
            let name = text.strip_prefix('%')?;
            let base = name.split_once('<').map_or(name, |(base, count)| {
                if count
                    .strip_suffix('>')
                    .is_some_and(|n| n.parse::<u32>().is_ok())
                {
                    base
                } else {
                    ""
                }
            });
            let valid = base.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && base
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.'));
            return valid.then(|| name.to_string());
        }
        // SASS registers keep their case; a dotted suffix (`R6.reuse`, `R2.64`) selects
        // or qualifies the register named before it, except in a special register's
        // name (`SR_TID.X`).
        if self.lexicon.sass {
            let base = if text.len() > 3
                && text
                    .get(..3)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("sr_"))
            {
                text
            } else {
                text.split_once('.').map_or(text, |(base, _)| base)
            };
            return self.registers.contains(base).then(|| base.to_string());
        }
        let stripped = text.strip_prefix(|c| self.lexicon.register_sigils.contains(&c));
        let bare = stripped.unwrap_or(text);
        if stripped.is_none()
            && !self.lexicon.register_sigils.is_empty()
            && bare.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        self.registers
            .contains(bare)
            .then(|| self.registers.canonical(bare))
    }

    fn register(&mut self, range: &Range<usize>) -> Result<Option<NodeId>, AsmError> {
        let Some(name) = self.register_name(self.text(range)) else {
            return Ok(None);
        };
        let attributes = vec![("name".to_string(), AttributeValue::Text(name))];
        Ok(Some(self.leaf(MachineNode::Register, range, attributes)?))
    }

    /// `[base, index, …]` with an optional trailing `!` (Arm pre-index writeback).
    fn bracketed_memory(&mut self, range: &Range<usize>) -> Result<NodeId, AsmError> {
        let text = self.text(range);
        let close = text.rfind(']').unwrap_or(text.len() - 1);
        let writeback = text[close + 1..].trim() == "!";
        let inner = range.start + 1..range.start + close;
        let mut attributes = Vec::new();
        if writeback {
            attributes.push(("writeback".to_string(), AttributeValue::Flag(true)));
        }
        self.memory_over(range, &inner, attributes)
    }

    /// A memory reference over `range` whose address is the sum of the terms `inner`
    /// holds, as brackets write it.
    fn memory_over(
        &mut self,
        range: &Range<usize>,
        inner: &Range<usize>,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, AsmError> {
        let terms = terms(self.source, inner);
        let mut children = Vec::new();
        for (term, role) in terms.iter().zip(self.bracket_roles(&terms)) {
            children.extend(self.memory_part(term, role)?);
        }
        self.node(MachineNode::Memory, range, attributes, &children)
    }

    /// `[base], offset`: Arm post-indexed addressing, which reads at `base` and then
    /// writes `base + offset` back.
    fn post_indexed_memory(
        &mut self,
        bracket: &Range<usize>,
        offset: &Range<usize>,
    ) -> Result<NodeId, AsmError> {
        let inner = bracket.start + 1..bracket.end - 1;
        let terms = terms(self.source, &inner);
        let mut children = Vec::new();
        for (term, role) in terms.iter().zip(self.bracket_roles(&terms)) {
            children.extend(self.memory_part(term, role)?);
        }
        let role = if self.register_name(self.text(offset)).is_some() {
            MemoryRole::Index
        } else {
            MemoryRole::Displacement
        };
        children.extend(self.memory_part(offset, Some(role))?);
        let attributes = vec![
            ("post_index".to_string(), AttributeValue::Flag(true)),
            ("writeback".to_string(), AttributeValue::Flag(true)),
        ];
        self.node(
            MachineNode::Memory,
            &(bracket.start..offset.end),
            attributes,
            &children,
        )
    }

    /// `disp(base, index, scale)` in AT&T, MIPS, RISC-V, PowerPC and m68k syntax, with
    /// m68k's `-(%a0)` and `(%a0)+`. The parentheses must hold a register, so a
    /// relocation operator (`%hi(sym)`) is not mistaken for one.
    fn parenthesized_memory(&mut self, range: &Range<usize>) -> Result<Option<NodeId>, AsmError> {
        let Some((children, attributes)) = self.parenthesized_parts(range)? else {
            return Ok(None);
        };
        Ok(Some(self.node(
            MachineNode::Memory,
            range,
            attributes,
            &children,
        )?))
    }

    /// The parts and attributes of a parenthesized memory reference over `range`, or
    /// `None`, having built nothing, when it is not one.
    #[allow(clippy::type_complexity)]
    fn parenthesized_parts(
        &mut self,
        range: &Range<usize>,
    ) -> Result<Option<(Vec<NodeId>, Vec<(String, AttributeValue)>)>, AsmError> {
        let text = self.text(range);
        let Some(open) = last_top_level_open(text) else {
            return Ok(None);
        };
        let Some(close) = text.rfind(')').filter(|&close| close > open) else {
            return Ok(None);
        };
        let inner = range.start + open + 1..range.start + close;
        let inner_terms = split_top_level(self.source, &inner, ',', self.lexicon.quoting);
        if !inner_terms
            .iter()
            .any(|term| self.register_name(self.text(term)).is_some())
        {
            return Ok(None);
        }
        let mut children = Vec::new();
        let mut attributes = Vec::new();
        let displacement = self.trimmed(range.start..range.start + open);
        if self.text(&displacement) == "-" {
            attributes.push(("pre_decrement".to_string(), AttributeValue::Flag(true)));
        } else if !displacement.is_empty() {
            children.extend(self.memory_part(&displacement, Some(MemoryRole::Displacement))?);
        }
        // `(base, index, scale)`, where an empty first term means there is no base
        // (`(,%rcx,8)`), and a constant before any register is a displacement (m68k's
        // `(8,%a0)`).
        let no_base = inner_terms.first().is_some_and(Range::is_empty);
        let mut registers = 0;
        for term in &inner_terms {
            if term.is_empty() {
                continue;
            }
            let role = if self.register_name(self.text(term)).is_some() {
                registers += 1;
                if registers == 1 && !no_base {
                    MemoryRole::Base
                } else {
                    MemoryRole::Index
                }
            } else if registers == 0 {
                MemoryRole::Displacement
            } else {
                MemoryRole::Scale
            };
            children.extend(self.memory_part(term, Some(role))?);
        }
        if text[close + 1..].trim() == "+" {
            attributes.push(("post_increment".to_string(), AttributeValue::Flag(true)));
        }
        Ok(Some((children, attributes)))
    }

    /// A parenthesized (or, for the SM83, bracketed) Z80 operand. It is memory, except
    /// that `jp (hl)` jumps to the address in the register, which is the operand, and
    /// that `in` and `out` address an I/O port, a memory reference marked `port`. The
    /// SM83's `(hl+)` and `(hl-)` read at `hl` and then step it, marked
    /// `post_increment` and `post_decrement`.
    fn z80_operand(&mut self, range: &Range<usize>) -> Result<NodeId, AsmError> {
        let inner = self.trimmed(range.start + 1..range.end - 1);
        let inner_text = self.text(&inner);
        if self.operation == "jp"
            && let Some(register) = self.register(&inner)?
        {
            return Ok(register);
        }
        let mut attributes = Vec::new();
        if matches!(
            self.operation.as_str(),
            "in" | "out" | "in0" | "out0" | "tstio"
        ) {
            attributes.push(("port".to_string(), AttributeValue::Flag(true)));
        }
        let stepped = match inner_text.as_bytes().last() {
            Some(b'+') => Some("post_increment"),
            Some(b'-') => Some("post_decrement"),
            _ => None,
        };
        if let Some(step) = stepped {
            let register = self.trimmed(inner.start..inner.end - 1);
            if self.register_name(self.text(&register)).is_some() {
                attributes.push((step.to_string(), AttributeValue::Flag(true)));
                let base = self.memory_part(&register, Some(MemoryRole::Base))?;
                return self.node(MachineNode::Memory, range, attributes, &base);
            }
        }
        self.memory_over(range, &inner, attributes)
    }

    /// A VAX memory operand that GNU marks beyond `disp(reg)`: deferred, `*4(r1)` and
    /// `*0x1234`, which reach the operand through the address stored there; absolute,
    /// `*$0x1234`; and indexed, `4(r1)[r2]`, whose index register is scaled by the
    /// operand's size. `None`, having built nothing, for any other operand.
    fn vax_memory(&mut self, range: &Range<usize>) -> Result<Option<NodeId>, AsmError> {
        let text = self.text(range);
        let mut core = range.clone();
        let mut index = None;
        if text.ends_with(']')
            && let Some(open) = text.rfind('[').filter(|&open| open > 0)
        {
            let inner = range.start + open + 1..range.end - 1;
            if self.register_name(self.text(&inner)).is_none() {
                return Ok(None);
            }
            index = Some(inner);
            core = range.start..range.start + open;
        }
        let deferred = self.text(&core).starts_with('*');
        if !deferred && index.is_none() {
            return Ok(None);
        }
        if deferred {
            core = core.start + 1..core.end;
        }
        let mut attributes = Vec::new();
        let mut children = Vec::new();
        // `*$0x1234`: the operand is at the address, which is the immediate deferred.
        let absolute = deferred && self.text(&core).starts_with('$');
        if absolute {
            core = core.start + 1..core.end;
        } else if deferred {
            attributes.push(("deferred".to_string(), AttributeValue::Flag(true)));
        }
        if !absolute && let Some((parts, flags)) = self.parenthesized_parts(&core)? {
            children.extend(parts);
            attributes.extend(flags);
        } else if !core.is_empty() {
            children.extend(self.memory_part(&core, Some(MemoryRole::Displacement))?);
        }
        if let Some(index) = index {
            children.extend(self.memory_part(&index, Some(MemoryRole::Index))?);
        }
        Ok(Some(self.node(
            MachineNode::Memory,
            range,
            attributes,
            &children,
        )?))
    }

    /// A memory reference written on a pointer register without brackets: AVR's `X+`,
    /// `-Y` and `Z+1`, MSP430's indirect `@r9` and `@r9+`, and the 8051's `@r0` and
    /// `@a+dptr`.
    fn pointer_register(&mut self, range: &Range<usize>) -> Result<Option<NodeId>, AsmError> {
        let text = self.text(range);
        let (register, attributes, displacement) = match self.isa {
            InstructionSet::AVR => {
                if let Some(register) = text.strip_prefix('-') {
                    let flag = ("pre_decrement".to_string(), AttributeValue::Flag(true));
                    (
                        range.start + 1..range.start + 1 + register.len(),
                        vec![flag],
                        None,
                    )
                } else if let Some(plus) = text.find('+') {
                    let register = range.start..range.start + plus;
                    if plus + 1 == text.len() {
                        let flag = ("post_increment".to_string(), AttributeValue::Flag(true));
                        (register, vec![flag], None)
                    } else {
                        (
                            register,
                            Vec::new(),
                            Some(range.start + plus + 1..range.end),
                        )
                    }
                } else {
                    return Ok(None);
                }
            }
            InstructionSet::MSP430 => {
                let Some(rest) = text.strip_prefix('@') else {
                    return Ok(None);
                };
                match rest.strip_suffix('+') {
                    Some(register) => {
                        let flag = ("post_increment".to_string(), AttributeValue::Flag(true));
                        (
                            range.start + 1..range.start + 1 + register.len(),
                            vec![flag],
                            None,
                        )
                    }
                    None => (range.start + 1..range.end, Vec::new(), None),
                }
            }
            // `@r0`, `@dptr`, and `@a+dptr`, whose base is the last register.
            InstructionSet::I8051 => {
                let Some(rest) = text.strip_prefix('@') else {
                    return Ok(None);
                };
                match rest.rsplit_once('+') {
                    Some((index, _)) => {
                        let index = range.start + 1..range.start + 1 + index.len();
                        let base = index.end + 1..range.end;
                        if self.register_name(self.text(&index)).is_none()
                            || self.register_name(self.text(&base)).is_none()
                        {
                            return Ok(None);
                        }
                        let mut children = self.memory_part(&base, Some(MemoryRole::Base))?;
                        children.extend(self.memory_part(&index, Some(MemoryRole::Index))?);
                        return Ok(Some(self.node(
                            MachineNode::Memory,
                            range,
                            Vec::new(),
                            &children,
                        )?));
                    }
                    None => (range.start + 1..range.end, Vec::new(), None),
                }
            }
            _ => return Ok(None),
        };
        if self.register_name(self.text(&register)).is_none() {
            return Ok(None);
        }
        let mut children = self.memory_part(&register, Some(MemoryRole::Base))?;
        if let Some(displacement) = displacement {
            children.extend(self.memory_part(&displacement, Some(MemoryRole::Displacement))?);
        }
        Ok(Some(self.node(
            MachineNode::Memory,
            range,
            attributes,
            &children,
        )?))
    }

    /// `{…}`: a register list (`{r4, lr}`, `{v0.4s, v1.4s}`, an AVX-512 mask `{k1}`),
    /// whose registers become parts of the operand, or a modifier when it holds anything
    /// else (`{z}`, `{sae}`, `{1to8}`).
    fn braced(&mut self, range: &Range<usize>) -> Result<Vec<NodeId>, AsmError> {
        let inner = self.trimmed(range.start + 1..range.end - 1);
        let items = if inner.is_empty() {
            Vec::new()
        } else {
            split_top_level(self.source, &inner, ',', self.lexicon.quoting)
        };
        let all_registers = !items.is_empty()
            && items.iter().all(|item| {
                let text = self.text(item);
                self.register_name(text).is_some()
                    || text.split_once('-').is_some_and(|(a, b)| {
                        self.register_name(a.trim()).is_some()
                            && self.register_name(b.trim()).is_some()
                    })
            });
        if !all_registers {
            return Ok(vec![self.leaf(MachineNode::Modifier, range, Vec::new())?]);
        }
        let mut registers = Vec::new();
        for item in items {
            registers.extend(self.part(&item)?);
        }
        Ok(registers)
    }

    /// The role of each of a bracketed reference's `terms` (`[rdi + 4*rcx + 8]`,
    /// `[x1, x2, lsl #3]`): a register or constant joined to its neighbour by `*` is an
    /// index or a scale, the first other register is the base and later ones are
    /// indexes, a constant after a shift word is a shift, and any other constant or
    /// symbol is a displacement. A shift word itself has no role.
    fn bracket_roles(&self, terms: &[Range<usize>]) -> Vec<Option<MemoryRole>> {
        let joined = |left: Option<&Range<usize>>, right: Option<&Range<usize>>| match (left, right)
        {
            (Some(left), Some(right)) => self.source[left.end..right.start].contains('*'),
            _ => false,
        };
        let mut based = false;
        let mut roles = Vec::with_capacity(terms.len());
        for (index, term) in terms.iter().enumerate() {
            let previous = index.checked_sub(1).and_then(|index| terms.get(index));
            let product = joined(previous, Some(term)) || joined(Some(term), terms.get(index + 1));
            let text = self.text(term);
            let negated = text
                .strip_prefix('-')
                .is_some_and(|rest| self.register_name(rest.trim_start()).is_some());
            let role = if negated {
                // Arm's `[r1, -r2]`: a subtracted index.
                Some(MemoryRole::Index)
            } else if self.register_name(text).is_some() {
                if product || based {
                    Some(MemoryRole::Index)
                } else {
                    based = true;
                    Some(MemoryRole::Base)
                }
            } else if OPERAND_MODIFIERS.contains(&text.to_ascii_lowercase().as_str()) {
                None
            } else if product {
                Some(MemoryRole::Scale)
            } else if previous.is_some_and(|previous| {
                OPERAND_MODIFIERS.contains(&self.text(previous).to_ascii_lowercase().as_str())
            }) {
                Some(MemoryRole::Shift)
            } else {
                Some(MemoryRole::Displacement)
            };
            roles.push(role);
        }
        roles
    }

    /// One term of a memory reference, carrying its `role` when it is a register, a
    /// constant or a symbol.
    fn memory_part(
        &mut self,
        range: &Range<usize>,
        role: Option<MemoryRole>,
    ) -> Result<Vec<NodeId>, AsmError> {
        let Some(role) = role else {
            return self.part(range);
        };
        let text = self.text(range);
        let stated = (
            AttributeKey::Role.to_string(),
            AttributeValue::Text(role.name().to_string()),
        );
        if self.lexicon.sass
            && let Some(nodes) = self.sass_part(range, vec![stated.clone()])?
        {
            return Ok(nodes);
        }
        if let Some(name) = self.register_name(text) {
            let attributes = vec![("name".to_string(), AttributeValue::Text(name)), stated];
            return Ok(vec![self.leaf(MachineNode::Register, range, attributes)?]);
        }
        // A subtracted register (`-r2`) is the register, marked `negated`.
        if let Some(name) = text
            .strip_prefix('-')
            .and_then(|rest| self.register_name(rest.trim_start()))
        {
            let attributes = vec![
                ("name".to_string(), AttributeValue::Text(name)),
                stated,
                ("negated".to_string(), AttributeValue::Flag(true)),
            ];
            return Ok(vec![self.leaf(MachineNode::Register, range, attributes)?]);
        }
        if text.contains(['[', '(', '{']) {
            return self.part(range);
        }
        Ok(vec![self.term_with(range, vec![stated])?])
    }

    /// A single term: an immediate, a modifier word, or an address.
    fn term(&mut self, range: &Range<usize>) -> Result<NodeId, AsmError> {
        self.term_with(range, Vec::new())
    }

    /// A single term, with `extra` attributes when it is an immediate or an address.
    fn term_with(
        &mut self,
        range: &Range<usize>,
        extra: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, AsmError> {
        let text = self.text(range);
        let marked = text
            .strip_prefix(|c| self.lexicon.immediate_marks.contains(&c))
            .map(str::trim_start);
        if let Some(value) = marked {
            let mut attributes = Vec::new();
            if let Some(number) = constant(value, self.lexicon.precedence) {
                attributes.push(("value".to_string(), AttributeValue::Integer(number)));
            }
            attributes.extend(extra);
            return self.leaf(MachineNode::Immediate, range, attributes);
        }
        // A string or character constant (`"t.c"`, `'a'`).
        if text.len() >= 2
            && ((text.starts_with('"') && text.ends_with('"'))
                || (text.starts_with('\'') && text.ends_with('\'')))
        {
            return self.leaf(MachineNode::Immediate, range, extra);
        }
        let digits = if self.lexicon.s_expressions && !text.starts_with('$') {
            text.replace('_', "")
        } else {
            text.to_string()
        };
        if let Some(number) = constant(&digits, self.lexicon.precedence) {
            let mut attributes = vec![("value".to_string(), AttributeValue::Integer(number))];
            attributes.extend(extra);
            return self.leaf(MachineNode::Immediate, range, attributes);
        }
        if self.lexicon.ptx {
            // `0f3F800000` and `0d3FF0000000000000`: a float written by its bits.
            let bits = |prefix: &str, digits: usize| {
                text.strip_prefix(prefix)
                    .or_else(|| text.strip_prefix(&prefix.to_ascii_uppercase()))
                    .is_some_and(|hex| {
                        hex.len() == digits && hex.bytes().all(|b| b.is_ascii_hexdigit())
                    })
            };
            if bits("0f", 8) || bits("0d", 16) {
                return self.leaf(MachineNode::Immediate, range, extra);
            }
            // `.b32`, `.param`: a type or state space qualifying a declaration.
            if text.starts_with('.') && text.len() > 1 {
                return self.leaf(MachineNode::Modifier, range, Vec::new());
            }
        }
        // A decimal constant too wide for 64 bits (a printed double) is still a constant.
        let unsigned = digits.strip_prefix(['-', '+']).unwrap_or(&digits);
        if unsigned.len() > 19 && unsigned.bytes().all(|b| b.is_ascii_digit()) {
            return self.leaf(MachineNode::Immediate, range, extra);
        }
        let hex_floats = self.lexicon.s_expressions || self.lexicon.result_ids;
        if is_float(&digits) || (hex_floats && is_wat_float(&digits)) {
            return self.leaf(MachineNode::Immediate, range, extra);
        }
        if self.lexicon.s_expressions && VECTOR_SHAPES.contains(&text) {
            return self.leaf(MachineNode::Modifier, range, Vec::new());
        }
        // A SPIR-V enumerant or mask (`Function`, `Inline|Pure`): ids are `%` names.
        if self.lexicon.result_ids
            && text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '|'))
        {
            return self.leaf(MachineNode::Modifier, range, Vec::new());
        }
        if OPERAND_MODIFIERS.contains(&text.to_ascii_lowercase().as_str()) {
            return self.leaf(MachineNode::Modifier, range, Vec::new());
        }
        self.leaf(MachineNode::Address, range, extra)
    }

    /// A line of `llvm-objdump`'s own framing around the instructions it prints:
    /// `kernels.o:\tfile format elf64-amdgpu`, a `file-format` directive;
    /// `Disassembly of section .text:`, a `section` directive opening that section;
    /// and `0000000000000100 <sum>:`, a label with its `address`.
    fn objdump_frame(&mut self, range: &Range<usize>) -> Result<Option<Statement>, AsmError> {
        let text = self.text(range);
        let named = |name: &str| ("name".to_string(), AttributeValue::Text(name.to_string()));
        if let Some((file, format)) = text
            .split_once(":\tfile format ")
            .or_else(|| text.split_once(": file format "))
        {
            let attributes = vec![
                named("file-format"),
                (
                    "file".to_string(),
                    AttributeValue::Text(file.trim().to_string()),
                ),
                (
                    "format".to_string(),
                    AttributeValue::Text(format.trim().to_string()),
                ),
            ];
            let node = self.leaf(MachineNode::Directive, range, attributes)?;
            return Ok(Some(Statement::of(vec![node])));
        }
        if let Some(name) = text
            .strip_prefix("Disassembly of section ")
            .and_then(|rest| rest.strip_suffix(':'))
        {
            let name = name.to_string();
            let node = self.leaf(MachineNode::Directive, range, vec![named("section")])?;
            return Ok(Some(Statement {
                nodes: vec![node],
                section: Some(name),
                ends_section: false,
                syntax: None,
            }));
        }
        if let Some((address, rest)) = text.split_once(" <")
            && let Some(name) = rest.strip_suffix(">:")
            && (8..=16).contains(&address.len())
            && let Ok(address) = u64::from_str_radix(address, 16)
        {
            let attributes = vec![
                named(name),
                (
                    "address".to_string(),
                    AttributeValue::Integer(address as i64),
                ),
            ];
            let node = self.leaf(MachineNode::Label, range, attributes)?;
            return Ok(Some(Statement::of(vec![node])));
        }
        Ok(None)
    }

    /// A part of a SASS operand that SASS writes its own way, or `None`:
    ///
    /// - a branch target, `` `(.L_x_0) ``, an `Address` over the label;
    /// - a constant-bank read, `c[0x0][0x160]`, a `Memory { space: constant }` holding
    ///   the bank and the offset's terms;
    /// - a register with what qualifies it: a dotted suffix as modifiers (`R6.reuse`,
    ///   `R2.64`), and `negated` (`-R2`), `complemented` (`!P0`, `~R3`) or `absolute`
    ///   (`|R5|`) as flags, with `extra` attributes of its own.
    fn sass_part(
        &mut self,
        range: &Range<usize>,
        extra: Vec<(String, AttributeValue)>,
    ) -> Result<Option<Vec<NodeId>>, AsmError> {
        let text = self.text(range);
        if let Some(label) = text
            .strip_prefix("`(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            let inner = range.start + 2..range.start + 2 + label.len();
            return Ok(Some(vec![self.leaf(
                MachineNode::Address,
                &inner,
                extra,
            )?]));
        }
        if let Some(rest) = text.strip_prefix("c[")
            && let Some((bank, offset)) = rest.split_once("][")
            && let Some(offset) = offset.strip_suffix(']')
        {
            let bank_range = range.start + 2..range.start + 2 + bank.len();
            let offset_start = bank_range.end + 2;
            let offset_range = offset_start..offset_start + offset.len();
            let mut attributes = vec![(
                "space".to_string(),
                AttributeValue::Text("constant".to_string()),
            )];
            attributes.extend(extra);
            let mut children = self.part(&bank_range)?;
            for term in terms(self.source, &offset_range) {
                children.extend(self.part(&term)?);
            }
            return Ok(Some(vec![self.node(
                MachineNode::Memory,
                range,
                attributes,
                &children,
            )?]));
        }
        let mut inner = range.clone();
        let mut flags = Vec::new();
        for (mark, flag) in [
            ("-", "negated"),
            ("!", "complemented"),
            ("~", "complemented"),
        ] {
            if self.text(&inner).starts_with(mark) {
                flags.push(flag);
                inner = inner.start + 1..inner.end;
                break;
            }
        }
        let within = self.text(&inner);
        if within.len() > 2 && within.starts_with('|') && within.ends_with('|') {
            flags.push("absolute");
            inner = inner.start + 1..inner.end - 1;
        }
        let Some(name) = self.register_name(self.text(&inner)) else {
            return Ok(None);
        };
        let base = inner.start..inner.start + name.len();
        let mut attributes = vec![("name".to_string(), AttributeValue::Text(name))];
        attributes.extend(extra);
        for flag in flags {
            attributes.push((flag.to_string(), AttributeValue::Flag(true)));
        }
        let mut nodes = vec![self.leaf(MachineNode::Register, &base, attributes)?];
        let mut start = base.end;
        while start < inner.end {
            let end = self.source[start + 1..inner.end]
                .find('.')
                .map_or(inner.end, |dot| start + 1 + dot);
            nodes.push(self.leaf(MachineNode::Modifier, &(start..end), Vec::new())?);
            start = end;
        }
        Ok(Some(nodes))
    }

    /// One part of an `fxc` operand, or `None` for one read as any syntax reads it:
    ///
    /// - a literal, `l(1.000000, 0, 0, 0)`, an immediate, with its `value` when it is
    ///   one integer;
    /// - a parenthesised qualifier, `(float,float,float,float)`, a modifier;
    /// - a register with its component selection after it as a modifier (`r0.xyzw`,
    ///   `cb0[2].w`), the register `negated` (`-r1`) or `absolute` (`|r1|`);
    /// - any other word (`linear`, `immediateIndexed`), a modifier.
    fn fxc_part(&mut self, range: &Range<usize>) -> Result<Option<Vec<NodeId>>, AsmError> {
        if self.grouped(range) {
            return Ok(Some(vec![self.leaf(
                MachineNode::Modifier,
                range,
                Vec::new(),
            )?]));
        }
        let mut inner = range.clone();
        let mut flags = Vec::new();
        if self.text(&inner).starts_with('-') {
            flags.push("negated");
            inner = inner.start + 1..inner.end;
        }
        let within = self.text(&inner);
        if within.len() > 2 && within.starts_with('|') && within.ends_with('|') {
            flags.push("absolute");
            inner = inner.start + 1..inner.end - 1;
        }
        let flagged = |mut attributes: Vec<(String, AttributeValue)>| {
            for flag in &flags {
                attributes.push((flag.to_string(), AttributeValue::Flag(true)));
            }
            attributes
        };
        let within = self.text(&inner);
        // `l(1, 0, 0, 0)`: a literal, whose value is kept when it is one integer.
        if let Some(values) = within
            .strip_prefix("l(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            let mut attributes = Vec::new();
            if let Some(value) = integer(values.trim()) {
                attributes.push(("value".to_string(), AttributeValue::Integer(value)));
            }
            let attributes = flagged(attributes);
            return Ok(Some(vec![self.leaf(
                MachineNode::Immediate,
                range,
                attributes,
            )?]));
        }
        // The selection is the dotted suffix after any index: `cb0[r1.x + 2].yz`.
        let indexed = within.rfind(']').map_or(0, |close| close + 1);
        let base_end = within[indexed..]
            .find('.')
            .map_or(within.len(), |dot| indexed + dot);
        let base = inner.start..inner.start + base_end;
        if let Some(name) = self.register_name(self.text(&base)) {
            // A register indexed by others (`cb0[r1.x + 2]`, `x0[r2.y]`) holds the
            // parts of each index, so the registers that select the element are read,
            // and is named by its file alone (`cb0`), the index being its children.
            let mut parts = Vec::new();
            for bracket in self.brackets(&base) {
                for term in terms(self.source, &bracket) {
                    parts.extend(self.part(&term)?);
                }
            }
            let name = if parts.is_empty() {
                name
            } else {
                let file = self.text(&base).split('[').next().unwrap_or_default();
                self.register_name(file)
                    .unwrap_or_else(|| file.to_ascii_lowercase())
            };
            let attributes = flagged(vec![("name".to_string(), AttributeValue::Text(name))]);
            let register = if parts.is_empty() {
                self.leaf(MachineNode::Register, &base, attributes)?
            } else {
                self.node(MachineNode::Register, &base, attributes, &parts)?
            };
            let mut nodes = vec![register];
            if base.end < inner.end {
                nodes.push(self.leaf(MachineNode::Modifier, &(base.end..inner.end), Vec::new())?);
            }
            return Ok(Some(nodes));
        }
        let text = self.text(range);
        // `l0`, the label `call` and `label` name, is an address; other words qualify.
        let label = text
            .strip_prefix('l')
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
        if flags.is_empty()
            && !label
            && text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Ok(Some(vec![self.leaf(
                MachineNode::Modifier,
                range,
                Vec::new(),
            )?]));
        }
        Ok(None)
    }

    /// The insides of each top-level `[…]` in `range`.
    fn brackets(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let mut insides = Vec::new();
        let mut depth = 0usize;
        let mut open = 0;
        for (index, c) in self.text(range).char_indices() {
            match c {
                '[' => {
                    if depth == 0 {
                        open = index + 1;
                    }
                    depth += 1;
                }
                ']' if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        insides.push(range.start + open..range.start + index);
                    }
                }
                _ => {}
            }
        }
        insides
    }

    /// The name of the function a PTX `.entry` or `.func` directive over `range`
    /// defines, when it defines one: not an `.extern` declaration, nor a prototype the
    /// `;` after it ends.
    fn ptx_function(&self, range: &Range<usize>) -> Option<String> {
        let text = self.text(range);
        if self.source[range.end..].trim_start().starts_with(';') {
            return None;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.contains(&".extern") {
            return None;
        }
        let kind = text
            .match_indices(".entry")
            .chain(text.match_indices(".func"))
            .map(|(at, word)| at + word.len())
            .min()?;
        // `.func (.param .b32 r) name(…)`: past the return parameters, the name.
        let mut after = text[kind..].trim_start();
        if after.starts_with('(') {
            let close = after.find(')')?;
            after = after[close + 1..].trim_start();
        }
        let end = after
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')))
            .unwrap_or(after.len());
        (end > 0).then(|| after[..end].to_string())
    }

    /// Whether `range` is one parenthesised group, its first `(` closed by its last
    /// `)`.
    fn grouped(&self, range: &Range<usize>) -> bool {
        let text = self.text(range);
        text.starts_with('(') && text.ends_with(')') && last_top_level_open(text) == Some(0)
    }

    /// `range` with surrounding whitespace removed.
    fn trimmed(&self, range: Range<usize>) -> Range<usize> {
        trim(self.source, range)
    }
}

/// Whether `word` names a Direct3D shader stage and model: `vs_4_0`, `ps_5_1`,
/// `cs_4_0`, `lib_6_3`, or Direct3D 9's `ps_2_x`.
fn is_shader_model(word: &str) -> bool {
    let mut parts = word.split('_');
    let (Some(stage), Some(major), Some(minor), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    matches!(
        stage,
        "vs" | "ps" | "gs" | "hs" | "ds" | "cs" | "lib" | "ms" | "as"
    ) && major.len() == 1
        && major.bytes().all(|b| b.is_ascii_digit())
        && (minor == "x" || (minor.len() == 1 && minor.bytes().all(|b| b.is_ascii_digit())))
}

/// `range` with surrounding whitespace removed.
fn trim(source: &str, range: Range<usize>) -> Range<usize> {
    let text = &source[range.clone()];
    let start = range.start + (text.len() - text.trim_start().len());
    let end = range.start + text.trim_end().len();
    start..end.max(start)
}

/// The whitespace-separated words of `range`.
fn words<'s>(source: &'s str, range: &Range<usize>) -> impl Iterator<Item = Range<usize>> + 's {
    let base = range.start;
    let text = &source[range.clone()];
    text.split_whitespace().map(move |word| {
        let start = base + (word.as_ptr() as usize - text.as_ptr() as usize);
        start..start + word.len()
    })
}

/// Splits `range` at `separator` where it is not inside brackets, parentheses, braces or
/// a constant, and trims each piece. A space separator splits on any run of whitespace
/// and drops empty pieces; a comma keeps empty pieces (`(,%rax,4)` has an empty base).
fn split_top_level(
    source: &str,
    range: &Range<usize>,
    separator: char,
    quoting: Quoting,
) -> Vec<Range<usize>> {
    let text = &source[range.clone()];
    let mut pieces = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let mut index = 0;
    while index < text.len() {
        if let Some((length, _)) = quoting.literal_at(text, index) {
            index += length;
            continue;
        }
        let c = text[index..].chars().next().unwrap_or(' ');
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ if depth == 0 && (c == separator || (separator == ' ' && c.is_whitespace())) => {
                pieces.push(trim(source, range.start + start..range.start + index));
                start = index + c.len_utf8();
            }
            _ => {}
        }
        index += c.len_utf8();
    }
    pieces.push(trim(source, range.start + start..range.end));
    if separator == ' ' {
        pieces.retain(|piece| !piece.is_empty());
    }
    pieces
}

/// The terms inside a memory bracket: split at commas, `+`, `*` and whitespace, with a
/// `-` kept on the term it negates (`rbp - 8` is `rbp` and `-8`).
fn terms(source: &str, range: &Range<usize>) -> Vec<Range<usize>> {
    let text = &source[range.clone()];
    let mut terms = Vec::new();
    let mut start: Option<usize> = None;
    let mut depth = 0i32;
    for (index, c) in text.char_indices() {
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth -= 1,
            _ => {}
        }
        let splits = depth == 0 && (matches!(c, ',' | '+' | '*') || c.is_whitespace());
        if splits {
            // A lone `-` waits for the term it negates (`rbp - 8`).
            if let Some(begin) = start
                && &text[begin..index] != "-"
            {
                terms.push(range.start + begin..range.start + index);
                start = None;
            }
            continue;
        }
        // `#-16`: a sign after an immediate mark belongs to the constant.
        let marked = start.is_some_and(|begin| matches!(&text[begin..index], "#" | "$"));
        if c == '-' && depth == 0 && !marked {
            if let Some(begin) = start.take() {
                terms.push(range.start + begin..range.start + index);
            }
            start = Some(index);
            continue;
        }
        if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        terms.push(range.start + begin..range.end);
    }
    terms
}

/// The index of the `(` that opens the last top-level parenthesized group of `text`.
fn last_top_level_open(text: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut open = None;
    for (index, c) in text.char_indices() {
        match c {
            '(' => {
                if depth == 0 {
                    open = Some(index);
                }
                depth += 1;
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    open
}

/// Whether every bracket, parenthesis and brace in `text` closes, outside constants,
/// and every constant closes.
pub(crate) fn balanced(text: &str, quoting: Quoting) -> bool {
    let mut stack = Vec::new();
    let mut index = 0;
    while index < text.len() {
        if let Some((length, closed)) = quoting.literal_at(text, index) {
            if !closed {
                return false;
            }
            index += length;
            continue;
        }
        let c = text[index..].chars().next().unwrap_or(' ');
        match c {
            '[' => stack.push(']'),
            '(' => stack.push(')'),
            '{' => stack.push('}'),
            ']' | ')' | '}' if stack.pop() != Some(c) => return false,
            _ => {}
        }
        index += c.len_utf8();
    }
    stack.is_empty()
}

/// Where `separator` first occurs in `text` outside brackets and quoted literals.
pub(crate) fn top_level_separator(text: &str, separator: &str, quoting: Quoting) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = 0;
    while index < text.len() {
        if let Some((length, _)) = quoting.literal_at(text, index) {
            index += length;
            continue;
        }
        if depth == 0 && text[index..].starts_with(separator) {
            return Some(index);
        }
        let c = text[index..].chars().next().unwrap_or(' ');
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        index += c.len_utf8();
    }
    None
}

/// An integer literal: decimal, `0x` hexadecimal, `0b` binary, `0o` octal, or NASM's
/// `0FFh` hexadecimal, with an optional sign.
pub(crate) fn integer(text: &str) -> Option<i64> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let lower = digits.to_ascii_lowercase();
    let magnitude = if let Some(hex) = lower.strip_prefix("0x") {
        u64::from_str_radix(hex, 16).ok()?
    } else if let Some(binary) = lower.strip_prefix("0b") {
        u64::from_str_radix(binary, 2).ok()?
    } else if let Some(octal) = lower.strip_prefix("0o") {
        u64::from_str_radix(octal, 8).ok()?
    } else if let Some(hex) = lower
        .strip_suffix('h')
        .filter(|hex| hex.starts_with(|c: char| c.is_ascii_digit()))
    {
        u64::from_str_radix(hex, 16).ok()?
    } else if !lower.is_empty() && lower.bytes().all(|b| b.is_ascii_digit()) {
        lower.parse::<u64>().ok()?
    } else {
        return None;
    };
    if negative {
        0i64.checked_sub_unsigned(magnitude)
    } else {
        // An unsigned 64-bit constant above i64::MAX keeps its bits.
        Some(magnitude as i64)
    }
}

/// A floating-point literal (`1.5`, `-2.0e3`, `0f3F800000` in PTX).
fn is_float(text: &str) -> bool {
    let text = text.strip_prefix('-').unwrap_or(text);
    text.contains(['.', 'e', 'E'])
        && text.starts_with(|c: char| c.is_ascii_digit())
        && text.parse::<f64>().is_ok()
}

/// A WebAssembly float the decimal reading leaves out: `inf`, `nan`, `nan:0x200000`
/// and hexadecimal floats (`0x1p-3`, `-0x1.8p+1`), each with an optional sign.
fn is_wat_float(text: &str) -> bool {
    let text = text.strip_prefix(['-', '+']).unwrap_or(text);
    if text == "inf" || text == "nan" {
        return true;
    }
    if let Some(payload) = text.strip_prefix("nan:0x") {
        return !payload.is_empty() && payload.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let Some(hex) = text.strip_prefix("0x") else {
        return false;
    };
    let (mantissa, exponent) = match hex.split_once(['p', 'P']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (hex, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    (exponent.is_some() || mantissa.contains('.'))
        && !whole.is_empty()
        && whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_hexdigit())
        && exponent.is_none_or(|exponent| {
            let digits = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::{integer, split_top_level, terms};
    use crate::Quoting;

    fn texts(source: &str, ranges: Vec<std::ops::Range<usize>>) -> Vec<&str> {
        ranges.into_iter().map(|range| &source[range]).collect()
    }

    #[test]
    fn integers_in_every_base_are_read() {
        assert_eq!(integer("42"), Some(42));
        assert_eq!(integer("-0x10"), Some(-16));
        assert_eq!(integer("0b101"), Some(5));
        assert_eq!(integer("0FFh"), Some(255));
        assert_eq!(integer("0xffffffffffffffff"), Some(-1));
        assert_eq!(integer("foo"), None);
        assert_eq!(integer("-"), None);
    }

    #[test]
    fn operands_split_at_top_level_commas_only() {
        let source = "-8(%rbp,%rax,4), %ecx, \"a,b\"";
        assert_eq!(
            texts(
                source,
                split_top_level(source, &(0..source.len()), ',', Quoting::Gnu)
            ),
            ["-8(%rbp,%rax,4)", "%ecx", "\"a,b\""]
        );
    }

    #[test]
    fn memory_terms_keep_their_signs() {
        let source = "rbp - 8 + rax*4";
        assert_eq!(
            texts(source, terms(source, &(0..source.len()))),
            ["rbp", "- 8", "rax", "4"]
        );
        let source = "x0, #8";
        assert_eq!(
            texts(source, terms(source, &(0..source.len()))),
            ["x0", "#8"]
        );
        let source = "sp, #-16";
        assert_eq!(
            texts(source, terms(source, &(0..source.len()))),
            ["sp", "#-16"]
        );
    }
}
