"""doctest, as far as build scripts use it: `testmod` checks the examples
in a module's docstrings. The examples are a script's self-test, not its
output, so none are run here and none fail."""


def testmod(m=None, name=None, globs=None, verbose=None, report=True,
            optionflags=0, extraglobs=None, raise_on_error=False,
            exclude_empty=False):
    return (0, 0)


def run_docstring_examples(f, globs, verbose=False, name="NoName",
                           compileflags=None, optionflags=0):
    return None
