"""timeit: how long a statement takes to run, by the clock that measures
spans (time.perf_counter)."""

import time

_globals = globals

__all__ = ["Timer", "timeit", "repeat", "default_timer"]

default_timer = time.perf_counter
default_number = 1000000
default_repeat = 5

dummy_src_name = "<timeit-src>"


_template = """
def inner(_it, _timer{init}):
    {setup}
    _t0 = _timer()
    for _i in _it:
        {stmt}
        pass
    _t1 = _timer()
    return _t1 - _t0
"""


def reindent(src, indent):
    return src.replace("\n", "\n" + " " * indent)


def _piece(code, name, local_ns):
    """`code` as the source it adds to the timing function: its own text, or
    a call to it when it is a callable."""
    if isinstance(code, str):
        # Each is compiled alone first, so its syntax errors name it.
        compile(code, dummy_src_name, "exec")
        return reindent(code, 4 if name == "_setup" else 8), ""
    if callable(code):
        local_ns[name] = code
        return name + "()", ", " + name + "=" + name
    raise ValueError(name[1:] + " is neither a string nor callable")


class Timer:
    """Times `stmt` after running `setup` once. As in CPython, both run in
    one function's local scope, so neither changes `globals`."""

    def __init__(self, stmt="pass", setup="pass", timer=default_timer, globals=None):
        self.timer = timer
        local_ns = {}
        global_ns = _globals() if globals is None else globals
        stmt, init_stmt = _piece(stmt, "_stmt", local_ns)
        setup, init_setup = _piece(setup, "_setup", local_ns)
        src = _template.format(stmt=stmt, setup=setup, init=init_setup + init_stmt)
        self.src = src
        code = compile(src, dummy_src_name, "exec")
        exec(code, global_ns, local_ns)
        self.inner = local_ns["inner"]

    def timeit(self, number=default_number):
        return self.inner(range(number), self.timer)

    def repeat(self, repeat=default_repeat, number=default_number):
        return [self.timeit(number) for _ in range(repeat)]

    def autorange(self, callback=None):
        i = 1
        while True:
            for j in 1, 2, 5:
                number = i * j
                time_taken = self.timeit(number)
                if callback:
                    callback(number, time_taken)
                if time_taken >= 0.2:
                    return (number, time_taken)
            i *= 10

    def print_exc(self, file=None):
        import traceback
        traceback.print_exc(file=file)


def timeit(stmt="pass", setup="pass", timer=default_timer, number=default_number,
           globals=None):
    return Timer(stmt, setup, timer, globals).timeit(number)


def repeat(stmt="pass", setup="pass", timer=default_timer, repeat=default_repeat,
           number=default_number, globals=None):
    return Timer(stmt, setup, timer, globals).repeat(repeat, number)
