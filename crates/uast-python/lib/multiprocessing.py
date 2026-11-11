"""Process pools, with the work done in this process, one task after
another: the results are the same, only not concurrent."""

import os


def cpu_count():
    return os.cpu_count()


_start_method = 'fork'


def get_start_method(allow_none=False):
    return _start_method


def set_start_method(method, force=False):
    global _start_method
    _start_method = method


def get_all_start_methods():
    return ['fork', 'spawn', 'forkserver']


class _Result:

    def __init__(self, value, error):
        self._value = value
        self._error = error

    def get(self, timeout=None):
        if self._error is not None:
            raise self._error
        return self._value

    def wait(self, timeout=None):
        pass

    def ready(self):
        return True

    def successful(self):
        return self._error is None


class Pool:

    def __init__(self, processes=None, initializer=None, initargs=(),
                 maxtasksperchild=None):
        if initializer is not None:
            initializer(*initargs)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False

    def map(self, func, iterable, chunksize=None):
        return [func(x) for x in iterable]

    def starmap(self, func, iterable, chunksize=None):
        return [func(*x) for x in iterable]

    def imap(self, func, iterable, chunksize=1):
        for x in iterable:
            yield func(x)

    def imap_unordered(self, func, iterable, chunksize=1):
        for x in iterable:
            yield func(x)

    def apply(self, func, args=(), kwds={}):
        return func(*args, **kwds)

    def apply_async(self, func, args=(), kwds={}, callback=None,
                    error_callback=None):
        try:
            value = func(*args, **kwds)
        except Exception as e:
            if error_callback is not None:
                error_callback(e)
            return _Result(None, e)
        if callback is not None:
            callback(value)
        return _Result(value, None)

    def map_async(self, func, iterable, chunksize=None, callback=None,
                  error_callback=None):
        return self.apply_async(self.map, (func, iterable), {}, callback,
                                error_callback)

    def close(self):
        pass

    def join(self):
        pass

    def terminate(self):
        pass
