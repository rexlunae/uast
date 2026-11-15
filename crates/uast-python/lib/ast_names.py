"""_ast: the node classes of Python's syntax trees, and the compile()
flag that asks for one (PyCF_ONLY_AST); the ast module is built on it."""

from ast import *  # noqa: F401,F403
from ast import AST, PyCF_ONLY_AST, PyCF_TYPE_COMMENTS, PyCF_ALLOW_TOP_LEVEL_AWAIT  # noqa: F401
