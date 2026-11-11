//! The languages inside strings, docstrings and comments, read through the
//! tree-sitter bridge, across grammars.

use uast_contents::ContentParser;
use uast_core::{NodeId, SourceLanguage, Tree};
use uast_treesitter::{KindMapper, leaf_text, parse_with, parse_with_contents};

/// Groups every node by its grammar kind, as the lossless mapper of a
/// downstream tool does.
struct Lossless;

impl KindMapper for Lossless {
    fn map(
        &self,
        node: tree_sitter::Node<'_>,
        _: &str,
    ) -> Result<uast_core::Emitted, uast_core::MappingError> {
        if node.parent().is_none() {
            uast_core::structural(uast_core::NodeType::MODULE, vec![])
        } else {
            uast_core::group(node.kind())
        }
    }
}

fn read(language: tree_sitter::Language, dialect: &str, source: &str) -> Tree {
    let dialect: SourceLanguage = dialect.parse().unwrap();
    let tree =
        parse_with_contents(language, &dialect, &Lossless, &ContentParser, source).expect("parses");
    tree.check().expect("well formed");
    assert_eq!(leaf_text(&tree, source), source, "lossless");
    tree
}

/// Every embedded language opened in `tree`, with the source text of its body.
fn embedded<'a>(tree: &Tree, source: &'a str) -> Vec<(String, String, &'a str)> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| id != tree.root())
        .filter_map(|id: NodeId| {
            let node = tree.node(id);
            let language = node.attribute("language")?.as_text()?.to_string();
            let role = node
                .attribute("content_role")
                .and_then(|v| v.as_text())
                .unwrap_or("")
                .to_string();
            Some((
                language,
                role,
                &source[node.span.start as usize..node.span.end as usize],
            ))
        })
        .collect()
}

fn languages(found: &[(String, String, &str)]) -> Vec<String> {
    found
        .iter()
        .map(|(language, _, _)| language.clone())
        .collect()
}

#[test]
fn python_strings_docstrings_and_comments() {
    let source = concat!(
        "\"\"\"Tools for reading the user's files.\"\"\"\n",
        "import re\n",
        "PATTERN = re.compile(r'^(\\d+)-([a-z]+)$')\n",
        "def greet(name):\n",
        "    \"\"\"Say hello to someone.\n\n    Returns nothing.\"\"\"\n",
        "    # Print a friendly greeting.\n",
        "    print(\"Hello, %s! You have %d new messages.\" % (name, 3))\n",
        "    print('Could not open \\'%s\\'' % name)\n",
        "    query = \"SELECT id, name FROM users WHERE name = ?\"\n",
        "    data = '{\"a\": [1, 2]}'\n",
        "    mode = 'rb'\n",
        "    return f\"Bye {name}, see you soon\"\n",
    );
    let tree = read(tree_sitter_python::LANGUAGE.into(), "code:python", source);
    let found = embedded(&tree, source);
    let roles: Vec<&str> = found.iter().map(|(_, role, _)| role.as_str()).collect();
    assert!(roles.contains(&"docstring"), "{found:?}");
    assert!(roles.contains(&"comment"), "{found:?}");
    let langs = languages(&found);
    for expected in ["code:regex", "code:sql", "code:json", "code:printf"] {
        assert!(
            langs.iter().any(|l| l == expected),
            "{expected} in {found:?}"
        );
    }
    // The escaped quotes are inside the read text, and the source is intact.
    assert!(
        found
            .iter()
            .any(|(_, _, text)| *text == "Could not open \\'%s\\'"),
        "{found:?}"
    );
    // A mode string is not prose and stays as the grammar gave it.
    assert!(!found.iter().any(|(_, _, text)| *text == "rb"), "{found:?}");
    // Each literal part of an f-string is read on its own.
    assert!(
        found.iter().any(|(_, _, text)| *text == "Bye "),
        "{found:?}"
    );
}

#[test]
fn c_escapes_comments_and_doc_comments() {
    let source = concat!(
        "/**\n * Opens the configuration file.\n * Returns zero on success.\n */\n",
        "int open_config(void) {\n",
        "  // Read the defaults first.\n",
        "  const char *json = \"{\\\"retries\\\": 3}\";\n",
        "  printf(\"Loaded %zu settings from %s\\n\", n, path);\n",
        "  return 0;\n",
        "}\n",
    );
    let tree = read(tree_sitter_c::LANGUAGE.into(), "code:c", source);
    let found = embedded(&tree, source);
    let roles: Vec<&str> = found.iter().map(|(_, role, _)| role.as_str()).collect();
    assert!(roles.contains(&"doc_comment"), "{found:?}");
    assert!(roles.contains(&"comment"), "{found:?}");
    // JSON written with escaped quotes is read as JSON, over the escapes.
    assert!(
        found
            .iter()
            .any(|(l, _, text)| l == "code:json" && *text == "{\\\"retries\\\": 3}"),
        "{found:?}"
    );
    assert!(
        languages(&found).iter().any(|l| l == "code:printf"),
        "{found:?}"
    );
}

#[test]
fn rust_doc_comments_and_format_macros() {
    let source = concat!(
        "/// Adds two numbers together.\n",
        "fn add(a: i32, b: i32) -> i32 {\n",
        "    println!(\"The sum of {} and {b} is {:>4}\", a, a + b);\n",
        "    let re = Regex::new(r\"[0-9]+\");\n",
        "    a + b\n",
        "}\n",
    );
    let tree = read(tree_sitter_rust::LANGUAGE.into(), "code:rust", source);
    let found = embedded(&tree, source);
    let langs = languages(&found);
    assert!(langs.iter().any(|l| l == "code:brace-format"), "{found:?}");
    assert!(langs.iter().any(|l| l == "code:regex"), "{found:?}");
    assert!(
        found.iter().any(|(_, role, _)| role == "doc_comment"),
        "{found:?}"
    );
}

#[test]
fn typescript_template_and_html() {
    let source = concat!(
        "// Render the banner.\n",
        "const html = '<p class=\"note\">Saved</p>';\n",
        "const msg = `Welcome back, ${user}!`;\n",
    );
    let tree = read(
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "code:typescript",
        source,
    );
    let langs = languages(&embedded(&tree, source));
    assert!(langs.iter().any(|l| l == "code:xml"), "{langs:?}");
}

#[test]
fn cpp_raw_strings_and_block_comments() {
    let source = "/* Totals per region. */\nauto q = R\"(SELECT region, sum(total) FROM sales GROUP BY region)\";\n";
    let tree = read(tree_sitter_cpp::LANGUAGE.into(), "code:c++", source);
    let langs = languages(&embedded(&tree, source));
    assert!(langs.iter().any(|l| l == "code:sql"), "{langs:?}");
}

#[test]
fn reading_contents_only_adds_below_the_literals() {
    // Without a reader the tree is the plain spine; with one, every node of
    // the plain spine outside strings and comments is still there.
    let source = "x = 'Hello there'  # a note\n";
    let dialect: SourceLanguage = "code:python".parse().unwrap();
    let plain = parse_with(
        tree_sitter_python::LANGUAGE.into(),
        &dialect,
        &Lossless,
        source,
    )
    .unwrap();
    let read = read(tree_sitter_python::LANGUAGE.into(), "code:python", source);
    assert!(read.pre_order_ids().len() > plain.pre_order_ids().len());
    let kinds = |tree: &Tree| -> Vec<String> {
        tree.pre_order_ids()
            .into_iter()
            .filter_map(|id| {
                Some(
                    tree.node(id)
                        .attribute("syntax_kind")?
                        .as_text()?
                        .to_string(),
                )
            })
            .filter(|kind| !matches!(kind.as_str(), "string_content"))
            .collect()
    };
    assert_eq!(kinds(&plain), kinds(&read));
}
