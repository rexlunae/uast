//! One object file read into an `Image` subtree.

use std::collections::HashSet;

use object::{
    FileKind, Object, ObjectKind, ObjectSection, ObjectSegment, ObjectSymbol, ObjectSymbolTable,
    Relocation, RelocationFlags, RelocationKind, RelocationTarget, SectionIndex, SectionKind,
    SymbolIndex, SymbolKind,
};
use uast_core::{
    AttributeKey, AttributeName, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId,
    ObjectNode, Span, TreeBuilder,
};
use uast_machine::{MachineCodeError, MachineReader};

use crate::ObjectError;
use crate::amdgpu;
use crate::code_run::{self, CodeRun};
use crate::fatbin::{fatbin_into, is_fatbin};
use crate::header::Header;
use crate::object_format::ObjectFormat;
use crate::processor_notes;
use crate::symbol_table::SymbolTable;

type Attributes = Vec<(String, AttributeValue)>;

/// Reads the object file `bytes`, of kind `kind`, into an `Image` inside `builder`.
///
/// The file sits at `base` in the builder's source, so every span is shifted by it.
/// The image states its language (`code:elf`) when `state_language` is set, which a
/// container does when the image is a member of something else.
pub(crate) fn image_into(
    builder: &mut TreeBuilder,
    bytes: &[u8],
    kind: FileKind,
    base: usize,
    state_language: bool,
) -> Result<NodeId, ObjectError> {
    let header = Header::of(bytes, kind)
        .ok_or_else(|| ObjectError::Format(format!("{kind:?} is not one image")))?;
    let file = object::File::parse(bytes)?;
    let mut children = vec![header_node(builder, &header, base, bytes.len())?];

    for segment in file.segments() {
        let mut attributes = Attributes::new();
        if let Ok(Some(name)) = segment.name() {
            attributes.push(text("name", name));
        }
        attributes.push(integer("address", segment.address()));
        attributes.push(integer("size", segment.size()));
        let (offset, size) = segment.file_range();
        let span = within(base, bytes.len(), offset, size);
        children.push(builder.push_leaf(ObjectNode::Segment.node_type(), span, attributes)?);
    }

    let names = symbol_names(&file);
    for section in file.sections() {
        children.push(section_into(
            builder, &file, &section, &header, &names, bytes, base,
        )?);
    }

    // The loader's relocations (`.rela.dyn`, `.rela.plt`) belong to no section; they
    // name the address they patch and a symbol of the dynamic table.
    if let Some(relocations) = file.dynamic_relocations() {
        let table = file.dynamic_symbol_table();
        for (address, relocation) in relocations {
            let mut attributes = vec![integer("address", address)];
            attributes.extend(relocation_attributes(&relocation, |index| {
                let symbol = table.as_ref()?.symbol_by_index(index).ok()?;
                symbol.name().ok().map(str::to_string)
            }));
            children.push(builder.push_leaf(
                ObjectNode::Relocation.node_type(),
                Span::EMPTY,
                attributes,
            )?);
        }
    }

    // The symbol table, then whatever only the dynamic table names: a stripped
    // executable or library keeps its imports and exports there alone.
    // Every entry of the symbol table is kept, even two locals of one name at one
    // address in different sections; a dynamic entry is left out only when the symbol
    // table already holds the same definition.
    let key = |symbol: &object::Symbol<'_, '_>| {
        (
            symbol.name().unwrap_or("").to_string(),
            symbol.address(),
            symbol.is_undefined(),
            symbol.section().index(),
        )
    };
    let in_symbol_table: HashSet<_> = file.symbols().map(|symbol| key(&symbol)).collect();
    let tables = file
        .symbols()
        .map(|symbol| (symbol, SymbolTable::Static))
        .chain(
            file.dynamic_symbols()
                .map(|symbol| (symbol, SymbolTable::Dynamic)),
        );
    for (symbol, table) in tables {
        let Ok(name) = symbol.name() else { continue };
        if name.is_empty()
            || header
                .isa
                .is_some_and(|isa| code_run::is_mapping_symbol(isa, name))
            || (table == SymbolTable::Dynamic && in_symbol_table.contains(&key(&symbol)))
        {
            continue;
        }
        let mut attributes = vec![text("name", name), text("table", table.name())];
        if !symbol.is_undefined() {
            attributes.push(integer("address", symbol.address()));
            attributes.push(integer("size", symbol.size()));
        }
        attributes.push(text("kind", symbol_kind(symbol.kind())));
        attributes.push(text("binding", binding(&symbol)));
        if let Some(index) = symbol.section().index()
            && let Ok(section) = file.section_by_index(index)
            && let Ok(section_name) = section.name()
        {
            attributes.push(text("section", section_name));
        }
        children.push(builder.push_leaf(
            ObjectNode::Symbol.node_type(),
            Span::EMPTY,
            attributes,
        )?);
    }

    let mut attributes = Attributes::new();
    if state_language {
        attributes.push(text(
            AttributeKey::Language,
            &format!("code:{}", header.format),
        ));
    }
    attributes.push(text("kind", object_kind(file.kind())));
    if let Some(isa) = header.isa {
        attributes.push(text("isa", isa.as_str()));
    }
    if let Some(sass) = header.sass {
        attributes.push(text("processor", &sass.processor()));
    }
    // The part of the instruction set the code needs, where the file says: the x86-64
    // level of a GNU property note, the ISA string of the RISC-V attributes.
    if header.format == ObjectFormat::Elf
        && let Some(processor) = elf_processor(&file, &header)
    {
        attributes.push(text("processor", &processor));
    }
    // EM_AMDGPU: the processor and its features, from the flags, the OS ABI and its
    // version.
    if header.format == ObjectFormat::Elf
        && header.machine == 224
        && let (Some(flags), Some(&os_abi), Some(&abi_version)) =
            (header.flags, bytes.get(7), bytes.get(8))
    {
        attributes.extend(amdgpu::attributes(flags, os_abi, abi_version));
    }
    attributes.push(integer("bits", u64::from(header.bits)));
    // An object file's header and tables are read in its byte order, so the image
    // always states it.
    attributes.push(text(AttributeKey::ByteOrder, header.order.name()));
    if file.kind() == ObjectKind::Executable || file.kind() == ObjectKind::Dynamic {
        attributes.push(integer("entry", file.entry()));
    }
    let span = within(base, bytes.len(), 0, bytes.len() as u64);
    Ok(builder.push(ObjectNode::Image.node_type(), span, attributes, &children)?)
}

/// The processor an ELF file's notes or attributes name for its code, in its
/// instruction set's terms.
fn elf_processor(file: &object::File<'_>, header: &Header) -> Option<String> {
    let big = header.order == ByteOrder::Big;
    match header.isa? {
        InstructionSet::X86_64 => {
            let alignment = if header.bits == 64 { 8 } else { 4 };
            // A file without sections (a stripped executable) keeps the note in its
            // `PT_GNU_PROPERTY` segment.
            let notes = match file.section_by_name(".note.gnu.property") {
                Some(section) => section.data().ok()?,
                None => gnu_property_segment(file)?,
            };
            processor_notes::x86_64_level(notes, alignment, big).map(|level| level.to_string())
        }
        InstructionSet::RISCV32 | InstructionSet::RISCV64 | InstructionSet::RISCV128 => {
            let section = file.section_by_name(".riscv.attributes")?;
            processor_notes::riscv_arch(section.data().ok()?, big).map(|arch| arch.to_string())
        }
        _ => None,
    }
}

/// The bytes of an ELF file's `PT_GNU_PROPERTY` segment, if it has one.
fn gnu_property_segment<'data>(file: &object::File<'data>) -> Option<&'data [u8]> {
    use object::read::elf::ProgramHeader;
    fn find<'data, Elf: object::read::elf::FileHeader>(
        elf: &object::read::elf::ElfFile<'data, Elf>,
    ) -> Option<&'data [u8]> {
        let endian = elf.endian();
        elf.elf_program_headers()
            .iter()
            .find(|segment| segment.p_type(endian) == object::elf::PT_GNU_PROPERTY)?
            .data(endian, elf.data())
            .ok()
    }
    match file {
        object::File::Elf32(elf) => find(elf),
        object::File::Elf64(elf) => find(elf),
        _ => None,
    }
}

fn header_node(
    builder: &mut TreeBuilder,
    header: &Header,
    base: usize,
    length: usize,
) -> Result<NodeId, ObjectError> {
    let mut attributes = vec![integer("machine", u64::from(header.machine))];
    if let Some(flags) = header.flags {
        attributes.push(integer("flags", u64::from(flags)));
    }
    let span = within(base, length, 0, header.end);
    Ok(builder.push_leaf(ObjectNode::Header.node_type(), span, attributes)?)
}

/// One section: its placement, its code decoded where it holds code, and its
/// relocations.
fn section_into<'data>(
    builder: &mut TreeBuilder,
    file: &object::File<'data>,
    section: &object::Section<'data, '_>,
    header: &Header,
    names: &[(SectionIndex, u64, String)],
    bytes: &[u8],
    base: usize,
) -> Result<NodeId, ObjectError> {
    let name = section.name().unwrap_or("");
    let file_range = section.file_range();
    let span = file_range.map_or(Span::EMPTY, |(offset, size)| {
        within(base, bytes.len(), offset, size)
    });
    let mut children = Vec::new();
    // A host executable's CUDA kernels, as a fat binary.
    if name == ".nv_fatbin"
        && span != Span::EMPTY
        && is_fatbin(&bytes[(span.start as usize - base)..])
    {
        let data = &bytes[(span.start as usize - base)..(span.end as usize - base)];
        // Section bytes that only open like a fat binary are left as bytes, and
        // whatever the failed read pushed is dropped, so the tree stays whole.
        let mark = builder.len();
        match fatbin_into(builder, data, span.start as usize) {
            Ok(archive) => children.push(archive),
            Err(_) => builder.truncate(mark),
        }
    }
    if section.kind() == SectionKind::Text
        && let Some(isa) = header.isa
        && let Some((offset, _)) = file_range
        && span != Span::EMPTY
    {
        let data = &bytes[(span.start as usize - base)..(span.end as usize - base)];
        let in_section: Vec<(u64, &str)> = names
            .iter()
            .filter(|(index, _, _)| *index == section.index())
            .map(|(_, address, name)| (address.wrapping_sub(section.address()), name.as_str()))
            .collect();
        for run in code_run::runs(isa, data.len() as u64, &in_section) {
            children.extend(run_into(
                builder,
                section,
                header,
                &in_section,
                run,
                data,
                base + offset as usize,
            )?);
        }
    }
    for (offset, relocation) in section.relocations() {
        let mut attributes = vec![integer("offset", offset)];
        attributes.extend(relocation_attributes(&relocation, |index| {
            symbol_name(file, index)
        }));
        if let RelocationTarget::Section(index) = relocation.target()
            && let Ok(target) = file.section_by_index(index)
            && let Ok(target) = target.name()
        {
            attributes.push(text("section", target));
        }
        children.push(builder.push_leaf(
            ObjectNode::Relocation.node_type(),
            Span::EMPTY,
            attributes,
        )?);
    }

    let mut attributes = vec![
        text("name", name),
        text("kind", section_kind(section.kind())),
    ];
    attributes.push(integer("address", section.address()));
    attributes.push(integer("size", section.size()));
    Ok(builder.push(ObjectNode::Section.node_type(), span, attributes, &children)?)
}

/// One run of a code section: a machine `Program` for code, a machine `Data` leaf for
/// the data a mapping symbol marks. A run of an instruction set no decoder reads is
/// left out, so the section keeps its span but no body.
fn run_into(
    builder: &mut TreeBuilder,
    section: &object::Section<'_, '_>,
    header: &Header,
    symbols: &[(u64, &str)],
    run: CodeRun,
    data: &[u8],
    section_base: usize,
) -> Result<Option<NodeId>, ObjectError> {
    let address = section.address().wrapping_add(run.start);
    let start = run.start as usize;
    let end = run.end as usize;
    let span = Span {
        start: (section_base + start) as u64,
        end: (section_base + end) as u64,
    };
    let Some(isa) = run.isa else {
        let attributes = vec![integer("address", address)];
        return Ok(Some(builder.push_leaf(
            MachineNode::Data.node_type(),
            span,
            attributes,
        )?));
    };
    let labels: Vec<(u64, String)> = symbols
        .iter()
        .filter(|(offset, _)| (run.start..run.end).contains(offset))
        .filter(|(_, name)| !code_run::is_mapping_symbol(isa, name))
        .map(|(offset, name)| (section.address().wrapping_add(*offset), name.to_string()))
        .collect();
    if isa == InstructionSet::SASS
        && let Some(sass) = header.sass
    {
        let program = sass.at(address).program_into(
            builder,
            &data[start..end],
            section_base + start,
            &labels,
        )?;
        return Ok(Some(program));
    }
    if isa == InstructionSet::AMDGCN
        && let Some(amdgpu) = header.amdgpu
    {
        let program = amdgpu.at(address).program_into(
            builder,
            &data[start..end],
            section_base + start,
            &labels,
        )?;
        return Ok(Some(program));
    }
    let reader = MachineReader::new(isa).at(address);
    let reader = if isa.byte_orders().contains(&header.order) {
        reader.with_byte_order(header.order)
    } else {
        reader
    };
    match reader.program_into(builder, &data[start..end], section_base + start, &labels) {
        Ok(program) => Ok(Some(program)),
        Err(MachineCodeError::Unsupported(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// What a relocation does and what it refers to, whose symbols `name_of` names.
fn relocation_attributes(
    relocation: &Relocation,
    name_of: impl Fn(SymbolIndex) -> Option<String>,
) -> Attributes {
    let mut attributes = vec![text("kind", relocation_kind(relocation.kind()))];
    if let Some(number) = raw_type(relocation.flags()) {
        attributes.push(integer("type", u64::from(number)));
    }
    if let RelocationTarget::Symbol(index) = relocation.target()
        && let Some(target) = name_of(index)
    {
        attributes.push(text("symbol", &target));
    }
    if relocation.addend() != 0 {
        attributes.push((
            "addend".to_string(),
            AttributeValue::Integer(relocation.addend()),
        ));
    }
    attributes
}

/// The defined, named symbols of `file` by section, with their addresses, for labels
/// and mapping symbols. A Thumb function's address has its low bit set; the label
/// goes where its code starts.
fn symbol_names(file: &object::File<'_>) -> Vec<(SectionIndex, u64, String)> {
    let thumb = file.architecture() == object::Architecture::Arm;
    let mut seen = HashSet::new();
    file.symbols()
        .chain(file.dynamic_symbols())
        .filter(|symbol| !symbol.is_undefined())
        .filter_map(|symbol| {
            let index = symbol.section().index()?;
            let name = symbol.name().ok().filter(|name| !name.is_empty())?;
            let mut address = symbol.address();
            if thumb && symbol.kind() == SymbolKind::Text {
                address &= !1;
            }
            seen.insert((index, address, name))
                .then(|| (index, address, name.to_string()))
        })
        .collect()
}

fn symbol_name(file: &object::File<'_>, index: SymbolIndex) -> Option<String> {
    let symbol = file.symbol_by_index(index).ok()?;
    let name = symbol.name().ok()?;
    if !name.is_empty() {
        return Some(name.to_string());
    }
    // A section symbol has no name of its own; it stands for its section.
    let section = file.section_by_index(symbol.section().index()?).ok()?;
    section.name().ok().map(str::to_string)
}

fn binding(symbol: &object::Symbol<'_, '_>) -> &'static str {
    if symbol.is_undefined() {
        "undefined"
    } else if symbol.is_weak() {
        "weak"
    } else if symbol.is_global() {
        "global"
    } else {
        "local"
    }
}

fn object_kind(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Relocatable => "relocatable",
        ObjectKind::Executable => "executable",
        ObjectKind::Dynamic => "dynamic",
        ObjectKind::Core => "core",
        _ => "unknown",
    }
}

fn section_kind(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Text => "text",
        SectionKind::Data => "data",
        SectionKind::ReadOnlyData
        | SectionKind::ReadOnlyDataWithRel
        | SectionKind::ReadOnlyString => "read-only-data",
        SectionKind::UninitializedData | SectionKind::Common => "uninitialized-data",
        SectionKind::Tls => "tls",
        SectionKind::UninitializedTls => "uninitialized-tls",
        SectionKind::Debug | SectionKind::DebugString => "debug",
        SectionKind::Note => "note",
        SectionKind::Linker => "linker",
        SectionKind::Metadata => "metadata",
        SectionKind::OtherString | SectionKind::Other => "other",
        _ => "unknown",
    }
}

fn symbol_kind(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Text => "code",
        SymbolKind::Data => "data",
        SymbolKind::Section => "section",
        SymbolKind::File => "file",
        SymbolKind::Label => "label",
        SymbolKind::Tls => "tls",
        _ => "unknown",
    }
}

fn relocation_kind(kind: RelocationKind) -> &'static str {
    match kind {
        RelocationKind::None => "none",
        RelocationKind::Absolute => "absolute",
        RelocationKind::Relative => "relative",
        RelocationKind::Got => "got",
        RelocationKind::GotRelative => "got-relative",
        RelocationKind::GotBaseRelative => "got-base-relative",
        RelocationKind::GotBaseOffset => "got-base-offset",
        RelocationKind::PltRelative => "plt-relative",
        RelocationKind::ImageOffset => "image-offset",
        RelocationKind::SectionOffset => "section-offset",
        RelocationKind::SectionIndex => "section-index",
        _ => "other",
    }
}

/// The format's own number for a relocation, which says exactly what it does where
/// the kind is only a family.
fn raw_type(flags: RelocationFlags) -> Option<u32> {
    match flags {
        RelocationFlags::Elf { r_type } => Some(r_type),
        RelocationFlags::Coff { typ } => Some(typ.into()),
        RelocationFlags::MachO { r_type, .. } => Some(r_type.into()),
        RelocationFlags::Xcoff { r_rtype, .. } => Some(r_rtype.into()),
        _ => None,
    }
}

/// The span of `size` bytes at `offset` in a file of `length` bytes at `base`, or an
/// empty span when the file does not hold them (a malformed table).
fn within(base: usize, length: usize, offset: u64, size: u64) -> Span {
    match offset.checked_add(size) {
        Some(end) if end <= length as u64 => Span {
            start: base as u64 + offset,
            end: base as u64 + end,
        },
        _ => Span::EMPTY,
    }
}

fn text(key: impl AttributeName, value: &str) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.to_string()),
    )
}

/// An address or size, as the 64 bits of an `Integer` in two's complement.
fn integer(key: &str, value: u64) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Integer(value as i64))
}
