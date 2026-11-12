"""atexit: functions run when the interpreter ends, as CPython runs them.

They run after the program ends, whether it returned, called sys.exit or
raised, the last registered first. One that raises is reported on
standard error, the rest still run, and the program's exit status is kept.
Running them is the script runner's: it calls _run_exitfuncs when the
program has ended, if this module was imported."""

import sys

_exitfuncs = []


def register(func, /, *args, **kwargs):
    if not callable(func):
        raise TypeError("the first argument must be callable")
    _exitfuncs.append((func, args, kwargs))
    return func


def unregister(func, /):
    _exitfuncs[:] = [entry for entry in _exitfuncs if entry[0] != func]


def _clear():
    del _exitfuncs[:]


def _ncallbacks():
    return len(_exitfuncs)


def _run_exitfuncs():
    while _exitfuncs:
        func, args, kwargs = _exitfuncs.pop()
        try:
            func(*args, **kwargs)
        except BaseException:
            # Where the report cannot be written (standard error closed,
            # or set to None), it is dropped, and the rest still run.
            err = sys.stderr
            if err is None:
                continue
            try:
                print("Exception ignored in atexit callback %r:" % (func,), file=err)
                import traceback

                traceback.print_exc(file=err)
            except BaseException:
                pass
