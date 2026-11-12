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

Module = _define('Module', ('body', 'type_ignores'), mod)
Expression = _define('Expression', ('body',), mod)
Interactive = _define('Interactive', ('body',), mod)

Name = _define('Name', ('id', 'ctx'), expr)
Constant = _define('Constant', ('value', 'kind'), expr)
Attribute = _define('Attribute', ('value', 'attr', 'ctx'), expr)
Call = _define('Call', ('func', 'args', 'keywords'), expr)
BoolOp = _define('BoolOp', ('op', 'values'), expr)
BinOp = _define('BinOp', ('left', 'op', 'right'), expr)
UnaryOp = _define('UnaryOp', ('op', 'operand'), expr)
Compare = _define('Compare', ('left', 'ops', 'comparators'), expr)
Subscript = _define('Subscript', ('value', 'slice', 'ctx'), expr)
Slice = _define('Slice', ('lower', 'upper', 'step'), expr)
List = _define('List', ('elts', 'ctx'), expr)
Tuple = _define('Tuple', ('elts', 'ctx'), expr)
Set = _define('Set', ('elts',), expr)
Dict = _define('Dict', ('keys', 'values'), expr)
IfExp = _define('IfExp', ('test', 'body', 'orelse'), expr)
Lambda = _define('Lambda', ('args', 'body'), expr)
Starred = _define('Starred', ('value', 'ctx'), expr)
JoinedStr = _define('JoinedStr', ('values',), expr)
NamedExpr = _define('NamedExpr', ('target', 'value'), expr)
Await = _define('Await', ('value',), expr)
Yield = _define('Yield', ('value',), expr)
Expr_ = _define('Expr_', ('parts',), expr)

Expr = _define('Expr', ('value',), stmt)
Assign = _define('Assign', ('targets', 'value'), stmt)
Return = _define('Return', ('value',), stmt)
Pass = _define('Pass', (), stmt)
Break = _define('Break', (), stmt)
Continue = _define('Continue', (), stmt)
Stmt = _define('Stmt', ('kind', 'body'), stmt)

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
keyword = _define('keyword', ('arg', 'value'))
arguments = _define('arguments', ('args',))
arg = _define('arg', ('arg',))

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


class _Reader:
    def __init__(self, source):
        self.source = source

    def at(self, node, made):
        _, _, _, _, line, col, end_line, end_col, _ = node
        made.lineno, made.col_offset = line, col
        made.end_lineno, made.end_col_offset = end_line, end_col
        return made

    def named(self, node):
        return [c for c in node[8] if c[2]]

    def text(self, node):
        if node[3] is not None:
            return node[3]
        lines = self.source.splitlines(keepends=True)
        start = sum(len(l.encode()) for l in lines[:node[4] - 1]) + node[5]
        end = sum(len(l.encode()) for l in lines[:node[6] - 1]) + node[7]
        return self.source.encode()[start:end].decode()

    def field(self, node, name):
        for c in node[8]:
            if c[1] == name:
                return c
        return None

    def expr(self, node, ctx=None):
        kind = node[0]
        ctx = ctx or Load()
        parts = self.named(node)
        if kind == 'identifier':
            return self.at(node, Name(self.text(node), ctx))
        if kind in ('integer', 'float', 'string', 'concatenated_string',
                    'true', 'false', 'none', 'ellipsis'):
            text = self.text(node)
            value = ... if kind == 'ellipsis' else literal_eval(text)
            return self.at(node, Constant(value, None))
        if kind == 'parenthesized_expression':
            return self.expr(parts[0], ctx)
        if kind == 'attribute':
            return self.at(node, Attribute(
                self.expr(self.field(node, 'object')),
                self.text(self.field(node, 'attribute')), ctx))
        if kind == 'call':
            args, keywords = [], []
            for a in self.named(self.field(node, 'arguments')):
                if a[0] == 'keyword_argument':
                    keywords.append(keyword(self.text(self.field(a, 'name')),
                                            self.expr(self.field(a, 'value'))))
                elif a[0] == 'dictionary_splat':
                    keywords.append(keyword(None, self.expr(self.named(a)[0])))
                else:
                    args.append(self.expr(a))
            return self.at(node, Call(self.expr(self.field(node, 'function')),
                                      args, keywords))
        if kind == 'boolean_operator':
            op = And() if self.text(self.field(node, 'operator')) == 'and' else Or()
            return self.at(node, BoolOp(op, [self.expr(self.field(node, 'left')),
                                             self.expr(self.field(node, 'right'))]))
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
            return self.at(node, Subscript(self.expr(self.field(node, 'value')),
                                           self.expr(self.field(node, 'subscript')), ctx))
        if kind in ('list', 'tuple', 'expression_list', 'set'):
            elts = [self.expr(c, ctx) for c in parts]
            made = {'list': List, 'set': Set}.get(kind, Tuple)
            return self.at(node, made(elts) if made is Set else made(elts, ctx))
        if kind == 'dictionary':
            pairs = [p for p in parts if p[0] == 'pair']
            return self.at(node, Dict([self.expr(self.field(p, 'key')) for p in pairs],
                                      [self.expr(self.field(p, 'value')) for p in pairs]))
        if kind == 'conditional_expression':
            body, test, orelse = (self.expr(c) for c in parts)
            return self.at(node, IfExp(test, body, orelse))
        if kind == 'list_splat':
            return self.at(node, Starred(self.expr(parts[0]), ctx))
        return self.at(node, Expr_([self.expr(c) for c in parts]))

    def stmt(self, node):
        kind = node[0]
        parts = self.named(node)
        if kind == 'expression_statement':
            if parts and parts[0][0] == 'assignment':
                a = parts[0]
                value = self.field(a, 'right')
                return self.at(node, Assign([self.expr(self.field(a, 'left'), Store())],
                                            self.expr(value) if value else None))
            return self.at(node, Expr(self.expr(parts[0])))
        if kind == 'return_statement':
            return self.at(node, Return(self.expr(parts[0]) if parts else None))
        if kind == 'pass_statement':
            return self.at(node, Pass())
        if kind == 'break_statement':
            return self.at(node, Break())
        if kind == 'continue_statement':
            return self.at(node, Continue())
        body = []
        for c in parts:
            if c[0] == 'block':
                body.extend(self.stmt(s) for s in self.named(c))
            elif c[0].endswith('statement') or c[0].endswith('definition'):
                body.append(self.stmt(c))
        return self.at(node, Stmt(kind, body))


def parse(source, filename='<unknown>', mode='exec', **kwargs):
    if isinstance(source, bytes):
        source = source.decode()
    reader = _Reader(source)
    tree = _parse_tree(source)
    statements = reader.named(tree)
    if mode == 'eval':
        node = statements[0]
        while node[0] == 'expression_statement':
            node = reader.named(node)[0]
        made = Expression(reader.expr(node))
    else:
        made = Module([reader.stmt(s) for s in statements], [])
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


def dump(node, annotate_fields=True, include_attributes=False, **kwargs):
    return repr(node)
