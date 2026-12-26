//! The six verbs that change who and what is in the graph (§2.8): `add-node`, `remove-node`, `add-edge`,
//! `remove-edge`, `add-hyperedge` and `remove-hyperedge`.
//!
//! They follow the rule's pre-state law as field writes do: every subject's operands are reduced first, against the
//! graph as the rule found it, and the changes land afterwards in the order collected. So an element a rule mints
//! has no identity while the rule is read. Its name stands for a slot instead, and a slot is good for the only two
//! places a new element is named again in the same list: an end of an edge and a member of a hyperedge.

mod roster;

use std::collections::BTreeMap;

use crate::evaluator::{EvalCode, EvalEnv, EvalError, Value};
use crate::fuel::cost;
use crate::intrinsic_host::IntrinsicHost;
use crate::reader::{Atom, SExpr};
use crate::structural_verbs::{self, EffectExecutor, PendingWrite, WriteOperand};
use crate::typecheck::TypeEnv;
use crate::types::BslType;
use crate::write_log::Write;
use babylon_graph::stable_element::MintedStems;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};

const SHAPE_VERBS: [&str; 6] = [
    "add-node",
    "remove-node",
    "add-edge",
    "remove-edge",
    "add-hyperedge",
    "remove-hyperedge",
];

/// One collected effect, not yet applied: a field write or a change of shape, in one sequence.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingEffect {
    /// A write to one field.
    Write(PendingWrite),
    /// A change of who or what is in the graph.
    Shape(ShapeChange),
}

/// A node a rule names: one the graph already has, or one the same rule mints, by its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedNode {
    /// A live node.
    Live(NodeId),
    /// The node the rule's mint of this slot makes.
    Minted(u32),
}

/// One change of shape, its operands already reduced against the pre-state.
#[derive(Debug, Clone, PartialEq)]
pub enum ShapeChange {
    /// `add-node`.
    AddNode {
        /// The slot later changes of the rule name the node by.
        slot: u32,
        /// The declared node type.
        node_type: String,
        /// The name the rule gave the node, the stem of its stable name.
        stem: String,
        /// The fields it opens with.
        fields: Vec<(String, WriteOperand)>,
    },
    /// `remove-node`. Its edges leave with it, and so do its memberships.
    RemoveNode(NodeId),
    /// `add-edge`.
    AddEdge {
        /// The declared edge type.
        edge_type: String,
        /// The source.
        from: NamedNode,
        /// The target.
        to: NamedNode,
        /// The strength it opens with.
        strength: f64,
        /// The other fields it opens with.
        fields: Vec<(String, f64)>,
    },
    /// `remove-edge`.
    RemoveEdge {
        /// The declared edge type.
        edge_type: String,
        /// The source.
        from: NodeId,
        /// The target.
        to: NodeId,
    },
    /// `add-hyperedge`.
    AddHyperedge {
        /// The declared hyperedge type.
        hyperedge_type: String,
        /// The name the rule gave the hyperedge, the stem of its stable name.
        stem: String,
        /// Its members, whole.
        members: Vec<NamedNode>,
        /// The fields it opens with.
        fields: Vec<(String, f64)>,
    },
    /// `remove-hyperedge`.
    RemoveHyperedge(HyperedgeId),
}

/// The names a rule has minted for one subject, while it is read.
#[derive(Debug, Clone, Default)]
pub(super) struct MintScope {
    /// The slot of each node named so far, or none for a hyperedge, which nothing in the list can name again.
    names: BTreeMap<String, Option<u32>>,
}

/// What the changes applied so far have made and left.
#[derive(Debug, Default)]
pub(super) struct AppliedShape {
    nodes: BTreeMap<u32, NodeId>,
    stems: MintedStems,
    changed: bool,
}

impl EffectExecutor<'_> {
    /// Forget the names minted for the last subject. Slots stay spent for the whole rule.
    pub(crate) fn begin_subject(&mut self) {
        self.scope = MintScope::default();
    }

    /// The stems of what the applied changes minted, or none where they left the shape alone.
    pub(crate) fn into_minted_stems(self) -> Option<MintedStems> {
        self.applied.changed.then_some(self.applied.stems)
    }

    /// Whether `head` is one of the six verbs.
    pub(super) fn is_shape_verb(head: &str) -> bool {
        SHAPE_VERBS.contains(&head)
    }

    /// Reduce one shape verb against the pre-state.
    pub(super) fn collect_shape_change(
        &mut self,
        verb: &str,
        items: &[SExpr],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<ShapeChange, EvalError> {
        crate::evaluator::charge(fuel, cost::STRUCTURAL_VERB_BASE)?;
        match (verb, items) {
            ("add-node", [_, node_type, name, inits @ ..]) => {
                let node_type = Self::enum_member(node_type)?.to_owned();
                let fields = self.node_inits(inits, env, host, fuel)?;
                let slot = self.next_slot;
                self.next_slot = slot.checked_add(1).ok_or_else(|| {
                    EvalError::coded(
                        EvalCode::Overflow,
                        "a rule mints more nodes than u32 counts",
                    )
                })?;
                let stem = self.declare(name, Some(slot), env)?;
                Ok(ShapeChange::AddNode {
                    slot,
                    node_type,
                    stem,
                    fields,
                })
            }
            ("remove-node", [_, node]) => {
                Self::resolve_node(node, env, host, fuel).map(ShapeChange::RemoveNode)
            }
            (
                "add-edge",
                [_, edge_type, from, to, SExpr::Atom(Atom::Keyword(keyword)), strength, inits @ ..],
            ) if keyword == "strength" => {
                let edge_type = Self::enum_member(edge_type)?.to_owned();
                let from = self.named_node(from, env, host, fuel)?;
                let to = self.named_node(to, env, host, fuel)?;
                let strength = match crate::evaluator::evaluate(strength, env, host, fuel)? {
                    Value::Real(strength) if strength.is_finite() => strength,
                    other => {
                        return Err(EvalError::coded(
                            EvalCode::NonFinite,
                            format!("add-edge :strength must be a finite real, got {other:?}"),
                        ))
                    }
                };
                let fields = self.real_inits(verb, inits, env, host, fuel)?;
                Ok(ShapeChange::AddEdge {
                    edge_type,
                    from,
                    to,
                    strength: structural_verbs::canonical_zero(strength),
                    fields,
                })
            }
            ("remove-edge", [_, edge_type, from, to]) => Ok(ShapeChange::RemoveEdge {
                edge_type: Self::enum_member(edge_type)?.to_owned(),
                from: Self::resolve_node(from, env, host, fuel)?,
                to: Self::resolve_node(to, env, host, fuel)?,
            }),
            ("add-hyperedge", [_, hyperedge_type, name, SExpr::List(members), inits @ ..]) => {
                let hyperedge_type = Self::enum_member(hyperedge_type)?.to_owned();
                refuse_membership_fields(self.types, &hyperedge_type)
                    .map_err(structural_verbs::plain)?;
                let members = match members.first() {
                    Some(SExpr::Atom(Atom::Symbol(head))) if head == "members-where" => {
                        roster::select(members, env, host, fuel)?
                    }
                    Some(SExpr::Atom(Atom::Symbol(head))) if head == "members" => members[1..]
                        .iter()
                        .map(|member| self.named_node(member, env, host, fuel))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => {
                        return Err(structural_verbs::plain(
                            "add-hyperedge needs members or members-where",
                        ))
                    }
                };
                let fields = self.real_inits(verb, inits, env, host, fuel)?;
                let stem = self.declare(name, None, env)?;
                Ok(ShapeChange::AddHyperedge {
                    hyperedge_type,
                    stem,
                    members,
                    fields,
                })
            }
            ("remove-hyperedge", [_, hyperedge]) => {
                Self::resolve_hyperedge(hyperedge, env, host, fuel)
                    .map(ShapeChange::RemoveHyperedge)
            }
            _ => Err(structural_verbs::plain(format!(
                "({verb} …) — unrecognized shape (§2.8)"
            ))),
        }
    }

    /// Give a mint its name for the rest of its list.
    fn declare(
        &mut self,
        name: &SExpr,
        slot: Option<u32>,
        env: &EvalEnv<'_>,
    ) -> Result<String, EvalError> {
        let SExpr::Atom(Atom::Symbol(name)) = name else {
            return Err(structural_verbs::plain(format!(
                "a minted element is named by a symbol, found {name:?}"
            )));
        };
        if env.bindings.contains_key(name) || self.scope.names.contains_key(name) {
            return Err(structural_verbs::plain(format!(
                "the minted name {name} is already taken"
            )));
        }
        self.scope.names.insert(name.clone(), slot);
        Ok(name.clone())
    }

    fn named_node(
        &self,
        expr: &SExpr,
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<NamedNode, EvalError> {
        if let SExpr::Atom(Atom::Symbol(name)) = expr {
            if let Some(Some(slot)) = self.scope.names.get(name) {
                crate::evaluator::charge(fuel, cost::VARIABLE_REF)?;
                return Ok(NamedNode::Minted(*slot));
            }
        }
        Self::resolve_node(expr, env, host, fuel).map(NamedNode::Live)
    }

    /// The fields a minted node opens with, each in its declared lane.
    fn node_inits(
        &self,
        inits: &[SExpr],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<Vec<(String, WriteOperand)>, EvalError> {
        let mut fields = Vec::with_capacity(inits.len());
        for init in inits {
            let (field, value) = field_init(init).map_err(structural_verbs::plain)?;
            let currency = matches!(
                self.types.fields.get(field).map(|decl| &decl.ty),
                Some(BslType::Currency)
            );
            let operand = if currency {
                let value = crate::evaluator::evaluate(value, env, host, fuel)?;
                let amount = structural_verbs::currency_write_value(value, field, "add-node")?;
                structural_verbs::store_range_check_currency(field, amount)?;
                WriteOperand::Currency(amount)
            } else {
                let value = self.numeric_write_value(value, env, host, fuel, field, "add-node")?;
                self.store_range_check(field, value)?;
                WriteOperand::Real(structural_verbs::canonical_zero(value))
            };
            push_once(&mut fields, field, operand)?;
        }
        Ok(fields)
    }

    /// The fields a minted edge or hyperedge opens with. Neither has a Currency lane.
    fn real_inits(
        &self,
        verb: &str,
        inits: &[SExpr],
        env: &EvalEnv<'_>,
        host: &dyn IntrinsicHost,
        fuel: &mut u64,
    ) -> Result<Vec<(String, f64)>, EvalError> {
        let mut fields = Vec::with_capacity(inits.len());
        for init in inits {
            let (field, value) = field_init(init).map_err(structural_verbs::plain)?;
            let value = self.numeric_write_value(value, env, host, fuel, field, verb)?;
            self.store_range_check(field, value)?;
            push_once(&mut fields, field, structural_verbs::canonical_zero(value))?;
        }
        Ok(fields)
    }

    /// Perform one collected effect against the live graph.
    ///
    /// # Errors
    /// What [`Self::apply_pending_write`] refuses, and the substrate's existence discipline (`E-EVAL-031`) for a
    /// change of shape: an edge that is already there, or an element an earlier effect of the rule removed.
    pub fn apply_pending_effect(
        &mut self,
        effect: &PendingEffect,
        graph: &mut dyn GraphSubstrate,
    ) -> Result<(), EvalError> {
        match effect {
            PendingEffect::Write(write) => self.apply_pending_write(write, graph),
            PendingEffect::Shape(change) => {
                self.ensure_record_capacity()?;
                let write = self.apply_shape_change(change, graph)?;
                self.applied.changed = true;
                self.record(write)
            }
        }
    }

    fn apply_shape_change(
        &mut self,
        change: &ShapeChange,
        graph: &mut dyn GraphSubstrate,
    ) -> Result<Write, EvalError> {
        match change {
            ShapeChange::AddNode {
                slot,
                node_type,
                stem,
                fields,
            } => {
                let id = graph
                    .add_node(node_type)
                    .map_err(structural_verbs::from_graph)?;
                for (field, operand) in fields {
                    match operand {
                        WriteOperand::Real(value) => graph.update_node(id, field, *value),
                        WriteOperand::Currency(amount) => {
                            graph.update_node_currency(id, field, *amount)
                        }
                    }
                    .map_err(structural_verbs::from_graph)?;
                }
                self.applied.nodes.insert(*slot, id);
                self.applied.stems.nodes.insert(id, stem.clone());
                Ok(Write::NodeAdded {
                    id,
                    node_type: node_type.clone(),
                })
            }
            ShapeChange::RemoveNode(id) => {
                graph
                    .remove_node(*id)
                    .map_err(structural_verbs::from_graph)?;
                Ok(Write::NodeRemoved { id: *id })
            }
            ShapeChange::AddEdge {
                edge_type,
                from,
                to,
                strength,
                fields,
            } => {
                let (from, to) = (self.made(*from)?, self.made(*to)?);
                graph
                    .add_edge(edge_type, from, to, *strength)
                    .map_err(structural_verbs::from_graph)?;
                for (field, value) in fields {
                    graph
                        .update_edge(edge_type, from, to, field, *value)
                        .map_err(structural_verbs::from_graph)?;
                }
                Ok(Write::EdgeAdded {
                    edge_type: edge_type.clone(),
                    from,
                    to,
                })
            }
            ShapeChange::RemoveEdge {
                edge_type,
                from,
                to,
            } => {
                graph
                    .remove_edge(edge_type, *from, *to)
                    .map_err(structural_verbs::from_graph)?;
                Ok(Write::EdgeRemoved {
                    edge_type: edge_type.clone(),
                    from: *from,
                    to: *to,
                })
            }
            ShapeChange::AddHyperedge {
                hyperedge_type,
                stem,
                members,
                fields,
            } => {
                let members = members
                    .iter()
                    .map(|member| self.made(*member))
                    .collect::<Result<Vec<_>, _>>()?;
                let id = graph
                    .add_hyperedge(hyperedge_type, &members)
                    .map_err(structural_verbs::from_graph)?;
                for (field, value) in fields {
                    graph
                        .update_hyperedge_attribute(id, field, *value)
                        .map_err(structural_verbs::from_graph)?;
                }
                self.applied.stems.hyperedges.insert(id, stem.clone());
                Ok(Write::HyperedgeAdded {
                    id,
                    hyperedge_type: hyperedge_type.clone(),
                })
            }
            ShapeChange::RemoveHyperedge(id) => {
                graph
                    .remove_hyperedge(*id)
                    .map_err(structural_verbs::from_graph)?;
                Ok(Write::HyperedgeRemoved { id: *id })
            }
        }
    }

    fn made(&self, node: NamedNode) -> Result<NodeId, EvalError> {
        match node {
            NamedNode::Live(id) => Ok(id),
            NamedNode::Minted(slot) => self.applied.nodes.get(&slot).copied().ok_or_else(|| {
                structural_verbs::plain(format!("slot {slot} names a node no earlier effect made"))
            }),
        }
    }
}

fn push_once<T>(fields: &mut Vec<(String, T)>, field: &str, value: T) -> Result<(), EvalError> {
    if fields.iter().any(|(name, _)| name == field) {
        return Err(structural_verbs::plain(format!(
            "a minted element opens {field} twice"
        )));
    }
    fields.push((field.to_owned(), value));
    Ok(())
}

fn field_init(init: &SExpr) -> Result<(&str, &SExpr), String> {
    if let SExpr::List(pair) = init {
        if let [SExpr::Atom(Atom::QName(field)), value] = pair.as_slice() {
            return Ok((field, value));
        }
    }
    Err(format!(
        "a field a minted element opens with is (<qname> <expr>), found {init:?}"
    ))
}

/// A membership is written whole when it is made, and no verb says what a new one opens with.
fn refuse_membership_fields(types: &TypeEnv, hyperedge_type: &str) -> Result<(), String> {
    let owned = types.membership_fields.keys().find(|field| {
        crate::tick::namespace_to_node_type(field.split('/').next().unwrap_or(field))
            == hyperedge_type
    });
    match owned {
        Some(field) => Err(format!(
            "add-hyperedge {hyperedge_type}: its members carry {field}, and add-hyperedge gives a member no fields"
        )),
        None => Ok(()),
    }
}

/// Every name the rule's effects mint, in source order.
#[must_use]
pub fn minted_names(rule: &SExpr) -> Vec<String> {
    let mut names = Vec::new();
    collect_minted_names(rule, &mut names);
    names
}

fn collect_minted_names(expr: &SExpr, names: &mut Vec<String>) {
    let SExpr::List(items) = expr else { return };
    if let [SExpr::Atom(Atom::Symbol(head)), _, SExpr::Atom(Atom::Symbol(name)), ..] =
        items.as_slice()
    {
        if matches!(head.as_str(), "add-node" | "add-hyperedge") && !names.contains(name) {
            names.push(name.clone());
        }
    }
    for child in items {
        collect_minted_names(child, names);
    }
}

/// Refuse, at load, a shape verb where no effect stands, one whose operands are not the verb's, and a minted name
/// used before its mint, outside its list, or for anything but an end of an edge or a member of a hyperedge.
///
/// A `choose` branch takes none: it sets what was drawn, and a later rule changes the shape from that.
///
/// # Errors
/// A message naming the verb or the name.
pub fn check_shape_verbs(rule: &SExpr, types: &TypeEnv) -> Result<(), String> {
    let minted = minted_names(rule);
    let checker = ShapeChecker { types, minted };
    let SExpr::List(sections) = rule else {
        return checker.expression(rule);
    };
    for section in sections {
        match section {
            SExpr::List(items) if matches!(items.first(), Some(SExpr::Atom(Atom::Symbol(head))) if head == "effects") =>
            {
                checker.effects(&items[1..], &mut Vec::new())?;
            }
            other => checker.expression(other)?,
        }
    }
    Ok(())
}

struct ShapeChecker<'a> {
    types: &'a TypeEnv,
    minted: Vec<String>,
}

impl ShapeChecker<'_> {
    fn effects(&self, effects: &[SExpr], scope: &mut Vec<String>) -> Result<(), String> {
        let opened = scope.len();
        for effect in effects {
            self.effect(effect, scope)?;
        }
        scope.truncate(opened);
        Ok(())
    }

    fn effect(&self, effect: &SExpr, scope: &mut Vec<String>) -> Result<(), String> {
        let SExpr::List(items) = effect else {
            return self.expression(effect);
        };
        let Some(SExpr::Atom(Atom::Symbol(head))) = items.first() else {
            return self.expression(effect);
        };
        match (head.as_str(), items.as_slice()) {
            ("guard", [_, condition, nested @ ..]) => {
                self.expression(condition)?;
                self.effects(nested, scope)
            }
            ("for-each", [_, query, nested @ ..]) => {
                self.expression(query)?;
                let (_, nested) = crate::evaluator::strip_as_name(nested);
                self.effects(nested, scope)
            }
            (verb, _) if SHAPE_VERBS.contains(&verb) => self.verb(verb, items, scope),
            _ => self.expression(effect),
        }
    }

    fn verb(&self, verb: &str, items: &[SExpr], scope: &mut Vec<String>) -> Result<(), String> {
        match (verb, items) {
            ("add-node", [_, node_type, SExpr::Atom(Atom::Symbol(name)), inits @ ..]) => {
                enum_operand(verb, node_type)?;
                self.inits(inits)?;
                declare(verb, name, scope)
            }
            ("remove-node" | "remove-hyperedge", [_, element]) => self.expression(element),
            (
                "add-edge",
                [_, edge_type, from, to, SExpr::Atom(Atom::Keyword(keyword)), strength, inits @ ..],
            ) if keyword == "strength" => {
                enum_operand(verb, edge_type)?;
                self.named(from, scope)?;
                self.named(to, scope)?;
                self.expression(strength)?;
                self.inits(inits)
            }
            ("remove-edge", [_, edge_type, from, to]) => {
                enum_operand(verb, edge_type)?;
                self.expression(from)?;
                self.expression(to)
            }
            (
                "add-hyperedge",
                [_, hyperedge_type, SExpr::Atom(Atom::Symbol(name)), SExpr::List(members), inits @ ..],
            ) => {
                refuse_membership_fields(self.types, enum_operand(verb, hyperedge_type)?)?;
                match members.first() {
                    Some(SExpr::Atom(Atom::Symbol(head))) if head == "members-where" => {
                        roster::parse(members)?;
                        for operand in &members[2..] {
                            self.expression(operand)?;
                        }
                    }
                    Some(SExpr::Atom(Atom::Symbol(head)))
                        if head == "members" && members.len() > 1 =>
                    {
                        for member in &members[1..] {
                            self.named(member, scope)?;
                        }
                    }
                    _ => {
                        return Err(
                            "add-hyperedge requires members or members-where (§2.8)".to_owned()
                        )
                    }
                }
                self.inits(inits)?;
                declare(verb, name, scope)
            }
            _ => Err(format!(
                "({verb} …) does not have the verb's operands (§2.8)"
            )),
        }
    }

    fn inits(&self, inits: &[SExpr]) -> Result<(), String> {
        inits
            .iter()
            .try_for_each(|init| self.expression(field_init(init)?.1))
    }

    fn named(&self, node: &SExpr, scope: &[String]) -> Result<(), String> {
        match node {
            SExpr::Atom(Atom::Symbol(name)) if scope.contains(name) => Ok(()),
            _ => self.expression(node),
        }
    }

    /// An expression holds no shape verb and no minted name. An event's payload labels are neither.
    fn expression(&self, expr: &SExpr) -> Result<(), String> {
        match expr {
            SExpr::Atom(Atom::Symbol(name)) if self.minted.contains(name) => Err(format!(
                "the minted name {name} stands only for an end of an edge or a member of a hyperedge, after its mint \
                 and in the same list"
            )),
            SExpr::Atom(_) => Ok(()),
            SExpr::List(items) => {
                let mut rest = items.as_slice();
                if let Some(SExpr::Atom(Atom::Symbol(head))) = items.first() {
                    if head=="members-where" {
                        return Err("members-where stands only as the roster of add-hyperedge".to_owned());
                    }
                    if SHAPE_VERBS.contains(&head.as_str()) {
                        return Err(format!(
                            "({head} …) changes the graph's shape and stands only as an effect, under guard or \
                             for-each at most"
                        ));
                    }
                    rest = &items[1..];
                    if head == "emit" && matches!(items.get(1), Some(SExpr::Atom(Atom::EnumRef { .. }))) {
                        return items[2..].iter().try_for_each(|payload| match payload {
                            SExpr::List(pair) => {
                                pair.iter().skip(1).try_for_each(|value| self.expression(value))
                            }
                            SExpr::Atom(_) => self.expression(payload),
                        });
                    }
                }
                rest.iter().try_for_each(|child| self.expression(child))
            }
        }
    }
}

fn enum_operand<'e>(verb: &str, operand: &'e SExpr) -> Result<&'e str, String> {
    match operand {
        SExpr::Atom(Atom::EnumRef { member, .. }) => Ok(member),
        other => Err(format!(
            "({verb} …) operand 1 is an enum-ref, found {other:?}"
        )),
    }
}

fn declare(verb: &str, name: &str, scope: &mut Vec<String>) -> Result<(), String> {
    let legal = name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
        && name.len() <= MAX_STEM_BYTES;
    if !legal || crate::bindings::RESERVED_NAMES.contains(&name) {
        return Err(format!(
            "({verb} …): {name} cannot start an element's name: at most {MAX_STEM_BYTES} lowercase letters, digits \
             and hyphens, and no reserved name"
        ));
    }
    if scope.iter().any(|taken| taken == name) {
        return Err(format!(
            "({verb} …): the name {name} is already minted here"
        ));
    }
    scope.push(name.to_owned());
    Ok(())
}

/// The longest stem that still leaves room for `-m` and any identity in an element's 64-byte name.
const MAX_STEM_BYTES: usize = 40;

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use super::{check_shape_verbs, minted_names};
    use crate::typecheck::TypeEnv;

    fn check(effects: &str) -> Result<(), String> {
        let source = format!("(rule organization/probe (when #t) (effects {effects}))");
        let (rule, _) = crate::reader::read(&source).expect("the probe parses");
        let types = TypeEnv {
            membership_fields: BTreeMap::from([(
                "coalition/weight".to_owned(),
                "ORGANIZATION".to_owned(),
            )]),
            fields: HashMap::new(),
            exemptions: &[],
        };
        check_shape_verbs(&rule, &types)
    }

    #[test]
    fn a_minted_name_stands_for_an_end_or_a_member_after_its_mint() {
        for effects in [
            "(add-node NodeType/ORGANIZATION local (organization/members 4)) \
             (add-edge EdgeType/HOLDS self local :strength 1.0c)",
            "(add-node NodeType/ORGANIZATION local) \
             (add-hyperedge HyperedgeType/FRONT front (members self local))",
            "(for-each (nodes NodeType/WORKPLACE) :as shop \
               (add-node NodeType/ORGANIZATION local) \
               (add-edge EdgeType/AT local shop :strength 1.0c))",
            "(guard #t (remove-edge EdgeType/HOLDS self self) (remove-node self))",
        ] {
            assert_eq!(check(effects), Ok(()), "{effects}");
        }
    }

    #[test]
    fn a_minted_name_used_anywhere_else_is_refused_by_name() {
        for effects in [
            // before its mint
            "(add-edge EdgeType/HOLDS self local :strength 1.0c) (add-node NodeType/ORGANIZATION local)",
            // outside the list that made it
            "(guard #t (add-node NodeType/ORGANIZATION local)) \
             (add-edge EdgeType/HOLDS self local :strength 1.0c)",
            // as a field write's target, a value and a node to remove
            "(add-node NodeType/ORGANIZATION local) (update-node local organization/members (set 1))",
            "(add-node NodeType/ORGANIZATION local) (emit EventType/FOUNDED (local 1) (who local))",
            "(add-node NodeType/ORGANIZATION local) (remove-node local)",
            // A minted slot is still unavailable to any pre-state query.
            "(add-node NodeType/ORGANIZATION local) (add-hyperedge HyperedgeType/FRONT f \
                (members-where NodeType/ORGANIZATION (nodes NodeType/ORGANIZATION) (= it local)))",
        ] {
            let refusal = check(effects).expect_err(effects);
            assert!(refusal.contains("minted name local"), "{effects}: {refusal}");
        }
    }

    #[test]
    fn a_shape_verb_stands_only_as_an_effect() {
        for (effects, verb) in [
            (
                "(emit EventType/FOUNDED (who (add-node NodeType/ORGANIZATION x)))",
                "add-node",
            ),
            (
                "(emit EventType/FOUNDED (who (emit (remove-node self))))",
                "remove-node",
            ),
            (
                "(emit EventType/FOUNDED (who 1 (remove-node self)))",
                "remove-node",
            ),
            (
                "(guard (remove-node self) (remove-node self))",
                "remove-node",
            ),
            (
                "(choose :sample organization/split :slot 0 \
                   (branch Split/YES 1 (effects (remove-node self))))",
                "remove-node",
            ),
        ] {
            let refusal = check(effects).expect_err(effects);
            assert!(refusal.contains(verb), "{effects}: {refusal}");
        }
        assert_eq!(
            check("(emit EventType/FOUNDED (add-node 5) (severity 1))"),
            Ok(()),
            "a payload's label is not a verb"
        );
    }

    #[test]
    fn operands_that_are_not_the_verbs_are_refused() {
        for effects in [
            "(remove-node)",
            "(add-node ORGANIZATION local)",
            "(add-node NodeType/ORGANIZATION local 5)",
            "(add-node NodeType/ORGANIZATION self)",
            "(add-node NodeType/ORGANIZATION Local)",
            "(add-node NodeType/ORGANIZATION a-name-that-leaves-no-room-for-an-identity)",
            "(add-node NodeType/ORGANIZATION twin) (add-node NodeType/ORGANIZATION twin)",
            "(add-edge EdgeType/HOLDS self self)",
            "(add-hyperedge HyperedgeType/FRONT front (self))",
            "(add-hyperedge HyperedgeType/FRONT front (members))",
        ] {
            assert!(check(effects).is_err(), "{effects}");
        }
        let refusal = check("(add-hyperedge HyperedgeType/COALITION front (members self))")
            .expect_err("a coalition's members carry a field");
        assert!(refusal.contains("coalition/weight"), "{refusal}");
    }

    #[test]
    fn the_minted_names_are_read_in_source_order() {
        let (rule, _) = crate::reader::read(
            "(rule a/b (effects (guard #t (add-node NodeType/X second-first)) \
             (add-hyperedge HyperedgeType/Y then (members self))))",
        )
        .expect("the probe parses");
        assert_eq!(minted_names(&rule), ["second-first", "then"]);
    }
}
