//! What a line asks, gives and takes, told where it is asked for: a box over each pamphlet, over the
//! State's files and over the lines that offer the rest. The table itself says only how things stand.

use babylon_interface::kit::{TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems};
use babylon_interface::theme::{InterfaceFonts, Theme};
use babylon_practice_contract::{self as practice_contract, TreeNodeId};
use bevy::prelude::{App, Commands, IntoScheduleConfigs, MessageReader, Res, Update};

use super::doctrine;
use crate::tooltip::{self, Composed, Span};

/// What a box over the table tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Told {
    /// How a node is declared.
    Declaring,
    /// What holding a node does.
    Holding,
    /// What a node takes, and what happens when it is not paid.
    Paying,
    /// How the State takes up a node of its own tree.
    State,
    /// What one node requires, excludes, costs and grants.
    Node(TreeNodeId),
}

const PREFIX: &str = "doctrine/";
const NODE: &str = "node/";

impl Told {
    fn word(&self) -> String {
        match self {
            Self::Declaring => "declaring".into(),
            Self::Holding => "holding".into(),
            Self::Paying => "paying".into(),
            Self::State => "state".into(),
            Self::Node(id) => format!("{NODE}{}", id.as_str()),
        }
    }

    /// The anchor that opens this box.
    pub(super) fn anchor(&self) -> TooltipAnchor {
        TooltipAnchor(TooltipKey::new(format!("{PREFIX}{}", self.word())))
    }

    fn from_key(key: &TooltipKey) -> Option<Self> {
        let word = key.as_str().strip_prefix(PREFIX)?;
        if let Some(slug) = word.strip_prefix(NODE) {
            return TreeNodeId::new(slug).ok().map(Self::Node);
        }
        [Self::Declaring, Self::Holding, Self::Paying, Self::State]
            .into_iter()
            .find(|told| told.word() == word)
    }

    /// The heading of the box, and the words that offer it.
    pub(super) fn heading(&self) -> String {
        match self {
            Self::Declaring => "How a line is declared".into(),
            Self::Holding => "What a line does".into(),
            Self::Paying => "What a line takes".into(),
            Self::State => "How the State's tree grows".into(),
            Self::Node(id) => doctrine::node_name(id),
        }
    }

    fn lines(&self) -> Vec<String> {
        match self {
            Self::Declaring => doctrine::HOW_TO_DECLARE.map(str::to_owned).to_vec(),
            Self::Holding => doctrine::WHAT_A_LINE_DOES
                .map(str::to_owned)
                .into_iter()
                .chain([doctrine::base_words()])
                .collect(),
            Self::Paying => doctrine::WHAT_A_LINE_TAKES.map(str::to_owned).to_vec(),
            Self::State => vec![doctrine::STATE_RULE.to_owned()],
            Self::Node(id) => practice_contract::doctrine_tree_catalog()
                .get(id)
                .map(|node| doctrine::node_terms(node).to_vec())
                .unwrap_or_default(),
        }
    }
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        let Some(told) = Told::from_key(&request.key) else {
            continue;
        };
        let composed = Composed {
            heading: told.heading(),
            lines: told
                .lines()
                .into_iter()
                .map(|line| vec![Span::Words(line)])
                .collect(),
        };
        tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
    }
}

pub(super) fn install(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}

#[cfg(test)]
mod tests {
    use super::super::doctrine;
    use super::Told;
    use babylon_practice_contract as practice_contract;

    #[test]
    fn a_key_spells_its_box_and_no_other() {
        let catalog = practice_contract::doctrine_tree_catalog();
        let nodes = catalog.nodes().map(|node| Told::Node(node.id.clone()));
        for told in [Told::Declaring, Told::Holding, Told::Paying, Told::State]
            .into_iter()
            .chain(nodes)
        {
            assert_eq!(Told::from_key(&told.anchor().0).as_ref(), Some(&told));
            assert!(!told.lines().is_empty(), "{told:?}");
        }
    }

    #[test]
    fn a_node_tells_all_it_asks_and_gives() {
        let catalog = practice_contract::doctrine_tree_catalog();
        for node in catalog.nodes() {
            assert_eq!(
                Told::Node(node.id.clone()).lines(),
                doctrine::node_terms(node)
            );
        }
    }
}
