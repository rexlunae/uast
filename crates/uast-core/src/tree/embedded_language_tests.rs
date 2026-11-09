// Embedded languages and code-switching (spec 0001 §4.3, PR-6): a `language`
// on any node governs its subtree, and a nested grammar opens on the body
// shape PR-1 would require of a root.

use crate::tree::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder, TreeError};
use crate::{LanguageTag, SourceLanguage};

fn language(tag: &str) -> Vec<(String, AttributeValue)> {
    vec![("language".into(), AttributeValue::Text(tag.into()))]
}

/// An English discourse whose single paragraph holds `inner`, built by `add`.
fn english_around(
    add: impl FnOnce(&mut TreeBuilder) -> NodeId,
) -> Result<(Tree, NodeId), TreeError> {
    let mut builder = TreeBuilder::new();
    let inner = add(&mut builder);
    let sentence = builder.push(NodeType::SENTENCE, Span::EMPTY, Vec::new(), &[inner])?;
    let paragraph = builder.push(NodeType::PARAGRAPH, Span::EMPTY, Vec::new(), &[sentence])?;
    let discourse = builder.push(NodeType::DISCOURSE, Span::EMPTY, Vec::new(), &[paragraph])?;
    let root = builder.push(NodeType::ROOT, Span::EMPTY, language("en"), &[discourse])?;
    Ok((builder.finish(root)?, inner))
}

fn tag(text: &str) -> SourceLanguage {
    SourceLanguage::Natural(text.parse::<LanguageTag>().expect("valid language tag"))
}

#[test]
fn a_word_can_switch_language_and_its_neighbours_keep_the_root_language() {
    let (tree, word) = english_around(|builder| {
        builder
            .push(NodeType::TOKEN, Span::EMPTY, language("de"), &[])
            .expect("a German token")
    })
    .expect("a human language switches at any granularity");

    assert_eq!(tree.language_of(word).unwrap(), tag("de"));
    let sentence = tree.parent_of(word).expect("the token's sentence");
    assert_eq!(tree.language_of(sentence).unwrap(), tag("en"));
}

#[test]
fn an_embedded_grammar_opens_on_its_body_shape() {
    let (tree, object) = english_around(|builder| {
        builder
            .push(NodeType::OBJECT, Span::EMPTY, language("code:json"), &[])
            .expect("a JSON object")
    })
    .expect("JSON embedded on an Object");
    assert_eq!(tree.language_of(object).unwrap().to_string(), "code:json");

    let error = english_around(|builder| {
        builder
            .push(NodeType::GROUP, Span::EMPTY, language("code:json"), &[])
            .expect("a group")
    })
    .expect_err("JSON cannot open on a Group");
    assert!(
        matches!(error, TreeError::BadEmbeddedBody { .. }),
        "{error}"
    );
}

#[test]
fn restating_the_inherited_language_is_not_a_boundary() {
    let mut builder = TreeBuilder::new();
    let value = builder
        .push(NodeType::NUMBER, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let key = builder
        .push(NodeType::STRING, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let member = builder
        .push(
            NodeType::MEMBER,
            Span::EMPTY,
            language("code:json"),
            &[key, value],
        )
        .unwrap();
    let object = builder
        .push(NodeType::OBJECT, Span::EMPTY, Vec::new(), &[member])
        .unwrap();
    let root = builder
        .push(
            NodeType::ROOT,
            Span::EMPTY,
            language("code:json"),
            &[object],
        )
        .unwrap();
    builder
        .finish(root)
        .expect("a Member restating JSON inside JSON opens nothing");
}

#[test]
fn a_malformed_nested_language_is_an_error() {
    let error = english_around(|builder| {
        builder
            .push(NodeType::TOKEN, Span::EMPTY, language("not a tag!"), &[])
            .unwrap()
    })
    .expect_err("a nested language must parse");
    assert!(
        matches!(error, TreeError::InvalidLanguage { .. }),
        "{error}"
    );
}

#[test]
fn a_node_with_no_language_on_its_path_has_none() {
    let mut builder = TreeBuilder::new();
    let body = builder
        .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let root = builder
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
        .unwrap();
    let tree = builder.finish(root).unwrap();
    assert_eq!(tree.language_of(body).unwrap(), tag("und"));
    assert!(matches!(
        tree.language_of(NodeId::new(999)),
        Err(TreeError::UnknownNode { .. })
    ));
}

#[test]
fn a_replacement_keeps_the_language_its_root_declared() {
    let (host, placeholder) = english_around(|builder| {
        builder
            .push(NodeType::TOKEN, Span::EMPTY, Vec::new(), &[])
            .unwrap()
    })
    .unwrap();

    let mut builder = TreeBuilder::new();
    let object = builder
        .push(
            NodeType::OBJECT,
            Span::EMPTY,
            vec![
                ("alpha".into(), AttributeValue::Flag(true)),
                ("title".into(), AttributeValue::Text("settings".into())),
            ],
            &[],
        )
        .unwrap();
    let root = builder
        .push(
            NodeType::ROOT,
            Span::EMPTY,
            language("code:json"),
            &[object],
        )
        .unwrap();
    let json = builder.finish(root).unwrap();

    let revised = host.replace_subtree(placeholder, &json).unwrap();
    let object = revised
        .pre_order_ids()
        .into_iter()
        .find(|&id| revised.node(id).node_type == NodeType::OBJECT)
        .unwrap();
    assert_eq!(
        revised.language_of(object).unwrap().to_string(),
        "code:json"
    );
    let keys: Vec<&str> = revised
        .node(object)
        .attributes
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        keys,
        ["alpha", "language", "title"],
        "attributes stay sorted"
    );

    // A replacement in the host's own language adds no attribute.
    let mut builder = TreeBuilder::new();
    let token = builder
        .push(NodeType::TOKEN, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let discourse = builder
        .push(NodeType::DISCOURSE, Span::EMPTY, Vec::new(), &[token])
        .unwrap();
    let root = builder
        .push(NodeType::ROOT, Span::EMPTY, language("en"), &[discourse])
        .unwrap();
    let english = builder.finish(root).unwrap();
    let revised = host.replace_subtree(placeholder, &english).unwrap();
    assert!(
        revised
            .pre_order_ids()
            .into_iter()
            .filter(|&id| id != revised.root())
            .all(|id| revised.node(id).attributes.is_empty())
    );
}

#[test]
fn a_tree_read_from_part_of_a_source_is_grafted_where_that_part_is() {
    // `{"a":1}` read on its own, then placed at byte 4 of `see {"a":1}`.
    let mut inner = TreeBuilder::new();
    let number = inner
        .push_leaf(NodeType::NUMBER, Span::new(5, 6).unwrap(), Vec::new())
        .unwrap();
    let key = inner
        .push_leaf(NodeType::STRING, Span::new(1, 4).unwrap(), Vec::new())
        .unwrap();
    let member = inner
        .push(
            NodeType::MEMBER,
            Span::new(1, 6).unwrap(),
            Vec::new(),
            &[key, number],
        )
        .unwrap();
    let object = inner
        .push(
            NodeType::OBJECT,
            Span::new(0, 7).unwrap(),
            Vec::new(),
            &[member],
        )
        .unwrap();
    let root = inner
        .push(
            NodeType::ROOT,
            Span::new(0, 7).unwrap(),
            language("code:json"),
            &[object],
        )
        .unwrap();
    let inner = inner.finish(root).unwrap();
    let body = inner.body().unwrap();

    let mut outer = TreeBuilder::new();
    let word = outer
        .push_leaf(NodeType::TOKEN, Span::new(0, 3).unwrap(), Vec::new())
        .unwrap();
    let space = outer
        .push_leaf(NodeType::TOKEN, Span::new(3, 4).unwrap(), Vec::new())
        .unwrap();
    let grafted = outer.graft(&inner, body, 4, language("code:json")).unwrap();
    let sentence = outer
        .push(
            NodeType::SENTENCE,
            Span::new(0, 11).unwrap(),
            Vec::new(),
            &[word, space, grafted],
        )
        .unwrap();
    let paragraph = outer
        .push(
            NodeType::PARAGRAPH,
            Span::new(0, 11).unwrap(),
            Vec::new(),
            &[sentence],
        )
        .unwrap();
    let discourse = outer
        .push(
            NodeType::DISCOURSE,
            Span::new(0, 11).unwrap(),
            Vec::new(),
            &[paragraph],
        )
        .unwrap();
    let root = outer
        .push(
            NodeType::ROOT,
            Span::new(0, 11).unwrap(),
            language("en"),
            &[discourse],
        )
        .unwrap();
    let tree = outer.finish(root).unwrap();

    let object = tree.node(grafted);
    assert_eq!((object.span.start, object.span.end), (4, 11));
    assert_eq!(tree.language_of(grafted).unwrap().to_string(), "code:json");
    let member = tree.node(object.children[0]);
    assert_eq!((member.span.start, member.span.end), (5, 10));
    assert_eq!(tree.language_of(word).unwrap(), tag("en"));
}

/// A tree whose body has two leaves, the second referring to the first.
fn referring_pair() -> (Tree, NodeId) {
    let mut inner = TreeBuilder::new();
    let first = inner
        .push_leaf(NodeType::TOKEN, Span::new(0, 1).unwrap(), Vec::new())
        .unwrap();
    let second = inner
        .push_leaf(
            NodeType::TOKEN,
            Span::new(1, 2).unwrap(),
            vec![("refers".into(), AttributeValue::NodeRef(first))],
        )
        .unwrap();
    let pair = inner
        .push(
            NodeType::OBJECT,
            Span::new(0, 10).unwrap(),
            Vec::new(),
            &[first, second],
        )
        .unwrap();
    let root = inner
        .push(
            NodeType::ROOT,
            Span::new(0, 10).unwrap(),
            language("code:json"),
            &[pair],
        )
        .unwrap();
    let tree = inner.finish(root).unwrap();
    let body = tree.body().unwrap();
    (tree, body)
}

#[test]
fn a_reference_inside_a_graft_points_at_the_copy() {
    let (inner, body) = referring_pair();
    let mut outer = TreeBuilder::new();
    for at in 0..3 {
        outer
            .push_leaf(NodeType::TOKEN, Span::new(at, at + 1).unwrap(), Vec::new())
            .unwrap();
    }
    let grafted = outer.graft(&inner, body, 3, Vec::new()).unwrap();
    let (first, second) = {
        let children = &outer.node(grafted).unwrap().children;
        (children[0], children[1])
    };
    assert_eq!(
        outer.node(second).unwrap().attribute("refers"),
        Some(&AttributeValue::NodeRef(first))
    );
}

#[test]
fn a_failed_graft_leaves_nothing_behind() {
    let (inner, body) = referring_pair();
    let mut outer = TreeBuilder::new();
    let word = outer
        .push_leaf(NodeType::TOKEN, Span::new(0, 1).unwrap(), Vec::new())
        .unwrap();
    // The leaves move without overflowing; their parent's end does not.
    assert!(outer.graft(&inner, body, u64::MAX - 5, Vec::new()).is_err());
    assert_eq!(outer.len(), 1);
    let group = outer
        .push(
            NodeType::GROUP,
            Span::new(0, 1).unwrap(),
            Vec::new(),
            &[word],
        )
        .unwrap();
    let root = outer
        .push(
            NodeType::ROOT,
            Span::new(0, 1).unwrap(),
            Vec::new(),
            &[group],
        )
        .unwrap();
    assert!(outer.finish(root).is_ok());
}
