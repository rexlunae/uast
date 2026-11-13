"""clang.cindex: libclang's Python bindings, answered by the interpreter's
own C++ front end (uast-cxx) instead of a native libclang.

A translation unit is read as clang 24 for x86-64 Linux reads it, from the
command line given to `Index.parse`. Cursors, types, kinds and locations
are numbered and named as libclang numbers and names them, for the part of
the API tools walking declarations use: kinds, spellings, locations,
children, semantic parents, definitions, types with their declarations,
template arguments, sizes, alignments, fields, bases and field offsets.

No native library is loaded, so `Config`'s library settings are kept but
change nothing.
"""

import _cindex


class TranslationUnitLoadError(Exception):
    """A translation unit could not be read at all."""


class TranslationUnitSaveError(Exception):
    pass


class LibclangError(Exception):
    def __init__(self, message):
        self.m = message

    def __str__(self):
        return self.m


_CURSOR_KINDS = (
    ('UNEXPOSED_DECL', 1), ('STRUCT_DECL', 2), ('UNION_DECL', 3),
    ('CLASS_DECL', 4), ('ENUM_DECL', 5), ('FIELD_DECL', 6),
    ('ENUM_CONSTANT_DECL', 7), ('FUNCTION_DECL', 8), ('VAR_DECL', 9),
    ('PARM_DECL', 10), ('OBJC_INTERFACE_DECL', 11), ('OBJC_CATEGORY_DECL', 12),
    ('OBJC_PROTOCOL_DECL', 13), ('OBJC_PROPERTY_DECL', 14),
    ('OBJC_IVAR_DECL', 15), ('OBJC_INSTANCE_METHOD_DECL', 16),
    ('OBJC_CLASS_METHOD_DECL', 17), ('OBJC_IMPLEMENTATION_DECL', 18),
    ('OBJC_CATEGORY_IMPL_DECL', 19), ('TYPEDEF_DECL', 20), ('CXX_METHOD', 21),
    ('NAMESPACE', 22), ('LINKAGE_SPEC', 23), ('CONSTRUCTOR', 24),
    ('DESTRUCTOR', 25), ('CONVERSION_FUNCTION', 26),
    ('TEMPLATE_TYPE_PARAMETER', 27), ('TEMPLATE_NON_TYPE_PARAMETER', 28),
    ('TEMPLATE_TEMPLATE_PARAMETER', 29), ('FUNCTION_TEMPLATE', 30),
    ('CLASS_TEMPLATE', 31), ('CLASS_TEMPLATE_PARTIAL_SPECIALIZATION', 32),
    ('NAMESPACE_ALIAS', 33), ('USING_DIRECTIVE', 34),
    ('USING_DECLARATION', 35), ('TYPE_ALIAS_DECL', 36),
    ('OBJC_SYNTHESIZE_DECL', 37), ('OBJC_DYNAMIC_DECL', 38),
    ('CXX_ACCESS_SPEC_DECL', 39), ('OBJC_SUPER_CLASS_REF', 40),
    ('OBJC_PROTOCOL_REF', 41), ('OBJC_CLASS_REF', 42), ('TYPE_REF', 43),
    ('CXX_BASE_SPECIFIER', 44), ('TEMPLATE_REF', 45), ('NAMESPACE_REF', 46),
    ('MEMBER_REF', 47), ('LABEL_REF', 48), ('OVERLOADED_DECL_REF', 49),
    ('VARIABLE_REF', 50), ('INVALID_FILE', 70), ('NO_DECL_FOUND', 71),
    ('NOT_IMPLEMENTED', 72), ('INVALID_CODE', 73), ('UNEXPOSED_EXPR', 100),
    ('DECL_REF_EXPR', 101), ('MEMBER_REF_EXPR', 102), ('CALL_EXPR', 103),
    ('OBJC_MESSAGE_EXPR', 104), ('BLOCK_EXPR', 105), ('INTEGER_LITERAL', 106),
    ('FLOATING_LITERAL', 107), ('IMAGINARY_LITERAL', 108),
    ('STRING_LITERAL', 109), ('CHARACTER_LITERAL', 110), ('PAREN_EXPR', 111),
    ('UNARY_OPERATOR', 112), ('ARRAY_SUBSCRIPT_EXPR', 113),
    ('BINARY_OPERATOR', 114), ('COMPOUND_ASSIGNMENT_OPERATOR', 115),
    ('CONDITIONAL_OPERATOR', 116), ('CSTYLE_CAST_EXPR', 117),
    ('COMPOUND_LITERAL_EXPR', 118), ('INIT_LIST_EXPR', 119),
    ('ADDR_LABEL_EXPR', 120), ('GENERIC_SELECTION_EXPR', 122),
    ('GNU_NULL_EXPR', 123), ('CXX_STATIC_CAST_EXPR', 124),
    ('CXX_DYNAMIC_CAST_EXPR', 125), ('CXX_REINTERPRET_CAST_EXPR', 126),
    ('CXX_CONST_CAST_EXPR', 127), ('CXX_FUNCTIONAL_CAST_EXPR', 128),
    ('CXX_TYPEID_EXPR', 129), ('CXX_BOOL_LITERAL_EXPR', 130),
    ('CXX_NULL_PTR_LITERAL_EXPR', 131), ('CXX_THIS_EXPR', 132),
    ('CXX_THROW_EXPR', 133), ('CXX_NEW_EXPR', 134), ('CXX_DELETE_EXPR', 135),
    ('CXX_UNARY_EXPR', 136), ('OBJC_STRING_LITERAL', 137),
    ('OBJC_ENCODE_EXPR', 138), ('OBJC_SELECTOR_EXPR', 139),
    ('OBJC_PROTOCOL_EXPR', 140), ('OBJC_BRIDGE_CAST_EXPR', 141),
    ('PACK_EXPANSION_EXPR', 142), ('SIZE_OF_PACK_EXPR', 143),
    ('LAMBDA_EXPR', 144), ('OBJ_BOOL_LITERAL_EXPR', 145),
    ('OBJ_SELF_EXPR', 146), ('OMP_ARRAY_SECTION_EXPR', 147),
    ('OBJC_AVAILABILITY_CHECK_EXPR', 148), ('FIXED_POINT_LITERAL', 149),
    ('OMP_ARRAY_SHAPING_EXPR', 150), ('OMP_ITERATOR_EXPR', 151),
    ('CXX_ADDRSPACE_CAST_EXPR', 152), ('CONCEPT_SPECIALIZATION_EXPR', 153),
    ('REQUIRES_EXPR', 154), ('CXX_PAREN_LIST_INIT_EXPR', 155),
    ('PACK_INDEXING_EXPR', 156), ('UNEXPOSED_STMT', 200), ('LABEL_STMT', 201),
    ('COMPOUND_STMT', 202), ('CASE_STMT', 203), ('DEFAULT_STMT', 204),
    ('IF_STMT', 205), ('SWITCH_STMT', 206), ('WHILE_STMT', 207),
    ('DO_STMT', 208), ('FOR_STMT', 209), ('GOTO_STMT', 210),
    ('INDIRECT_GOTO_STMT', 211), ('CONTINUE_STMT', 212), ('BREAK_STMT', 213),
    ('RETURN_STMT', 214), ('ASM_STMT', 215), ('OBJC_AT_TRY_STMT', 216),
    ('OBJC_AT_CATCH_STMT', 217), ('OBJC_AT_FINALLY_STMT', 218),
    ('OBJC_AT_THROW_STMT', 219), ('OBJC_AT_SYNCHRONIZED_STMT', 220),
    ('OBJC_AUTORELEASE_POOL_STMT', 221), ('OBJC_FOR_COLLECTION_STMT', 222),
    ('CXX_CATCH_STMT', 223), ('CXX_TRY_STMT', 224),
    ('CXX_FOR_RANGE_STMT', 225), ('SEH_TRY_STMT', 226),
    ('SEH_EXCEPT_STMT', 227), ('SEH_FINALLY_STMT', 228), ('MS_ASM_STMT', 229),
    ('NULL_STMT', 230), ('DECL_STMT', 231), ('OMP_PARALLEL_DIRECTIVE', 232),
    ('OMP_SIMD_DIRECTIVE', 233), ('OMP_FOR_DIRECTIVE', 234),
    ('OMP_SECTIONS_DIRECTIVE', 235), ('OMP_SECTION_DIRECTIVE', 236),
    ('OMP_SINGLE_DIRECTIVE', 237), ('OMP_PARALLEL_FOR_DIRECTIVE', 238),
    ('OMP_PARALLEL_SECTIONS_DIRECTIVE', 239), ('OMP_TASK_DIRECTIVE', 240),
    ('OMP_MASTER_DIRECTIVE', 241), ('OMP_CRITICAL_DIRECTIVE', 242),
    ('OMP_TASKYIELD_DIRECTIVE', 243), ('OMP_BARRIER_DIRECTIVE', 244),
    ('OMP_TASKWAIT_DIRECTIVE', 245), ('OMP_FLUSH_DIRECTIVE', 246),
    ('SEH_LEAVE_STMT', 247), ('OMP_ORDERED_STANDALONE_DIRECTIVE', 248),
    ('OMP_ATOMIC_DIRECTIVE', 249), ('OMP_FOR_SIMD_DIRECTIVE', 250),
    ('OMP_PARALLELFORSIMD_DIRECTIVE', 251), ('OMP_TARGET_DIRECTIVE', 252),
    ('OMP_TEAMS_DIRECTIVE', 253), ('OMP_TASKGROUP_DIRECTIVE', 254),
    ('OMP_CANCELLATION_POINT_DIRECTIVE', 255), ('OMP_CANCEL_DIRECTIVE', 256),
    ('OMP_TARGET_DATA_DIRECTIVE', 257), ('OMP_TASK_LOOP_DIRECTIVE', 258),
    ('OMP_TASK_LOOP_SIMD_DIRECTIVE', 259), ('OMP_DISTRIBUTE_DIRECTIVE', 260),
    ('OMP_TARGET_ENTER_DATA_DIRECTIVE', 261),
    ('OMP_TARGET_EXIT_DATA_DIRECTIVE', 262),
    ('OMP_TARGET_PARALLEL_DIRECTIVE', 263),
    ('OMP_TARGET_PARALLELFOR_DIRECTIVE', 264),
    ('OMP_TARGET_UPDATE_DIRECTIVE', 265),
    ('OMP_DISTRIBUTE_PARALLELFOR_DIRECTIVE', 266),
    ('OMP_DISTRIBUTE_PARALLEL_FOR_SIMD_DIRECTIVE', 267),
    ('OMP_DISTRIBUTE_SIMD_DIRECTIVE', 268),
    ('OMP_TARGET_PARALLEL_FOR_SIMD_DIRECTIVE', 269),
    ('OMP_TARGET_SIMD_DIRECTIVE', 270),
    ('OMP_TEAMS_DISTRIBUTE_DIRECTIVE', 271),
    ('OMP_TEAMS_DISTRIBUTE_SIMD_DIRECTIVE', 272),
    ('OMP_TEAMS_DISTRIBUTE_PARALLEL_FOR_SIMD_DIRECTIVE', 273),
    ('OMP_TEAMS_DISTRIBUTE_PARALLEL_FOR_DIRECTIVE', 274),
    ('OMP_TARGET_TEAMS_DIRECTIVE', 275),
    ('OMP_TARGET_TEAMS_DISTRIBUTE_DIRECTIVE', 276),
    ('OMP_TARGET_TEAMS_DISTRIBUTE_PARALLEL_FOR_DIRECTIVE', 277),
    ('OMP_TARGET_TEAMS_DISTRIBUTE_PARALLEL_FOR_SIMD_DIRECTIVE', 278),
    ('OMP_TARGET_TEAMS_DISTRIBUTE_SIMD_DIRECTIVE', 279),
    ('BUILTIN_BIT_CAST_EXPR', 280), ('OMP_MASTER_TASK_LOOP_DIRECTIVE', 281),
    ('OMP_PARALLEL_MASTER_TASK_LOOP_DIRECTIVE', 282),
    ('OMP_MASTER_TASK_LOOP_SIMD_DIRECTIVE', 283),
    ('OMP_PARALLEL_MASTER_TASK_LOOP_SIMD_DIRECTIVE', 284),
    ('OMP_PARALLEL_MASTER_DIRECTIVE', 285), ('OMP_DEPOBJ_DIRECTIVE', 286),
    ('OMP_SCAN_DIRECTIVE', 287), ('OMP_TILE_DIRECTIVE', 288),
    ('OMP_CANONICAL_LOOP', 289), ('OMP_INTEROP_DIRECTIVE', 290),
    ('OMP_DISPATCH_DIRECTIVE', 291), ('OMP_MASKED_DIRECTIVE', 292),
    ('OMP_UNROLL_DIRECTIVE', 293), ('OMP_META_DIRECTIVE', 294),
    ('OMP_GENERIC_LOOP_DIRECTIVE', 295),
    ('OMP_TEAMS_GENERIC_LOOP_DIRECTIVE', 296),
    ('OMP_TARGET_TEAMS_GENERIC_LOOP_DIRECTIVE', 297),
    ('OMP_PARALLEL_GENERIC_LOOP_DIRECTIVE', 298),
    ('OMP_TARGET_PARALLEL_GENERIC_LOOP_DIRECTIVE', 299),
    ('OMP_PARALLEL_MASKED_DIRECTIVE', 300),
    ('OMP_MASKED_TASK_LOOP_DIRECTIVE', 301),
    ('OMP_MASKED_TASK_LOOP_SIMD_DIRECTIVE', 302),
    ('OMP_PARALLEL_MASKED_TASK_LOOP_DIRECTIVE', 303),
    ('OMP_PARALLEL_MASKED_TASK_LOOP_SIMD_DIRECTIVE', 304),
    ('OMP_ERROR_DIRECTIVE', 305), ('OMP_SCOPE_DIRECTIVE', 306),
    ('OMP_REVERSE_DIRECTIVE', 307), ('OMP_INTERCHANGE_DIRECTIVE', 308),
    ('OMP_ASSUME_DIRECTIVE', 309), ('OMP_STRIPE_DIRECTIVE', 310),
    ('OMP_FUSE_DIRECTIVE', 311), ('OMP_SPLIT_DIRECTIVE', 312),
    ('OMP_ORDERED_BLOCK_ASSOC_DIRECTIVE', 313), ('OMP_FLATTEN_DIRECTIVE', 314),
    ('OPEN_ACC_COMPUTE_DIRECTIVE', 320), ('OPEN_ACC_LOOP_CONSTRUCT', 321),
    ('OPEN_ACC_COMBINED_CONSTRUCT', 322), ('OPEN_ACC_DATA_CONSTRUCT', 323),
    ('OPEN_ACC_ENTER_DATA_CONSTRUCT', 324),
    ('OPEN_ACC_EXIT_DATA_CONSTRUCT', 325),
    ('OPEN_ACC_HOST_DATA_CONSTRUCT', 326), ('OPEN_ACC_WAIT_CONSTRUCT', 327),
    ('OPEN_ACC_INIT_CONSTRUCT', 328), ('OPEN_ACC_SHUTDOWN_CONSTRUCT', 329),
    ('OPEN_ACC_SET_CONSTRUCT', 330), ('OPEN_ACC_UPDATE_CONSTRUCT', 331),
    ('OPEN_ACC_ATOMIC_CONSTRUCT', 332), ('OPEN_ACC_CACHE_CONSTRUCT', 333),
    ('TRANSLATION_UNIT', 350), ('UNEXPOSED_ATTR', 400),
    ('IB_ACTION_ATTR', 401), ('IB_OUTLET_ATTR', 402),
    ('IB_OUTLET_COLLECTION_ATTR', 403), ('CXX_FINAL_ATTR', 404),
    ('CXX_OVERRIDE_ATTR', 405), ('ANNOTATE_ATTR', 406),
    ('ASM_LABEL_ATTR', 407), ('PACKED_ATTR', 408), ('PURE_ATTR', 409),
    ('CONST_ATTR', 410), ('NODUPLICATE_ATTR', 411), ('CUDACONSTANT_ATTR', 412),
    ('CUDADEVICE_ATTR', 413), ('CUDAGLOBAL_ATTR', 414), ('CUDAHOST_ATTR', 415),
    ('CUDASHARED_ATTR', 416), ('VISIBILITY_ATTR', 417),
    ('DLLEXPORT_ATTR', 418), ('DLLIMPORT_ATTR', 419),
    ('NS_RETURNS_RETAINED', 420), ('NS_RETURNS_NOT_RETAINED', 421),
    ('NS_RETURNS_AUTORELEASED', 422), ('NS_CONSUMES_SELF', 423),
    ('NS_CONSUMED', 424), ('OBJC_EXCEPTION', 425), ('OBJC_NSOBJECT', 426),
    ('OBJC_INDEPENDENT_CLASS', 427), ('OBJC_PRECISE_LIFETIME', 428),
    ('OBJC_RETURNS_INNER_POINTER', 429), ('OBJC_REQUIRES_SUPER', 430),
    ('OBJC_ROOT_CLASS', 431), ('OBJC_SUBCLASSING_RESTRICTED', 432),
    ('OBJC_EXPLICIT_PROTOCOL_IMPL', 433), ('OBJC_DESIGNATED_INITIALIZER', 434),
    ('OBJC_RUNTIME_VISIBLE', 435), ('OBJC_BOXABLE', 436), ('FLAG_ENUM', 437),
    ('CONVERGENT_ATTR', 438), ('WARN_UNUSED_ATTR', 439),
    ('WARN_UNUSED_RESULT_ATTR', 440), ('ALIGNED_ATTR', 441),
    ('PREPROCESSING_DIRECTIVE', 500), ('MACRO_DEFINITION', 501),
    ('MACRO_INSTANTIATION', 502), ('INCLUSION_DIRECTIVE', 503),
    ('MODULE_IMPORT_DECL', 600), ('TYPE_ALIAS_TEMPLATE_DECL', 601),
    ('STATIC_ASSERT', 602), ('FRIEND_DECL', 603), ('CONCEPT_DECL', 604),
    ('OVERLOAD_CANDIDATE', 700),
)

_TYPE_KINDS = (
    ('INVALID', 0), ('UNEXPOSED', 1), ('VOID', 2), ('BOOL', 3), ('CHAR_U', 4),
    ('UCHAR', 5), ('CHAR16', 6), ('CHAR32', 7), ('USHORT', 8), ('UINT', 9),
    ('ULONG', 10), ('ULONGLONG', 11), ('UINT128', 12), ('CHAR_S', 13),
    ('SCHAR', 14), ('WCHAR', 15), ('SHORT', 16), ('INT', 17), ('LONG', 18),
    ('LONGLONG', 19), ('INT128', 20), ('FLOAT', 21), ('DOUBLE', 22),
    ('LONGDOUBLE', 23), ('NULLPTR', 24), ('OVERLOAD', 25), ('DEPENDENT', 26),
    ('OBJCID', 27), ('OBJCCLASS', 28), ('OBJCSEL', 29), ('FLOAT128', 30),
    ('HALF', 31), ('FLOAT16', 32), ('SHORTACCUM', 33), ('ACCUM', 34),
    ('LONGACCUM', 35), ('USHORTACCUM', 36), ('UACCUM', 37), ('ULONGACCUM', 38),
    ('BFLOAT16', 39), ('IBM128', 40), ('COMPLEX', 100), ('POINTER', 101),
    ('BLOCKPOINTER', 102), ('LVALUEREFERENCE', 103), ('RVALUEREFERENCE', 104),
    ('RECORD', 105), ('ENUM', 106), ('TYPEDEF', 107), ('OBJCINTERFACE', 108),
    ('OBJCOBJECTPOINTER', 109), ('FUNCTIONNOPROTO', 110),
    ('FUNCTIONPROTO', 111), ('CONSTANTARRAY', 112), ('VECTOR', 113),
    ('INCOMPLETEARRAY', 114), ('VARIABLEARRAY', 115),
    ('DEPENDENTSIZEDARRAY', 116), ('MEMBERPOINTER', 117), ('AUTO', 118),
    ('ELABORATED', 119), ('PIPE', 120), ('OCLIMAGE1DRO', 121),
    ('OCLIMAGE1DARRAYRO', 122), ('OCLIMAGE1DBUFFERRO', 123),
    ('OCLIMAGE2DRO', 124), ('OCLIMAGE2DARRAYRO', 125),
    ('OCLIMAGE2DDEPTHRO', 126), ('OCLIMAGE2DARRAYDEPTHRO', 127),
    ('OCLIMAGE2DMSAARO', 128), ('OCLIMAGE2DARRAYMSAARO', 129),
    ('OCLIMAGE2DMSAADEPTHRO', 130), ('OCLIMAGE2DARRAYMSAADEPTHRO', 131),
    ('OCLIMAGE3DRO', 132), ('OCLIMAGE1DWO', 133), ('OCLIMAGE1DARRAYWO', 134),
    ('OCLIMAGE1DBUFFERWO', 135), ('OCLIMAGE2DWO', 136),
    ('OCLIMAGE2DARRAYWO', 137), ('OCLIMAGE2DDEPTHWO', 138),
    ('OCLIMAGE2DARRAYDEPTHWO', 139), ('OCLIMAGE2DMSAAWO', 140),
    ('OCLIMAGE2DARRAYMSAAWO', 141), ('OCLIMAGE2DMSAADEPTHWO', 142),
    ('OCLIMAGE2DARRAYMSAADEPTHWO', 143), ('OCLIMAGE3DWO', 144),
    ('OCLIMAGE1DRW', 145), ('OCLIMAGE1DARRAYRW', 146),
    ('OCLIMAGE1DBUFFERRW', 147), ('OCLIMAGE2DRW', 148),
    ('OCLIMAGE2DARRAYRW', 149), ('OCLIMAGE2DDEPTHRW', 150),
    ('OCLIMAGE2DARRAYDEPTHRW', 151), ('OCLIMAGE2DMSAARW', 152),
    ('OCLIMAGE2DARRAYMSAARW', 153), ('OCLIMAGE2DMSAADEPTHRW', 154),
    ('OCLIMAGE2DARRAYMSAADEPTHRW', 155), ('OCLIMAGE3DRW', 156),
    ('OCLSAMPLER', 157), ('OCLEVENT', 158), ('OCLQUEUE', 159),
    ('OCLRESERVEID', 160), ('OBJCOBJECT', 161), ('OBJCTYPEPARAM', 162),
    ('ATTRIBUTED', 163), ('OCLINTELSUBGROUPAVCMCEPAYLOAD', 164),
    ('OCLINTELSUBGROUPAVCIMEPAYLOAD', 165),
    ('OCLINTELSUBGROUPAVCREFPAYLOAD', 166),
    ('OCLINTELSUBGROUPAVCSICPAYLOAD', 167),
    ('OCLINTELSUBGROUPAVCMCERESULT', 168),
    ('OCLINTELSUBGROUPAVCIMERESULT', 169),
    ('OCLINTELSUBGROUPAVCREFRESULT', 170),
    ('OCLINTELSUBGROUPAVCSICRESULT', 171),
    ('OCLINTELSUBGROUPAVCIMERESULTSINGLEREFERENCESTREAMOUT', 172),
    ('OCLINTELSUBGROUPAVCIMERESULTSDUALREFERENCESTREAMOUT', 173),
    ('OCLINTELSUBGROUPAVCIMERESULTSSINGLEREFERENCESTREAMIN', 174),
    ('OCLINTELSUBGROUPAVCIMEDUALREFERENCESTREAMIN', 175), ('EXTVECTOR', 176),
    ('ATOMIC', 177), ('BTFTAGATTRIBUTED', 178), ('HLSLRESOURCE', 179),
    ('HLSLATTRIBUTEDRESOURCE', 180), ('HLSLINLINESPIRV', 181),
    ('PREDEFINEDSUGAR', 182), ('NONE', 0), ('LVALUE', 1), ('RVALUE', 2),
)


class _Kind:
    """One value of a libclang enumeration: its number and name."""

    def __init__(self, value, name):
        self.value = value
        self.name = name

    def from_param(self):
        return self.value

    def __repr__(self):
        return "%s.%s" % (type(self).__name__, self.name)

    def __eq__(self, other):
        return type(other) is type(self) and other.value == self.value

    def __ne__(self, other):
        return not self.__eq__(other)

    def __hash__(self):
        return hash((type(self).__name__, self.value))

    @classmethod
    def from_id(cls, value):
        kind = cls._by_value.get(value)
        if kind is None:
            raise ValueError("Unknown template argument kind %d" % value)
        return kind

    @classmethod
    def get_all_kinds(cls):
        return list(cls._by_value.values())


def _enumerate(cls, pairs):
    cls._by_value = {}
    for name, value in pairs:
        kind = cls(value, name)
        setattr(cls, name, kind)
        cls._by_value.setdefault(value, kind)


class CursorKind(_Kind):
    """What a cursor is."""

    def is_declaration(self):
        return 1 <= self.value <= 39 or 600 <= self.value <= 699

    def is_reference(self):
        return 40 <= self.value <= 69

    def is_expression(self):
        return 100 <= self.value <= 199

    def is_statement(self):
        return 200 <= self.value <= 299

    def is_attribute(self):
        return 400 <= self.value <= 499

    def is_invalid(self):
        return 70 <= self.value <= 99

    def is_translation_unit(self):
        return self.value == 350

    def is_preprocessing(self):
        return 500 <= self.value <= 599

    def is_unexposed(self):
        return self.value in (1, 100, 200, 400)


class TypeKind(_Kind):
    """What a type is."""

    @property
    def spelling(self):
        return self.name


class TemplateArgumentKind(_Kind):
    pass


class AccessSpecifier(_Kind):
    pass


_enumerate(CursorKind, _CURSOR_KINDS)
_enumerate(TypeKind, _TYPE_KINDS)
_enumerate(TemplateArgumentKind, (
    ("NULL", 0), ("TYPE", 1), ("DECLARATION", 2), ("NULLPTR", 3),
    ("INTEGRAL", 4), ("TEMPLATE", 5), ("TEMPLATE_EXPANSION", 6),
    ("EXPRESSION", 7), ("PACK", 8), ("INVALID", 9)))
_enumerate(AccessSpecifier, (
    ("INVALID", 0), ("PUBLIC", 1), ("PROTECTED", 2), ("PRIVATE", 3),
    ("NONE", 4)))


class File:
    """A file a translation unit read."""

    def __init__(self, name):
        self._name = name

    @property
    def name(self):
        return self._name

    def __str__(self):
        return self._name

    def __repr__(self):
        return "<File: %s>" % self._name

    def __eq__(self, other):
        return isinstance(other, File) and other._name == self._name

    def __hash__(self):
        return hash(self._name)


class SourceLocation:
    """A place in a file: its file (None for the command line and
    built-in macros), line and column from 1, and byte offset."""

    def __init__(self, file, line, column, offset):
        self.file = File(file) if file is not None else None
        self.line = line
        self.column = column
        self.offset = offset

    def __eq__(self, other):
        return (isinstance(other, SourceLocation) and
                (self.file, self.line, self.column) ==
                (other.file, other.line, other.column))

    def __repr__(self):
        name = self.file.name if self.file is not None else None
        return "<SourceLocation file %r, line %r, column %r>" % (
            name, self.line, self.column)


_NOWHERE = (None, 0, 0, 0)


def _location(found):
    if found is None:
        found = _NOWHERE
    return SourceLocation(found[0], found[1], found[2], found[3])


class Diagnostic:
    """A problem met reading a translation unit."""

    Ignored = 0
    Note = 1
    Warning = 2
    Error = 3
    Fatal = 4

    DisplaySourceLocation = 0x01
    DisplayColumn = 0x02
    DisplaySourceRanges = 0x04
    DisplayOption = 0x08
    DisplayCategoryId = 0x10
    DisplayCategoryName = 0x20
    _FormatOptionsMask = 0x3F

    def __init__(self, severity, spelling, location):
        self.severity = severity
        self.spelling = spelling
        self.location = location
        self.children = []
        self.ranges = []
        self.fixits = []
        self.category_number = 0
        self.category_name = ""
        self.option = ""
        self.disable_option = ""

    def format(self, options=None):
        what = {0: "ignored", 1: "note", 2: "warning", 3: "error",
                4: "fatal error"}.get(self.severity, "error")
        where = ""
        if self.location.file is not None:
            where = "%s:%d:%d: " % (self.location.file.name,
                                    self.location.line, self.location.column)
        return "%s%s: %s" % (where, what, self.spelling)

    def __str__(self):
        return self.format()

    def __repr__(self):
        return "<Diagnostic severity %r, location %r, spelling %r>" % (
            self.severity, self.location, self.spelling)


class Cursor:
    """A cursor: a declaration, or a part of one, in a translation unit.
    A cursor for nothing (what `Type.get_declaration` gives a type with
    no declaration) has kind NO_DECL_FOUND."""

    def __init__(self, tu, id, kind=None):
        self._tu = tu
        self._id = id
        self._kind = kind

    @staticmethod
    def _of(tu, id):
        return Cursor(tu, id) if id is not None else None

    def _ask(self, what):
        return getattr(_cindex, what)(self._tu._unit, self._id)

    def __eq__(self, other):
        return (isinstance(other, Cursor) and other._tu is self._tu and
                other._id == self._id and
                (self._id is not None or other._kind == self._kind))

    def __ne__(self, other):
        return not self.__eq__(other)

    def __hash__(self):
        return hash(self._id)

    @property
    def hash(self):
        return hash(self._id)

    @property
    def kind(self):
        if self._kind is None:
            self._kind = CursorKind.from_id(self._ask("kind"))
        return self._kind

    @property
    def spelling(self):
        if self._id is None:
            return ""
        return self._ask("spelling")

    @property
    def displayname(self):
        return self.spelling

    @property
    def location(self):
        if self._id is None:
            return _location(None)
        return _location(self._ask("location"))

    @property
    def translation_unit(self):
        return self._tu

    def get_children(self):
        if self._id is None:
            return []
        return [Cursor(self._tu, c) for c in self._ask("children")]

    def walk_preorder(self):
        yield self
        for child in self.get_children():
            for descendant in child.walk_preorder():
                yield descendant

    @property
    def semantic_parent(self):
        if self._id is None:
            return None
        return Cursor._of(self._tu, self._ask("semantic_parent"))

    @property
    def lexical_parent(self):
        if self._id is None:
            return None
        return Cursor._of(self._tu, self._ask("lexical_parent"))

    def get_definition(self):
        if self._id is None:
            return None
        return Cursor._of(self._tu, self._ask("definition"))

    def is_definition(self):
        return self._id is not None and self._ask("definition") == self._id

    @property
    def referenced(self):
        if self._id is None:
            return None
        return Cursor._of(self._tu, self._ask("referenced"))

    @property
    def canonical(self):
        return self

    @property
    def type(self):
        if self._id is None:
            return Type(self._tu, None)
        return Type(self._tu, self._ask("cursor_type"))

    @property
    def underlying_typedef_type(self):
        return Type(self._tu, self._ask("underlying_typedef_type"))

    @property
    def enum_type(self):
        return Type(self._tu, self._ask("enum_type"))

    @property
    def enum_value(self):
        return self._ask("enum_value")

    def _arguments(self):
        if self._id is None:
            return None
        return self._ask("cursor_template_arguments")

    def get_num_template_arguments(self):
        args = self._arguments()
        return -1 if args is None else len(args)

    def get_template_argument_kind(self, num):
        return TemplateArgumentKind.from_id(self._arguments()[num][0])

    def get_template_argument_type(self, num):
        return Type(self._tu, self._arguments()[num][1])

    def get_template_argument_value(self, num):
        return self._arguments()[num][2]

    def get_template_argument_unsigned_value(self, num):
        value = self._arguments()[num][2]
        return value if value is None or value >= 0 else value + (1 << 64)

    def get_field_offsetof(self):
        return self._ask("field_offset")

    def is_anonymous(self):
        return self.spelling.startswith("(anonymous ")

    def __repr__(self):
        return "<Cursor %s %r>" % (self.kind.name, self.spelling)


class Type:
    """A type of a translation unit. A cursor with no type has a type of
    kind INVALID."""

    def __init__(self, tu, id, canonical=False):
        self._tu = tu
        self._id = id
        # Reached as a canonical type, whose template parameters are
        # spelled by place.
        self._canonical = canonical

    def _ask(self, what):
        return getattr(_cindex, what)(self._tu._unit, self._id)

    def _derived(self, id):
        return Type(self._tu, id, self._canonical)

    def __eq__(self, other):
        return (isinstance(other, Type) and other._tu is self._tu and
                other._id == self._id)

    def __ne__(self, other):
        return not self.__eq__(other)

    def __hash__(self):
        return hash(self._id)

    @property
    def kind(self):
        if self._id is None:
            return TypeKind.INVALID
        return TypeKind.from_id(self._ask("type_kind"))

    @property
    def spelling(self):
        if self._id is None:
            return ""
        return self._ask("canonical_spelling" if self._canonical else "type_spelling")

    @property
    def translation_unit(self):
        return self._tu

    def get_canonical(self):
        if self._id is None:
            return self
        return Type(self._tu, self._ask("canonical"), True)

    def is_const_qualified(self):
        return self._id is not None and self._ask("is_const")

    def get_declaration(self):
        found = None if self._id is None else self._ask("type_declaration")
        if found is None:
            return Cursor(self._tu, None, CursorKind.NO_DECL_FOUND)
        return Cursor(self._tu, found)

    def _arguments(self):
        if self._id is None:
            return None
        return self._ask("type_template_arguments")

    def get_num_template_arguments(self):
        args = self._arguments()
        return -1 if args is None else len(args)

    def get_template_argument_type(self, num):
        args = self._arguments()
        if args is None or not 0 <= num < len(args):
            return Type(self._tu, None)
        return self._derived(args[num][1])

    def get_size(self):
        return -1 if self._id is None else self._ask("size")

    def get_align(self):
        return -1 if self._id is None else self._ask("align")

    def get_array_element_type(self):
        return self._derived(None if self._id is None else
                             self._ask("element_type"))

    @property
    def element_type(self):
        return self.get_array_element_type()

    def get_array_size(self):
        return -1 if self._id is None else self._ask("array_size")

    @property
    def element_count(self):
        return self.get_array_size()

    def get_pointee(self):
        return self._derived(None if self._id is None else
                             self._ask("pointee"))

    def get_result(self):
        return self._derived(None if self._id is None else
                             self._ask("result_type"))

    def get_fields(self):
        if self._id is None:
            return []
        return [Cursor(self._tu, c) for c in self._ask("fields")]

    def get_bases(self):
        if self._id is None:
            return []
        return [Cursor(self._tu, c) for c in self._ask("bases")]

    def get_offset(self, fieldname):
        for field in self.get_fields():
            if field.spelling == fieldname:
                return field.get_field_offsetof()
        return -5

    def __repr__(self):
        return "<Type %s %r>" % (self.kind.name, self.spelling)


# The clang flags whose value may be the next argument.
_FLAGS_WITH_VALUES = frozenset([
    "-I", "-D", "-U", "-x", "-o", "-include", "-imacros", "-isystem",
    "-iquote", "-idirafter", "-isysroot", "-iprefix", "-iwithprefix",
    "-iwithprefixbefore", "-include-pch", "-target", "-arch", "-Xclang",
    "-mllvm", "-MF", "-MT", "-MQ", "-resource-dir", "--sysroot", "-F",
    "-L", "-l", "--include-directory", "--define-macro",
])


def _source_argument(args):
    """Where the last source file is among clang's arguments."""
    found = None
    i = 0
    while i < len(args):
        a = str(args[i])
        if a in _FLAGS_WITH_VALUES:
            i += 2
            continue
        if not a.startswith("-"):
            found = i
        i += 1
    return found


class TranslationUnit:
    """A C++ translation unit read from a command line."""

    PARSE_NONE = 0
    PARSE_DETAILED_PROCESSING_RECORD = 1
    PARSE_INCOMPLETE = 2
    PARSE_PRECOMPILED_PREAMBLE = 4
    PARSE_CACHE_COMPLETION_RESULTS = 8
    PARSE_SKIP_FUNCTION_BODIES = 64
    PARSE_INCLUDE_BRIEF_COMMENTS_IN_CODE_COMPLETION = 128

    def __init__(self, unit, index=None):
        self._unit = unit
        self.index = index

    @classmethod
    def from_source(cls, filename, args=None, unsaved_files=None, options=0,
                    index=None):
        if unsaved_files:
            raise TranslationUnitLoadError(
                "unsaved files are not supported")
        args = list(args or [])
        if filename is None:
            # The source is named among the arguments, not as the value of
            # a flag such as `-I include`.
            at = _source_argument(args)
            if at is None:
                raise TranslationUnitLoadError("Error parsing translation unit.")
            filename = args[at]
            args = args[:at] + args[at + 1:]
        if hasattr(filename, "__fspath__"):
            filename = filename.__fspath__()
        return cls(_cindex.parse(filename, [str(a) for a in args], options),
                   index)

    @property
    def cursor(self):
        return Cursor(self, _cindex.root(self._unit))

    @property
    def spelling(self):
        return self.cursor.spelling

    @property
    def diagnostics(self):
        return [Diagnostic(severity, message, _location(where))
                for severity, message, where in _cindex.diagnostics(self._unit)]

    def get_includes(self, depth=-1):
        return iter(())

    def get_file(self, filename):
        return File(filename)

    def __repr__(self):
        return "<TranslationUnit %r>" % self.spelling


class Index:
    """Where translation units are made."""

    def __init__(self, excludeDecls=False):
        self.excludeDecls = excludeDecls

    @staticmethod
    def create(excludeDecls=False):
        return Index(excludeDecls)

    def parse(self, path, args=None, unsaved_files=None, options=0):
        return TranslationUnit.from_source(path, args, unsaved_files, options,
                                           self)

    def read(self, path):
        raise TranslationUnitLoadError("saved translation units are not supported")


class _Library:
    """What stands for the native library: there is none to load."""

    def clang_getClangVersion(self):
        return "clang version 24.0.0 (uast-cxx)"


class Config:
    """Where the native library would be; kept, but nothing is loaded."""

    library_path = None
    library_file = None
    compatibility_check = False
    loaded = False

    @staticmethod
    def set_library_path(path):
        Config.library_path = path

    @staticmethod
    def set_library_file(filename):
        Config.library_file = filename

    @staticmethod
    def set_compatibility_check(check_status):
        Config.compatibility_check = check_status

    @property
    def lib(self):
        Config.loaded = True
        return _Library()

    def get_filename(self):
        return Config.library_file or "libclang.so"

    def get_cindex_library(self):
        return self.lib

    def function_exists(self, name):
        return hasattr(_Library, name)


conf = Config()


def get_clang_version():
    return conf.lib.clang_getClangVersion()


__all__ = [
    "AccessSpecifier", "Config", "Cursor", "CursorKind", "Diagnostic", "File",
    "Index", "LibclangError", "SourceLocation", "TemplateArgumentKind",
    "TranslationUnit", "TranslationUnitLoadError",
    "TranslationUnitSaveError", "Type", "TypeKind",
]
