//! Reads a STEP file's lexemes into the cad dialect.

use std::collections::HashMap;

use uast_core::{AttributeValue, CadNode, NodeId};

use crate::parameter::Parameter;
use crate::plan::{Plan, integer, text};
use crate::step_lexeme::StepLexeme;
use crate::step_lexeme_kind::StepLexemeKind;
use crate::step_string::decode;
use crate::{
    CadError, CadIssue, StepDocument, StepHeader, StepHeaderEntity, StepInstance, StepSchema,
};

/// How deeply lists may nest before the file is refused, so that a hostile
/// file cannot exhaust the stack.
const MAX_DEPTH: usize = 256;

/// The state of one read: where it is in the lexemes, the tree planned so
/// far, and what the file has declared.
pub(crate) struct StepReader<'a> {
    source: &'a [u8],
    lexemes: Vec<StepLexeme>,
    at: usize,
    plan: Plan,
    issues: Vec<CadIssue>,
    header: StepHeader,
    instances: Vec<StepInstance>,
    numbers: HashMap<u64, usize>,
    references: Vec<(usize, u64, usize)>,
}

impl<'a> StepReader<'a> {
    pub(crate) fn new(source: &'a [u8], lexemes: Vec<StepLexeme>) -> Self {
        Self {
            source,
            lexemes,
            at: 0,
            plan: Plan::new(),
            issues: Vec::new(),
            header: StepHeader::default(),
            instances: Vec::new(),
            numbers: HashMap::new(),
            references: Vec::new(),
        }
    }

    /// Reads the whole file.
    pub(crate) fn read(mut self) -> Result<StepDocument, CadError> {
        match self.peek() {
            Some(lexeme) if self.is_keyword(lexeme, "ISO-10303-21") => {
                self.emit();
            }
            _ => return Err(CadError::NotStep),
        }
        self.expect(StepLexemeKind::Semicolon)?;
        loop {
            let lexeme = self.peek().ok_or(CadError::Unterminated {
                offset: self.source.len(),
            })?;
            if lexeme.kind != StepLexemeKind::Keyword {
                return Err(CadError::Unexpected {
                    offset: lexeme.start,
                });
            }
            match self.word(lexeme).as_str() {
                "HEADER" => self.header_section()?,
                "DATA" => self.data_section(false)?,
                "REFERENCE" => self.data_section(true)?,
                "ANCHOR" | "SIGNATURE" => self.opaque_section(lexeme)?,
                "END-ISO-10303-21" => {
                    self.emit();
                    self.expect(StepLexemeKind::Semicolon)?;
                    break;
                }
                _ => {
                    return Err(CadError::Unexpected {
                        offset: lexeme.start,
                    });
                }
            }
        }
        if let Some(lexeme) = self.peek() {
            return Err(CadError::Unexpected {
                offset: lexeme.start,
            });
        }
        self.finish()
    }

    fn finish(mut self) -> Result<StepDocument, CadError> {
        for (token, number, offset) in std::mem::take(&mut self.references) {
            match self.numbers.get(&number) {
                Some(&index) => self.plan.set(
                    token,
                    (
                        "target".to_string(),
                        AttributeValue::NodeRef(NodeId::new(index as u32)),
                    ),
                ),
                None => self.issues.push(CadIssue::DanglingReference {
                    offset: offset as u64,
                    instance: number,
                }),
            }
        }
        self.issues.sort_by_key(CadIssue::offset);
        let schema = self
            .header
            .schemas
            .first()
            .and_then(|name| StepSchema::from_schema_name(name));
        let language = match schema {
            Some(schema) => format!("code:step@{}", schema.version()),
            None => "code:step".to_string(),
        };
        let tree = self.plan.finish(self.source.len(), language)?;
        Ok(StepDocument {
            tree,
            header: self.header,
            schema,
            instances: self.instances,
            issues: self.issues,
        })
    }

    /// Emits the trivia before the next lexeme that matters, and returns it.
    fn peek(&mut self) -> Option<StepLexeme> {
        while let Some(&lexeme) = self.lexemes.get(self.at) {
            if !lexeme.kind.is_trivia() {
                return Some(lexeme);
            }
            self.emit();
        }
        None
    }

    /// Emits the current lexeme as a token; the token's index.
    fn emit(&mut self) -> usize {
        self.emit_with(Vec::new())
    }

    fn emit_with(&mut self, attributes: Vec<(String, AttributeValue)>) -> usize {
        let lexeme = self.lexemes[self.at];
        self.at += 1;
        self.plan.token(
            lexeme.kind.token_kind(),
            lexeme.start,
            lexeme.end,
            attributes,
        )
    }

    /// Emits the next lexeme if it is of `kind`, and refuses the file if not.
    fn expect(&mut self, kind: StepLexemeKind) -> Result<StepLexeme, CadError> {
        match self.peek() {
            Some(lexeme) if lexeme.kind == kind => {
                self.emit();
                Ok(lexeme)
            }
            Some(lexeme) => Err(CadError::Unexpected {
                offset: lexeme.start,
            }),
            None => Err(CadError::Unterminated {
                offset: self.source.len(),
            }),
        }
    }

    /// A keyword's text, upper case.
    fn word(&self, lexeme: StepLexeme) -> String {
        String::from_utf8_lossy(lexeme.bytes(self.source)).to_ascii_uppercase()
    }

    fn is_keyword(&self, lexeme: StepLexeme, word: &str) -> bool {
        lexeme.kind == StepLexemeKind::Keyword
            && lexeme
                .bytes(self.source)
                .eq_ignore_ascii_case(word.as_bytes())
    }

    /// Whether the next lexeme is `ENDSEC`; if so it and its `;` are emitted
    /// and the section closed.
    fn end_section(&mut self, lexeme: StepLexeme) -> Result<bool, CadError> {
        if !self.is_keyword(lexeme, "ENDSEC") {
            return Ok(false);
        }
        self.emit();
        self.expect(StepLexemeKind::Semicolon)?;
        self.plan.close();
        Ok(true)
    }

    fn open_section(&mut self, lexeme: StepLexeme) {
        let keyword = self.word(lexeme);
        self.plan
            .open(CadNode::Section, vec![text("keyword", keyword)]);
        self.emit();
    }

    fn header_section(&mut self) -> Result<(), CadError> {
        let start = self.peek().expect("the caller peeked").start;
        let header = self.peek().expect("the caller peeked");
        self.open_section(header);
        self.expect(StepLexemeKind::Semicolon)?;
        let mut seen = Vec::new();
        loop {
            let lexeme = self.peek().ok_or(CadError::Unterminated {
                offset: self.source.len(),
            })?;
            if self.end_section(lexeme)? {
                break;
            }
            if lexeme.kind != StepLexemeKind::Keyword {
                return Err(CadError::Unexpected {
                    offset: lexeme.start,
                });
            }
            let (name, parameters) = self.record(0)?;
            self.expect(StepLexemeKind::Semicolon)?;
            if let Some(entity) = StepHeaderEntity::from_name(&name) {
                seen.push(entity);
                self.header_entity(entity, &parameters, lexeme.start);
            }
        }
        for entity in StepHeaderEntity::ALL {
            if !seen.contains(&entity) {
                self.issues.push(CadIssue::MissingHeaderEntity {
                    offset: start as u64,
                    entity,
                });
            }
        }
        Ok(())
    }

    /// Fills the header from one of its required entities.
    fn header_entity(&mut self, entity: StepHeaderEntity, parameters: &[Parameter], at: usize) {
        let mut valid = true;
        let mut string = |index: usize| -> Option<String> {
            match parameters.get(index) {
                Some(Parameter::Text(Some(text))) => Some(text.clone()).filter(|t| !t.is_empty()),
                Some(Parameter::Omitted | Parameter::Text(None)) => None,
                _ => {
                    valid = false;
                    None
                }
            }
        };
        let header = &mut self.header;
        match entity {
            StepHeaderEntity::FileDescription => {
                header.implementation_level = string(1);
            }
            StepHeaderEntity::FileName => {
                header.name = string(0);
                header.time_stamp = string(1);
                header.preprocessor = string(4);
                header.originating_system = string(5);
                header.authorization = string(6);
            }
            StepHeaderEntity::FileSchema => {}
        }
        let mut list = |index: usize| -> Vec<String> {
            match parameters.get(index).map(|p| (p, p.texts())) {
                Some((_, Some(texts))) => texts.into_iter().filter(|t| !t.is_empty()).collect(),
                Some((Parameter::Omitted, None)) => Vec::new(),
                _ => {
                    valid = false;
                    Vec::new()
                }
            }
        };
        match entity {
            StepHeaderEntity::FileDescription => header.description = list(0),
            StepHeaderEntity::FileName => {
                header.authors = list(2);
                header.organizations = list(3);
            }
            StepHeaderEntity::FileSchema => header.schemas = list(0),
        }
        if !valid {
            self.issues
                .push(CadIssue::InvalidValue { offset: at as u64 });
        }
    }

    /// A `DATA` section, or with `external` a `REFERENCE` section, whose
    /// instances name resources in other files.
    fn data_section(&mut self, external: bool) -> Result<(), CadError> {
        let keyword = self.peek().expect("the caller peeked");
        self.open_section(keyword);
        if self.peek().is_some_and(|l| l.kind == StepLexemeKind::Open) {
            self.list(0)?;
        }
        self.expect(StepLexemeKind::Semicolon)?;
        loop {
            let lexeme = self.peek().ok_or(CadError::Unterminated {
                offset: self.source.len(),
            })?;
            if self.end_section(lexeme)? {
                return Ok(());
            }
            if lexeme.kind != StepLexemeKind::InstanceName {
                return Err(CadError::Unexpected {
                    offset: lexeme.start,
                });
            }
            self.instance(lexeme, external)?;
        }
    }

    /// An `ANCHOR` or `SIGNATURE` section, kept as tokens; a reference in it
    /// is still resolved.
    fn opaque_section(&mut self, keyword: StepLexeme) -> Result<(), CadError> {
        self.open_section(keyword);
        loop {
            let lexeme = self.peek().ok_or(CadError::Unterminated {
                offset: self.source.len(),
            })?;
            if self.end_section(lexeme)? {
                return Ok(());
            }
            self.parameter_token(lexeme);
        }
    }

    fn instance(&mut self, name: StepLexeme, external: bool) -> Result<(), CadError> {
        let number = std::str::from_utf8(&name.bytes(self.source)[1..])
            .ok()
            .and_then(|digits| digits.parse::<u64>().ok())
            .filter(|&number| i64::try_from(number).is_ok())
            .ok_or(CadError::Unexpected { offset: name.start })?;
        self.plan
            .open(CadNode::Instance, vec![integer("instance", number as i64)]);
        self.emit();
        self.expect(StepLexemeKind::Equals)?;
        let mut entities = Vec::new();
        match self.peek() {
            Some(lexeme) if lexeme.kind == StepLexemeKind::Keyword && !external => {
                let (entity, _) = self.record(0)?;
                self.plan.attribute(text("entity", entity.clone()));
                entities.push(entity);
            }
            Some(lexeme) if lexeme.kind == StepLexemeKind::Open && !external => {
                self.emit();
                loop {
                    match self.peek() {
                        Some(lexeme) if lexeme.kind == StepLexemeKind::Keyword => {
                            entities.push(self.record(0)?.0);
                        }
                        Some(lexeme)
                            if lexeme.kind == StepLexemeKind::Close && !entities.is_empty() =>
                        {
                            self.emit();
                            break;
                        }
                        Some(lexeme) => {
                            return Err(CadError::Unexpected {
                                offset: lexeme.start,
                            });
                        }
                        None => {
                            return Err(CadError::Unterminated {
                                offset: self.source.len(),
                            });
                        }
                    }
                }
            }
            Some(lexeme) if lexeme.kind == StepLexemeKind::Resource && external => {
                self.emit();
            }
            Some(lexeme) => {
                return Err(CadError::Unexpected {
                    offset: lexeme.start,
                });
            }
            None => {
                return Err(CadError::Unterminated {
                    offset: self.source.len(),
                });
            }
        }
        self.expect(StepLexemeKind::Semicolon)?;
        let index = self.plan.close();
        match self.numbers.entry(number) {
            std::collections::hash_map::Entry::Occupied(_) => {
                self.issues.push(CadIssue::DuplicateInstance {
                    offset: name.start as u64,
                    instance: number,
                });
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(index);
            }
        }
        self.instances.push(StepInstance {
            offset: name.start as u64,
            instance: number,
            entities,
            node: NodeId::new(index as u32),
        });
        Ok(())
    }

    /// `NAME(parameters)`: its upper-case name and its parameters.
    fn record(&mut self, depth: usize) -> Result<(String, Vec<Parameter>), CadError> {
        let keyword = self.peek().expect("the caller peeked");
        let name = self.word(keyword);
        self.plan
            .open(CadNode::Record, vec![text("entity", name.clone())]);
        self.emit();
        self.expect(StepLexemeKind::Open)?;
        let mut parameters = Vec::new();
        self.parameters(&mut parameters, depth)?;
        self.plan.close();
        Ok((name, parameters))
    }

    /// A `List` node: `(`, its parameters, `)`.
    fn list(&mut self, depth: usize) -> Result<Vec<Parameter>, CadError> {
        self.plan.open(CadNode::List, Vec::new());
        self.emit();
        let mut items = Vec::new();
        self.parameters(&mut items, depth)?;
        self.plan.close();
        Ok(items)
    }

    /// The parameters after an emitted `(`, up to and including the `)`.
    fn parameters(&mut self, out: &mut Vec<Parameter>, depth: usize) -> Result<(), CadError> {
        if depth > MAX_DEPTH {
            return Err(CadError::Unexpected {
                offset: self.lexemes[self.at.saturating_sub(1)].start,
            });
        }
        if self.peek().is_some_and(|l| l.kind == StepLexemeKind::Close) {
            self.emit();
            return Ok(());
        }
        loop {
            out.push(self.parameter(depth)?);
            match self.peek() {
                Some(lexeme) if lexeme.kind == StepLexemeKind::Comma => {
                    self.emit();
                }
                Some(lexeme) if lexeme.kind == StepLexemeKind::Close => {
                    self.emit();
                    return Ok(());
                }
                Some(lexeme) => {
                    return Err(CadError::Unexpected {
                        offset: lexeme.start,
                    });
                }
                None => {
                    return Err(CadError::Unterminated {
                        offset: self.source.len(),
                    });
                }
            }
        }
    }

    fn parameter(&mut self, depth: usize) -> Result<Parameter, CadError> {
        let lexeme = self.peek().ok_or(CadError::Unterminated {
            offset: self.source.len(),
        })?;
        Ok(match lexeme.kind {
            StepLexemeKind::Open => Parameter::List(self.list(depth + 1)?),
            StepLexemeKind::Keyword => {
                let name = self.word(lexeme);
                self.plan.open(CadNode::Typed, vec![text("type", name)]);
                self.emit();
                self.expect(StepLexemeKind::Open)?;
                let mut inner = Vec::new();
                self.parameters(&mut inner, depth + 1)?;
                self.plan.close();
                Parameter::Other
            }
            StepLexemeKind::String
            | StepLexemeKind::InstanceName
            | StepLexemeKind::Omitted
            | StepLexemeKind::Integer
            | StepLexemeKind::Real
            | StepLexemeKind::Enumeration
            | StepLexemeKind::Binary
            | StepLexemeKind::Derived
            | StepLexemeKind::OtherName
            | StepLexemeKind::Resource => self.parameter_token(lexeme),
            _ => {
                return Err(CadError::Unexpected {
                    offset: lexeme.start,
                });
            }
        })
    }

    /// One lexeme as a token: a string with the text it decodes to, a
    /// reference with the instance it names.
    fn parameter_token(&mut self, lexeme: StepLexeme) -> Parameter {
        match lexeme.kind {
            StepLexemeKind::String => {
                let raw = &self.source[lexeme.start + 1..lexeme.end - 1];
                let decoded = decode(raw);
                let mut attributes = Vec::new();
                match &decoded {
                    Some(value) if value.as_bytes() != raw => {
                        attributes.push(text("value", value.clone()));
                    }
                    Some(_) => {}
                    None => self.issues.push(CadIssue::InvalidString {
                        offset: lexeme.start as u64,
                    }),
                }
                self.emit_with(attributes);
                Parameter::Text(decoded)
            }
            StepLexemeKind::InstanceName => {
                let number = std::str::from_utf8(&lexeme.bytes(self.source)[1..])
                    .ok()
                    .and_then(|digits| digits.parse::<u64>().ok())
                    .filter(|&number| i64::try_from(number).is_ok());
                match number {
                    Some(number) => {
                        let token = self.emit_with(vec![integer("instance", number as i64)]);
                        self.references.push((token, number, lexeme.start));
                    }
                    None => {
                        self.issues.push(CadIssue::InvalidValue {
                            offset: lexeme.start as u64,
                        });
                        self.emit();
                    }
                }
                Parameter::Other
            }
            StepLexemeKind::Omitted => {
                self.emit();
                Parameter::Omitted
            }
            _ => {
                self.emit();
                Parameter::Other
            }
        }
    }
}
