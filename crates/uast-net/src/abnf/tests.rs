use super::{AbnfIssue, AbnfReader};
use uast_core::{AttributeValue, NodeId, NodeType, Tree};

/// The text a node spans.
fn slice<'a>(source: &'a str, tree: &Tree, id: NodeId) -> &'a str {
    let span = tree.node(id).span;
    &source[span.start as usize..span.end as usize]
}

fn of_type(tree: &Tree, node_type: NodeType) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == node_type)
        .collect()
}

fn attribute(tree: &Tree, id: NodeId, key: &str) -> Option<AttributeValue> {
    tree.node(id).attribute(key).cloned()
}

/// RFC 5234 section 4, ABNF's definition of itself, with its comments.
const RFC_5234: &str = "rulelist       =  1*( rule / (*c-wsp c-nl) )

rule           =  rulename defined-as elements c-nl
                       ; continues if next line starts
                       ;  with white space

rulename       =  ALPHA *(ALPHA / DIGIT / \"-\")

defined-as     =  *c-wsp (\"=\" / \"=/\") *c-wsp
                       ; basic rules definition and
                       ;  incremental alternatives

elements       =  alternation *c-wsp

c-wsp          =  WSP / (c-nl WSP)

c-nl           =  comment / CRLF
                       ; comment or newline

comment        =  \";\" *(WSP / VCHAR) CRLF

alternation    =  concatenation
                  *(*c-wsp \"/\" *c-wsp concatenation)

concatenation  =  repetition *(1*c-wsp repetition)

repetition     =  [repeat] element

repeat         =  1*DIGIT / (*DIGIT \"*\" *DIGIT)

element        =  rulename / group / option /
                  char-val / num-val / prose-val

group          =  \"(\" *c-wsp alternation *c-wsp \")\"

option         =  \"[\" *c-wsp alternation *c-wsp \"]\"

char-val       =  DQUOTE *(%x20-21 / %x23-7E) DQUOTE
                       ; quoted string of SP and VCHAR
                       ;  without DQUOTE

num-val        =  \"%\" (bin-val / dec-val / hex-val)

bin-val        =  \"b\" 1*BIT
                  [ 1*(\".\" 1*BIT) / (\"-\" 1*BIT) ]
                       ; series of concatenated bit values
                       ;  or single ONEOF range

dec-val        =  \"d\" 1*DIGIT
                  [ 1*(\".\" 1*DIGIT) / (\"-\" 1*DIGIT) ]

hex-val        =  \"x\" 1*HEXDIG
                  [ 1*(\".\" 1*HEXDIG) / (\"-\" 1*HEXDIG) ]

prose-val      =  \"<\" *(%x20-3D / %x3F-7E) \">\"
                       ; bracketed string of SP and VCHAR
                       ;  without angles
                       ; prose description, to be used as
                       ;  last resort
";

#[test]
fn abnf_reads_its_own_definition() {
    let document = AbnfReader::read(RFC_5234).expect("RFC 5234 reads");
    let tree = &document.tree;
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    let rules = of_type(tree, NodeType::ASSIGNMENT);
    assert_eq!(rules.len(), 21);
    assert_eq!(
        attribute(tree, rules[0], "name"),
        Some(AttributeValue::Text("rulelist".into()))
    );
    // A rule spans its continuation lines, comments and all.
    assert_eq!(
        slice(RFC_5234, tree, rules[8]),
        "alternation    =  concatenation\n                  *(*c-wsp \"/\" *c-wsp concatenation)"
    );
    let comments: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
        .collect();
    assert_eq!(comments.len(), 13);
    assert_eq!(
        slice(RFC_5234, tree, comments[0]),
        "; continues if next line starts"
    );
    // Comments on a rule's continuation lines are the rule's.
    assert_eq!(tree.parent_of(comments[0]), Some(rules[1]));
    // References to rules point at the names that define them, before or
    // after; core rules say so.
    let names = of_type(tree, NodeType::NAME);
    let reference = names
        .iter()
        .copied()
        .find(|&id| slice(RFC_5234, tree, id) == "rule" && attribute(tree, id, "rule").is_some())
        .expect("a reference to rule");
    let Some(AttributeValue::NodeRef(target)) = attribute(tree, reference, "rule") else {
        panic!("a rule reference");
    };
    assert_eq!(slice(RFC_5234, tree, target), "rule");
    assert_eq!(tree.parent_of(target), Some(rules[1]));
    let alpha = names
        .iter()
        .copied()
        .find(|&id| slice(RFC_5234, tree, id) == "ALPHA")
        .expect("ALPHA");
    assert_eq!(
        attribute(tree, alpha, "core"),
        Some(AttributeValue::Flag(true))
    );
}

#[test]
fn repetitions_options_and_values() {
    let source = "a = 2*3b [c] 4d *e 1*f\r\nb = %x41-5A / %d13.10 / %s\"Ab\" / \"x\" / <prose>\r\nc = (b)\r\nd = b\r\ne = b\r\nf = b\r\n";
    let document = AbnfReader::read(source).expect("reads");
    let tree = &document.tree;
    let loops = of_type(tree, NodeType::LOOP);
    let bounds: Vec<_> = loops
        .iter()
        .map(|&id| (attribute(tree, id, "min"), attribute(tree, id, "max")))
        .collect();
    let int = |value| Some(AttributeValue::Integer(value));
    assert_eq!(
        bounds,
        [
            (int(2), int(3)),
            (int(0), int(1)),
            (int(4), int(4)),
            (int(0), None),
            (int(1), None)
        ]
    );
    let literals = of_type(tree, NodeType::LITERAL);
    assert_eq!(slice(source, tree, literals[0]), "%x41-5A");
    assert_eq!(attribute(tree, literals[0], "radix"), int(16));
    assert_eq!(attribute(tree, literals[0], "first"), int(0x41));
    assert_eq!(attribute(tree, literals[0], "last"), int(0x5A));
    // %d13.10 is a concatenation of two values.
    assert_eq!(slice(source, tree, literals[2]), "10");
    assert_eq!(attribute(tree, literals[2], "value"), int(10));
    assert_eq!(attribute(tree, literals[2], "radix"), int(10));
    let dotted = tree.parent_of(literals[2]).expect("a parent");
    assert_eq!(slice(source, tree, dotted), "%d13.10");
    assert_eq!(
        attribute(tree, *literals.last().unwrap(), "prose"),
        Some(AttributeValue::Flag(true))
    );
    let strings = of_type(tree, NodeType::STRING);
    assert_eq!(
        attribute(tree, strings[0], "case_sensitive"),
        Some(AttributeValue::Flag(true))
    );
    assert_eq!(
        attribute(tree, strings[1], "case_sensitive"),
        Some(AttributeValue::Flag(false))
    );
    let groups = of_type(tree, NodeType::GROUP);
    let combinators: Vec<_> = groups
        .iter()
        .filter_map(|&id| attribute(tree, id, "combinator"))
        .collect();
    assert_eq!(
        combinators,
        [
            AttributeValue::Text("concatenation".into()),
            AttributeValue::Text("alternation".into()),
            AttributeValue::Text("concatenation".into())
        ]
    );
}

#[test]
fn issues_name_undefined_and_redefined_rules() {
    let source = "a = b / Digit\nA = \"x\"\nc =/ \"y\"\nc = \"z\"\nc =/ a\n";
    let document = AbnfReader::read(source).expect("reads");
    assert_eq!(
        document.issues,
        [
            AbnfIssue::Undefined {
                name: "b".into(),
                offset: 4
            },
            AbnfIssue::Redefined {
                name: "A".into(),
                offset: 14
            },
            AbnfIssue::IncrementalBeforeDefinition {
                name: "c".into(),
                offset: 22
            },
        ]
    );
    let tree = &document.tree;
    let rules = of_type(tree, NodeType::ASSIGNMENT);
    assert_eq!(
        attribute(tree, rules[4], "incremental"),
        Some(AttributeValue::Flag(true))
    );
}

#[test]
fn a_rule_list_that_breaks_the_syntax_is_refused() {
    assert!(AbnfReader::read("a = (b\n").is_err());
    assert!(AbnfReader::read("a = 3*2b\n").is_err());
    assert!(AbnfReader::read("a = %x5A-41\n").is_err());
    assert!(AbnfReader::read("= b\n").is_err());
}

#[test]
fn a_comment_ending_a_rule_is_the_rule_s() {
    let source = "a = b ; note\n; alone\nb = \"x\"\n";
    let tree = &AbnfReader::read(source).expect("reads").tree;
    let rules = of_type(tree, NodeType::ASSIGNMENT);
    let comments: Vec<_> = of_type(tree, NodeType::TOKEN);
    assert_eq!(slice(source, tree, comments[0]), "; note");
    assert_eq!(tree.parent_of(comments[0]), Some(rules[0]));
    assert_eq!(slice(source, tree, comments[1]), "; alone");
    assert_ne!(tree.parent_of(comments[1]), Some(rules[0]));
    assert_ne!(tree.parent_of(comments[1]), Some(rules[1]));
}

#[test]
fn issues_come_in_document_order() {
    let issues = AbnfReader::read("a = missing\na = \"x\"\n")
        .expect("reads")
        .issues;
    let offsets: Vec<_> = issues.iter().map(AbnfIssue::offset).collect();
    assert_eq!(offsets, [4, 12]);
    assert!(matches!(issues[0], AbnfIssue::Undefined { .. }));
}

#[test]
fn what_rfc_5234_forbids_does_not_read() {
    use super::AbnfError;
    assert_eq!(AbnfReader::read("").map(|_| ()), Err(AbnfError::Empty));
    assert_eq!(AbnfReader::read("  ").map(|_| ()), Err(AbnfError::Empty));
    assert!(AbnfReader::read("\n").is_ok());
    assert_eq!(
        AbnfReader::read("a = 4294967296*b\n").map(|_| ()),
        Err(AbnfError::InvalidNumber { offset: 4 })
    );
    assert_eq!(
        AbnfReader::read("a = 1*4294967296b\n").map(|_| ()),
        Err(AbnfError::InvalidNumber { offset: 6 })
    );
    assert!(matches!(
        AbnfReader::read("a = b ;\u{1}\n"),
        Err(AbnfError::UnexpectedByte { offset: 7, byte: 1 })
    ));
}
