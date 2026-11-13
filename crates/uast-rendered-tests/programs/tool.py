"""Writes a header of defines, as a build script does."""
import argparse
import json
import os
import sys

from shapes import NAME


def parse(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True)
    parser.add_argument("--define", "-D", action="append", default=[])
    parser.add_argument("--guard")
    parser.add_argument("--verbose", action="store_true")
    parser.add_argument("inputs", nargs="*")
    return parser.parse_args(argv)


def defines(pairs):
    for pair in pairs:
        name, _, value = pair.partition("=")
        yield name, value or "1"


def main(argv):
    args = parse(argv)
    guard = args.guard or os.path.basename(args.output).upper().replace(".", "_") + "_"
    lines = ["#ifndef %s" % guard, "#define %s" % guard, ""]
    for name, value in sorted(defines(args.define)):
        lines.append("#define {} {}".format(name, value))
    for path in args.inputs:
        with open(path) as source:
            data = json.load(source)
        for key in sorted(data):
            lines.append("#define %s %s" % (key.upper(), json.dumps(data[key])))
    lines += ["", "#endif  // %s" % guard, ""]
    text = "\n".join(lines)
    os.makedirs(os.path.dirname(args.output), exist_ok=True)
    if os.path.exists(args.output):
        with open(args.output) as existing:
            if existing.read() == text:
                print("unchanged")
                return 0
    with open(args.output, "w") as out:
        out.write(text)
    if args.verbose:
        print("wrote", os.path.basename(args.output), "for", NAME)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
