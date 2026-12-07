//! Every clause the grammar accepts at the top of a query is accepted at the
//! top of a subquery body too — `CALL { … }`, `EXISTS { … }`,
//! `COLLECT { … }` and `COUNT { … }` — and no input yields an `ERROR` node without a
//! diagnostic.

use decypher::cst::parse;
use decypher::syntax::{SyntaxKind, SyntaxNode};

/// One query body per clause keyword, each opening with that keyword, and
/// the CST node its clause builds.
const CLAUSES: &[(&str, &str, SyntaxKind)] = &[
    ("MATCH", "MATCH (n) RETURN n AS z", SyntaxKind::MATCH_CLAUSE),
    (
        "OPTIONAL",
        "OPTIONAL MATCH (n) RETURN n AS z",
        SyntaxKind::MATCH_CLAUSE,
    ),
    ("RETURN", "RETURN 1 AS z", SyntaxKind::RETURN_CLAUSE),
    ("WITH", "WITH 1 AS z RETURN z", SyntaxKind::WITH_CLAUSE),
    (
        "UNWIND",
        "UNWIND [1] AS z RETURN z",
        SyntaxKind::UNWIND_CLAUSE,
    ),
    ("CREATE", "CREATE (n)", SyntaxKind::CREATE_CLAUSE),
    ("MERGE", "MERGE (n)", SyntaxKind::MERGE_CLAUSE),
    ("DELETE", "DELETE n", SyntaxKind::DELETE_CLAUSE),
    ("DETACH", "DETACH DELETE n", SyntaxKind::DELETE_CLAUSE),
    ("SET", "SET n.p = 1", SyntaxKind::SET_CLAUSE),
    ("REMOVE", "REMOVE n.p", SyntaxKind::REMOVE_CLAUSE),
    (
        "FOREACH",
        "FOREACH (x IN [1] | CREATE (n))",
        SyntaxKind::FOREACH_CLAUSE,
    ),
    (
        "CALL",
        "CALL { RETURN 1 AS z } RETURN z",
        SyntaxKind::CALL_SUBQUERY_CLAUSE,
    ),
    ("YIELD", "YIELD z RETURN z", SyntaxKind::IN_QUERY_CALL),
    (
        "LOAD",
        "LOAD CSV FROM 'a' AS x RETURN 1 AS z",
        SyntaxKind::LOAD_CSV_CLAUSE,
    ),
    (
        "LOAD WITH HEADERS",
        "LOAD CSV WITH HEADERS FROM 'a' AS x FIELDTERMINATOR ';' RETURN x AS z",
        SyntaxKind::LOAD_CSV_CLAUSE,
    ),
    ("FINISH", "MATCH (n) FINISH", SyntaxKind::FINISH_CLAUSE),
    ("USE", "USE db RETURN 1 AS z", SyntaxKind::USE_CLAUSE),
    ("SHOW", "SHOW INDEXES", SyntaxKind::SHOW_CLAUSE),
    ("DROP", "DROP INDEX i", SyntaxKind::DROP_INDEX),
];

/// The node of kind `outer` that the subquery syntax builds.
fn subquery(tree: &SyntaxNode, outer: SyntaxKind) -> SyntaxNode {
    tree.descendants()
        .find(|n| n.kind() == outer)
        .unwrap_or_else(|| panic!("no {outer:?} in {tree:#?}"))
}

/// Parse `query`, require no diagnostics and no `ERROR` element, and
/// require a node of kind `clause` inside the subquery node of kind `outer`.
fn assert_clause_inside(query: &str, outer: SyntaxKind, clause: SyntaxKind) {
    let parsed = parse(query);
    assert!(
        parsed.errors.is_empty(),
        "{query}: unexpected diagnostics {:?}",
        parsed.errors
    );
    let errors: Vec<_> = parsed
        .tree
        .descendants_with_tokens()
        .filter(|e| e.kind() == SyntaxKind::ERROR)
        .collect();
    assert!(errors.is_empty(), "{query}: ERROR elements {errors:?}");
    let sub = subquery(&parsed.tree, outer);
    assert!(
        sub.descendants().any(|n| n.kind() == clause),
        "{query}: no {clause:?} inside {outer:?}: {sub:#?}"
    );
}

#[test]
fn every_clause_opens_a_call_subquery() {
    for &(_, body, clause) in CLAUSES {
        let query = format!("MATCH (n) CALL {{ {body} }} RETURN 1 AS done");
        assert_clause_inside(&query, SyntaxKind::CALL_SUBQUERY_CLAUSE, clause);
    }
}

#[test]
fn every_clause_opens_an_exists_subquery() {
    for &(_, body, clause) in CLAUSES {
        let query = format!("MATCH (n) WHERE EXISTS {{ {body} }} RETURN n");
        assert_clause_inside(&query, SyntaxKind::EXISTS_SUBQUERY, clause);
    }
}

#[test]
fn every_clause_opens_a_collect_subquery() {
    for &(_, body, clause) in CLAUSES {
        let query = format!("MATCH (n) RETURN COLLECT {{ {body} }} AS c");
        assert_clause_inside(&query, SyntaxKind::COLLECT_SUBQUERY, clause);
    }
}

#[test]
fn every_clause_opens_a_count_subquery() {
    for &(_, body, clause) in CLAUSES {
        let query = format!("MATCH (n) RETURN COUNT {{ {body} }} AS c");
        assert_clause_inside(&query, SyntaxKind::COUNT_SUBQUERY, clause);
    }
}

/// The query that first showed the gap, through to the AST.
#[test]
fn load_csv_inside_call_reaches_the_ast() {
    let query = "CALL { LOAD CSV FROM 'a' AS x RETURN 1 AS z } RETURN z";
    decypher::parse(query).expect("LOAD CSV opens a CALL subquery");
    let query = "MATCH (n) WHERE EXISTS { LOAD CSV FROM 'a' AS x RETURN x } RETURN n";
    decypher::parse(query).expect("LOAD CSV opens an EXISTS subquery");
}

/// Every `ERROR` node or token in a tree lies within some diagnostic's span.
fn assert_no_silent_error(query: &str) {
    let parsed = parse(query);
    for element in parsed.tree.descendants_with_tokens() {
        if element.kind() != SyntaxKind::ERROR {
            continue;
        }
        let at = usize::from(element.text_range().start());
        assert!(
            parsed
                .errors
                .iter()
                .any(|e| e.span.start <= at && at <= e.span.end),
            "{query:?}: ERROR at {at} without a diagnostic (diagnostics: {:?})",
            parsed.errors
        );
    }
}

#[test]
fn every_error_node_carries_a_diagnostic() {
    // Each recovery path that builds an ERROR node.
    for query in [
        "MATCH (n) CALL { 1 2 3 } RETURN n",
        "MATCH (n) WHERE EXISTS { MATCH (n) 1 } RETURN n",
        "MATCH (n) RETURN COLLECT { MATCH (m) RETURN m 7 } AS c",
        "CALL { RETURN 1 AS z ) } RETURN z",
        "CALL .x()",
        "DROP NOTHING",
        "RETURN",
        "MATCH (n RETURN n",
        "§",
        "RETURN 1 § 2",
        "MATCH (n) WHERE n.p = § RETURN n",
        "1 2 3",
    ] {
        assert_no_silent_error(query);
    }
    // And random token soup.
    let words = [
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        "-",
        "->",
        "<-",
        ":R",
        "n",
        "1",
        "'s'",
        ",",
        "|",
        ".",
        "=",
        "§",
        "$p",
        "MATCH ",
        "RETURN ",
        "WITH ",
        "CALL ",
        "EXISTS ",
        "COLLECT ",
        "LOAD CSV ",
        "FROM ",
        "AS ",
        "DROP ",
        "YIELD ",
        "WHERE ",
        "UNION ",
        "FOREACH ",
        "SET ",
        "CASE ",
        "END ",
    ];
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..20_000 {
        let len = (next() % 16) as usize;
        let body: String = (0..len)
            .map(|_| words[(next() % words.len() as u64) as usize])
            .collect();
        for query in [
            body.clone(),
            format!("CALL {{ {body} }} RETURN 1"),
            format!("MATCH (n) WHERE EXISTS {{ {body} }} RETURN n"),
            format!("RETURN {body}"),
        ] {
            assert_no_silent_error(&query);
        }
    }
}

/// Every part of a `UNION` chain inside `CALL { … }` reaches the AST, in
/// order, each with its own `ALL`.
#[test]
fn every_union_part_of_a_call_body_reaches_the_ast() {
    use decypher::ast::query::{QueryBody, ReadingClause, SingleQueryKind};
    let query = decypher::parse(
        "CALL { RETURN 1 AS v UNION RETURN 2 AS v UNION ALL RETURN 3 AS v UNION RETURN 4 AS v } \
         RETURN v",
    )
    .expect("parses");
    let QueryBody::SingleQuery(single) = &query.statements[0] else {
        panic!("a single query: {query:?}");
    };
    let SingleQueryKind::SinglePart(part) = &single.kind else {
        panic!("a single-part query: {single:?}");
    };
    let ReadingClause::CallSubquery(call) = &part.reading_clauses[0] else {
        panic!("a CALL subquery: {part:?}");
    };
    assert_four_union_parts(&call.query);
}

/// `body` is the four-part chain `1 UNION 2 UNION ALL 3 UNION 4`: every part
/// in order, each with its own `ALL`.
fn assert_four_union_parts(body: &decypher::ast::query::RegularQuery) {
    assert!(format!("{:?}", body.single_query).contains("Integer(1)"));
    let parts: Vec<(bool, String)> = body
        .unions
        .iter()
        .map(|u| (u.all, format!("{:?}", u.single_query)))
        .collect();
    assert_eq!(parts.len(), 3, "{parts:?}");
    for (i, (all, n)) in [(false, 2), (true, 3), (false, 4)].into_iter().enumerate() {
        assert_eq!(parts[i].0, all, "part {}", i + 1);
        for other in [2, 3, 4] {
            assert_eq!(
                parts[i].1.contains(&format!("Integer({other})")),
                other == n,
                "part {}: {}",
                i + 1,
                parts[i].1
            );
        }
    }
}

/// The subquery expression `RETURN <expr> AS e` projects.
fn returned_expression(query: &str) -> decypher::ast::expr::Expression {
    use decypher::ast::query::{QueryBody, SinglePartBody, SingleQueryKind};
    let query = decypher::parse(query).unwrap_or_else(|e| panic!("{query}: {e:?}"));
    let QueryBody::SingleQuery(single) = &query.statements[0] else {
        panic!("a single query: {query:?}");
    };
    let SingleQueryKind::SinglePart(part) = &single.kind else {
        panic!("a single-part query: {single:?}");
    };
    let SinglePartBody::Return(ret) = &part.body else {
        panic!("a RETURN: {part:?}");
    };
    ret.items[0].expression.clone()
}

const FOUR_PARTS: &str =
    "RETURN 1 AS v UNION RETURN 2 AS v UNION ALL RETURN 3 AS v UNION RETURN 4 AS v";

/// `EXISTS`, `COUNT` and `COLLECT` subqueries take a full query, `UNION`
/// included (Cypher Manual, "EXISTS subqueries", "COUNT subqueries",
/// "COLLECT subqueries"), and every part reaches the AST.
#[test]
fn every_union_part_of_a_subquery_expression_reaches_the_ast() {
    use decypher::ast::expr::{ExistsInner, Expression};
    match returned_expression(&format!("RETURN EXISTS {{ {FOUR_PARTS} }} AS e")) {
        Expression::Exists(exists) => match *exists.inner {
            ExistsInner::RegularQuery(query) => assert_four_union_parts(&query),
            other => panic!("a query body: {other:?}"),
        },
        other => panic!("an EXISTS subquery: {other:?}"),
    }
    match returned_expression(&format!("RETURN COUNT {{ {FOUR_PARTS} }} AS e")) {
        Expression::CountSubquery(count) => assert_four_union_parts(&count.query),
        other => panic!("a COUNT subquery: {other:?}"),
    }
    match returned_expression(&format!("RETURN COLLECT {{ {FOUR_PARTS} }} AS e")) {
        Expression::CollectSubquery(collect) => assert_four_union_parts(&collect.query),
        other => panic!("a COLLECT subquery: {other:?}"),
    }
}

/// A `UNION` with no part after it, or before it, is a diagnosed error in
/// every subquery body.
#[test]
fn an_empty_union_part_is_a_syntax_error() {
    for body in [
        "RETURN 1 AS v UNION",
        "UNION RETURN 1 AS v",
        "RETURN 1 AS v UNION ALL UNION RETURN 2 AS v",
    ] {
        for query in [
            format!("CALL {{ {body} }} RETURN v"),
            format!("RETURN EXISTS {{ {body} }} AS e"),
            format!("RETURN COUNT {{ {body} }} AS e"),
            format!("RETURN COLLECT {{ {body} }} AS e"),
        ] {
            assert!(!parse(&query).errors.is_empty(), "{query}");
            assert!(decypher::parse(&query).is_err(), "{query}");
            assert_no_silent_error(&query);
        }
    }
}

/// A `UNION` chain of any length parses, and its tree stays shallow: the
/// parts are sibling `UNION` nodes (a nested chain used to overflow the
/// stack, in the parser and in the tree's drop, a few thousand parts in).
#[test]
fn a_long_union_chain_in_a_subquery_parses() {
    let chain = vec!["RETURN 1 AS v"; 50_000].join(" UNION ALL ");
    for query in [
        format!("CALL {{ {chain} }} RETURN v"),
        format!("RETURN COUNT {{ {chain} }} AS e"),
    ] {
        let parsed = parse(&query);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors.first());
        let unions = parsed
            .tree
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::UNION)
            .collect::<Vec<_>>();
        assert_eq!(unions.len(), 49_999);
        assert!(
            unions
                .iter()
                .all(|u| u.children().all(|child| child.kind() != SyntaxKind::UNION))
        );
    }
}
