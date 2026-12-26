//! A query roster is evaluated against the rule's pre-state. Only live nodes
//! can satisfy it. A listed roster may also refer to the rule's minted slots.

use super::NamedNode;
use crate::evaluator::{self, EvalCode, EvalEnv, EvalError};
use crate::intrinsic_host::IntrinsicHost;
use crate::query::{self, Element};
use crate::reader::{Atom, SExpr};
use crate::structural_verbs;

/// One roster, read without the surrounding add-hyperedge.
pub(super) struct QueryRoster<'a> {
    kind: &'a str,
    query: &'a SExpr,
    name: Option<String>,
    condition: &'a SExpr,
}

pub(super) fn parse(items: &[SExpr]) -> Result<QueryRoster<'_>, String> {
    let malformed =
        || "expected (members-where NodeType/MEMBER <query> <elem-name>? <cond>)".to_owned();
    let [SExpr::Atom(Atom::Symbol(head)), SExpr::Atom(Atom::EnumRef { enum_type, member }), query @ SExpr::List(parts), rest @ ..] =
        items
    else {
        return Err(malformed());
    };
    if head != "members-where" || enum_type != "NodeType" {
        return Err(malformed());
    }
    if !matches!(parts.first(), Some(SExpr::Atom(Atom::Symbol(form))) if matches!(form.as_str(), "nodes" | "neighbors" | "members-of"))
    {
        return Err("members-where: this query yields no elements that can be members (use nodes, neighbors or members-of)".to_owned());
    }
    let (name, rest) = evaluator::strip_as_name(rest);
    let [condition] = rest else {
        return Err(malformed());
    };
    if matches!(condition, SExpr::Atom(Atom::Keyword(_))) {
        return Err(malformed());
    }
    Ok(QueryRoster {
        kind: member,
        query,
        name,
        condition,
    })
}

pub(super) fn select(
    items: &[SExpr],
    env: &EvalEnv<'_>,
    host: &dyn IntrinsicHost,
    fuel: &mut u64,
) -> Result<Vec<NamedNode>, EvalError> {
    let found = parse(items).map_err(structural_verbs::plain)?;
    let graph = evaluator::require_graph(env, "members-where")?;
    let mut members = Vec::new();
    for element in query::materialize(found.query, env, host, fuel)? {
        let Element::Node(member) = element else {
            return Err(structural_verbs::plain("members-where needs a node query"));
        };
        if graph
            .node_type_of(member)
            .map_err(structural_verbs::from_graph)?
            != found.kind
        {
            continue;
        }
        let at = evaluator::with_element(env, found.name.clone(), element);
        if evaluator::as_bool(evaluator::evaluate(found.condition, &at, host, fuel)?)? {
            members.push(NamedNode::Live(member));
        }
    }
    if members.is_empty() {
        return Err(EvalError::coded(
            EvalCode::ExistenceDiscipline,
            format!(
                "members-where found nobody of NodeType/{}; guard the tie with exists (§2.8)",
                found.kind
            ),
        ));
    }
    Ok(members)
}
