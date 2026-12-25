//! Making and cutting ties by rule (§2.8, ADR501): `add-edge` and `remove-edge` on a tie between two
//! elements, `add-hyperedge` and `remove-hyperedge` on one tie that holds several.
//!
//! The four follow the same two passes as every other effect. **Collect** reads every operand
//! against the rule's pre-state and builds a [`PendingShape`]; no graph changes, so no subject sees
//! another's tie. **Apply** changes the graph in the order collected. A tie made this way has no
//! name inside the rule that made it: the new handle exists only at apply, so everything the tie
//! carries is written by the verb that makes it, and a later rule reads it back by query.
//!
//! **No tie is ever left with nobody in it.** Three things hold that, and none of them is a check
//! an author can forget:
//!
//! 1. An empty `(members)` list does not load, and a `members-where` that finds nobody is refused.
//!    There is no verb that takes one member out: a changed roster is a removal and a fresh tie in
//!    one effect list (D26).
//! 2. A tie to an element that is not there, or that names one element twice, is refused by the
//!    graph (`E-EVAL-031`) and the whole tick is dropped with it.
//! 3. No rule can remove an element: `add-node` and `remove-node` are still refused at load. Below
//!    the language, the graph drops a tie when its last member goes.
//!
//! **Who is in it.** A rule names a tie's members one by one, or by what they did: `members-where`
//! takes everyone of one kind whom a query finds and a condition keeps. The act is read from the
//! graph, so it has to be on record there before this rule runs.
//!
//! **Room.** The static fuel proof (§3.7) multiplies by how many ties of a type there can be. A rule
//! that makes ties could outgrow that number, so a tie is made only while its type is under its
//! ceiling, and a type with no ceiling can't be made at all.

use crate::bound_checker;
use crate::evaluator::{self, EvalCode, EvalEnv, EvalError, Value};
use crate::fuel::{cost, CardinalityCeilings};
use crate::grammar::GrammarError;
use crate::intrinsic_host::IntrinsicHost;
use crate::query::{self, EdgeKey, Element};
use crate::reader::{Atom, SExpr};
use crate::structural_verbs::{
    self, EffectExecutor, PendingWrite, UpdateOp, WriteOperand, WriteTarget,
};
use crate::typecheck::TypeEnv;
use crate::types::BslType;
use crate::write_log::{MintedMemberValue, Write};
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter, Result as FmtResult};

/// The four heads this module serves.
const TIE_VERBS: [&str; 4] = [
    "add-edge",
    "remove-edge",
    "add-hyperedge",
    "remove-hyperedge",
];

/// One collected effect that is not yet applied: a field write, or a tie made or cut.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingEffect {
    /// A write to a declared field of something that exists.
    Field(PendingWrite),
    /// A tie made or cut.
    Shape(PendingShape),
}

/// One tie to make or cut, every operand already read against the rule's pre-state.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingShape {
    /// `add-edge`: a tie between two elements, with its strength and any other fields it starts with.
    AddEdge {
        /// The new tie's key.
        edge: EdgeKey,
        /// The `:strength` operand.
        strength: f64,
        /// The other fields it starts with, in source order.
        fields: Vec<(String, f64)>,
    },
    /// `remove-edge`.
    RemoveEdge(EdgeKey),
    /// `add-hyperedge`: one tie over several members, made whole.
    AddHyperedge {
        /// The declared type.
        hyperedge_type: String,
        /// The members in ascending order; the declared order is never observable (D25).
        members: Vec<NodeId>,
        /// The tie's own fields, in source order.
        fields: Vec<(String, f64)>,
        /// What each membership carries, by member and then in source order.
        member_values: Vec<MintedMemberValue>,
    },
    /// `remove-hyperedge`.
    RemoveHyperedge(HyperedgeId),
}

/// What one rule did to the graph's shape, for the caller that keeps the elements' lasting names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeChange {
    /// Whether any tie was made or cut.
    pub changed: bool,
    /// Every tie over several members the rule made, in the order made, cut again or not.
    pub minted_hyperedges: Vec<HyperedgeId>,
}

/// How many ties of each type there may be: `EdgeType/MEMBER` or `HyperedgeType/MEMBER` to ceiling.
pub type TieRoom = BTreeMap<String, u64>;

/// A tie form that does not load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TieFormError {
    /// The reference's code, where it gives one.
    pub code: Option<&'static str>,
    /// What is wrong, naming the form.
    pub message: String,
}

impl Display for TieFormError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self.code {
            Some(code) => write!(f, "{code}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

fn form_error(message: impl Into<String>) -> TieFormError {
    TieFormError {
        code: None,
        message: message.into(),
    }
}

fn coded(code: &'static str, message: impl Into<String>) -> TieFormError {
    TieFormError {
        code: Some(code),
        message: message.into(),
    }
}

fn governed(error: &GrammarError) -> TieFormError {
    TieFormError {
        code: Some(error.spec_code()),
        message: error.to_string(),
    }
}

/// A parsed `add-hyperedge`, borrowed from the rule: shared by the load check and collection, so the
/// two cannot read one form two ways.
struct GroupTieForm<'a> {
    hyperedge_type: &'a str,
    name: &'a str,
    /// The `(members …)` or `(members-where …)` form as written, for its static length.
    written: &'a [SExpr],
    roster: Roster<'a>,
    fields: Vec<(&'a str, &'a SExpr)>,
}

/// Who a new tie holds: named one by one, or by what they did.
enum Roster<'a> {
    Listed(Vec<MemberItem<'a>>),
    Where(MembersWhere<'a>),
}

/// `(members-where <NodeType/MEMBER> <query> <elem-name>? <cond> <field-init>*)`.
struct MembersWhere<'a> {
    node_type: &'a str,
    query: &'a SExpr,
    elem_name: Option<String>,
    act: &'a SExpr,
    values: Vec<(&'a str, &'a SExpr)>,
}

struct MemberItem<'a> {
    /// The annotated `NodeType` member, or `None` for a bare item.
    node_type: Option<&'a str>,
    member: &'a SExpr,
    values: Vec<(&'a str, &'a SExpr)>,
}

struct PairTieForm<'a> {
    edge_type: &'a str,
    from: &'a SExpr,
    to: &'a SExpr,
    strength: &'a SExpr,
    fields: Vec<(&'a str, &'a SExpr)>,
}

fn field_inits<'a>(
    verb: &str,
    items: &'a [SExpr],
) -> Result<Vec<(&'a str, &'a SExpr)>, TieFormError> {
    items
        .iter()
        .map(|item| match item {
            SExpr::List(pair) => match pair.as_slice() {
                [SExpr::Atom(Atom::QName(field)), value] => Ok((field.as_str(), value)),
                _ => Err(item),
            },
            SExpr::Atom(_) => Err(item),
        })
        .collect::<Result<_, _>>()
        .map_err(|item| {
            form_error(format!(
                "{verb}: a field-init is (<qname> <expr>), found {item:?}"
            ))
        })
}

fn pair_tie_form(items: &[SExpr]) -> Result<PairTieForm<'_>, TieFormError> {
    let [_, SExpr::Atom(Atom::EnumRef { member, .. }), from, to, SExpr::Atom(Atom::Keyword(keyword)), strength, inits @ ..] =
        items
    else {
        return Err(form_error(
            "expected (add-edge <EdgeType/MEMBER> <expr> <expr> :strength <expr> <field-init>*)",
        ));
    };
    if keyword != "strength" {
        return Err(form_error(format!(
            "add-edge takes :strength, found :{keyword}"
        )));
    }
    Ok(PairTieForm {
        edge_type: member,
        from,
        to,
        strength,
        fields: field_inits("add-edge", inits)?,
    })
}

fn member_item(item: &SExpr) -> Result<MemberItem<'_>, TieFormError> {
    let SExpr::List(parts) = item else {
        return Ok(MemberItem {
            node_type: None,
            member: item,
            values: Vec::new(),
        });
    };
    if !matches!(parts.first(), Some(SExpr::Atom(Atom::Symbol(head))) if head == "member") {
        return Ok(MemberItem {
            node_type: None,
            member: item,
            values: Vec::new(),
        });
    }
    let [_, SExpr::Atom(Atom::EnumRef { enum_type, member }), expr, inits @ ..] = parts.as_slice()
    else {
        return Err(form_error(
            "expected (member <NodeType/MEMBER> <expr> <field-init>*)",
        ));
    };
    if enum_type != "NodeType" {
        return Err(form_error(format!(
            "a member item is annotated with a NodeType, found {enum_type}/{member}"
        )));
    }
    Ok(MemberItem {
        node_type: Some(member),
        member: expr,
        values: field_inits("member", inits)?,
    })
}

/// The query heads that yield elements a tie can hold; the other three yield ties.
const ELEMENT_QUERIES: [&str; 3] = ["nodes", "neighbors", "members-of"];

fn members_where(operands: &[SExpr]) -> Result<MembersWhere<'_>, TieFormError> {
    let shape = || {
        form_error(
            "expected (members-where <NodeType/MEMBER> <query> <elem-name>? <cond> <field-init>*)",
        )
    };
    let [SExpr::Atom(Atom::EnumRef { member, .. }), query, rest @ ..] = operands else {
        return Err(shape());
    };
    let (elem_name, rest) = evaluator::strip_as_name(rest);
    let [act, inits @ ..] = rest else {
        return Err(shape());
    };
    let head = match query {
        SExpr::List(items) => match items.first() {
            Some(SExpr::Atom(Atom::Symbol(head))) => head.as_str(),
            _ => return Err(shape()),
        },
        SExpr::Atom(_) => return Err(shape()),
    };
    if !ELEMENT_QUERIES.contains(&head) {
        return Err(form_error(format!(
            "members-where: ({head} …) yields no elements, so nobody it finds can stand in a tie"
        )));
    }
    Ok(MembersWhere {
        node_type: member,
        query,
        elem_name,
        act,
        values: field_inits("members-where", inits)?,
    })
}

fn roster(written: &[SExpr]) -> Result<Roster<'_>, TieFormError> {
    match written {
        [SExpr::Atom(Atom::Symbol(head)), listed @ ..] if head == "members" => {
            if listed.is_empty() {
                return Err(form_error(
                    "add-hyperedge: (members <member-item>+) names nobody — a tie holds at least \
                     one member",
                ));
            }
            let items = listed.iter().map(member_item).collect::<Result<_, _>>()?;
            Ok(Roster::Listed(items))
        }
        [SExpr::Atom(Atom::Symbol(head)), operands @ ..] if head == "members-where" => {
            Ok(Roster::Where(members_where(operands)?))
        }
        other => Err(form_error(format!(
            "add-hyperedge: expected a (members …) or (members-where …) roster, found {:?}",
            other.first()
        ))),
    }
}

fn group_tie_form(items: &[SExpr]) -> Result<GroupTieForm<'_>, TieFormError> {
    let [_, SExpr::Atom(Atom::EnumRef { member, .. }), SExpr::Atom(Atom::Symbol(name)), SExpr::List(written), inits @ ..] =
        items
    else {
        return Err(form_error(
            "expected (add-hyperedge <HyperedgeType/MEMBER> <new-name> <members> <field-init>*)",
        ));
    };
    Ok(GroupTieForm {
        hyperedge_type: member,
        name,
        written,
        roster: roster(written)?,
        fields: field_inits("add-hyperedge", inits)?,
    })
}

fn owner_of(field: &str) -> String {
    crate::tick::namespace_to_node_type(field.split('/').next().unwrap_or(field))
}

/// Every field a tie starts with is declared, owned by the tie's own type, written once, and not a
/// membership's.
fn check_fields(
    verb_type: &str,
    fields: &[(&str, &SExpr)],
    types: &TypeEnv,
) -> Result<(), TieFormError> {
    let member = verb_type.rsplit('/').next().unwrap_or(verb_type);
    let mut seen = BTreeSet::new();
    for (field, _) in fields {
        if !types.fields.contains_key(*field) {
            return Err(form_error(format!(
                "{verb_type}: field `{field}` was never declared (§3.6)"
            )));
        }
        if owner_of(field) != member || types.membership_fields.contains_key(*field) {
            return Err(governed(&GrammarError::FieldInitOwnerMismatch {
                field: (*field).to_owned(),
                verb_type: verb_type.to_owned(),
                owner: owner_of(field),
            }));
        }
        if !seen.insert(*field) {
            return Err(coded(
                "E-PARSE-041",
                format!("{verb_type}: field `{field}` is written twice in one form"),
            ));
        }
    }
    Ok(())
}

/// The membership fields `hyperedge_type` declares for members of `node_type`, or for any member.
fn payload<'a>(types: &'a TypeEnv, hyperedge_type: &str, node_type: Option<&str>) -> Vec<&'a str> {
    types
        .membership_fields
        .iter()
        .filter(|(field, member)| {
            owner_of(field) == hyperedge_type
                && node_type.is_none_or(|node_type| node_type == member.as_str())
        })
        .map(|(field, _)| field.as_str())
        .collect()
}

/// A membership is written whole when its tie is made: exactly the declared fields, once each.
fn check_member_values(
    hyperedge_type: &str,
    node_type: Option<&str>,
    values: &[(&str, &SExpr)],
    types: &TypeEnv,
) -> Result<(), TieFormError> {
    let Some(node_type) = node_type else {
        if payload(types, hyperedge_type, None).is_empty() {
            return Ok(());
        }
        return Err(coded(
            "E-LOAD-047",
            format!(
                "HyperedgeType/{hyperedge_type} declares membership fields, so every member is \
                 written (member <NodeType/MEMBER> <expr> <field-init>*), found a bare member (§2.8)"
            ),
        ));
    };
    let declared = payload(types, hyperedge_type, Some(node_type));
    let mut seen = BTreeSet::new();
    for (field, _) in values {
        if !declared.contains(field) {
            return Err(governed(&GrammarError::FieldInitOwnerMismatch {
                field: (*field).to_owned(),
                verb_type: format!("{hyperedge_type}/{node_type}"),
                owner: owner_of(field),
            }));
        }
        if !seen.insert(*field) {
            return Err(governed(&GrammarError::MemberFieldTwice {
                field: (*field).to_owned(),
            }));
        }
    }
    match declared.iter().find(|field| !seen.contains(**field)) {
        Some(missing) => Err(coded(
            "E-LOAD-047",
            format!(
                "membership field `{missing}` is declared for NodeType/{node_type} members of \
                 HyperedgeType/{hyperedge_type} but not written: a membership is written whole (§2.8)"
            ),
        )),
        None => Ok(()),
    }
}

/// Every tie form a rule can reach, in source order. A payload label that is spelt like a verb is a
/// label, so only its value is entered (the same rule as the deferred-verb walk).
fn tie_forms<'a>(expr: &'a SExpr, out: &mut Vec<(&'a str, &'a [SExpr])>) {
    let SExpr::List(items) = expr else { return };
    if let Some(SExpr::Atom(Atom::Symbol(head))) = items.first() {
        if TIE_VERBS.contains(&head.as_str()) {
            out.push((head, items));
        }
        if head == "emit" && matches!(items.get(1), Some(SExpr::Atom(Atom::EnumRef { .. }))) {
            for item in &items[2..] {
                if let SExpr::List(pair) = item {
                    for value in pair.iter().skip(1) {
                        tie_forms(value, out);
                    }
                }
            }
            return;
        }
    }
    for item in items {
        tie_forms(item, out);
    }
}

/// Check every tie form of a rule at load, and return the room for each type the rule can make.
///
/// `taken` holds the rule's binding and element names, which a new tie's name may not shadow.
///
/// # Errors
///
/// [`TieFormError`]: a form that is not §2.8's, a field that is undeclared, another type's, written
/// twice or the strength (`E-TYPE-014`, `E-PARSE-041`); a membership not written whole
/// (`E-LOAD-047`); more members than the type allows (`E-LOAD-042`); a name already in use
/// (`E-PARSE-022`); or a type with no ceiling to stay under (`E-LOAD-045`).
pub fn check_tie_forms(
    rule: &SExpr,
    types: &TypeEnv,
    ceilings: &CardinalityCeilings,
    taken: &[String],
) -> Result<TieRoom, TieFormError> {
    let mut forms = Vec::new();
    tie_forms(rule, &mut forms);
    let mut room = TieRoom::new();
    let mut names: BTreeSet<&str> = taken.iter().map(String::as_str).collect();
    names.extend(crate::bindings::RESERVED_NAMES);
    for (verb, items) in forms {
        let made = match verb {
            "add-edge" => {
                let form = pair_tie_form(items)?;
                let verb_type = format!("EdgeType/{}", form.edge_type);
                if let Some((field, _)) = form
                    .fields
                    .iter()
                    .find(|(field, _)| field.ends_with("/strength"))
                {
                    return Err(governed(&GrammarError::StrengthFieldInit {
                        field: (*field).to_owned(),
                    }));
                }
                check_fields(&verb_type, &form.fields, types)?;
                verb_type
            }
            "add-hyperedge" => {
                let form = group_tie_form(items)?;
                let verb_type = format!("HyperedgeType/{}", form.hyperedge_type);
                if !names.insert(form.name) {
                    return Err(coded(
                        "E-PARSE-022",
                        format!(
                            "add-hyperedge: the name `{}` is already in use here",
                            form.name
                        ),
                    ));
                }
                check_fields(&verb_type, &form.fields, types)?;
                let tie = form.hyperedge_type;
                match &form.roster {
                    Roster::Listed(items) => {
                        for item in items {
                            check_member_values(tie, item.node_type, &item.values, types)?;
                        }
                    }
                    Roster::Where(found) => {
                        check_member_values(tie, Some(found.node_type), &found.values, types)?;
                    }
                }
                check_roster_length(&verb_type, form.written, ceilings)?;
                verb_type
            }
            "remove-edge" => {
                let [_, SExpr::Atom(Atom::EnumRef { .. }), _, _] = items else {
                    return Err(form_error(
                        "expected (remove-edge <EdgeType/MEMBER> <expr> <expr>)",
                    ));
                };
                continue;
            }
            _ => {
                let [_, _] = items else {
                    return Err(form_error("expected (remove-hyperedge <expr>)"));
                };
                continue;
            }
        };
        let Some(ceiling) = ceilings.ceiling(&made) else {
            return Err(coded(
                "E-LOAD-045",
                format!(
                    "{verb} makes {made}, which has no ceiling: declare its room in the scenario \
                     with (ceiling {made} :ceiling <count>) (§3.7)"
                ),
            ));
        };
        room.insert(made, ceiling);
    }
    Ok(room)
}

fn check_roster_length(
    verb_type: &str,
    written: &[SExpr],
    ceilings: &CardinalityCeilings,
) -> Result<(), TieFormError> {
    let Some(max) = ceilings.max_members(verb_type) else {
        return Err(coded(
            "E-LOAD-042",
            format!("{verb_type} declares no :max-members, so a tie of it has no static bound"),
        ));
    };
    let most = bound_checker::roster_ceiling(written, ceilings).map_err(|error| TieFormError {
        code: error.spec_code(),
        message: error.to_string(),
    })?;
    if most > max {
        return Err(coded(
            "E-LOAD-042",
            format!(
                "add-hyperedge can name up to {most} members, over {verb_type}'s :max-members {max}"
            ),
        ));
    }
    Ok(())
}

fn at_eval(error: TieFormError) -> EvalError {
    structural_verbs::plain(error.message)
}

impl EffectExecutor<'_> {
    /// Allow this executor to make ties, up to `room` of each type. Without it every new tie is
    /// refused: a caller that never said how many there may be cannot make one.
    #[must_use]
    pub fn with_room(mut self, room: TieRoom) -> Self {
        self.room = room;
        self
    }

    /// What this executor has done to the graph's shape so far.
    #[must_use]
    pub fn into_shape_change(self) -> ShapeChange {
        self.shape
    }

    /// Collect one tie verb against the pre-state.
    pub(super) fn collect_tie(
        &self,
        verb: &str,
        items: &[SExpr],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<PendingShape, EvalError> {
        evaluator::charge(fuel, cost::STRUCTURAL_VERB_BASE)?;
        match verb {
            "add-edge" => self.collect_add_edge(items, env, host, fuel),
            "add-hyperedge" => self.collect_add_hyperedge(items, env, host, fuel),
            "remove-edge" => {
                let [_, type_ref, from, to] = items else {
                    return Err(structural_verbs::plain(
                        "(remove-edge <enum-ref> <expr> <expr>) — unrecognized shape",
                    ));
                };
                Ok(PendingShape::RemoveEdge(EdgeKey {
                    edge_type: Self::enum_member(type_ref)?.to_owned(),
                    source: Self::resolve_node(from, env, host, fuel)?,
                    target: Self::resolve_node(to, env, host, fuel)?,
                }))
            }
            _ => {
                let [_, tie] = items else {
                    return Err(structural_verbs::plain(
                        "(remove-hyperedge <expr>) — unrecognized shape",
                    ));
                };
                Ok(PendingShape::RemoveHyperedge(Self::resolve_hyperedge(
                    tie, env, host, fuel,
                )?))
            }
        }
    }

    fn collect_add_edge(
        &self,
        items: &[SExpr],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<PendingShape, EvalError> {
        let form = pair_tie_form(items).map_err(at_eval)?;
        let edge = EdgeKey {
            edge_type: form.edge_type.to_owned(),
            source: Self::resolve_node(form.from, env, host, fuel)?,
            target: Self::resolve_node(form.to, env, host, fuel)?,
        };
        let strength = match evaluator::evaluate(form.strength, env, host, fuel)? {
            Value::Real(strength) if strength.is_finite() => {
                structural_verbs::canonical_zero(strength)
            }
            Value::Real(strength) => {
                return Err(EvalError::coded(
                    EvalCode::NonFinite,
                    format!("add-edge :strength must be finite, got {strength}"),
                ))
            }
            other => {
                return Err(structural_verbs::plain(format!(
                    ":strength must evaluate in the binary64 lane, got {other:?}"
                )))
            }
        };
        let fields = self.collect_fields("add-edge", &form.fields, env, host, fuel)?;
        Ok(PendingShape::AddEdge {
            edge,
            strength,
            fields,
        })
    }

    fn collect_fields(
        &self,
        verb: &str,
        fields: &[(&str, &SExpr)],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<Vec<(String, f64)>, EvalError> {
        fields
            .iter()
            .map(|(field, value)| {
                let value = self.numeric_write_value(value, env, host, fuel, field, verb)?;
                Ok(((*field).to_owned(), value))
            })
            .collect()
    }

    fn collect_add_hyperedge(
        &self,
        items: &[SExpr],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<PendingShape, EvalError> {
        let form = group_tie_form(items).map_err(at_eval)?;
        let (mut members, mut member_values) = match &form.roster {
            Roster::Listed(items) => self.collect_listed(items, env, host, fuel)?,
            Roster::Where(found) => self.collect_members_where(found, env, host, fuel)?,
        };
        members.sort_unstable();
        // By member, keeping each member's own source order (the sort is stable).
        member_values.sort_by_key(|value| value.member);
        let fields = self.collect_fields("add-hyperedge", &form.fields, env, host, fuel)?;
        Ok(PendingShape::AddHyperedge {
            hyperedge_type: form.hyperedge_type.to_owned(),
            members,
            fields,
            member_values,
        })
    }

    /// Everyone of one kind whom the query finds and the act keeps. The kind filters before the act
    /// is asked, so a workforce can be searched for the people in it and the workplace, which is a
    /// member too, is passed over.
    fn collect_members_where(
        &self,
        found: &MembersWhere<'_>,
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<(Vec<NodeId>, Vec<MintedMemberValue>), EvalError> {
        let graph = evaluator::require_graph(env, "members-where")?;
        let (mut members, mut member_values) = (Vec::new(), Vec::new());
        for element in query::materialize(found.query, env, host, fuel)? {
            let Element::Node(member) = element else {
                return Err(structural_verbs::plain(
                    "members-where: the query yielded a tie, and only elements stand in one",
                ));
            };
            let kind = graph
                .node_type_of(member)
                .map_err(structural_verbs::from_graph)?;
            if kind != found.node_type {
                continue;
            }
            let at = evaluator::with_element(env, found.elem_name.clone(), element);
            if !evaluator::as_bool(evaluator::evaluate(found.act, &at, host, fuel)?)? {
                continue;
            }
            members.push(member);
            for (field, value) in &found.values {
                member_values.push(MintedMemberValue {
                    member,
                    field: (*field).to_owned(),
                    value: self.member_value(field, value, &at, host, fuel)?,
                });
            }
        }
        if members.is_empty() {
            return Err(EvalError::coded(
                EvalCode::ExistenceDiscipline,
                format!(
                    "members-where found nobody: no NodeType/{} did it, and a tie holds at least one \
                     member. Ask first, with (guard (exists <query> <cond>) …) (§2.8)",
                    found.node_type
                ),
            ));
        }
        Ok((members, member_values))
    }

    fn collect_listed(
        &self,
        items: &[MemberItem<'_>],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<(Vec<NodeId>, Vec<MintedMemberValue>), EvalError> {
        let graph = evaluator::require_graph(env, "add-hyperedge")?;
        let mut members = Vec::with_capacity(items.len());
        let mut member_values = Vec::new();
        for item in items {
            let member = Self::resolve_node(item.member, env, host, fuel)?;
            if let Some(expected) = item.node_type {
                let actual = graph
                    .node_type_of(member)
                    .map_err(structural_verbs::from_graph)?;
                if actual != expected {
                    return Err(EvalError::coded(
                        EvalCode::AccessorTypeOrValueMismatch,
                        format!(
                            "add-hyperedge: a member is annotated NodeType/{expected}, but it is a \
                             {actual} (§2.8)"
                        ),
                    ));
                }
            }
            members.push(member);
            for (field, value) in &item.values {
                member_values.push(MintedMemberValue {
                    member,
                    field: (*field).to_owned(),
                    value: self.member_value(field, value, env, host, fuel)?,
                });
            }
        }
        Ok((members, member_values))
    }

    fn member_value(
        &self,
        field: &str,
        value: &SExpr,
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<WriteOperand, EvalError> {
        let currency = matches!(
            self.types.fields.get(field).map(|decl| &decl.ty),
            Some(BslType::Currency)
        );
        if currency {
            let value = evaluator::evaluate(value, env, host, fuel)?;
            let value = structural_verbs::currency_write_value(value, field, "add-hyperedge")?;
            structural_verbs::store_range_check_currency(field, value)?;
            return Ok(WriteOperand::Currency(value));
        }
        let value = structural_verbs::canonical_zero(self.numeric_write_value(
            value,
            env,
            host,
            fuel,
            field,
            "add-hyperedge",
        )?);
        self.store_range_check(field, value)?;
        Ok(WriteOperand::Real(value))
    }

    /// Apply one collected effect.
    ///
    /// # Errors
    ///
    /// As [`Self::apply_pending_write`] for a field; for a tie, `E-EVAL-031` when it already exists,
    /// is not there to cut, or names an element that is missing or repeated, and an uncoded refusal
    /// when its type is full.
    pub fn apply_pending_effect(
        &mut self,
        effect: &PendingEffect,
        graph: &mut dyn GraphSubstrate,
    ) -> Result<(), EvalError> {
        match effect {
            PendingEffect::Field(write) => self.apply_pending_write(write, graph),
            PendingEffect::Shape(shape) => {
                self.ensure_record_capacity()?;
                self.apply_shape(shape, graph)?;
                self.shape.changed = true;
                Ok(())
            }
        }
    }

    fn apply_shape(
        &mut self,
        shape: &PendingShape,
        graph: &mut dyn GraphSubstrate,
    ) -> Result<(), EvalError> {
        match shape {
            PendingShape::AddEdge {
                edge,
                strength,
                fields,
            } => {
                let key = format!("EdgeType/{}", edge.edge_type);
                self.take_room(&key, || graph.edges(&edge.edge_type).len())?;
                graph
                    .add_edge(&edge.edge_type, edge.source, edge.target, *strength)
                    .map_err(structural_verbs::from_graph)?;
                self.record(Write::EdgeAdded {
                    edge_type: edge.edge_type.clone(),
                    from: edge.source,
                    to: edge.target,
                    strength: *strength,
                })?;
                self.write_first_fields(&WriteTarget::Edge(edge.clone()), fields, graph)
            }
            PendingShape::RemoveEdge(edge) => {
                graph
                    .remove_edge(&edge.edge_type, edge.source, edge.target)
                    .map_err(structural_verbs::from_graph)?;
                self.give_room(&format!("EdgeType/{}", edge.edge_type));
                self.record(Write::EdgeRemoved {
                    edge_type: edge.edge_type.clone(),
                    from: edge.source,
                    to: edge.target,
                })
            }
            PendingShape::AddHyperedge {
                hyperedge_type,
                members,
                fields,
                member_values,
            } => {
                let key = format!("HyperedgeType/{hyperedge_type}");
                self.take_room(&key, || graph.hyperedges(hyperedge_type).len())?;
                let id = graph
                    .add_hyperedge(hyperedge_type, members)
                    .map_err(structural_verbs::from_graph)?;
                for value in member_values {
                    match value.value {
                        WriteOperand::Real(amount) => graph.update_membership_attribute(
                            id,
                            value.member,
                            &value.field,
                            amount,
                        ),
                        WriteOperand::Currency(amount) => {
                            graph.update_membership_currency(id, value.member, &value.field, amount)
                        }
                    }
                    .map_err(structural_verbs::from_graph)?;
                }
                self.shape.minted_hyperedges.push(id);
                self.record(Write::HyperedgeAdded {
                    id,
                    hyperedge_type: hyperedge_type.clone(),
                    members: members.clone(),
                    member_values: member_values.clone(),
                })?;
                self.write_first_fields(&WriteTarget::Hyperedge(id), fields, graph)
            }
            PendingShape::RemoveHyperedge(id) => {
                let hyperedge_type = graph
                    .hyperedge_type_of(*id)
                    .map_err(structural_verbs::from_graph)?
                    .to_owned();
                graph
                    .remove_hyperedge(*id)
                    .map_err(structural_verbs::from_graph)?;
                self.give_room(&format!("HyperedgeType/{hyperedge_type}"));
                self.record(Write::HyperedgeRemoved {
                    id: *id,
                    hyperedge_type,
                })
            }
        }
    }

    fn write_first_fields(
        &mut self,
        target: &WriteTarget,
        fields: &[(String, f64)],
        graph: &mut dyn GraphSubstrate,
    ) -> Result<(), EvalError> {
        for (field, value) in fields {
            self.apply_pending_write(
                &PendingWrite {
                    target: target.clone(),
                    field: field.clone(),
                    op: UpdateOp::Set,
                    operand: WriteOperand::Real(*value),
                },
                graph,
            )?;
        }
        Ok(())
    }

    /// Take one place of `key`'s room. `count` is read once per type and kept from then on, so a
    /// rule that makes many ties does not count them all each time.
    fn take_room(&mut self, key: &str, count: impl FnOnce() -> usize) -> Result<(), EvalError> {
        let Some(ceiling) = self.room.get(key).copied() else {
            return Err(structural_verbs::plain(format!(
                "a rule may not make {key}: it has no declared room (§3.7)"
            )));
        };
        let standing = match self.standing.get(key) {
            Some(standing) => *standing,
            None => u64::try_from(count()).map_err(|_| {
                structural_verbs::plain(format!("{key}: the count does not fit u64"))
            })?,
        };
        if standing >= ceiling {
            return Err(structural_verbs::plain(format!(
                "{key} is full: {standing} of {ceiling}. The fuel proof counts on that ceiling, so \
                 the scenario has to declare more room (§3.7)"
            )));
        }
        self.standing.insert(key.to_owned(), standing + 1);
        Ok(())
    }

    fn give_room(&mut self, key: &str) {
        if let Some(standing) = self.standing.get_mut(key) {
            *standing = standing.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The law over many orders: whatever a rule makes and cuts, and whatever the graph drops from
    //! under it, no tie stands with nobody in it, and no type goes over its room.

    use super::{PendingEffect, PendingShape, TieRoom};
    use crate::query::EdgeKey;
    use crate::structural_verbs::EffectExecutor;
    use crate::typecheck::TypeEnv;
    use crate::types::EnumRegistry;
    use babylon_graph::memory::MemoryGraph;
    use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    const GROUPS: u64 = 5;
    const ROOM: usize = 4;

    /// A fixed walk (xorshift), so a failure names the seed that made it.
    struct Walk(u64);

    impl Walk {
        fn below(&mut self, bound: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % bound
        }

        fn group(&mut self) -> NodeId {
            NodeId(self.below(GROUPS))
        }

        fn effect(&mut self) -> PendingEffect {
            let edge = EdgeKey {
                edge_type: "SOLIDARITY".to_owned(),
                source: self.group(),
                target: self.group(),
            };
            PendingEffect::Shape(match self.below(4) {
                0 => PendingShape::AddEdge {
                    edge,
                    strength: 0.5,
                    fields: Vec::new(),
                },
                1 => PendingShape::RemoveEdge(edge),
                2 => PendingShape::AddHyperedge {
                    hyperedge_type: "KITCHEN".to_owned(),
                    members: (0..self.below(4)).map(|_| self.group()).collect(),
                    fields: Vec::new(),
                    member_values: Vec::new(),
                },
                _ => PendingShape::RemoveHyperedge(HyperedgeId(self.below(12))),
            })
        }
    }

    fn assert_law(graph: &MemoryGraph, seed: u64) {
        let kitchens = graph.hyperedges("KITCHEN");
        assert!(kitchens.len() <= ROOM, "seed {seed}: over its room");
        assert!(
            graph.edges("SOLIDARITY").len() <= ROOM,
            "seed {seed}: over its room"
        );
        for id in kitchens {
            let members = graph.members_of(id).expect("a standing tie has members");
            let distinct: BTreeSet<_> = members.iter().collect();
            assert!(
                !members.is_empty(),
                "seed {seed}: {id:?} was left to nobody"
            );
            assert_eq!(
                distinct.len(),
                members.len(),
                "seed {seed}: one group twice"
            );
            assert!(members.iter().all(|member| graph.node_exists(*member)));
        }
        for (from, to) in graph.edges("SOLIDARITY") {
            assert!(
                graph.node_exists(from) && graph.node_exists(to),
                "seed {seed}: a lost end"
            );
        }
    }

    #[test]
    fn no_order_of_makes_cuts_and_losses_leaves_a_tie_to_nobody() {
        let types = TypeEnv {
            fields: HashMap::new(),
            exemptions: &[],
            membership_fields: BTreeMap::new(),
        };
        let enums = EnumRegistry::default();
        let room = TieRoom::from([
            ("EdgeType/SOLIDARITY".to_owned(), ROOM as u64),
            ("HyperedgeType/KITCHEN".to_owned(), ROOM as u64),
        ]);
        let (mut made, mut refused) = (0_u32, 0_u32);
        for seed in 1..=400 {
            let mut graph = MemoryGraph::new();
            for _ in 0..GROUPS {
                graph
                    .add_node("SOCIAL_CLASS")
                    .expect("a fresh graph has room");
            }
            let mut walk = Walk(seed);
            // Three rules, each its own executor, and between them a group is gone.
            for _ in 0..3 {
                let mut executor = EffectExecutor::new(&types, &enums).with_room(room.clone());
                for _ in 0..20 {
                    match executor.apply_pending_effect(&walk.effect(), &mut graph) {
                        Ok(()) => made += 1,
                        Err(_) => refused += 1,
                    }
                    assert_law(&graph, seed);
                }
                let group = walk.group();
                if graph.node_exists(group) {
                    graph.remove_node(group).expect("the group was there");
                }
                assert_law(&graph, seed);
            }
        }
        assert!(
            made > 2_000 && refused > 2_000,
            "both happen: {made} made or cut, {refused} refused"
        );
    }

    #[test]
    fn an_executor_that_was_given_no_room_makes_no_tie() {
        let types = TypeEnv {
            fields: HashMap::new(),
            exemptions: &[],
            membership_fields: BTreeMap::new(),
        };
        let enums = EnumRegistry::default();
        let mut graph = MemoryGraph::new();
        let group = graph
            .add_node("SOCIAL_CLASS")
            .expect("a fresh graph has room");
        let mut executor = EffectExecutor::new(&types, &enums);
        let tie = PendingEffect::Shape(PendingShape::AddHyperedge {
            hyperedge_type: "KITCHEN".to_owned(),
            members: vec![group],
            fields: Vec::new(),
            member_values: Vec::new(),
        });
        let refusal = executor
            .apply_pending_effect(&tie, &mut graph)
            .expect_err("nobody said how many there may be");
        assert!(
            refusal.message.contains("no declared room"),
            "{}",
            refusal.message
        );
        assert_eq!(graph.hyperedges("KITCHEN"), []);
        assert!(!executor.into_shape_change().changed);
    }
}
