#[cfg(test)]
mod tests {
    //! `Tree::production` is what constrained generation consults before a
    //! node closes; `check` is what runs after. If they disagree, a decoder
    //! that trusts `production` can build a tree that `check` then rejects.

    use crate::math::{MathNode, ScriptPosition};
    use crate::tree::{Arity, AttributeValue, Node, NodeId, NodeType, Span, Tree, TreeBuilder};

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
