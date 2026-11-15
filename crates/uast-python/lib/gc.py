"""gc: the interpreter's cycle collector, which runs on its own as the
program goes: in the young generation, then in the values made since it
last looked at them all, and then in all values."""

import _gc

garbage = []
callbacks = []


def collect(generation=2):
    return _gc.collect()


def enable():
    _gc.enable()


def disable():
    _gc.disable()


def isenabled():
    return _gc.isenabled()


def get_count():
    return (_gc.count(), 0, 0)


def get_threshold():
    return (_gc.threshold(), 10, 10)


def set_threshold(threshold0, threshold1=None, threshold2=None):
    _gc.set_threshold(threshold0)


def get_stats():
    return [
        {"collections": runs, "collected": freed, "uncollectable": 0}
        for runs, freed in _gc.stats()
    ]


def get_objects(generation=None):
    return []


def get_referrers(*objs):
    return []


def get_referents(*objs):
    return []


def is_tracked(obj):
    return not isinstance(obj, (int, float, str, bytes, bool, type(None)))


def freeze():
    pass


def unfreeze():
    pass


def get_freeze_count():
    return 0
