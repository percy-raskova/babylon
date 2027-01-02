//! The committed turn on screen, by the identities the store gives it (ADR578, UI-07).
//!
//! Everything a screen reads belongs to one closed turn of one game as one view may read it. So
//! this is the key of every loader: what it asks for beside the turn, like a county or a household,
//! stands next to it. An answer that comes back for another turn is thrown away.

use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_ui::ObserverFrame;

/// The turn that shows: the game, the view and the period, and what the store calls them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnOnScreen {
    /// The game, the view, the period, and which of the session's reads installed it.
    pub(crate) context: ObservationContext,
    /// The digest of the world the game opened with.
    pub(crate) foundation: String,
    /// The digest of the turn's close. The founding has none.
    pub(crate) tick_hash: Option<String>,
}

impl TurnOnScreen {
    /// The turn of the installed frame; `None` while the session waits for another one.
    pub(crate) fn of(session: &ObserverSession, frame: &ObserverFrame) -> Option<Self> {
        let installed = frame.for_session(session)?;
        Some(Self {
            context: session.context(),
            foundation: installed.foundation_digest.clone(),
            tick_hash: installed.tick_content_hash.clone(),
        })
    }

    /// Whether `other` is the same closed turn in the same view. One committed turn holds one
    /// reading, however often the session asked for it.
    pub(crate) fn is(&self, other: &Self) -> bool {
        let generation = other.context.generation;
        let context = ObservationContext {
            generation,
            ..self.context.clone()
        };
        context == other.context
            && self.foundation == other.foundation
            && self.tick_hash == other.tick_hash
    }

    /// What the store calls the turn, where it has closed: its foundation and its close.
    pub(crate) fn closed(&self) -> Option<(&str, &str)> {
        Some((&self.foundation, self.tick_hash.as_deref()?))
    }
}

/// Test support: a closed turn that no session installed.
#[cfg(test)]
impl TurnOnScreen {
    pub(crate) fn at(tick: u64) -> Self {
        use babylon_persistence::identity::CampaignId;

        Self {
            context: ObservationContext {
                campaign: CampaignId::from_uuid(uuid::Uuid::nil()),
                perspective: crate::navigation::Perspective::FullObserver,
                tick,
                generation: 1,
            },
            foundation: "world".into(),
            tick_hash: Some(format!("close {tick}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TurnOnScreen;
    use crate::navigation::Perspective;
    use babylon_persistence::identity::CampaignId;
    use uuid::Uuid;

    #[test]
    fn a_turn_asked_for_again_is_the_same_turn() {
        let mut again = TurnOnScreen::at(4);
        again.context.generation += 1;
        assert!(TurnOnScreen::at(4).is(&again));
        assert_ne!(TurnOnScreen::at(4), again);
    }

    #[test]
    fn another_period_view_world_or_close_is_another_turn() {
        let changes: [fn(&mut TurnOnScreen); 5] = [
            |other| other.context.tick += 1,
            |other| other.context.perspective = Perspective::PlayerKnowledge,
            |other| other.context.campaign = CampaignId::from_uuid(Uuid::max()),
            |other| other.foundation = "another world".into(),
            |other| other.tick_hash = None,
        ];
        for change in changes {
            let mut other = TurnOnScreen::at(4);
            change(&mut other);
            assert!(!TurnOnScreen::at(4).is(&other));
        }
    }

    #[test]
    fn the_founding_has_no_close() {
        assert_eq!(TurnOnScreen::at(4).closed(), Some(("world", "close 4")));
        let founding = TurnOnScreen {
            tick_hash: None,
            ..TurnOnScreen::at(4)
        };
        assert_eq!(founding.closed(), None);
    }
}
