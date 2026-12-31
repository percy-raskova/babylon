//! The rules of a fight, told where they are asked for: a box over each lane, each control and the
//! line that offers them all. The table itself says only what is going on.

use babylon_interface::kit::{TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems};
use babylon_interface::theme::{InterfaceFonts, Theme};
use babylon_practice_contract::EngagementLane;
use bevy::prelude::{
    Added, App, Commands, Entity, IntoScheduleConfigs, MessageReader, Query, Res, Update,
};

use super::contact::{ContactControl, Them};
use super::ui::{ActionButton, OrganizerAction};
use crate::tooltip::{self, Composed, Span};

/// What a box over the table tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    /// How a fight goes from the first card to the last.
    Fight,
    /// What a lane is, and which round it decides.
    Lane(EngagementLane),
    /// What sealing the hand does.
    Seal,
    /// What leaving the hand to the engine does.
    Engine,
    /// What passing does.
    Pass,
    /// What going to the militia brings and costs (ADR507).
    GoToThem,
}

const PREFIX: &str = "contact/";

impl Rule {
    const ALL: [Self; 8] = [
        Self::Fight,
        Self::Lane(EngagementLane::Street),
        Self::Lane(EngagementLane::Word),
        Self::Lane(EngagementLane::Eyes),
        Self::Seal,
        Self::Engine,
        Self::Pass,
        Self::GoToThem,
    ];

    const fn word(self) -> &'static str {
        match self {
            Self::Fight => "fight",
            Self::Lane(EngagementLane::Street) => "street",
            Self::Lane(EngagementLane::Word) => "word",
            Self::Lane(EngagementLane::Eyes) => "eyes",
            Self::Seal => "seal",
            Self::Engine => "engine",
            Self::Pass => "pass",
            Self::GoToThem => "go-to-them",
        }
    }

    /// The anchor that opens this rule's box.
    pub(super) fn anchor(self) -> TooltipAnchor {
        TooltipAnchor(TooltipKey::new(format!("{PREFIX}{}", self.word())))
    }

    fn from_key(key: &TooltipKey) -> Option<Self> {
        let word = key.as_str().strip_prefix(PREFIX)?;
        Self::ALL.into_iter().find(|rule| rule.word() == word)
    }

    /// The rule a control of the table stands for.
    const fn of_control(control: ContactControl) -> Option<Self> {
        match control {
            ContactControl::Seal => Some(Self::Seal),
            ContactControl::Engine => Some(Self::Engine),
            ContactControl::Pass => Some(Self::Pass),
            ContactControl::Face(Them::Militia) => Some(Self::GoToThem),
            _ => None,
        }
    }

    /// The heading and the lines of the box.
    const fn told(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Fight => (
                "How a fight goes",
                &[
                    "Approach is decided on Eyes.",
                    "Contact is decided on Street.",
                    "Break is decided on Eyes and Street.",
                    "Word is scored over the whole fight.",
                ],
            ),
            Self::Lane(EngagementLane::Street) => (
                "Street is force",
                &["It decides Contact, and Break together with Eyes."],
            ),
            Self::Lane(EngagementLane::Word) => (
                "Word is how the county reads it",
                &["It decides no round. It is scored over the whole fight."],
            ),
            Self::Lane(EngagementLane::Eyes) => (
                "Eyes is who sees whom",
                &["It decides Approach, and Break together with Street."],
            ),
            Self::Seal => (
                "Play it here",
                &["A sealed hand is final. There is no starting over."],
            ),
            Self::Engine => (
                "Play it for us",
                &["The hand is played for us, with the same dice."],
            ),
            Self::Pass => (
                "Wait out the round",
                &["A pass in Approach refuses battle."],
            ),
            Self::GoToThem => (
                "Pick the fight ourselves",
                &[
                    "Beat them and some leave it for good. The rest stay off the street for a while.",
                    "The county hears that we picked it, and winning proves nothing about what we provide.",
                    "It counts as an attack of ours. Too many, and the county turns on us.",
                ],
            ),
        }
    }
}

/// Gives the controls of the table that have a rule its box.
fn anchor_controls(
    mut commands: Commands,
    controls: Query<(Entity, &ActionButton), Added<ActionButton>>,
) {
    for (entity, button) in &controls {
        if let OrganizerAction::Contact(control) = button.0 {
            if let Some(rule) = Rule::of_control(control) {
                commands.entity(entity).try_insert(rule.anchor());
            }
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
        let Some(rule) = Rule::from_key(&request.key) else {
            continue;
        };
        let (heading, lines) = rule.told();
        let told = Composed {
            heading: heading.to_owned(),
            lines: lines
                .iter()
                .map(|line| vec![Span::Words((*line).to_owned())])
                .collect(),
        };
        tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &told);
    }
}

pub(super) fn install(app: &mut App) {
    tooltip::install(app);
    app.add_systems(
        Update,
        (
            anchor_controls.before(TooltipSystems::Step),
            fill_bodies.after(TooltipSystems::Step),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::super::contact;
    use super::Rule;

    #[test]
    fn a_key_spells_its_rule_and_no_other() {
        for rule in Rule::ALL {
            assert_eq!(Rule::from_key(&rule.anchor().0), Some(rule));
        }
    }

    #[test]
    fn the_boxes_lose_nothing_the_reading_tells() {
        let told = Rule::ALL
            .map(|rule| {
                let (heading, lines) = rule.told();
                format!("{heading}. {}", lines.join(" "))
            })
            .join(" ");
        for (reading, boxed) in [
            ("Street is force", "Street is force"),
            (
                "Word is how the county reads it",
                "Word is how the county reads it",
            ),
            ("Eyes is who sees whom", "Eyes is who sees whom"),
            ("Approach is decided on Eyes", "Approach is decided on Eyes"),
            ("Contact on Street", "Contact is decided on Street"),
            ("Break on both", "Break is decided on Eyes and Street"),
            (
                "Word is scored over the whole fight",
                "Word is scored over the whole fight",
            ),
            (
                "a sealed hand is final, with no starting over",
                "A sealed hand is final",
            ),
            (
                "have it played for you, with the same dice",
                "with the same dice",
            ),
        ] {
            assert!(contact::RULES.contains(reading), "{reading}");
            assert!(told.contains(boxed), "{boxed}");
        }
    }
}
