"""_thread: the program runs on one thread, whose locks are threading's."""

from threading import Lock, get_ident

LockType = Lock
RLock = Lock
error = RuntimeError
TIMEOUT_MAX = 4294967.0


def allocate_lock():
    return Lock()


def get_native_id():
    return get_ident()
