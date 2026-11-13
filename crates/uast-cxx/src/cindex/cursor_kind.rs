/// What a cursor is, numbered as libclang's `CXCursorKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CursorKind {
    TranslationUnit = 350,
    Namespace = 22,
    LinkageSpec = 23,
    StructDecl = 2,
    UnionDecl = 3,
    ClassDecl = 4,
    ClassTemplate = 31,
    ClassTemplatePartialSpecialization = 32,
    EnumDecl = 5,
    EnumConstantDecl = 7,
    TypedefDecl = 20,
    TypeAliasDecl = 36,
    TypeAliasTemplateDecl = 601,
    FieldDecl = 6,
    VarDecl = 9,
    FunctionDecl = 8,
    FunctionTemplate = 30,
    CxxMethod = 21,
    Constructor = 24,
    Destructor = 25,
    ConversionFunction = 26,
    TemplateTypeParameter = 27,
    TemplateNonTypeParameter = 28,
    TemplateTemplateParameter = 29,
    UsingDeclaration = 35,
    UsingDirective = 34,
    NamespaceAlias = 33,
    StaticAssert = 602,
    FriendDecl = 603,
    CxxAccessSpecDecl = 39,
    ConceptDecl = 604,
    UnexposedDecl = 1,
    CxxBaseSpecifier = 44,
    AnnotateAttr = 406,
    MacroDefinition = 501,
    DeclRefExpr = 101,
}

impl CursorKind {
    /// Its number in libclang.
    pub fn value(self) -> u32 {
        self as u32
    }
}
