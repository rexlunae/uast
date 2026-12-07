use uast_core::{AssemblySyntax, InstructionSet};

use crate::Precedence;

use crate::Quoting;

/// The lexical rules of one assembly syntax for one instruction set: what starts a
/// comment, what separates statements, and how immediates and registers are marked.
///
/// GNU `as` lets each instruction set choose its own comment character, so `#` starts a
/// comment in x86 and RISC-V code and an immediate in Arm code. These rules are the
/// whole difference between the dialects of the GNU family that a reader needs; the
/// rest of a line has one shape everywhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexicon {
    /// Strings that start a comment running to the end of the line.
    pub line_comments: &'static [&'static str],
    /// The marks that open and close a block comment, if the syntax has one:
    /// `/* … */`, or WebAssembly's `(; … ;)`.
    pub block_comment: Option<(&'static str, &'static str)>,
    /// Whether `#` in the first column starts a comment even where it is otherwise an
    /// immediate marker (GNU `as` treats a leading `#` as a comment for every target).
    pub hash_at_line_start: bool,
    /// The character that separates statements on one line, if any.
    pub separator: Option<char>,
    /// The character that separates an instruction's operands: a comma, or a space
    /// in WebAssembly, whose immediates are listed (`br_table 0 1 0`).
    pub operand_separator: char,
    /// Characters that mark an immediate (`$` in AT&T, `#` in Arm).
    pub immediate_marks: &'static [char],
    /// Characters that may precede a register name (`%` in AT&T, `$` in MIPS).
    pub register_sigils: &'static [char],
    /// Whether a mnemonic's dot-separated suffixes are modifiers (`b.eq`, `fadd.s`,
    /// `move.l`) rather than part of its name. x86 has no such suffixes.
    pub dotted_modifiers: bool,
    /// Whether the syntax writes directives without a leading dot (`section`, `db`,
    /// `PROC`), so they must be recognised by name.
    pub bare_directives: bool,
    /// How string and character constants are quoted.
    pub quoting: Quoting,
    /// A prefix written fused to the mnemonic that names an encoding rather than an
    /// operation: RISC-V `c.` marks a compressed instruction (`c.addi` is `addi` in
    /// two bytes).
    pub mnemonic_prefix: Option<&'static str>,
    /// The WebAssembly text format's conventions: `key=value` immediates
    /// (`offset=8`), `nan`, `inf` and hexadecimal floats, `_` between digits, vector
    /// shapes (`i32x4`) as modifiers, and parenthesised groups (`(result i32)`,
    /// `(local i64)`) as modifiers within an instruction and directives on their own.
    pub s_expressions: bool,
    /// SPIR-V's conventions: an instruction may open with the id it defines
    /// (`%5 = OpLoad …`), ids are written `%name`, bare words are enumerants
    /// (`Function`, `Inline|Pure`) and so modifiers, and opcode names keep their case.
    pub result_ids: bool,
    /// PTX's conventions: an instruction may be guarded by a predicate (`@%p1`,
    /// `@!%p1`); every `%name` is a register, since PTX declares its virtual registers,
    /// and no name without the sigil is one; register names keep their case; `.b32`
    /// type words are modifiers; `0f3F800000` and `0d…` are floats by their bits; a
    /// statement continues over line breaks inside parentheses; and `{` and `}` on
    /// their own are statements, the `}` that closes a function's body closing the
    /// section its `.entry` or `.func` opened.
    pub ptx: bool,
    /// The conventions of NVIDIA SASS as `nvdisasm` prints it: an instruction may be
    /// guarded by a predicate (`@P0`, `@!PT`); registers keep their case and carry
    /// their reuse and half-word selections as modifiers (`R6.reuse`, `R3.H1_H1`),
    /// except a special register, whose name includes its dot (`SR_TID.X`); a register
    /// operand may be negated, complemented or taken as an absolute value (`-R2`,
    /// `!P0`, `|R5|`); `c[bank][offset]` reads the constant banks; a branch target is
    /// written `` `(label) ``; and the comments `/*0040*/` before an instruction and
    /// `/* 0x… */` after it give its address and its encoding.
    pub sass: bool,
    /// The conventions of Direct3D's `fxc` assembly: the first line names the shader
    /// model (`ps_4_0`) and is a directive; a mnemonic may carry parenthesised
    /// qualifiers (`sample_indexable(texture2d)(float,float,float,float)`) and a `_sat`
    /// suffix, which are modifiers; a register may be negated and taken as an absolute
    /// value (`-|r0.x|`); `l(…)` is a literal; and bare words (`linear`,
    /// `immediateIndexed`) qualify the instruction.
    pub fxc: bool,
    /// How tightly the operators of a constant expression bind.
    pub precedence: Precedence,
}

impl Lexicon {
    /// The rules for `syntax` applied to `isa`.
    pub fn of(isa: InstructionSet, syntax: AssemblySyntax) -> Self {
        let x86 = isa.is_x86();
        match syntax {
            AssemblySyntax::Spirv => Self {
                line_comments: &[";"],
                block_comment: None,
                hash_at_line_start: false,
                separator: None,
                operand_separator: ' ',
                immediate_marks: &[],
                register_sigils: &[],
                dotted_modifiers: false,
                bare_directives: false,
                quoting: Quoting::Gnu,
                mnemonic_prefix: None,
                s_expressions: false,
                result_ids: true,
                ptx: false,
                sass: false,
                fxc: false,
                precedence: Precedence::Gnu,
            },
            AssemblySyntax::Fxc => Self {
                line_comments: &["//"],
                block_comment: None,
                hash_at_line_start: false,
                separator: None,
                operand_separator: ',',
                immediate_marks: &[],
                register_sigils: &[],
                dotted_modifiers: false,
                bare_directives: false,
                quoting: Quoting::Gnu,
                mnemonic_prefix: None,
                s_expressions: false,
                result_ids: false,
                ptx: false,
                sass: false,
                fxc: true,
                precedence: Precedence::Gnu,
            },
            AssemblySyntax::Wat => Self {
                line_comments: &[";;"],
                block_comment: Some(("(;", ";)")),
                hash_at_line_start: false,
                separator: None,
                operand_separator: ' ',
                immediate_marks: &[],
                register_sigils: &[],
                // `i32.add` is one name: the type is part of the operation.
                dotted_modifiers: false,
                bare_directives: false,
                quoting: Quoting::Gnu,
                mnemonic_prefix: None,
                s_expressions: true,
                result_ids: false,
                ptx: false,
                sass: false,
                fxc: false,
                precedence: Precedence::Gnu,
            },
            AssemblySyntax::Nasm | AssemblySyntax::Masm => Self {
                line_comments: &[";"],
                block_comment: None,
                hash_at_line_start: false,
                separator: None,
                operand_separator: ',',
                immediate_marks: &[],
                register_sigils: &[],
                dotted_modifiers: false,
                bare_directives: true,
                quoting: Quoting::Paired,
                mnemonic_prefix: None,
                s_expressions: false,
                result_ids: false,
                ptx: false,
                sass: false,
                fxc: false,
                precedence: if syntax == AssemblySyntax::Masm {
                    Precedence::Masm
                } else {
                    Precedence::Nasm
                },
            },
            // GNU `as` in Intel mode: `#` comments, and `;` separates statements as it
            // does in AT&T mode.
            AssemblySyntax::Intel => Self {
                line_comments: &["#"],
                block_comment: Some(("/*", "*/")),
                hash_at_line_start: true,
                separator: Some(';'),
                operand_separator: ',',
                immediate_marks: &[],
                register_sigils: &[],
                dotted_modifiers: false,
                bare_directives: false,
                quoting: Quoting::Gnu,
                mnemonic_prefix: None,
                s_expressions: false,
                result_ids: false,
                ptx: false,
                sass: false,
                fxc: false,
                precedence: Precedence::Gnu,
            },
            AssemblySyntax::Gnu => {
                let (line_comments, separator): (&'static [&'static str], Option<char>) = match isa
                {
                    InstructionSet::ARM | InstructionSet::THUMB => (&["@", "//"], Some(';')),
                    InstructionSet::AARCH64
                    | InstructionSet::HEXAGON
                    | InstructionSet::PTX
                    | InstructionSet::SASS
                    | InstructionSet::IA64 => (&["//"], Some(';')),
                    InstructionSet::SPARC | InstructionSet::SPARCV9 | InstructionSet::SH => {
                        (&["!"], Some(';'))
                    }
                    // LLVM writes AMDGPU comments with `;`, and `llvm-objdump` with `//`.
                    InstructionSet::AMDGCN => (&[";", "//"], None),
                    InstructionSet::M68K
                    | InstructionSet::COLDFIRE
                    | InstructionSet::AVR
                    | InstructionSet::MSP430
                    | InstructionSet::Z80
                    | InstructionSet::SM83
                    | InstructionSet::MOS6502
                    | InstructionSet::WDC65816
                    | InstructionSet::I8051
                    | InstructionSet::PIC => (&[";"], None),
                    _ => (&["#"], Some(';')),
                };
                let immediate_marks: &'static [char] = match isa {
                    // GNU `as` writes VAX immediates as Unix does, not with DEC's `#`.
                    _ if x86 => &['$'],
                    InstructionSet::VAX => &['$'],
                    InstructionSet::ARM
                    | InstructionSet::THUMB
                    | InstructionSet::AARCH64
                    | InstructionSet::M68K
                    | InstructionSet::COLDFIRE
                    | InstructionSet::MSP430
                    | InstructionSet::HEXAGON
                    | InstructionSet::SH
                    | InstructionSet::MOS6502
                    | InstructionSet::WDC65816
                    | InstructionSet::I8051
                    | InstructionSet::PDP11 => &['#'],
                    _ => &[],
                };
                let register_sigils: &'static [char] = match isa {
                    _ if x86 => &['%'],
                    InstructionSet::SPARC
                    | InstructionSet::SPARCV9
                    | InstructionSet::M68K
                    | InstructionSet::COLDFIRE
                    | InstructionSet::S390
                    | InstructionSet::S390X
                    | InstructionSet::PTX => &['%'],
                    InstructionSet::MIPS
                    | InstructionSet::MIPS64
                    | InstructionSet::LOONGARCH32
                    | InstructionSet::LOONGARCH64 => &['$'],
                    _ => &[],
                };
                Self {
                    line_comments,
                    block_comment: Some(("/*", "*/")),
                    hash_at_line_start: true,
                    separator,
                    operand_separator: ',',
                    immediate_marks,
                    register_sigils,
                    dotted_modifiers: !x86,
                    bare_directives: false,
                    quoting: if isa == InstructionSet::Z80 {
                        Quoting::Primed
                    } else {
                        Quoting::Gnu
                    },
                    mnemonic_prefix: match isa {
                        InstructionSet::RISCV32
                        | InstructionSet::RISCV64
                        | InstructionSet::RISCV128 => Some("c."),
                        _ => None,
                    },
                    s_expressions: false,
                    result_ids: false,
                    ptx: isa == InstructionSet::PTX,
                    sass: isa == InstructionSet::SASS,
                    fxc: false,
                    precedence: Precedence::Gnu,
                }
            }
        }
    }

    /// Whether a line comment starts at the beginning of `rest`; `at_line_start` says
    /// whether only whitespace precedes it on its line.
    pub fn line_comment_at(&self, rest: &str, at_line_start: bool) -> bool {
        (self.hash_at_line_start && at_line_start && rest.starts_with('#'))
            || self.line_comments.iter().any(|mark| rest.starts_with(mark))
    }
}

#[cfg(test)]
mod tests {
    use super::Lexicon;
    use uast_core::{AssemblySyntax, InstructionSet};

    #[test]
    fn the_comment_character_follows_the_instruction_set() {
        let arm = Lexicon::of(InstructionSet::ARM, AssemblySyntax::Gnu);
        assert!(arm.line_comment_at("@ note", false));
        assert!(!arm.line_comment_at("#4", false), "an Arm immediate");
        assert!(arm.line_comment_at("# 1 \"file.c\"", true));

        let x86 = Lexicon::of(InstructionSet::X86_64, AssemblySyntax::Gnu);
        assert!(x86.line_comment_at("# note", false));
        assert_eq!(x86.immediate_marks, &['$']);
        assert_eq!(x86.register_sigils, &['%']);
        assert!(!x86.dotted_modifiers);

        let nasm = Lexicon::of(InstructionSet::X86, AssemblySyntax::Nasm);
        assert!(nasm.line_comment_at("; note", false) && nasm.bare_directives);

        let wat = Lexicon::of(InstructionSet::WASM32, AssemblySyntax::Wat);
        assert!(wat.line_comment_at(";; note", false) && !wat.line_comment_at("; x", false));
        assert_eq!(wat.block_comment, Some(("(;", ";)")));
        assert_eq!(wat.operand_separator, ' ');

        let sass = Lexicon::of(InstructionSet::SASS, AssemblySyntax::Gnu);
        assert!(sass.sass && !sass.ptx && sass.line_comment_at("//---- .text.k", true));

        let mips = Lexicon::of(InstructionSet::MIPS, AssemblySyntax::Gnu);
        assert_eq!(mips.register_sigils, &['$']);
        assert!(mips.dotted_modifiers);
    }
}
