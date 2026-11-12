"""signal: a program's signal handlers, as the program sets and reads them.

The interpreter delivers no signals from outside; a handler runs only
when the program raises its signal itself with `raise_signal`.
"""

SIG_DFL = 0
SIG_IGN = 1

SIGHUP = 1
SIGINT = 2
SIGQUIT = 3
SIGILL = 4
SIGTRAP = 5
SIGABRT = 6
SIGBUS = 7
SIGFPE = 8
SIGKILL = 9
SIGUSR1 = 10
SIGSEGV = 11
SIGUSR2 = 12
SIGPIPE = 13
SIGALRM = 14
SIGTERM = 15
SIGCHLD = 17
SIGCONT = 18
SIGSTOP = 19
SIGTSTP = 20
NSIG = 65


def default_int_handler(signalnum, frame):
    raise KeyboardInterrupt


_handlers = {SIGINT: default_int_handler}


def _check(signalnum):
    if not isinstance(signalnum, int) or isinstance(signalnum, bool):
        raise TypeError("signal number must be an integer")
    if signalnum < 1 or signalnum >= NSIG:
        raise ValueError("signal number out of range")


def getsignal(signalnum):
    _check(signalnum)
    return _handlers.get(signalnum, SIG_DFL)


def signal(signalnum, handler):
    _check(signalnum)
    if signalnum in (SIGKILL, SIGSTOP):
        raise OSError(22, "Invalid argument")
    if handler not in (SIG_DFL, SIG_IGN) and not callable(handler):
        raise TypeError(
            "signal handler must be signal.SIG_IGN, signal.SIG_DFL, or a callable object"
        )
    previous = getsignal(signalnum)
    _handlers[signalnum] = handler
    return previous


def raise_signal(signalnum):
    handler = getsignal(signalnum)
    if handler == SIG_IGN:
        return
    if handler == SIG_DFL:
        raise SystemExit(128 + signalnum)
    handler(signalnum, None)


def strsignal(signalnum):
    _check(signalnum)
    return _names.get(signalnum)


def valid_signals():
    return set(range(1, NSIG))


_names = {
    SIGHUP: "Hangup",
    SIGINT: "Interrupt",
    SIGQUIT: "Quit",
    SIGILL: "Illegal instruction",
    SIGTRAP: "Trace/breakpoint trap",
    SIGABRT: "Aborted",
    SIGBUS: "Bus error",
    SIGFPE: "Floating point exception",
    SIGKILL: "Killed",
    SIGUSR1: "User defined signal 1",
    SIGSEGV: "Segmentation fault",
    SIGUSR2: "User defined signal 2",
    SIGPIPE: "Broken pipe",
    SIGALRM: "Alarm clock",
    SIGTERM: "Terminated",
    SIGCHLD: "Child exited",
    SIGCONT: "Continued",
    SIGSTOP: "Stopped (signal)",
    SIGTSTP: "Stopped",
}
