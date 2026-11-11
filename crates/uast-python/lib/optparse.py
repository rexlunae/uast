"""optparse: the older command-line parser (a subset of CPython's)."""

import sys as _sys
import os as _os


class OptParseError(Exception):
    pass


class OptionError(OptParseError):
    pass


class BadOptionError(OptParseError):
    pass


class OptionValueError(OptParseError):
    pass


SUPPRESS_HELP = "SUPPRESS" + "HELP"
NO_DEFAULT = ("NO", "DEFAULT")

_CONVERT = {"string": str, "str": str, "int": int, "long": int,
            "float": float, "choice": str}


class Values:
    def __init__(self, defaults=None):
        if defaults:
            for key in defaults:
                setattr(self, key, defaults[key])

    def ensure_value(self, attr, value):
        if getattr(self, attr, None) is None:
            setattr(self, attr, value)
        return getattr(self, attr)

    def __eq__(self, other):
        return isinstance(other, Values) and vars(self) == vars(other)

    def __repr__(self):
        return "<Values at 0x0: %r>" % (vars(self),)


class Option:
    def __init__(self, *opts, action="store", type=None, dest=None,
                 default=NO_DEFAULT, nargs=None, const=None, choices=None,
                 callback=None, callback_args=None, callback_kwargs=None,
                 help=None, metavar=None):
        self.short_opts = [o for o in opts if not o.startswith("--")]
        self.long_opts = [o for o in opts if o.startswith("--")]
        self.action = action
        if type is None and action in ("store", "append") and choices is not None:
            type = "choice"
        if type is None and action in ("store", "append"):
            type = "string"
        self.type = type
        if dest is None and action in ("store", "append", "store_true",
                                       "store_false", "store_const",
                                       "append_const", "count", "callback"):
            if self.long_opts:
                dest = self.long_opts[0][2:].replace("-", "_")
            elif self.short_opts:
                dest = self.short_opts[0][1]
        self.dest = dest
        self.default = default
        if nargs is None and action in ("store", "append"):
            nargs = 1
        self.nargs = nargs
        self.const = const
        self.choices = choices
        self.callback = callback
        self.callback_args = callback_args or ()
        self.callback_kwargs = callback_kwargs or {}
        self.help = help
        self.metavar = metavar

    def takes_value(self):
        return self.type is not None and self.action != "callback" or (
            self.action == "callback" and self.nargs)

    def convert(self, opt, value):
        if self.type == "choice" and self.choices is not None and value not in self.choices:
            raise OptionValueError(
                "option %s: invalid choice: %r (choose from %s)"
                % (opt, value, ", ".join([repr(c) for c in self.choices])))
        convert = _CONVERT.get(self.type, str)
        try:
            return convert(value)
        except ValueError:
            raise OptionValueError(
                "option %s: invalid %s value: %r" % (opt, self.type, value))

    def names(self):
        return self.short_opts + self.long_opts

    def take_action(self, opt, value, values, parser):
        action = self.action
        if action == "store":
            setattr(values, self.dest, value)
        elif action == "store_const":
            setattr(values, self.dest, self.const)
        elif action == "store_true":
            setattr(values, self.dest, True)
        elif action == "store_false":
            setattr(values, self.dest, False)
        elif action == "append":
            values.ensure_value(self.dest, []).append(value)
        elif action == "append_const":
            values.ensure_value(self.dest, []).append(self.const)
        elif action == "count":
            setattr(values, self.dest, values.ensure_value(self.dest, 0) + 1)
        elif action == "callback":
            self.callback(self, opt, value, parser, *self.callback_args,
                          **self.callback_kwargs)
        elif action == "help":
            parser.print_help()
            _sys.exit(0)
        elif action == "version":
            parser.print_version()
            _sys.exit(0)
        else:
            raise ValueError("unknown action %r" % action)


make_option = Option


class OptionGroup:
    def __init__(self, parser, title, description=None):
        self.parser = parser
        self.title = title
        self.description = description

    def add_option(self, *args, **kwargs):
        return self.parser.add_option(*args, **kwargs)


class OptionParser:
    def __init__(self, usage=None, option_list=None, option_class=Option,
                 version=None, conflict_handler="error", description=None,
                 formatter=None, add_help_option=True, prog=None,
                 epilog=None):
        self.usage = usage
        self.version = version
        self.description = description
        self.epilog = epilog
        self.prog = prog
        self.options = []
        self.defaults = {}
        self.allow_interspersed = True
        if add_help_option:
            self.add_option("-h", "--help", action="help",
                            help="show this help message and exit")
        if version:
            self.add_option("--version", action="version",
                            help="show program's version number and exit")
        for option in option_list or []:
            self.add_option(option)

    def get_prog_name(self):
        if self.prog is not None:
            return self.prog
        return _os.path.basename(_sys.argv[0])

    def add_option(self, *args, **kwargs):
        if len(args) == 1 and isinstance(args[0], Option):
            option = args[0]
        else:
            option = Option(*args, **kwargs)
        self.options.append(option)
        if option.dest is not None:
            if option.default is not NO_DEFAULT:
                self.defaults[option.dest] = option.default
            elif option.dest not in self.defaults:
                self.defaults[option.dest] = None
        return option

    def add_options(self, options):
        for option in options:
            self.add_option(option)

    def add_option_group(self, *args, **kwargs):
        if len(args) == 1 and isinstance(args[0], OptionGroup):
            return args[0]
        return OptionGroup(self, *args, **kwargs)

    def set_defaults(self, **kwargs):
        for key in kwargs:
            self.defaults[key] = kwargs[key]

    def set_default(self, dest, value):
        self.defaults[dest] = value

    def get_default_values(self):
        return Values(dict(self.defaults))

    def disable_interspersed_args(self):
        self.allow_interspersed = False

    def enable_interspersed_args(self):
        self.allow_interspersed = True

    def has_option(self, opt):
        return self._find(opt) is not None

    def get_option(self, opt):
        return self._find(opt)

    def _find(self, opt):
        for option in self.options:
            if opt in option.names():
                return option
        if opt.startswith("--"):
            found = [o for o in self.options
                     for n in o.long_opts if n.startswith(opt)]
            if len(found) == 1:
                return found[0]
        return None

    def _value(self, option, opt, rargs, attached):
        if option.nargs == 1 or option.nargs is None:
            if attached is not None:
                raw = attached
            elif rargs:
                raw = rargs.pop(0)
            else:
                self.error("%s option requires 1 argument" % opt)
            return option.convert(opt, raw)
        if len(rargs) < option.nargs:
            self.error("%s option requires %d arguments" % (opt, option.nargs))
        raws = rargs[:option.nargs]
        del rargs[:option.nargs]
        return tuple([option.convert(opt, r) for r in raws])

    def parse_args(self, args=None, values=None):
        if args is None:
            args = _sys.argv[1:]
        rargs = list(args)
        largs = []
        if values is None:
            values = self.get_default_values()
        try:
            while rargs:
                arg = rargs.pop(0)
                if arg == "--":
                    largs.extend(rargs)
                    rargs = []
                elif arg.startswith("--"):
                    attached = None
                    if "=" in arg:
                        arg, attached = arg.split("=", 1)
                    option = self._find(arg)
                    if option is None:
                        raise BadOptionError("no such option: %s" % arg)
                    if option.takes_value():
                        value = self._value(option, arg, rargs, attached)
                    else:
                        if attached is not None:
                            raise BadOptionError("%s option does not take a value" % arg)
                        value = None
                    option.take_action(arg, value, values, self)
                elif arg.startswith("-") and arg != "-":
                    i = 1
                    while i < len(arg):
                        opt = "-" + arg[i]
                        option = self._find(opt)
                        if option is None:
                            raise BadOptionError("no such option: %s" % opt)
                        i += 1
                        if option.takes_value():
                            attached = arg[i:] if i < len(arg) else None
                            value = self._value(option, opt, rargs, attached)
                            option.take_action(opt, value, values, self)
                            break
                        option.take_action(opt, None, values, self)
                elif self.allow_interspersed:
                    largs.append(arg)
                else:
                    largs.append(arg)
                    largs.extend(rargs)
                    rargs = []
        except OptParseError as e:
            self.error(str(e))
        return self.check_values(values, largs)

    def check_values(self, values, args):
        return values, args

    def get_usage(self):
        usage = self.usage or "%prog [options]"
        return "Usage: " + usage.replace("%prog", self.get_prog_name()) + "\n"

    def print_usage(self, file=None):
        print(self.get_usage(), end="", file=file or _sys.stdout)

    def get_version(self):
        if self.version:
            return self.version.replace("%prog", self.get_prog_name())
        return ""

    def print_version(self, file=None):
        print(self.get_version(), file=file or _sys.stdout)

    def format_help(self):
        lines = [self.get_usage()]
        if self.description:
            lines.append(self.description + "\n")
        lines.append("Options:\n")
        for option in self.options:
            if option.help == SUPPRESS_HELP:
                continue
            names = ", ".join(option.names())
            if option.takes_value():
                meta = option.metavar or (option.dest or "value").upper()
                names = ", ".join([n + ("=" if n.startswith("--") else " ") + meta
                                   for n in option.names()])
            lines.append("  %-22s%s\n" % (names, option.help or ""))
        if self.epilog:
            lines.append("\n" + self.epilog + "\n")
        return "\n".join(lines)

    def print_help(self, file=None):
        print(self.format_help(), end="", file=file or _sys.stdout)

    def error(self, msg):
        print(self.get_usage(), end="", file=_sys.stderr)
        print("%s: error: %s" % (self.get_prog_name(), msg), file=_sys.stderr)
        _sys.exit(2)

    def exit(self, status=0, msg=None):
        if msg:
            print(msg, end="", file=_sys.stderr)
        _sys.exit(status)
