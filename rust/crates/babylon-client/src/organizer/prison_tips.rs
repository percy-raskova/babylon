//! How an uprising goes and what the guards are measured against, told in a box over the words that offer it on the
//! jails' and prisons' page (ADR450, ADR451).

use babylon_interface::kit::{TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems};
use babylon_interface::theme::{InterfaceFonts, Theme};
use bevy::prelude::{App, Commands, IntoScheduleConfigs, MessageReader, Res, Update};

use crate::tooltip::{self, Composed, Span};

/// What a box on the page tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Told {
    /// Why people rise.
    Rising,
    /// How an uprising ends.
    Ending,
    /// What our members' hours do there.
    Hours,
    /// Prisoners against guards.
    Guards,
}

const PREFIX: &str = "prisons/";

impl Told {
    pub(super) const ALL: [Self; 4] = [Self::Rising, Self::Ending, Self::Hours, Self::Guards];

    const fn word(self) -> &'static str {
        match self {
            Self::Rising => "rising",
            Self::Ending => "ending",
            Self::Hours => "hours",
            Self::Guards => "guards",
        }
    }

    /// The anchor that opens this box.
    pub(super) fn anchor(self) -> TooltipAnchor {
        TooltipAnchor(TooltipKey::new(format!("{PREFIX}{}", self.word())))
    }

    fn from_key(key: &TooltipKey) -> Option<Self> {
        let word = key.as_str().strip_prefix(PREFIX)?;
        Self::ALL.into_iter().find(|told| told.word() == word)
    }

    /// The heading of the box, and the words that offer it.
    pub(super) const fn heading(self) -> &'static str {
        match self {
            Self::Rising => "Why people rise",
            Self::Ending => "How an uprising ends",
            Self::Hours => "What our hours do",
            Self::Guards => "Prisoners against guards",
        }
    }

    const fn lines(self) -> &'static [&'static str] {
        match self {
            Self::Rising => &[
                "Public money pays for the police who take people in and for the officers who hold them.",
                "Where it falls short, fewer officers hold the same people and deliver less of what they need.",
                "People rise once standing together carries more of them through than serving time quietly.",
            ],
            Self::Ending => &[
                "Half of the people held have to be organized to hold the place.",
                "To win, people outside must give more hours than the State needs to end it by force. Then the State settles, and people go home.",
                "Otherwise the State takes it back and people die. The organized who live are moved to other prisons and organize again.",
            ],
            Self::Hours => &[
                "Study organizes people inside. Work with families brings the hours outside that an uprising needs to win.",
                "Officers break organizing up, so it grows fastest where the most people are held for each officer.",
                "Where our members work, people have a line to the outside and wait until half are organized.",
                "An order stands until we change it. How many are organized is known only where our members work.",
            ],
            Self::Guards => &[
                "On one side stand the people held who are organized. On the other stands the most who could be with the guards still on top.",
                "Where the prisoners lead, they can rise, or can hold what they took.",
                "The gap adds up how far apart the two sides are at every place. It is only measured: the rules read each place by itself.",
            ],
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
            heading: told.heading().into(),
            lines: told
                .lines()
                .iter()
                .map(|line| vec![Span::Words((*line).to_owned())])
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
    use super::Told;

    #[test]
    fn a_key_spells_its_box_and_no_other() {
        for told in Told::ALL {
            assert_eq!(Told::from_key(&told.anchor().0), Some(told));
        }
    }
}
