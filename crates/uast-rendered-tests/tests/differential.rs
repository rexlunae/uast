//! Each program under `programs/` run twice: evaluated from its source,
//! and as the Rust it was rendered to when this crate was built. Both runs
//! must end with the same status and write the same.

use uast_python::{CompiledModules, EvaluatedModule, ScriptEnvironment, ScriptRun, SourceDigest};

fn programs() -> String {
    format!("{}/programs", env!("CARGO_MANIFEST_DIR"))
}

/// The rendered modules, as the registry a run takes.
fn rendered() -> CompiledModules {
    uast_rendered_tests::modules()
        .into_iter()
        .fold(CompiledModules::new(), |modules, module| {
            modules.with(
                module.path,
                module.name,
                SourceDigest::from_bytes(module.source),
                module.code,
            )
        })
}

/// Runs the script at `path`, which finds its modules in `directory`,
/// evaluated and rendered, each with the arguments `args` gives that run,
/// and gives both runs and the modules the rendered run still read and
/// evaluated.
fn each_at(
    path: &str,
    directory: &str,
    args: impl Fn(&str) -> Vec<String>,
) -> (ScriptRun, ScriptRun, Vec<EvaluatedModule>) {
    let evaluated = ScriptRun::of(path, &args("evaluated"), directory).expect("the script is read");
    let (compiled, left) = ScriptRun::with_compiled(
        ScriptEnvironment::new(directory),
        path,
        &args("rendered"),
        rendered(),
    )
    .expect("the script is found");
    (evaluated, compiled, left)
}

/// [`each_at`], for `script` under `programs/`.
fn each(
    script: &str,
    args: impl Fn(&str) -> Vec<String>,
) -> (ScriptRun, ScriptRun, Vec<EvaluatedModule>) {
    each_at(&format!("{}/{script}", programs()), &programs(), args)
}

/// Runs `script` both ways and gives the run, which both must agree on,
/// and the modules the rendered run still read and evaluated.
fn both(script: &str, args: &[&str]) -> (ScriptRun, Vec<EvaluatedModule>) {
    let (evaluated, compiled, left) =
        each(script, |_| args.iter().map(|a| a.to_string()).collect());
    assert_eq!(compiled, evaluated, "{script} rendered against evaluated");
    (compiled, left)
}

/// What CPython 3.13 prints for `script`, which both runs must print.
fn expected(script: &str) -> String {
    let name = script.trim_end_matches(".py");
    let path = format!("{}/expected/{name}.txt", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("what the script prints is kept")
}

/// `script` prints what CPython prints for it, both ways, and ends well.
fn prints_as_python(script: &str, args: &[&str]) -> Vec<EvaluatedModule> {
    let (run, left) = both(script, args);
    assert_eq!(run.stderr, "", "{script}");
    assert_eq!(run.stdout, expected(script), "{script}");
    assert_eq!(run.status, 0, "{script}");
    left
}

#[test]
fn functions_defaults_and_a_try_in_a_loop() {
    assert_eq!(prints_as_python("basics.py", &["a", "b"]), []);
}

#[test]
fn loops_handlers_and_finally_leave_as_python_does() {
    assert_eq!(prints_as_python("control.py", &[]), []);
}

#[test]
fn parameters_closures_generators_and_decorators() {
    assert_eq!(prints_as_python("functions.py", &[]), []);
}

#[test]
fn classes_and_a_package_of_rendered_modules() {
    assert_eq!(prints_as_python("classes.py", &[]), []);
}

#[test]
fn rendered_code_runs_beside_code_that_is_evaluated() {
    // `exec`, `eval` and `locals` see the variables of rendered code, and
    // a module nothing was rendered for is read and evaluated, and said
    // to have been.
    let left = prints_as_python("dynamic.py", &[]);
    let programs = programs();
    let loaded = |file: &str, name: &str| EvaluatedModule {
        path: format!("{programs}/{file}"),
        name: name.to_string(),
        package: file.ends_with("/__init__.py"),
        file: format!("{programs}/{file}"),
    };
    assert_eq!(
        left,
        [
            loaded("evaluated/__init__.py", "evaluated"),
            loaded("evaluated/plain.py", "evaluated.plain"),
        ]
    );
}

#[test]
fn a_file_that_changed_since_it_was_rendered_is_evaluated() {
    // The Rust rendered from `basics.py` is given as rendered from
    // something else, as it would be had the file changed since: the file
    // runs as it is now, and the run says it was read and evaluated.
    let path = format!("{}/basics.py", programs());
    let stale = uast_rendered_tests::modules().into_iter().fold(
        CompiledModules::new(),
        |modules, module| {
            let source = if module.path == path {
                SourceDigest::of(b"print('what the file held before')\n")
            } else {
                SourceDigest::from_bytes(module.source)
            };
            modules.with(module.path, module.name, source, module.code)
        },
    );
    let args = ["a".to_string(), "b".to_string()];
    let (run, left) =
        ScriptRun::with_compiled(ScriptEnvironment::new(&programs()), &path, &args, stale)
            .expect("the script is found");
    assert_eq!(run.stdout, expected("basics.py"));
    assert_eq!(
        left,
        [EvaluatedModule {
            path: path.clone(),
            name: "__main__".to_string(),
            package: false,
            file: path,
        }]
    );
}

#[test]
fn of_the_modules_compiled_for_one_path_the_one_the_file_holds_is_run() {
    // A relative path names another file from another directory, so two
    // files may be compiled for one path and name. Whichever was added
    // first, the one compiled from what the file holds now runs.
    let path = format!("{}/basics.py", programs());
    let other = SourceDigest::of(b"print('another file by that path')\n");
    for other_first in [true, false] {
        let modules = uast_rendered_tests::modules().into_iter().fold(
            CompiledModules::new(),
            |modules, module| {
                let own = SourceDigest::from_bytes(module.source);
                if module.path != path {
                    return modules.with(module.path, module.name, own, module.code);
                }
                let (first, second) = if other_first {
                    (other, own)
                } else {
                    (own, other)
                };
                modules
                    .with(module.path, module.name, first, module.code)
                    .with(module.path, module.name, second, module.code)
            },
        );
        let args = ["a".to_string(), "b".to_string()];
        let (run, left) =
            ScriptRun::with_compiled(ScriptEnvironment::new(&programs()), &path, &args, modules)
                .expect("the script is found");
        assert_eq!(run.stdout, expected("basics.py"));
        assert_eq!(left, [], "the other file's first: {other_first}");
    }
}

#[test]
fn assignments_operators_and_an_exit_through_finally() {
    let (run, left) = both("statements.py", &[]);
    assert_eq!(run.stdout, expected("statements.py"));
    assert_eq!(run.stderr, "to stderr\n");
    assert_eq!(run.status, 4);
    assert_eq!(left, []);
}

#[test]
fn an_augmented_assignment_changes_its_target_where_python_does() {
    // Lists, sets and dicts change for every name they have, a class's
    // in-place method is asked first, and a target's parts are evaluated
    // once, in Python's order.
    assert_eq!(prints_as_python("augmented.py", &[]), []);
}

#[test]
fn values_are_formatted_as_python_formats_them() {
    assert_eq!(prints_as_python("formatting.py", &[]), []);
}

#[test]
fn sequences_are_taken_apart_and_only_exceptions_raised() {
    assert_eq!(prints_as_python("unpacking.py", &[]), []);
}

#[test]
fn a_boolean_is_the_number_it_counts_as() {
    // Equal to 1 or 0 in comparisons, sequences, dict keys and sets; a
    // boolean again from `&`, `|` and `^` of two; a count for a sequence,
    // which is repeated within what a size and memory hold.
    assert_eq!(prints_as_python("booleans.py", &[]), []);
}

#[test]
fn an_error_is_of_the_class_python_raises() {
    // A name with no value is not deleted; an `OSError` is of the class
    // its number names; zero has no negative power; a set is no element; a
    // class test, `str`, `with`, `max` and the in-memory streams refuse
    // what CPython refuses; `re` and `struct` raise their own classes.
    assert_eq!(prints_as_python("error_classes.py", &[]), []);
}

#[test]
fn an_error_says_what_python_says() {
    // An element that is not there, a name with no value, a member a value
    // has not, operands an operator means nothing for, a call whose
    // arguments do not fit, what cannot be called, gone through, indexed or
    // hashed, division by zero and a module not found, each in CPython's
    // words; what a `NameError`, an `AttributeError` and an `ImportError`
    // hold by name; and the qualified names of functions.
    assert_eq!(prints_as_python("error_words.py", &[]), []);
}

#[test]
fn an_open_file_reads_what_the_file_holds_now() {
    // What another handle, a copy over the file, or the handle itself has
    // written since it was opened, read whole, by line and by iteration,
    // with the place reached kept (grit's pak_util.py compresses a pack it
    // wrote by name through the temporary file's own handle); and
    // `shutil.copyfileobj`, between any two objects that read and write.
    assert_eq!(prints_as_python("open_files.py", &[]), []);
}

#[test]
fn a_text_file_s_lines_end_as_it_was_opened_to_end_them() {
    // `open(newline=...)`: which endings end a line that is read and
    // whether they are read as `\n`, what a `\n` written becomes, the
    // endings met so far (`newlines`), and the place reached staying a
    // place in the file; through `io.open`, `codecs.open`, a path, a
    // temporary file and `reconfigure` too.
    assert_eq!(prints_as_python("line_endings.py", &[]), []);
}

#[test]
fn a_memoryview_is_a_view_of_the_bytes_another_object_holds() {
    // Indexed, sliced, compared, hashed, cast and released as CPython's;
    // written through to a bytearray; read wherever bytes are taken,
    // and refused there when it steps over bytes.
    assert_eq!(prints_as_python("memoryview.py", &[]), []);
}

#[test]
fn bytes_like_objects_are_taken_where_bytes_are() {
    // A bytearray, a memoryview and an object of a class deriving from
    // bytes given to the methods of bytes, `in`, `bytes.hex`, hashlib,
    // zlib, binascii, struct and `BytesIO`; and what each refuses, an
    // object that only says which bytes it is among it.
    assert_eq!(prints_as_python("bytes_like.py", &[]), []);
}

#[test]
fn a_bytearray_is_made_changed_and_compared_as_cpythons_is() {
    // What a bytearray is made of, indexed and sliced by, set to and
    // extended with, what it takes beside it and refuses, the methods
    // of bytes on it, and how it is copied and pickled.
    assert_eq!(prints_as_python("bytearray.py", &[]), []);
}

#[test]
fn an_array_is_made_copied_pickled_and_combined_as_cpythons_is() {
    // Set up by `__new__`, so a class deriving from array need not ask
    // for it, and with its items where no attribute of such a class
    // reaches; read-only type code and item size; copies, slices, sums
    // and products plain arrays; pickled in machine formats and made
    // again from them; searched while a copy changes; and the operators
    // and what each refuses.
    assert_eq!(prints_as_python("arrays.py", &[]), []);
}

#[test]
fn operands_are_asked_in_pythons_order() {
    // Which of two objects an operator asks first: the right one when
    // its class derives from the left one's and says its side anew (or,
    // for a comparison, derives from it at all), and not a second time;
    // two objects of one class from the left only, but both ways for a
    // comparison. With the calls each case makes.
    assert_eq!(prints_as_python("operator_order.py", &[]), []);
}

#[test]
fn a_built_in_answers_an_operator_its_subclass_says_nothing_of() {
    // Once the operands' own methods decline, the operator of the built-in
    // type an operand is, or extends without saying that side itself,
    // answers as far as it takes the other operand, as CPython's type
    // slots do; `!=` asks `__eq__` only of a side with no `__ne__`; a class
    // defining `__eq__` without `__hash__` has no hash; and unary operators
    // of int and float subclasses and through `__pos__`.
    assert_eq!(prints_as_python("operator_routes.py", &[]), []);
}

#[test]
fn what_stands_for_a_whole_number_is_taken_as_one() {
    // An object of a class deriving from int, or with an `__index__`, as
    // a subscript, a slice bound, a repetition count and an integer
    // argument, and what is refused in CPython's words; the members of
    // IntEnum, IntFlag and StrEnum as the ints and strings they are.
    assert_eq!(prints_as_python("index_protocol.py", &[]), []);
}

#[test]
fn a_list_is_gone_through_as_it_is_at_each_step() {
    // A loop over a list meets what its body adds, takes out or changes;
    // an iterator goes on from where a loop, a search or `next` left it,
    // and stays run out once it has run out.
    assert_eq!(prints_as_python("live_iteration.py", &[]), []);
}

#[test]
fn built_in_iterators_make_each_element_when_asked() {
    // `enumerate`, `zip`, `map`, `filter` and `reversed` give an iterator
    // that takes one element from its sources at a time, so they work over
    // an endless generator and are used up once. `any`, `all`, `sum`,
    // `min`, `max`, `set`, `dict` and their kin look at an element before
    // they ask for the next, so they stop where CPython stops and meet
    // what an element's own code adds to the list.
    assert_eq!(prints_as_python("lazy_builtins.py", &[]), []);
}

#[test]
fn object_and_type_are_the_interpreters_own_classes() {
    // Everything is an instance of `object` and every class and type
    // derives from it; a class of the program's that is named `object`
    // or `type` is another class.
    assert_eq!(prints_as_python("class_checks.py", &[]), []);
}

#[test]
fn a_walk_goes_where_its_caller_leaves_it_to() {
    // `os.walk` lists a directory when it reaches it: pruning or
    // reordering the directories it handed out decides where it goes,
    // `next()` takes one directory, and what is made or removed
    // meanwhile is met.
    assert_eq!(prints_as_python("os_walk.py", &[]), []);
}

#[test]
fn matches_and_in_memory_lines_come_one_at_a_time() {
    // `re.finditer` gives an iterator; an `io.StringIO` or `io.BytesIO`
    // is its own iterator and reads a line at each step; `io.StringIO`
    // keeps newlines as its `newline` says.
    assert_eq!(prints_as_python("text_iterators.py", &[]), []);
}

#[test]
fn a_match_after_an_empty_one_may_start_where_it_ended() {
    // After an empty match the next one is looked for where it ended,
    // and may start there if it takes something, as Python has it since
    // 3.7, in `findall`, `finditer`, `sub` and `split` alike. Escapes
    // Python gives no meaning to are refused where they are.
    assert_eq!(prints_as_python("empty_matches.py", &[]), []);
}

#[test]
fn a_buffer_keeps_its_size_while_its_bytes_are_held() {
    // While a view or a search holds the bytes of a bytearray or an
    // array, it may not change its size, and a view whose bytes a search
    // holds may not be released; what holds them lets go when it is
    // released, runs out or is freed.
    assert_eq!(prints_as_python("buffer_exports.py", &[]), []);
}

#[test]
fn in_memory_files_write_seek_and_close_as_pythons() {
    // `io.StringIO` and `io.BytesIO`: what is written at the end is kept
    // as pieces until it is read, so a file built of many small writes
    // costs what is written; written elsewhere, past the end or after a
    // truncation, it is what CPython's holds.
    assert_eq!(prints_as_python("in_memory_files.py", &[]), []);
}

#[test]
fn named_tuples_copy_pickle_and_match_as_pythons() {
    // A named tuple is made again by its type at every protocol (by
    // `copyreg._reconstructor` and `tuple.__new__` before protocol 2);
    // its type has CPython's members, and its fields are properties that
    // refuse to be set.
    assert_eq!(prints_as_python("named_tuples.py", &[]), []);
}

#[test]
fn namespaces_and_modules_are_types_of_their_own_as_in_python() {
    // `types.SimpleNamespace` is a class of its own, with CPython's repr,
    // equality, copies and pickles; `types.ModuleType` makes modules with
    // CPython's attributes, and a class deriving from it makes modules.
    assert_eq!(prints_as_python("namespaces.py", &[]), []);
}

#[test]
fn a_module_is_a_value_of_its_own_apart_from_its_dict() {
    // A module is an object of `types.ModuleType` whose `__dict__` is its
    // namespace, a dict, which `globals()` and a function's `__globals__`
    // are; its own `__getattr__` and `__dir__` are asked, and copies and
    // pickles refuse it, as in CPython.
    assert_eq!(prints_as_python("modules.py", &[]), []);
}

#[test]
fn text_is_searched_between_two_places() {
    // `str.find`, `count`, `startswith` and their kin with a start and
    // an end, which the interpreter finds the bytes of without walking
    // the string each time.
    assert_eq!(prints_as_python("text_places.py", &[]), []);
}

#[test]
fn numbers_are_made_of_text_and_of_bytes() {
    // `int()` and `float()` of text, bytes, buffers of bytes and
    // objects, in CPython's words where they are refused.
    assert_eq!(prints_as_python("number_constructors.py", &[]), []);
}

#[test]
fn bytes_are_formatted_and_subcommands_required_as_python_does() {
    // `%` with bytes on the left, as grit packs brotli sizes, and an
    // argparse subparsers action made required after it is made, as
    // pak_util.py does.
    assert_eq!(prints_as_python("bytes_formatting.py", &[]), []);
}

#[test]
fn generator_scripts_find_what_python_gives_them() {
    // iter() with a sentinel (ANGLE), methods told from built-ins as ply's
    // yacc tells them (blink's IDL parser), string.Template given None
    // and keywords (devtools), and the UTF-16 and UTF-32 codecs (grit).
    assert_eq!(prints_as_python("generator_scripts.py", &[]), []);
}

#[test]
fn a_format_specification_gives_what_python_gives() {
    // Every part of a format specification with every kind of value, the
    // fields of `str.format`, f-strings and `%`: 3,400 results, printed as
    // a checksum a row (the script prints each one when given `all`).
    assert_eq!(prints_as_python("format_specs.py", &[]), []);
}

#[test]
fn a_build_script_writes_the_same_file() {
    let directory =
        std::env::temp_dir().join(format!("uast-rendered-tests-{}", std::process::id()));
    let output = |run: &str| directory.join(run).join("gen/config.h");
    let args = |run: &str| {
        [
            "--output",
            &output(run).to_string_lossy(),
            "-D",
            "ZED=26",
            "--define",
            "ALPHA",
            "--verbose",
            "tool_input.json",
        ]
        .map(String::from)
        .to_vec()
    };
    let (evaluated, compiled, left) = each("tool.py", args);
    assert_eq!(compiled, evaluated);
    assert_eq!(
        (
            compiled.status,
            compiled.stdout.as_str(),
            compiled.stderr.as_str()
        ),
        (0, "wrote config.h for shapes in shapes\n", "")
    );
    assert_eq!(left, []);
    // What CPython writes for the same arguments.
    let header = include_str!("../expected/config.h");
    for run in ["evaluated", "rendered"] {
        assert_eq!(
            std::fs::read_to_string(output(run)).unwrap(),
            header,
            "{run}"
        );
    }
    // Run again, each finds its file as it would write it.
    let (evaluated, compiled, _) = each("tool.py", args);
    assert_eq!(compiled, evaluated);
    assert_eq!(compiled.stdout, "unchanged\n");
    // A wrong argument is refused the same way, with the same usage.
    let (run, _) = both("tool.py", &["--nothing"]);
    assert_eq!((run.status, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.contains("--output"), "{}", run.stderr);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn an_uncaught_error_is_reported_from_the_same_places() {
    let (run, _) = both("failing.py", &[]);
    assert_eq!(run.status, 1);
    assert_eq!(run.stdout, "before\n");
    // The lines the error came up through, outermost first, then the error.
    let programs = programs();
    let places: Vec<String> = [16, 10, 6]
        .iter()
        .map(|line| format!("  File \"{programs}/failing.py\", line {line}"))
        .collect();
    let lines: Vec<&str> = run.stderr.lines().collect();
    assert_eq!(lines[0], "Traceback (most recent call last):");
    assert_eq!(lines[1..4], places);
    assert!(lines[4].starts_with("IndexError: "), "{}", lines[4]);
    assert_eq!(lines.len(), 5);
    let (run, _) = both("failing.py", &["3"]);
    assert_eq!(
        (run.status, run.stdout.as_str(), run.stderr.as_str()),
        (3, "before\n", "")
    );
}

/// The Rust functions of `rust`, a rendered module: each from its `fn` to
/// the next one's.
fn functions(rust: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = rust.match_indices("\nfn ").map(|(at, _)| at).collect();
    starts.push(rust.len());
    starts
        .windows(2)
        .map(|pair| &rust[pair[0]..pair[1]])
        .collect()
}

#[test]
fn a_long_program_is_rendered_as_functions_that_stay_small() {
    // The program `long.rs` writes: thousands of statements at its top
    // level, literals of thousands of elements, expressions of hundreds of
    // parts, hundreds of functions. Rendered as one Rust function for each
    // body it would want more stack for one call than a thread has.
    let path = uast_rendered_tests::LONG;
    let directory = std::path::Path::new(path)
        .parent()
        .unwrap()
        .to_string_lossy();
    let (evaluated, compiled, left) = each_at(path, &directory, |_| vec![]);
    assert_eq!(compiled, evaluated);
    assert_eq!(compiled.stderr, "");
    assert_eq!(compiled.stdout, expected("long.py"));
    assert_eq!(compiled.status, 0);
    assert_eq!(left, []);
    // However long the program, no function of it is: each holds a
    // bounded part and hands the rest on.
    let rust = std::fs::read_to_string(uast_rendered_tests::LONG_RENDERED).unwrap();
    let functions = functions(&rust);
    assert!(functions.len() > 2000, "{} functions", functions.len());
    let longest = functions.iter().max_by_key(|f| f.len()).unwrap();
    assert!(
        longest.len() < 16 * 1024,
        "a function of {} bytes: {}",
        longest.len(),
        &longest[..400]
    );
}
