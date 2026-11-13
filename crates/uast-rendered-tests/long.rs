//! Writes a Python program far longer than its like is by hand, as the
//! scripts that generators write are: a top level of thousands of
//! statements, literals of thousands of elements, expressions of hundreds
//! of parts, hundreds of functions, loops left from the middle of long
//! bodies, and long chains of conditions and of handlers.
//!
//! The build renders it beside the programs under `programs/`. Rendered,
//! no Rust function may grow with it: each body is divided among
//! functions that each hold a bounded part.

use std::fmt::Write as _;

/// The program's source.
pub fn source() -> String {
    let mut py = String::new();
    top_level(&mut py);
    literals(&mut py);
    expressions(&mut py);
    functions(&mut py);
    loops(&mut py);
    conditions(&mut py);
    handlers(&mut py);
    py
}

/// `count` things `each` gives, with `between` between them.
fn joined(count: usize, between: &str, each: impl Fn(usize) -> String) -> String {
    (0..count).map(each).collect::<Vec<_>>().join(between)
}

/// `count` statements that each change `acc`, at `indent`, the `from`th
/// such run of the program.
fn changes(py: &mut String, indent: &str, from: usize, count: usize, with: &str) {
    for k in 0..count {
        writeln!(
            py,
            "{indent}acc = (acc * 31 + {with} + {}) % 1000003",
            from + k
        )
        .unwrap();
    }
}

fn top_level(py: &mut String) {
    py.push_str("total = 0\n");
    for k in 0..2000 {
        match k % 5 {
            0 => writeln!(py, "total = total + {k}"),
            1 => writeln!(py, "total = total - {k} * 2"),
            2 => writeln!(py, "total = total * 3 % 1000003"),
            3 => writeln!(py, "if total % 2 == 0:\n    total = total + 1"),
            _ => writeln!(py, "step_{k} = total"),
        }
        .unwrap();
    }
    py.push_str("print('top level', total, step_4, step_1999)\n");
}

fn literals(py: &mut String) {
    writeln!(py, "numbers = [{}]", joined(3000, ", ", |n| n.to_string())).unwrap();
    py.push_str("print('list', len(numbers), sum(numbers), numbers[1500])\n");
    let entry = |n: usize| format!("'k{n}': {}", n * n);
    writeln!(py, "names = {{{}}}", joined(1500, ", ", entry)).unwrap();
    py.push_str("print('dict', len(names), names['k777'])\n");
    writeln!(py, "words = ({})", joined(800, ", ", |n| format!("'w{n}'"))).unwrap();
    py.push_str("print('tuple', len(words), words[400], words[-1])\n");
    let row = |n: usize| format!("[{n}, {}, ['r{n}', ({n},)]]", n + 1);
    writeln!(py, "table = [{}]", joined(400, ", ", row)).unwrap();
    py.push_str("print('table', len(table), table[250])\n");
    py.push_str("base = 3\n");
    let element = |n: usize| format!("base * {n} + len(words[{n}])");
    writeln!(py, "mixed = [{}]", joined(500, ", ", element)).unwrap();
    py.push_str("print('mixed', len(mixed), sum(mixed), mixed[499])\n");
}

fn expressions(py: &mut String) {
    let sum = joined(150, " + ", |n| n.to_string());
    writeln!(py, "print('sum', {sum})").unwrap();
    let sum = joined(150, " + ", |n| format!("base * {n}"));
    writeln!(py, "print('names', {sum})").unwrap();
    py.push_str("def more(n):\n    return n + 1\n");
    writeln!(
        py,
        "print('nested', {}0{})",
        "more(".repeat(100),
        ")".repeat(100)
    )
    .unwrap();
    let all = joined(120, " and ", |n| format!("base + {n} > {n}"));
    writeln!(py, "print('all', {all})").unwrap();
    let any = joined(120, " or ", |n| format!("base + {n} < {n}"));
    writeln!(py, "print('any', {any} or 'none')").unwrap();
    let text = joined(120, " + ", |n| format!("'p{n}'"));
    writeln!(py, "print('text', {text})").unwrap();
    let choice = joined(80, " ", |n| format!("'c{n}' if base == {n} else"));
    writeln!(py, "print('choice', {choice} 'none')").unwrap();
    let chain = joined(60, " < ", |n| format!("base + {n}"));
    writeln!(py, "print('compare', {chain})").unwrap();
    py.push_str("def count(*values, **named):\n    return len(values) + 1000 * len(named)\n");
    let positional = joined(300, ", ", |n| format!("base + {n}"));
    let keywords = joined(150, ", ", |n| format!("k{n}=base"));
    writeln!(py, "print('call', count({positional}), count({keywords}))").unwrap();
    py.push_str("print('spread', count(*numbers, *words, **names))\n");
    let indexed = joined(100, " + ", |n| format!("table[{n}][2][1][0]"));
    writeln!(py, "print('indexed', {indexed})").unwrap();
}

fn functions(py: &mut String) {
    for k in 0..400 {
        writeln!(py, "def f{k}(x, y={k}, *, z=base):\n    return x + y * z").unwrap();
    }
    writeln!(py, "every = [{}]", joined(400, ", ", |k| format!("f{k}"))).unwrap();
    py.push_str("acc = 0\nfor f in every:\n    acc = acc + f(1) + f(2, 3) + f(4, z=5)\n");
    py.push_str("print('functions', acc)\n");
    let parameters = joined(120, ", ", |n| format!("p{n}={n}"));
    writeln!(
        py,
        "def wide({parameters}):\n    return p0 + p60 * 100 + p119 * 10000"
    )
    .unwrap();
    py.push_str("print('wide', wide(), wide(p60=7), wide(1, 2))\n");
}

fn loops(py: &mut String) {
    // A long body, left at three places far apart: for the next round,
    // for good, and with the function's value.
    py.push_str("def walk(stop, leave):\n    acc = 0\n    for n in range(30):\n");
    changes(py, "        ", 0, 60, "n");
    py.push_str("        if n % 2 == 1:\n            continue\n");
    changes(py, "        ", 60, 60, "n");
    py.push_str("        if n == stop:\n            break\n");
    changes(py, "        ", 120, 60, "n");
    py.push_str("        if n == leave:\n            return -acc\n");
    py.push_str("    else:\n        acc = acc + 1000003\n    return acc\n");
    py.push_str("print('walk', walk(8, 99), walk(99, 99), walk(99, 12))\n");
    // A loop in a loop, each with a long body: leaving the inner one
    // leaves that one only.
    py.push_str("def grid():\n    acc = 0\n    row = 0\n    while row < 6:\n");
    py.push_str("        row = row + 1\n        for column in range(6):\n");
    changes(py, "            ", 0, 40, "column");
    py.push_str("            if column == row:\n                break\n");
    changes(py, "            ", 40, 40, "row");
    py.push_str("            if column + row == 7:\n                continue\n");
    changes(py, "            ", 80, 40, "column * row");
    changes(py, "        ", 120, 40, "row");
    py.push_str("        if row == 5:\n            break\n");
    changes(py, "        ", 160, 40, "row");
    py.push_str("    return acc, row\nprint('grid', grid())\n");
    // Loops nested as deep as Python lets them be.
    py.push_str("def deep():\n    acc = 0\n");
    for depth in 0..18 {
        let indent = "    ".repeat(depth + 1);
        // Every other one goes round twice.
        let rounds = 2 - depth % 2;
        writeln!(py, "{indent}for a{depth} in range({rounds}):").unwrap();
        writeln!(
            py,
            "{indent}    acc = (acc * 7 + a{depth} + {depth}) % 1000003"
        )
        .unwrap();
        if depth == 9 {
            writeln!(py, "{indent}    if a0 + a8 == 2:\n{indent}        break").unwrap();
        }
        if depth == 17 {
            writeln!(py, "{indent}    if a2 == 1:\n{indent}        continue").unwrap();
            writeln!(py, "{indent}    acc = acc + 1").unwrap();
        }
    }
    py.push_str("    return acc\nprint('deep', deep())\n");
}

fn conditions(py: &mut String) {
    // Each branch is in the one before it.
    py.push_str("def pick(n):\n    if n == 0:\n        return 'p0'\n");
    for k in 1..250 {
        writeln!(py, "    elif n == {k} and base > 0:\n        return 'p{k}'").unwrap();
    }
    py.push_str("    else:\n        return 'many'\n");
    py.push_str("print('pick', pick(0), pick(125), pick(249), pick(-1))\n");
    py.push_str("def narrow(n):\n    acc = 0\n");
    for depth in 0..60 {
        let indent = "    ".repeat(depth + 1);
        writeln!(
            py,
            "{indent}if n > {depth}:\n{indent}    acc = acc + {depth} + base"
        )
        .unwrap();
    }
    py.push_str("    return acc\nprint('narrow', narrow(0), narrow(30), narrow(100))\n");
}

fn handlers(py: &mut String) {
    for k in 0..50 {
        writeln!(py, "class E{k}(Exception):\n    pass").unwrap();
    }
    writeln!(py, "kinds = [{}]", joined(50, ", ", |k| format!("E{k}"))).unwrap();
    py.push_str("def handled(k):\n    try:\n        raise kinds[k]('e' + str(k))\n");
    for k in 0..40 {
        writeln!(py, "    except E{k} as e:\n        return 'h{k} ' + str(e)").unwrap();
    }
    py.push_str("print('handled', handled(0), handled(20), handled(39))\n");
    py.push_str("try:\n    handled(45)\nexcept Exception as e:\n");
    py.push_str("    print('unhandled', type(e).__name__, e)\n");
}
