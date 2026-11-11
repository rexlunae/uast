"""Warning messages, shown on stderr."""

import sys

filters = []
_shown = set()


def formatwarning(message, category, filename, lineno, line=None):
    return '%s:%s: %s: %s\n' % (filename, lineno, category.__name__, message)


def showwarning(message, category, filename, lineno, file=None, line=None):
    if file is None:
        file = sys.stderr
    try:
        file.write(formatwarning(message, category, filename, lineno, line))
    except OSError:
        pass


def _action_for(message, category):
    text = str(message)
    for action, pattern, cls, _module, _lineno in filters:
        if not issubclass(category, cls):
            continue
        if pattern and not text.startswith(pattern):
            continue
        return action
    return 'default'


def warn(message, category=None, stacklevel=1, source=None):
    if isinstance(message, Warning):
        category = type(message)
    if category is None:
        category = UserWarning
    action = _action_for(message, category)
    if action == 'ignore':
        return
    if action == 'error':
        if isinstance(message, Warning):
            raise message
        raise category(message)
    # 'once' and 'module' show a text once. Where a warning comes from is
    # not known here, so 'default' (once per place) shows it every time
    # rather than hide it at a place it has not been shown.
    if action in ('once', 'module'):
        key = (str(message), category)
        if key in _shown:
            return
        _shown.add(key)
    showwarning(message, category, sys.argv[0] if sys.argv else '<unknown>', 0)


def warn_explicit(message, category, filename, lineno, module=None,
                  registry=None, module_globals=None, source=None):
    warn(message, category)


def filterwarnings(action, message='', category=Warning, module='', lineno=0,
                   append=False):
    entry = (action, message, category, module, lineno)
    if append:
        filters.append(entry)
    else:
        filters.insert(0, entry)


def simplefilter(action, category=Warning, lineno=0, append=False):
    filterwarnings(action, '', category, '', lineno, append)


def resetwarnings():
    del filters[:]


class catch_warnings:

    def __init__(self, record=False, module=None, action=None,
                 category=Warning, lineno=0, append=False):
        self._record = record
        self._action = action
        self._category = category
        self._lineno = lineno
        self._append = append

    def __enter__(self):
        global showwarning
        self._filters = list(filters)
        self._showwarning = showwarning
        if self._action is not None:
            simplefilter(self._action, self._category, self._lineno,
                         self._append)
        if self._record:
            log = []

            def record(message, category, filename, lineno, file=None,
                       line=None):
                log.append(WarningMessage(message, category, filename, lineno))
            showwarning = record
            return log
        return None

    def __exit__(self, *exc):
        global showwarning
        filters[:] = self._filters
        showwarning = self._showwarning
        return False


class WarningMessage:

    def __init__(self, message, category, filename, lineno, file=None,
                 line=None, source=None):
        self.message = message
        self.category = category
        self.filename = filename
        self.lineno = lineno
        self.file = file
        self.line = line
        self.source = source
