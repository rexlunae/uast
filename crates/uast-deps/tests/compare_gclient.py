"""Optional compatibility check against pinned official depot_tools."""
import argparse
import collections.abc
import json
from pathlib import Path
import subprocess
import sys

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--depot-tools", required=True, type=Path)
parser.add_argument("--deps", required=True, type=Path)
parser.add_argument("--environment", required=True, type=Path)
parser.add_argument("--actual", required=True, type=Path)
args = parser.parse_args()
revision = subprocess.check_output(
    ["git", "-C", str(args.depot_tools), "rev-parse", "HEAD"], text=True
).strip()
if revision != "96a7c1418eedaa6bea333a8941e8a0078681b4d0":
    raise SystemExit("depot_tools checkout must match the documented reference pin")
sys.path.insert(0, str(args.depot_tools.resolve()))
import gclient_eval


def plain(value):
    if isinstance(value, gclient_eval.ConstantString):
        return value.value
    if isinstance(value, collections.abc.Mapping):
        return {key: plain(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [plain(item) for item in value]
    return value


def compatibility_edges():
    variables = {"literal": gclient_eval.ConstantString("mac"), "host_os": "mac"}
    for expression in [
        "literal == 'mac'",
        "literal in ('mac', 'linux')",
        "(host_os == # target platform\n 'mac')",
        "(host_os != # other platform\n 'linux')",
        "(host_os in # target platforms\n ('mac', 'linux'))",
        "host_os == \\\n 'mac'",
    ]:
        if gclient_eval.EvaluateCondition(expression, variables) is not True:
            raise SystemExit(f"reference condition changed: {expression!r}")
    try:
        gclient_eval.EvaluateCondition("'a' in literal", variables)
    except TypeError:
        pass
    else:
        raise SystemExit("reference now accepts ConstantString as a container")
    try:
        gclient_eval.Exec("recursion = -1")
    except ValueError:
        pass
    else:
        raise SystemExit("reference now accepts unary minus in data")


compatibility_edges()
environment = json.loads(args.environment.read_text())
if environment.get("inherited"):
    raise SystemExit("oracle example supports root DEPS; use empty inherited vars")
builtins = environment.get("builtins", {})
overrides = environment.get("overrides", {})
scope = gclient_eval.Exec(
    args.deps.read_text(), builtin_vars=builtins, vars_override=overrides
)
variables = dict(scope.get("vars", {}))
variables.update(builtins)
variables.update({key: value for key, value in overrides.items() if key in variables})
conditions = {
    value["condition"]: gclient_eval.EvaluateCondition(value["condition"], variables)
    for value in scope.get("deps", {}).values()
    if isinstance(value, collections.abc.Mapping) and "condition" in value
}
expected = {
    "statements": plain(scope),
    "variables": plain(variables),
    "conditions": conditions,
}
actual = json.loads(args.actual.read_text())
if actual != expected:
    raise SystemExit("gclient comparison failed: assignments, variables or conditions differ")
print(
    f"Matches gclient: {len(scope)} assignments, {len(scope.get('deps', {}))} dependencies, "
    f"{len(variables)} variables, {len(conditions)} distinct conditions"
)
