"""importlib.machinery, as far as programs here use it: the loader of
source files and the suffixes it reads. The interpreter runs source only, so
no bytecode or extension module has a loader."""

import os
from importlib.abc import FileLoader, SourceLoader
from importlib.util import ModuleSpec, NamespaceLoader
from _frozen_importlib import BuiltinImporter, FrozenImporter, PathFinder

SOURCE_SUFFIXES = [".py"]
BYTECODE_SUFFIXES = []
EXTENSION_SUFFIXES = []


def all_suffixes():
    return SOURCE_SUFFIXES + BYTECODE_SUFFIXES + EXTENSION_SUFFIXES


class SourceFileLoader(FileLoader, SourceLoader):
    """Loads a module from its source file."""

    def path_stats(self, path):
        st = os.stat(path)
        return {"mtime": st.st_mtime, "size": st.st_size}
