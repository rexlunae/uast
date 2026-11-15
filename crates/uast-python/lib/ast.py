"""ast: Python's syntax trees, read from the parser's tree.

Expressions are read into the node classes Python has for them. A
statement is read into its class where this module knows it, and into a
`Stmt` holding its parts otherwise.
"""

from _ast_tree import literal_eval, parse_tree as _parse_tree


class AST:
    _fields = ()
    _attributes = ('lineno', 'col_offset', 'end_lineno', 'end_col_offset')

    def __init__(self, *args, **kwargs):
        for name, value in zip(self._fields, args):
            setattr(self, name, value)
        for name, value in kwargs.items():
            setattr(self, name, value)

    def __repr__(self):
        parts = ', '.join(f'{f}={getattr(self, f, None)!r}' for f in self._fields)
        return f'{type(self).__name__}({parts})'


def _define(name, fields, base=AST):
    return type(name, (base,), {"_fields": fields})

mod = _define('mod', ())
expr = _define('expr', ())
stmt = _define('stmt', ())
expr_context = _define('expr_context', ())
boolop = _define('boolop', ())
operator = _define('operator', ())
unaryop = _define('unaryop', ())
cmpop = _define('cmpop', ())
excepthandler = _define('excepthandler', ())
type_param = _define('type_param', ())

# What compile() is given to give the tree rather than code.
PyCF_ONLY_AST = 1024
PyCF_TYPE_COMMENTS = 4096
PyCF_ALLOW_TOP_LEVEL_AWAIT = 8192

Module = _define('Module', ('body', 'type_ignores'), mod)
Expression = _define('Expression', ('body',), mod)
Interactive = _define('Interactive', ('body',), mod)

# Statements, with CPython 3.13's fields.
FunctionDef = _define('FunctionDef', ('name', 'args', 'body', 'decorator_list', 'returns',
                                      'type_comment', 'type_params'), stmt)
AsyncFunctionDef = _define('AsyncFunctionDef', FunctionDef._fields, stmt)
ClassDef = _define('ClassDef', ('name', 'bases', 'keywords', 'body', 'decorator_list',
                                'type_params'), stmt)
Return = _define('Return', ('value',), stmt)
Delete = _define('Delete', ('targets',), stmt)
Assign = _define('Assign', ('targets', 'value', 'type_comment'), stmt)
AugAssign = _define('AugAssign', ('target', 'op', 'value'), stmt)
AnnAssign = _define('AnnAssign', ('target', 'annotation', 'value', 'simple'), stmt)
For = _define('For', ('target', 'iter', 'body', 'orelse', 'type_comment'), stmt)
AsyncFor = _define('AsyncFor', For._fields, stmt)
While = _define('While', ('test', 'body', 'orelse'), stmt)
If = _define('If', ('test', 'body', 'orelse'), stmt)
With = _define('With', ('items', 'body', 'type_comment'), stmt)
AsyncWith = _define('AsyncWith', With._fields, stmt)
Raise = _define('Raise', ('exc', 'cause'), stmt)
Try = _define('Try', ('body', 'handlers', 'orelse', 'finalbody'), stmt)
TryStar = _define('TryStar', Try._fields, stmt)
Assert = _define('Assert', ('test', 'msg'), stmt)
Import = _define('Import', ('names',), stmt)
ImportFrom = _define('ImportFrom', ('module', 'names', 'level'), stmt)
Global = _define('Global', ('names',), stmt)
Nonlocal = _define('Nonlocal', ('names',), stmt)
Expr = _define('Expr', ('value',), stmt)
Pass = _define('Pass', (), stmt)
Break = _define('Break', (), stmt)
Continue = _define('Continue', (), stmt)
TypeAlias = _define('TypeAlias', ('name', 'type_params', 'value'), stmt)
# A statement of a kind read no further (a match statement), with its
# statements.
Stmt = _define('Stmt', ('kind', 'body'), stmt)

# Expressions.
BoolOp = _define('BoolOp', ('op', 'values'), expr)
NamedExpr = _define('NamedExpr', ('target', 'value'), expr)
BinOp = _define('BinOp', ('left', 'op', 'right'), expr)
UnaryOp = _define('UnaryOp', ('op', 'operand'), expr)
Lambda = _define('Lambda', ('args', 'body'), expr)
IfExp = _define('IfExp', ('test', 'body', 'orelse'), expr)
Dict = _define('Dict', ('keys', 'values'), expr)
Set = _define('Set', ('elts',), expr)
ListComp = _define('ListComp', ('elt', 'generators'), expr)
SetComp = _define('SetComp', ('elt', 'generators'), expr)
DictComp = _define('DictComp', ('key', 'value', 'generators'), expr)
GeneratorExp = _define('GeneratorExp', ('elt', 'generators'), expr)
Await = _define('Await', ('value',), expr)
Yield = _define('Yield', ('value',), expr)
YieldFrom = _define('YieldFrom', ('value',), expr)
Compare = _define('Compare', ('left', 'ops', 'comparators'), expr)
Call = _define('Call', ('func', 'args', 'keywords'), expr)
FormattedValue = _define('FormattedValue', ('value', 'conversion', 'format_spec'), expr)
JoinedStr = _define('JoinedStr', ('values',), expr)
Constant = _define('Constant', ('value', 'kind'), expr)
Attribute = _define('Attribute', ('value', 'attr', 'ctx'), expr)
Subscript = _define('Subscript', ('value', 'slice', 'ctx'), expr)
Starred = _define('Starred', ('value', 'ctx'), expr)
Name = _define('Name', ('id', 'ctx'), expr)
List = _define('List', ('elts', 'ctx'), expr)
Tuple = _define('Tuple', ('elts', 'ctx'), expr)
Slice = _define('Slice', ('lower', 'upper', 'step'), expr)
# An expression of a kind read no further, with its parts.
Expr_ = _define('Expr_', ('parts',), expr)

Load = _define('Load', (), expr_context)
Store = _define('Store', (), expr_context)
Del = _define('Del', (), expr_context)
And = _define('And', (), boolop)
Or = _define('Or', (), boolop)
Add = _define('Add', (), operator)
Sub = _define('Sub', (), operator)
Mult = _define('Mult', (), operator)
Div = _define('Div', (), operator)
FloorDiv = _define('FloorDiv', (), operator)
Mod = _define('Mod', (), operator)
Pow = _define('Pow', (), operator)
LShift = _define('LShift', (), operator)
RShift = _define('RShift', (), operator)
BitOr = _define('BitOr', (), operator)
BitXor = _define('BitXor', (), operator)
BitAnd = _define('BitAnd', (), operator)
MatMult = _define('MatMult', (), operator)
Not = _define('Not', (), unaryop)
USub = _define('USub', (), unaryop)
UAdd = _define('UAdd', (), unaryop)
Invert = _define('Invert', (), unaryop)
Eq = _define('Eq', (), cmpop)
NotEq = _define('NotEq', (), cmpop)
Lt = _define('Lt', (), cmpop)
LtE = _define('LtE', (), cmpop)
Gt = _define('Gt', (), cmpop)
GtE = _define('GtE', (), cmpop)
Is = _define('Is', (), cmpop)
IsNot = _define('IsNot', (), cmpop)
In = _define('In', (), cmpop)
NotIn = _define('NotIn', (), cmpop)

comprehension = _define('comprehension', ('target', 'iter', 'ifs', 'is_async'))
ExceptHandler = _define('ExceptHandler', ('type', 'name', 'body'), excepthandler)
arguments = _define('arguments', ('posonlyargs', 'args', 'vararg', 'kwonlyargs',
                                  'kw_defaults', 'kwarg', 'defaults'))
arg = _define('arg', ('arg', 'annotation', 'type_comment'))
keyword = _define('keyword', ('arg', 'value'))
alias = _define('alias', ('name', 'asname'))
withitem = _define('withitem', ('context_expr', 'optional_vars'))
TypeVar = _define('TypeVar', ('name', 'bound', 'default_value'), type_param)
ParamSpec = _define('ParamSpec', ('name', 'default_value'), type_param)
TypeVarTuple = _define('TypeVarTuple', ('name', 'default_value'), type_param)

_SIMPLE_ESCAPES = {'\n': '', '\\': '\\', "'": "'", '"': '"', 'a': '\a', 'b': '\b',
                   'f': '\f', 'n': '\n', 'r': '\r', 't': '\t', 'v': '\v'}
_HEX_ESCAPES = {'x': 2, 'u': 4, 'U': 8}


def _unescaped(text):
    """`text`, a piece of a string literal's body, with its escapes read as
    a literal's are; one that is no escape (`\\{`, or a backslash ending the
    piece) keeps its backslash."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c != '\\' or i + 1 >= n:
            out.append(c)
            i += 1
            continue
        e = text[i + 1]
        if e in _SIMPLE_ESCAPES:
            out.append(_SIMPLE_ESCAPES[e])
            i += 2
        elif e in '01234567':
            j = i + 1
            while j < n and j < i + 4 and text[j] in '01234567':
                j += 1
            out.append(chr(int(text[i + 1:j], 8)))
            i = j
        elif e in _HEX_ESCAPES:
            digits = text[i + 2:i + 2 + _HEX_ESCAPES[e]]
            out.append(chr(int(digits, 16)))
            i += 2 + len(digits)
        elif e == 'N' and i + 2 < n and text[i + 2] == '{':
            # The name read as a literal's \N{...} reads it: a name holds
            # no quote or brace, so it quotes as it is.
            close = text.index('}', i + 3)
            out.append(literal_eval("'" + text[i:close + 1] + "'"))
            i = close + 1
        else:
            out.append(c)
            i += 1
    return ''.join(out)

_BINARY = {
    '+': Add,
    '-': Sub,
    '*': Mult,
    '/': Div,
    '//': FloorDiv,
    '%': Mod,
    '**': Pow,
    '<<': LShift,
    '>>': RShift,
    '|': BitOr,
    '^': BitXor,
    '&': BitAnd,
    '@': MatMult,
}
_UNARY = {
    'not': Not,
    '-': USub,
    '+': UAdd,
    '~': Invert,
}
_COMPARE = {
    '==': Eq,
    '!=': NotEq,
    '<': Lt,
    '<=': LtE,
    '>': Gt,
    '>=': GtE,
    'is': Is,
    'is not': IsNot,
    'in': In,
    'not in': NotIn,
}
# f-string conversions, as CPython numbers them (the character's code).
_CONVERSIONS = {'!s': 115, '!r': 114, '!a': 97}


class _Reader:
    def __init__(self, source):
        self.source = source
        self._data = source.encode()
        starts = [0]
        for at, byte in enumerate(self._data):
            if byte == 10:
                starts.append(at + 1)
        self._starts = starts

    def at(self, node, made):
        _, _, _, _, line, col, end_line, end_col, _ = node
        made.lineno, made.col_offset = line, col
        made.end_lineno, made.end_col_offset = end_line, end_col
        return made

    def named(self, node):
        return [c for c in node[8] if c[2]]

    def tokens(self, node):
        """The text of each unnamed child (keywords, punctuation)."""
        return [self.text(c) for c in node[8] if not c[2]]

    def text(self, node):
        if node[3] is not None:
            return node[3]
        start = self._starts[node[4] - 1] + node[5]
        end = self._starts[node[6] - 1] + node[7]
        return self._data[start:end].decode()

    def span(self, node):
        """Where the node starts and ends, in bytes of the source."""
        return (self._starts[node[4] - 1] + node[5], self._starts[node[6] - 1] + node[7])

    def field(self, node, name):
        for c in node[8]:
            if c[1] == name:
                return c
        return None

    def fields(self, node, name):
        return [c for c in node[8] if c[1] == name]

    def is_async(self, node):
        return 'async' in self.tokens(node)

    # Expressions.

    def expr(self, node, ctx=None):
        kind = node[0]
        ctx = ctx or Load()
        parts = self.named(node)
        if kind == 'identifier' or kind == 'keyword_identifier':
            return self.at(node, Name(self.text(node), ctx))
        if kind in ('integer', 'float', 'true', 'false', 'none', 'ellipsis'):
            text = self.text(node)
            value = ... if kind == 'ellipsis' else literal_eval(text)
            return self.at(node, Constant(value, None))
        if kind in ('string', 'concatenated_string'):
            return self.string(node)
        if kind == 'parenthesized_expression':
            made = self.expr(parts[0], ctx)
            made._parenthesized = True
            return made
        if kind == 'attribute':
            return self.at(node, Attribute(
                self.expr(self.field(node, 'object')),
                self.text(self.field(node, 'attribute')), ctx))
        if kind == 'call':
            return self.at(node, self.call(node))
        if kind == 'boolean_operator':
            op_text = self.text(self.field(node, 'operator'))
            op = And if op_text == 'and' else Or
            left = self.expr(self.field(node, 'left'))
            right = self.expr(self.field(node, 'right'))
            # a and b and c is one operation over three values.
            values = (left.values if isinstance(left, BoolOp) and isinstance(left.op, op)
                      and not getattr(left, '_parenthesized', False) else [left])
            return self.at(node, BoolOp(op(), values + [right]))
        if kind == 'binary_operator':
            op = _BINARY[self.text(self.field(node, 'operator'))]()
            return self.at(node, BinOp(self.expr(self.field(node, 'left')), op,
                                       self.expr(self.field(node, 'right'))))
        if kind in ('unary_operator', 'not_operator'):
            op = 'not' if kind == 'not_operator' else self.text(self.field(node, 'operator'))
            operand = self.field(node, 'argument') or parts[-1]
            return self.at(node, UnaryOp(_UNARY[op](), self.expr(operand)))
        if kind == 'comparison_operator':
            ops = [' '.join(self.text(o).split()) for o in node[8] if o[1] == 'operators']
            operands = [c for c in parts if c[1] != 'operators']
            return self.at(node, Compare(
                self.expr(operands[0]), [_COMPARE[o]() for o in ops],
                [self.expr(c) for c in operands[1:]]))
        if kind == 'subscript':
            subscripts = [self.slice_of(c) for c in self.fields(node, 'subscript')]
            if len(subscripts) == 1 and not self._trailing_comma(node):
                index = subscripts[0]
            else:
                # From the first index through the last, or its trailing comma.
                first = self.fields(node, 'subscript')[0]
                end = max([self.span(c)[1] for c in node[8]
                           if c[1] == 'subscript' or (not c[2] and self.text(c) == ',')])
                index = self.place(Tuple(subscripts, Load()), self.span(first)[0], end)
            return self.at(node, Subscript(self.expr(self.field(node, 'value')), index, ctx))
        if kind == 'slice':
            return self.slice_of(node)
        if kind in ('list', 'list_pattern'):
            return self.at(node, List([self.expr(c, ctx) for c in parts], ctx))
        if kind == 'tuple_pattern' and len(parts) == 1 and ',' not in self.tokens(node):
            # `(a) = 1` assigns to a, not to a tuple of one.
            return self.expr(parts[0], ctx)
        if kind in ('tuple', 'expression_list', 'pattern_list', 'tuple_pattern'):
            return self.at(node, Tuple([self.expr(c, ctx) for c in parts], ctx))
        if kind == 'set':
            return self.at(node, Set([self.expr(c) for c in parts]))
        if kind == 'dictionary':
            keys, values = [], []
            for p in parts:
                if p[0] == 'pair':
                    keys.append(self.expr(self.field(p, 'key')))
                    values.append(self.expr(self.field(p, 'value')))
                elif p[0] == 'dictionary_splat':
                    keys.append(None)
                    values.append(self.expr(self.named(p)[0]))
            return self.at(node, Dict(keys, values))
        if kind == 'conditional_expression':
            body, test, orelse = (self.expr(c) for c in parts)
            return self.at(node, IfExp(test, body, orelse))
        if kind in ('list_splat', 'list_splat_pattern'):
            return self.at(node, Starred(self.expr(parts[0], ctx), ctx))
        if kind == 'lambda':
            params = self.field(node, 'parameters')
            return self.at(node, Lambda(self.arguments(params),
                                        self.expr(self.field(node, 'body'))))
        if kind in ('list_comprehension', 'set_comprehension', 'generator_expression',
                    'dictionary_comprehension'):
            return self.at(node, self.comprehension_of(node))
        if kind == 'await':
            return self.at(node, Await(self.expr(parts[0])))
        if kind == 'yield':
            value = self.expr(parts[0]) if parts else None
            if 'from' in self.tokens(node):
                return self.at(node, YieldFrom(value))
            return self.at(node, Yield(value))
        if kind == 'named_expression':
            return self.at(node, NamedExpr(self.expr(self.field(node, 'name'), Store()),
                                           self.expr(self.field(node, 'value'))))
        if kind == 'as_pattern':
            return self.expr(parts[0], ctx)
        if kind == 'type':
            return self.expr(parts[0], ctx) if parts else self.at(node, Name(self.text(node), ctx))
        if kind == 'generic_type':
            # list[T] where a type is written, as in `type X = list[T]`.
            args = [self.expr(c) for c in self.named(parts[1])]
            index = args[0]
            if len(args) > 1:
                index = Tuple(args, Load())
                index.lineno, index.col_offset = args[0].lineno, args[0].col_offset
                index.end_lineno = args[-1].end_lineno
                index.end_col_offset = args[-1].end_col_offset
            return self.at(node, Subscript(self.expr(parts[0]), index, ctx or Load()))
        return self.at(node, Expr_([self.expr(c) for c in parts]))

    def _trailing_comma(self, node):
        # a[1,] is a tuple of one.
        tokens = [t for t in self.tokens(node) if t in (',', ']')]
        return len(tokens) >= 2 and tokens[-2] == ','

    def slice_of(self, node):
        if node[0] != 'slice':
            return self.expr(node)
        bounds = [None, None, None]
        place = 0
        for c in node[8]:
            if not c[2]:
                if self.text(c) == ':':
                    place += 1
                continue
            bounds[place] = self.expr(c)
        return self.at(node, Slice(*bounds))

    def call(self, node):
        function = self.expr(self.field(node, 'function'))
        arguments = self.field(node, 'arguments')
        if arguments[0] == 'generator_expression':
            return Call(function, [self.expr(arguments)], [])
        args, keywords = [], []
        for a in self.named(arguments):
            if a[0] == 'keyword_argument':
                keywords.append(self.at(a, keyword(self.text(self.field(a, 'name')),
                                                   self.expr(self.field(a, 'value')))))
            elif a[0] == 'dictionary_splat':
                keywords.append(self.at(a, keyword(None, self.expr(self.named(a)[0]))))
            else:
                args.append(self.expr(a))
        return Call(function, args, keywords)

    def comprehension_of(self, node):
        kind = node[0]
        generators = []
        for c in self.named(node)[1:]:
            if c[0] == 'for_in_clause':
                targets = self.fields(c, 'left')
                target = (self.expr(targets[0], Store()) if len(targets) == 1
                          else Tuple([self.expr(t, Store()) for t in targets], Store()))
                iters = self.fields(c, 'right')
                iterable = (self.expr(iters[0]) if len(iters) == 1
                            else Tuple([self.expr(t) for t in iters], Load()))
                generators.append(comprehension(target, iterable, [], int(self.is_async(c))))
            elif c[0] == 'if_clause':
                generators[-1].ifs.append(self.expr(self.named(c)[0]))
        body = self.field(node, 'body')
        if kind == 'dictionary_comprehension':
            return DictComp(self.expr(self.field(body, 'key')),
                            self.expr(self.field(body, 'value')), generators)
        made = {'list_comprehension': ListComp, 'set_comprehension': SetComp,
                'generator_expression': GeneratorExp}[kind]
        return made(self.expr(body), generators)

    # Strings.

    def string(self, node):
        pieces = [node] if node[0] == 'string' else [c for c in self.named(node)
                                                     if c[0] == 'string']
        if not any(self._formatted(p) for p in pieces):
            text = self.text(node)
            value = literal_eval(text) if node[0] == 'string' else literal_eval(
                ' '.join(self.text(p) for p in pieces))
            kind = 'u' if self.text(pieces[0])[:1] == 'u' else None
            return self.at(node, Constant(value, kind))
        values = []
        for p in pieces:
            self._string_values(p, values)
        return self.at(node, JoinedStr(self._merged(values)))

    def _formatted(self, piece):
        for c in piece[8]:
            if c[0] == 'string_start':
                return 'f' in self.text(c).lower()
        return False

    def _string_values(self, piece, values):
        start = ''
        for c in piece[8]:
            if c[0] == 'string_start':
                start = self.text(c)
        prefix = ''.join(ch for ch in start if ch.isalpha() and ch.lower() != 'f')
        quote = start[len(prefix) + ('f' in start.lower()):]
        formatted = 'f' in start.lower()
        for c in piece[8]:
            if c[0] in ('string_start', 'string_end'):
                continue
            if c[0] == 'interpolation':
                self.interpolation(c, values, (prefix, quote))
            elif c[2] or c[0] in ('string_content', 'escape_sequence'):
                text = self.text(c)
                if formatted:
                    text = text.replace('{{', '{').replace('}}', '}')
                values.append(self.at(c, Constant(literal_eval(prefix + quote + text + quote),
                                                  None)))

    def interpolation(self, node, values, quoting=('', "'")):
        expression = self.field(node, 'expression')
        value = self.expr(expression)
        conversion = self.field(node, 'type_conversion')
        spec = self.field(node, 'format_specifier')
        after = [c for c in node[8] if self.span(c)[0] >= self.span(expression)[1]]
        if after and not after[0][2] and self.text(after[0]) == '=':
            # f"{x=}" writes its own text, through the `=` and the spaces
            # after it, before the value, and shows the value's repr unless
            # told otherwise.
            start, end = self.span(node)[0] + 1, self.span(after[1])[0]
            values.append(self.place(Constant(self._data[start:end].decode(), None),
                                     start, self.span(after[0])[1]))
            if conversion is None and spec is None:
                conversion = 114
        if not isinstance(conversion, int):
            conversion = _CONVERSIONS.get(self.text(conversion), -1) if conversion else -1
        format_spec = None
        if spec is not None:
            # The spec's text runs between its nested `{...}` fields, which
            # are its only nodes besides the `:` that opens it.
            parts = []
            at, end = self.span(spec)
            for c in spec[8]:
                c_start, c_end = self.span(c)
                if not c[2] and self.text(c) == ':' and c_start == at:
                    at = c_end
                    continue
                if c[0] == 'format_expression':
                    if c_start > at:
                        parts.append(self._spec_text(at, c_start, quoting))
                    # A nested field is a field like any other: its own
                    # conversion, spec and `=`.
                    self.interpolation(c, parts, quoting)
                    at = c_end
            if end > at:
                parts.append(self._spec_text(at, end, quoting))
            format_spec = self.at(spec, JoinedStr(self._merged(parts)))
        values.append(self.at(node, FormattedValue(value, conversion, format_spec)))

    def _spec_text(self, start, end, quoting):
        """Literal text of a format spec, with its escapes read unless the
        string is raw."""
        prefix, _ = quoting
        text = self._data[start:end].decode()
        if 'r' not in prefix.lower():
            text = _unescaped(text)
        return self.place(Constant(text, None), start, end)

    def place(self, made, start, end):
        """Locates `made` at the source's bytes start..end."""
        made.lineno, made.col_offset = self._line_col(start)
        made.end_lineno, made.end_col_offset = self._line_col(end)
        return made

    def _line_col(self, at):
        low, high = 0, len(self._starts) - 1
        while low < high:
            mid = (low + high + 1) // 2
            if self._starts[mid] <= at:
                low = mid
            else:
                high = mid - 1
        return low + 1, at - self._starts[low]

    def type_params(self, node):
        """The `[T: bound, *Ts, **P]` of a function, class or type alias."""
        if node is None:
            return []
        params = []
        for t in self.named(node):
            inner = self.named(t)[0] if self.named(t) else t
            if inner[0] == 'constrained_type':
                name, bound = self.named(inner)
                made = TypeVar(self.text(name), self.expr(bound), None)
            elif inner[0] == 'splat_type':
                made = (ParamSpec if '**' in self.tokens(inner) else TypeVarTuple)(
                    self.text(self.named(inner)[0]), None)
            else:
                made = TypeVar(self.text(inner), None, None)
            params.append(self.at(t, made))
        return params

    def _merged(self, values):
        merged = []
        for v in values:
            if (isinstance(v, Constant) and merged and isinstance(merged[-1], Constant)):
                joined = Constant(merged[-1].value + v.value, None)
                for name in ('lineno', 'col_offset'):
                    if hasattr(merged[-1], name):
                        setattr(joined, name, getattr(merged[-1], name))
                for name in ('end_lineno', 'end_col_offset'):
                    if hasattr(v, name):
                        setattr(joined, name, getattr(v, name))
                merged[-1] = joined
            elif not (isinstance(v, Constant) and v.value == ''):
                merged.append(v)
        return merged

    # Parameters.

    def arguments(self, params):
        made = arguments([], [], None, [], [], None, [])
        if params is None:
            return made
        positional = made.args
        keyword_only = False
        for p in self.named(params):
            kind = p[0]
            if kind == 'positional_separator':
                made.posonlyargs = made.args
                made.args = positional = []
                continue
            if kind == 'keyword_separator':
                keyword_only = True
                continue
            if kind in ('list_splat_pattern', 'dictionary_splat_pattern') or (
                    kind == 'typed_parameter' and self.named(p)[0][0] in (
                        'list_splat_pattern', 'dictionary_splat_pattern')):
                inner = p if kind != 'typed_parameter' else self.named(p)[0]
                name = self.named(inner)[0]
                annotation = self.field(p, 'type') if kind == 'typed_parameter' else None
                made_arg = self.at(name, arg(self.text(name),
                                             self.expr(annotation) if annotation else None, None))
                if inner[0] == 'list_splat_pattern':
                    made.vararg = made_arg
                    keyword_only = True
                else:
                    made.kwarg = made_arg
                continue
            if kind == 'identifier':
                name, annotation, default = p, None, None
            elif kind == 'typed_parameter':
                name, annotation, default = self.named(p)[0], self.field(p, 'type'), None
            else:
                name = self.field(p, 'name')
                annotation = self.field(p, 'type')
                default = self.field(p, 'value')
            made_arg = self.at(name, arg(self.text(name),
                                         self.expr(annotation) if annotation else None, None))
            if keyword_only:
                made.kwonlyargs.append(made_arg)
                made.kw_defaults.append(self.expr(default) if default else None)
            else:
                positional.append(made_arg)
                if default:
                    made.defaults.append(self.expr(default))
        return made

    # Statements.

    def block(self, node):
        if node is None:
            return []
        if node[0] in ('block', 'module'):
            out = []
            for s in self.named(node):
                out.extend(self.stmts(s))
            return out
        return self.stmts(node)

    def stmts(self, node):
        # A line of simple statements separated by `;` is several.
        made = self.stmt(node)
        return made if isinstance(made, list) else [made]

    def target(self, node, ctx):
        return self.expr(node, ctx)

    def stmt(self, node):
        kind = node[0]
        parts = self.named(node)
        if kind == 'expression_statement':
            if len(parts) > 1:
                return self.at(node, Expr(self.at(node, Tuple([self.expr(c) for c in parts],
                                                              Load()))))
            first = parts[0]
            if first[0] == 'assignment':
                return self.at(node, self.assignment(first))
            if first[0] == 'augmented_assignment':
                op = _BINARY[self.text(self.field(first, 'operator'))[:-1]]()
                return self.at(node, AugAssign(self.target(self.field(first, 'left'), Store()),
                                               op, self.expr(self.field(first, 'right'))))
            return self.at(node, Expr(self.expr(first)))
        if kind == 'return_statement':
            return self.at(node, Return(self.expr(parts[0]) if parts else None))
        if kind == 'pass_statement':
            return self.at(node, Pass())
        if kind == 'break_statement':
            return self.at(node, Break())
        if kind == 'continue_statement':
            return self.at(node, Continue())
        if kind == 'decorated_definition':
            made = self.stmt(self.field(node, 'definition'))
            made.decorator_list = [self.expr(self.named(d)[0]) for d in parts
                                   if d[0] == 'decorator']
            # The definition keeps its own place: its `def` or `class` line.
            return made
        if kind == 'function_definition':
            made = (AsyncFunctionDef if self.is_async(node) else FunctionDef)(
                self.text(self.field(node, 'name')),
                self.arguments(self.field(node, 'parameters')),
                self.block(self.field(node, 'body')), [],
                self.expr(self.field(node, 'return_type'))
                if self.field(node, 'return_type') else None, None,
                self.type_params(self.field(node, 'type_parameters')))
            return self.at(node, made)
        if kind == 'class_definition':
            bases, keywords = [], []
            supers = self.field(node, 'superclasses')
            if supers is not None:
                for a in self.named(supers):
                    if a[0] == 'keyword_argument':
                        keywords.append(self.at(a, keyword(self.text(self.field(a, 'name')),
                                                           self.expr(self.field(a, 'value')))))
                    elif a[0] == 'dictionary_splat':
                        keywords.append(self.at(a, keyword(None, self.expr(self.named(a)[0]))))
                    else:
                        bases.append(self.expr(a))
            return self.at(node, ClassDef(self.text(self.field(node, 'name')), bases, keywords,
                                          self.block(self.field(node, 'body')), [],
                                          self.type_params(self.field(node, 'type_parameters'))))
        if kind == 'type_alias_statement':
            left = self.named(self.field(node, 'left'))[0]
            params = []
            if left[0] == 'generic_type':
                params = self.type_params(self.named(left)[1])
                left = self.named(left)[0]
            return self.at(node, TypeAlias(self.at(left, Name(self.text(left), Store())), params,
                                           self.expr(self.field(node, 'right'))))
        if kind == 'if_statement':
            return self.at(node, self.if_of(node, self.fields(node, 'alternative')))
        if kind == 'for_statement':
            made = (AsyncFor if self.is_async(node) else For)(
                self.target(self.field(node, 'left'), Store()),
                self.expr(self.field(node, 'right')),
                self.block(self.field(node, 'body')),
                self.else_of(self.field(node, 'alternative')), None)
            return self.at(node, made)
        if kind == 'while_statement':
            return self.at(node, While(self.expr(self.field(node, 'condition')),
                                       self.block(self.field(node, 'body')),
                                       self.else_of(self.field(node, 'alternative'))))
        if kind == 'with_statement':
            items = []
            for clause in parts:
                if clause[0] != 'with_clause':
                    continue
                for item in self.named(clause):
                    value = self.field(item, 'value') or self.named(item)[0]
                    if value[0] == 'as_pattern':
                        context = self.expr(self.named(value)[0])
                        alias_node = self.field(value, 'alias')
                        target = self.target(self.named(alias_node)[0], Store())
                        items.append(withitem(context, target))
                    else:
                        items.append(withitem(self.expr(value), None))
            made = (AsyncWith if self.is_async(node) else With)(
                items, self.block(self.field(node, 'body')), None)
            return self.at(node, made)
        if kind == 'try_statement':
            handlers, orelse, finalbody = [], [], []
            star = False
            for c in parts:
                if c[0] in ('except_clause', 'except_group_clause'):
                    star = star or c[0] == 'except_group_clause'
                    handlers.append(self.handler(c))
                elif c[0] == 'else_clause':
                    orelse = self.else_of(c)
                elif c[0] == 'finally_clause':
                    finalbody = self.block(self.named(c)[0])
            made = (TryStar if star else Try)(self.block(self.field(node, 'body')), handlers,
                                              orelse, finalbody)
            return self.at(node, made)
        if kind == 'raise_statement':
            cause = self.field(node, 'cause')
            exc = [c for c in parts if c[1] != 'cause']
            return self.at(node, Raise(self.expr(exc[0]) if exc else None,
                                       self.expr(cause) if cause else None))
        if kind == 'assert_statement':
            return self.at(node, Assert(self.expr(parts[0]),
                                        self.expr(parts[1]) if len(parts) > 1 else None))
        if kind == 'delete_statement':
            target = parts[0]
            targets = (self.named(target) if target[0] == 'expression_list' else [target])
            return self.at(node, Delete([self.expr(t, Del()) for t in targets]))
        if kind == 'import_statement':
            return self.at(node, Import([self.alias_of(c) for c in parts]))
        if kind == 'import_from_statement':
            module_node = self.field(node, 'module_name')
            level = 0
            module = None
            if module_node[0] == 'relative_import':
                for c in self.named(module_node):
                    if c[0] == 'import_prefix':
                        level = len(self.text(c).strip())
                    else:
                        module = self.text(c)
            else:
                module = self.text(module_node)
            names = [c for c in parts if c[1] != 'module_name']
            if names and names[0][0] == 'wildcard_import':
                aliases = [self.at(names[0], alias('*', None))]
            else:
                aliases = [self.alias_of(c) for c in names]
            return self.at(node, ImportFrom(module, aliases, level))
        if kind == 'global_statement':
            return self.at(node, Global([self.text(c) for c in parts]))
        if kind == 'nonlocal_statement':
            return self.at(node, Nonlocal([self.text(c) for c in parts]))
        body = []
        for c in parts:
            if c[0] == 'block':
                body.extend(self.block(c))
            elif c[0].endswith('statement') or c[0].endswith('definition'):
                body.extend(self.stmts(c))
        return self.at(node, Stmt(kind, body))

    def assignment(self, node):
        targets = []
        while True:
            targets.append(self.target(self.field(node, 'left'), Store()))
            annotation = self.field(node, 'type')
            right = self.field(node, 'right')
            if annotation is not None:
                target = targets[0]
                simple = int(isinstance(target, Name)
                             and self.field(node, 'left')[0] == 'identifier')
                return AnnAssign(target, self.expr(annotation),
                                 self.expr(right) if right else None, simple)
            if right is not None and right[0] == 'assignment':
                node = right
                continue
            return Assign(targets, self.expr(right), None)

    def if_of(self, node, alternatives):
        orelse = []
        if alternatives:
            first = alternatives[0]
            if first[0] == 'elif_clause':
                orelse = [self.at(first, self.if_of(first, alternatives[1:]))]
            else:
                orelse = self.else_of(first)
        return If(self.expr(self.field(node, 'condition')),
                  self.block(self.field(node, 'consequence')), orelse)

    def else_of(self, node):
        if node is None:
            return []
        body = self.field(node, 'body') or self.named(node)[0]
        return self.block(body)

    def handler(self, node):
        kind, name = None, None
        value = self.field(node, 'value')
        named = [c for c in self.named(node) if c[0] != 'block']
        if value is None and named:
            value = named[0]
        if value is not None:
            if value[0] == 'as_pattern':
                kind = self.expr(self.named(value)[0])
                alias_node = self.field(value, 'alias')
                name = self.text(self.named(alias_node)[0])
            else:
                kind = self.expr(value)
            alias_node = self.field(node, 'alias')
            if alias_node is not None:
                name = self.text(alias_node)
        body = [c for c in self.named(node) if c[0] == 'block']
        return self.at(node, ExceptHandler(kind, name, self.block(body[0]) if body else []))

    def alias_of(self, node):
        if node[0] == 'aliased_import':
            return self.at(node, alias(self.text(self.field(node, 'name')),
                                       self.text(self.field(node, 'alias'))))
        return self.at(node, alias(self.text(node), None))


def parse(source, filename='<unknown>', mode='exec', **kwargs):
    if isinstance(source, bytes):
        source = source.decode()
    reader = _Reader(source)
    tree = _parse_tree(source)
    module = tree if tree[0] == 'module' else next(
        (c for c in tree[8] if c[0] == 'module'), tree)
    if mode == 'eval':
        node = reader.named(module)[0]
        while node[0] == 'expression_statement':
            parts = reader.named(node)
            if len(parts) > 1:
                made = Expression(reader.at(node, Tuple([reader.expr(c) for c in parts],
                                                        Load())))
                break
            node = parts[0]
        else:
            made = Expression(reader.expr(node))
    else:
        made = Module(reader.block(module), [])
        if mode == 'single':
            made = Interactive(made.body)
    made._source = source
    return made


def iter_fields(node):
    for name in node._fields:
        if hasattr(node, name):
            yield name, getattr(node, name)


def iter_child_nodes(node):
    for _, value in iter_fields(node):
        if isinstance(value, AST):
            yield value
        elif isinstance(value, list):
            for item in value:
                if isinstance(item, AST):
                    yield item


def walk(node):
    from collections import deque
    todo = deque([node])
    while todo:
        node = todo.popleft()
        todo.extend(iter_child_nodes(node))
        yield node


class NodeVisitor:
    def visit(self, node):
        method = 'visit_' + node.__class__.__name__
        return getattr(self, method, self.generic_visit)(node)

    def generic_visit(self, node):
        for child in iter_child_nodes(node):
            self.visit(child)


def dump(node, annotate_fields=True, include_attributes=False, *, indent=None,
         show_empty=False):
    """The tree as CPython 3.13 shows it: a field that is None or an empty
    list is left out (a Constant's value is not)."""
    if indent is not None and not isinstance(indent, str):
        indent = ' ' * indent

    def _format(node, level=0):
        if indent is not None:
            level += 1
            prefix = '\n' + indent * level
            sep = ',\n' + indent * level
        else:
            prefix = ''
            sep = ', '
        if isinstance(node, AST):
            args = []
            allsimple = True
            keywords = annotate_fields
            for name in node._fields:
                if not hasattr(node, name):
                    keywords = True
                    continue
                value = getattr(node, name)
                if (not show_empty and (value is None or value == [])
                        and not (isinstance(node, Constant) and name == 'value')):
                    keywords = True
                    continue
                value, simple = _format(value, level)
                allsimple = allsimple and simple
                if keywords:
                    args.append('%s=%s' % (name, value))
                else:
                    args.append(value)
            if include_attributes and node._attributes:
                for name in node._attributes:
                    if not hasattr(node, name):
                        continue
                    value = getattr(node, name)
                    if value is None and name in ('end_lineno', 'end_col_offset'):
                        continue
                    value, simple = _format(value, level)
                    allsimple = allsimple and simple
                    args.append('%s=%s' % (name, value))
            if allsimple and len(args) <= 3:
                return '%s(%s)' % (node.__class__.__name__, ', '.join(args)), not args
            return '%s(%s%s)' % (node.__class__.__name__, prefix, sep.join(args)), False
        elif isinstance(node, list):
            if not node:
                return '[]', True
            return '[%s%s]' % (prefix, sep.join(_format(x, level)[0] for x in node)), False
        return repr(node), True

    if not isinstance(node, AST):
        raise TypeError('expected AST, got %r' % node.__class__.__name__)
    return _format(node)[0]
