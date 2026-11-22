#[cfg(test)]
mod tests {
    //! `Tree::production` is what constrained generation consults before a
    //! node closes; `check` is what runs after. If they disagree, a decoder
    //! that trusts `production` can build a tree that `check` then rejects.

    use crate::math::{MathNode, ScriptPosition};
    use crate::tree::{
        Arity, AttributeValue, Node, NodeId, NodeType, Span, Tree, TreeBuilder, TreeError,
    };

    #[test]
    fn a_math_leaf_carrying_children_is_rejected() {
        // A symbol's spelling is its span, not tokens below it. Math kinds are
        // not core leaf types, so the leaf guard has to know about them.
        for kind in [
            MathNode::Identifier,
            MathNode::Number,
            MathNode::Operator,
            MathNode::Text,
            MathNode::Space,
        ] {
            let mut builder = TreeBuilder::new();
            let child = builder
                .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
                .expect("token");
            let leaf = builder
                .push(kind.node_type(), Span::EMPTY, Vec::new(), &[child])
                .expect("leaf");
            assert!(
                wrapped(leaf, builder).is_err(),
                "{kind:?} must not take children"
            );
        }
    }

    fn wrapped(body: NodeId, mut builder: TreeBuilder) -> Result<Tree, crate::TreeError> {
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])?;
        builder.finish(root)
    }

    #[test]
    fn the_rule_read_before_closing_is_the_rule_checked_after() {
        // For every core node type with an arity rule, a node closed at each
        // count the rule admits is accepted, and one closed outside it is
        // rejected.
        for (node_type, counts) in [
            (NodeType::IF, 0..=4u32),
            (NodeType::RETURN, 0..=3),
            (NodeType::DECORATOR, 0..=3),
            (NodeType::ARGUMENT, 0..=3),
            (NodeType::LIST_ITEM, 0..=3),
        ] {
            let attributes = Vec::new();
            let rule = Arity::of(&Node::leaf(node_type, Span::EMPTY, attributes.clone()))
                .expect("the family has a rule");
            for count in counts {
                let mut builder = TreeBuilder::new();
                let children: Vec<NodeId> = (0..count)
                    .map(|_| {
                        builder
                            .push_leaf(NodeType::GROUP, Span::EMPTY, Vec::new())
                            .expect("child")
                    })
                    .collect();
                let node = builder
                    .push(node_type, Span::EMPTY, attributes.clone(), &children)
                    .expect("node");
                let checked = wrapped(node, builder).is_ok();
                assert_eq!(
                    checked,
                    rule.admits(count),
                    "{node_type:?} with {count} children"
                );
            }
        }
    }

    #[test]
    fn a_script_is_admitted_at_the_count_its_position_names() {
        for (position, admitted) in [("sub", 2u32), ("sup", 2), ("subsup", 3), ("supsub", 3)] {
            let attributes = vec![(
                "position".to_owned(),
                AttributeValue::Text(position.to_owned()),
            )];
            let rule = Arity::of(&Node::leaf(
                MathNode::Script.node_type(),
                Span::EMPTY,
                attributes.clone(),
            ))
            .expect("a positioned script has a rule");
            assert_eq!(rule, Arity::exactly(admitted), "{position}");
            for count in 1..=4 {
                let mut builder = TreeBuilder::new();
                let children: Vec<NodeId> = (0..count)
                    .map(|_| {
                        builder
                            .push_leaf(MathNode::Identifier.node_type(), Span::EMPTY, Vec::new())
                            .expect("child")
                    })
                    .collect();
                let node = builder
                    .push(
                        MathNode::Script.node_type(),
                        Span::EMPTY,
                        attributes.clone(),
                        &children,
                    )
                    .expect("script");
                assert_eq!(
                    wrapped(node, builder).is_ok(),
                    count == admitted,
                    "{position} with {count} children"
                );
            }
        }
    }

    #[test]
    fn every_math_kind_agrees_between_production_and_check() {
        // The core families are contiguous counts, which hid a Prescript bug:
        // its `(3, None)` bound admits 4, but a base and whole script pairs
        // means odd counts only. Walking every kind at every count is what
        // makes AG-1 a property of the rules rather than of the examples the
        // test happened to pick.
        for kind in MathNode::ALL {
            // A script needs a position to have a rule at all; give it one
            // that fixes the count.
            let attributes = match kind {
                MathNode::Script => vec![(
                    "position".to_owned(),
                    AttributeValue::Text("subsup".to_owned()),
                )],
                MathNode::UnderOver => vec![(
                    "position".to_owned(),
                    AttributeValue::Text("underover".to_owned()),
                )],
                _ => Vec::new(),
            };
            let Some(rule) = Arity::of(&Node::leaf(
                kind.node_type(),
                Span::EMPTY,
                attributes.clone(),
            )) else {
                continue;
            };
            for count in 0..=6u32 {
                let mut builder = TreeBuilder::new();
                let children: Vec<NodeId> = (0..count)
                    .map(|_| {
                        builder
                            .push_leaf(MathNode::Identifier.node_type(), Span::EMPTY, Vec::new())
                            .expect("child")
                    })
                    .collect();
                let node = builder
                    .push(kind.node_type(), Span::EMPTY, attributes.clone(), &children)
                    .expect("node");
                let result = wrapped(node, builder);
                // `production` rejecting a count must be rejection by `check`,
                // and the failure must be about the count, not about child
                // kinds (a `Fenced` also wants Operator/Row/Operator).
                if !rule.admits(count) {
                    match result {
                        Err(TreeError::UnexpectedArity { .. }) => {}
                        other => panic!(
                            "{kind:?}: production rejects {count} children, check gave {other:?}"
                        ),
                    }
                }
                // An admitted count must not be rejected *for its count*.
                if rule.admits(count)
                    && let Err(TreeError::UnexpectedArity { expected, .. }) = &result
                    && expected.contains("children")
                    && !expected.contains("only")
                {
                    panic!(
                        "{kind:?}: production admits {count} children, check rejected it: {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_prescript_takes_whole_pairs_of_scripts() {
        let rule = Arity::at_least_every(3, 2);
        for count in 0..=8 {
            assert_eq!(rule.admits(count), count >= 3 && count % 2 == 1, "{count}");
        }
        // The stride gates closing, not growth: 3 grows to 4 (to reach 5),
        // and 4 is not a legal place to stop.
        assert!(rule.admits_more(3));
        assert!(rule.admits_more(4));
        assert!(!rule.may_close(4));
        assert!(rule.may_close(5));
    }

    #[test]
    fn a_script_without_its_position_has_no_rule_and_is_rejected() {
        let mut builder = TreeBuilder::new();
        let child = builder
            .push_leaf(MathNode::Identifier.node_type(), Span::EMPTY, Vec::new())
            .expect("child");
        let script = builder
            .push(
                MathNode::Script.node_type(),
                Span::EMPTY,
                Vec::new(),
                &[child],
            )
            .expect("script");
        // No rule yet, so a caller cannot decide — but `check` still refuses.
        assert_eq!(
            Arity::of(&Node::leaf(
                MathNode::Script.node_type(),
                Span::EMPTY,
                Vec::new()
            )),
            None
        );
        assert!(wrapped(script, builder).is_err());
    }

    #[test]
    fn a_position_from_the_other_family_names_no_script_count() {
        // `under` is a limit position, so it does not name a script count.
        assert_eq!(ScriptPosition::from_name("under"), None);
        let attributes = vec![(
            "position".to_owned(),
            AttributeValue::Text("under".to_owned()),
        )];
        assert_eq!(
            Arity::of(&Node::leaf(
                MathNode::Script.node_type(),
                Span::EMPTY,
                attributes
            )),
            None
        );
    }

    #[test]
    fn production_reports_a_position_it_cannot_have_as_an_error() {
        // Spec 0001 §6.1: a node whose attributes name a rule it cannot have
        // is not "unknown". A producer reading the rule must be able to tell
        // an unfinished node from a malformed one before it closes.
        let mut builder = TreeBuilder::new();
        let child = builder
            .push_leaf(MathNode::Identifier.node_type(), Span::EMPTY, Vec::new())
            .expect("child");
        let script = builder
            .push(
                MathNode::Script.node_type(),
                Span::EMPTY,
                vec![(
                    "position".to_owned(),
                    AttributeValue::Text("under".to_owned()),
                )],
                &[child],
            )
            .expect("script");
        let root = builder
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[script])
            .expect("root");
        // The builder refuses it outright, which is the stronger answer.
        assert!(matches!(
            builder.finish(root),
            Err(TreeError::InvalidProductionAttribute { .. })
        ));
        // A deserialized arena can still hold one, and the public query must
        // report it as invalid rather than unknown.
        let bad = Tree::from_parts(
            vec![
                Node::leaf(MathNode::Identifier.node_type(), Span::EMPTY, Vec::new()),
                Node {
                    node_type: MathNode::Script.node_type(),
                    span: Span::EMPTY,
                    attributes: vec![(
                        "position".to_owned(),
                        AttributeValue::Text("under".to_owned()),
                    )],
                    children: vec![NodeId::new(0)],
                    subtree_size: 2,
                },
                Node {
                    node_type: NodeType::ROOT,
                    span: Span::EMPTY,
                    attributes: Vec::new(),
                    children: vec![NodeId::new(1)],
                    subtree_size: 3,
                },
            ],
            NodeId::new(2),
        );
        assert!(matches!(
            bad.production(NodeId::new(1)),
            Err(TreeError::InvalidProductionAttribute { .. })
        ));
        assert!(bad.check().is_err());
        // A script with no position at all is unknown, not invalid: the count
        // is not determined yet, so a producer may still fill it in.
        let bare = Tree::from_parts(
            vec![
                Node {
                    node_type: MathNode::Script.node_type(),
                    span: Span::EMPTY,
                    attributes: Vec::new(),
                    children: Vec::new(),
                    subtree_size: 1,
                },
                Node {
                    node_type: NodeType::ROOT,
                    span: Span::EMPTY,
                    attributes: Vec::new(),
                    children: vec![NodeId::new(0)],
                    subtree_size: 2,
                },
            ],
            NodeId::new(1),
        );
        assert_eq!(bare.production(NodeId::new(0)), Ok(None));
    }

    #[test]
    fn the_root_admits_one_body_and_tokens_beside_it() {
        let mut builder = TreeBuilder::new();
        let before = builder
            .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
            .expect("token");
        let body = builder
            .push_leaf(NodeType::GROUP, Span::EMPTY, Vec::new())
            .expect("body");
        let after = builder
            .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
            .expect("token");
        let root = builder
            .push(
                NodeType::ROOT,
                Span::EMPTY,
                Vec::new(),
                &[before, body, after],
            )
            .expect("root");
        let tree = builder
            .finish(root)
            .expect("one body with tokens beside it");
        assert_eq!(
            tree.production(tree.root()).unwrap(),
            Some(Arity::exactly(1))
        );
    }
}
