//! The green-tree builder the parser feeds.
//!
//! It takes the calls `rowan::GreenNodeBuilder` takes and builds the same
//! tree, without `rowan`'s node cache. That cache interns every node of at
//! most three children, and when its table grows it rehashes each interned
//! node by walking the node's whole subtree (`rowan` 0.16,
//! `green/node_cache.rs`, `node_hash`). Nested parentheses — `(`, an
//! expression, `)` at every level — are such nodes all the way down, so
//! each growth of the table cost time quadratic in the nesting depth.
//! Building each node directly costs time linear in its children; what is
//! given up is sharing identical subtrees between positions, a memory
//! saving the parser never relied on (green nodes compare by structure).

use rowan::{GreenNode, GreenToken, NodeOrToken, SyntaxKind};

/// A point in the builder's output that a later node may start at: see
/// [`TreeBuilder::start_node_at`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Checkpoint(usize);

/// Builds a green tree from a well-nested sequence of node starts, tokens
/// and node finishes.
#[derive(Default, Debug)]
pub(crate) struct TreeBuilder {
    /// Each open node's kind and the index in `children` of its first child.
    parents: Vec<(SyntaxKind, usize)>,
    /// The finished children of every open node, outermost first.
    children: Vec<NodeOrToken<GreenNode, GreenToken>>,
}

impl TreeBuilder {
    /// Add a token to the current node.
    pub(crate) fn token(&mut self, kind: SyntaxKind, text: &str) {
        self.children
            .push(NodeOrToken::Token(GreenToken::new(kind, text)));
    }

    /// Start a node, which becomes the current one.
    pub(crate) fn start_node(&mut self, kind: SyntaxKind) {
        self.parents.push((kind, self.children.len()));
    }

    /// Finish the current node; its parent becomes the current one again.
    pub(crate) fn finish_node(&mut self) {
        let (kind, first_child) = self.parents.pop().expect("a node to finish");
        let node = GreenNode::new(kind, self.children.drain(first_child..));
        self.children.push(NodeOrToken::Node(node));
    }

    /// Mark the current position, so that a node started later at it wraps
    /// whatever is added from here on.
    pub(crate) fn checkpoint(&self) -> Checkpoint {
        Checkpoint(self.children.len())
    }

    /// Start a node that wraps everything added to the current node since
    /// `checkpoint`.
    pub(crate) fn start_node_at(&mut self, checkpoint: Checkpoint, kind: SyntaxKind) {
        let Checkpoint(at) = checkpoint;
        assert!(
            at <= self.children.len(),
            "checkpoint no longer valid, was finish_node called early?"
        );
        if let Some(&(_, first_child)) = self.parents.last() {
            assert!(
                at >= first_child,
                "checkpoint no longer valid, was an unmatched start_node_at called?"
            );
        }
        self.parents.push((kind, at));
    }

    /// The finished tree: the one node every start and finish built.
    pub(crate) fn finish(mut self) -> GreenNode {
        assert_eq!(self.children.len(), 1);
        match self.children.pop() {
            Some(NodeOrToken::Node(node)) => node,
            _ => panic!("the tree's root is a node"),
        }
    }
}
