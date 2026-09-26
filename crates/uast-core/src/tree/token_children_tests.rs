// Child constraints (spec 0001 §5.2, §6) count only structural children:
// `Token` children, whether trivia or syntax, may interleave anywhere
// (§5.4). These trees are what a lossless JSON or Python parser produces.

use crate::tree::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder, TreeError};

fn token(b: &mut TreeBuilder, kind: &str) -> NodeId {
    b.push_leaf(
        NodeType::TOKEN,
        Span::EMPTY,
        vec![("kind".to_string(), AttributeValue::Text(kind.to_string()))],
    )
    .expect("token")
}

fn finish(b: TreeBuilder, body: NodeId, language: &str) -> Result<Tree, TreeError> {
    let mut b = b;
    let root = b
        .push(
            NodeType::ROOT,
            Span::EMPTY,
            vec![(
                "language".to_string(),
                AttributeValue::Text(language.to_string()),
            )],
            &[body],
        )
        .expect("root");
    b.finish(root)
}

/// `{ "k" : 1 }` with every punctuation and whitespace byte as a token.
fn json_object(value_type: NodeType) -> Result<Tree, TreeError> {
    let mut b = TreeBuilder::new();
    let open = token(&mut b, "symbol");
    let ws = token(&mut b, "whitespace");
    let key = b
        .push_leaf(NodeType::STRING, Span::EMPTY, Vec::new())
        .unwrap();
    let colon = token(&mut b, "symbol");
    let ws2 = token(&mut b, "whitespace");
    let value = b.push_leaf(value_type, Span::EMPTY, Vec::new()).unwrap();
    let member = b
        .push(
            NodeType::MEMBER,
            Span::EMPTY,
            Vec::new(),
            &[key, colon, ws2, value],
        )
        .unwrap();
    let close = token(&mut b, "symbol");
    let object = b
        .push(
            NodeType::OBJECT,
            Span::EMPTY,
            Vec::new(),
            &[open, ws, member, close],
        )
        .unwrap();
    finish(b, object, "json")
}

#[test]
fn tokens_interleave_with_members_and_objects() {
    json_object(NodeType::NUMBER).expect("tokens are not counted");
}

#[test]
fn structural_children_are_still_checked() {
    // A Token in value position leaves the Member with one structural child.
    let err = json_object(NodeType::TOKEN).expect_err("Member needs a value");
    assert!(matches!(err, TreeError::UnexpectedArity { .. }));

    // An Object still takes only Members besides tokens.
    let mut b = TreeBuilder::new();
    let open = token(&mut b, "symbol");
    let stray = b
        .push_leaf(NodeType::NUMBER, Span::EMPTY, Vec::new())
        .unwrap();
    let object = b
        .push(NodeType::OBJECT, Span::EMPTY, Vec::new(), &[open, stray])
        .unwrap();
    assert!(finish(b, object, "json").is_err());
}

#[test]
fn tokens_do_not_count_toward_fixed_arities_or_trailing_blocks() {
    let mut b = TreeBuilder::new();
    let kw = token(&mut b, "symbol");
    let cond = b
        .push_leaf(NodeType::NAME, Span::EMPTY, Vec::new())
        .unwrap();
    let colon = token(&mut b, "symbol");
    let block = b
        .push(NodeType::BLOCK, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let trailing = token(&mut b, "comment");
    let if_node = b
        .push(
            NodeType::IF,
            Span::EMPTY,
            Vec::new(),
            &[kw, cond, colon, block, trailing],
        )
        .unwrap();
    let def_kw = token(&mut b, "symbol");
    let body = b
        .push(NodeType::BLOCK, Span::EMPTY, Vec::new(), &[if_node])
        .unwrap();
    let nl = token(&mut b, "whitespace");
    let func = b
        .push(
            NodeType::FUNCTION_DEF,
            Span::EMPTY,
            Vec::new(),
            &[def_kw, body, nl],
        )
        .unwrap();
    let module = b
        .push(NodeType::MODULE, Span::EMPTY, Vec::new(), &[func])
        .unwrap();
    finish(b, module, "python").expect("If has 2 structural children; the def ends in a Block");
}

#[test]
fn root_tokens_surround_the_single_body() {
    // `  {}\n`: the whitespace lies outside the Object's span, so it sits
    // under Root beside the body.
    let mut b = TreeBuilder::new();
    let lead = token(&mut b, "whitespace");
    let object = b
        .push(NodeType::OBJECT, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let trail = token(&mut b, "whitespace");
    let root = b
        .push(
            NodeType::ROOT,
            Span::EMPTY,
            vec![(
                "language".to_string(),
                AttributeValue::Text("json".to_string()),
            )],
            &[lead, object, trail],
        )
        .unwrap();
    let tree = b.finish(root).expect("tokens beside the body are allowed");
    assert_eq!(tree.body(), Some(object));

    // Two structural children is still not a valid Root.
    let mut b = TreeBuilder::new();
    let a = b
        .push(NodeType::OBJECT, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let c = b
        .push(NodeType::OBJECT, Span::EMPTY, Vec::new(), &[])
        .unwrap();
    let root = b
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[a, c])
        .unwrap();
    assert!(matches!(b.finish(root), Err(TreeError::InvalidRoot { .. })));
}

#[test]
fn a_replacement_with_root_tokens_splices_only_its_body() {
    let mut b = TreeBuilder::new();
    let hole = b
        .push_leaf(NodeType::HOLE, Span::EMPTY, Vec::new())
        .unwrap();
    let group = b
        .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &[hole])
        .unwrap();
    let root = b
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[group])
        .unwrap();
    let tree = b.finish(root).unwrap();

    let mut b = TreeBuilder::new();
    let ws = token(&mut b, "whitespace");
    let name = b
        .push_leaf(NodeType::NAME, Span::EMPTY, Vec::new())
        .unwrap();
    let root = b
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[ws, name])
        .unwrap();
    let replacement = b.finish(root).unwrap();

    let filled = tree.fill_hole(hole, &replacement).unwrap();
    let group = filled.body().unwrap();
    let kids = &filled.node(group).children;
    assert_eq!(kids.len(), 1);
    assert_eq!(filled.node(kids[0]).node_type, NodeType::NAME);
}
