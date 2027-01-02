//! The money and the work of the turn on screen, summed by place for the two maps (ADR524).
//!
//! The payments come from [`TurnMoney`], which every screen shares (ADR574). This module stands
//! them at their places and puts the workplaces of the installed frame beside them.

use babylon_persistence::observer_reader::ObserverEconomyError;
use bevy::prelude::*;

use super::reading::Reading;
use crate::navigation::WorldLive;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverFrame;
use crate::turn_money::{self, Refusal, TurnMoney, TurnMoneyRead};

/// What the maps show, or the words that stand in place of it.
#[derive(Resource, Debug, Default)]
pub(super) struct Current {
    result: Option<Result<Reading, Refusal>>,
    period: Option<u64>,
    words: Option<String>,
}

impl Current {
    #[cfg(test)]
    pub(super) fn of(result: Result<Reading, Refusal>) -> Self {
        Self {
            words: result.as_ref().err().map(|refusal| refusal.words()),
            result: Some(result),
            period: None,
        }
    }

    pub(super) fn reading(&self) -> Option<&Reading> {
        self.result.as_ref()?.as_ref().ok()
    }

    /// The period that shows.
    pub(super) const fn period(&self) -> Option<u64> {
        self.period
    }

    /// The words that stand in place of the maps' money and work; `None` while they show.
    pub(super) fn words(&self) -> Option<String> {
        self.words.clone()
    }
}

/// Takes the maps' picture out of the turn's money each time that changes.
fn stand(
    turn: Res<TurnMoney>,
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    mut current: ResMut<Current>,
) {
    if !turn.is_changed() {
        return;
    }
    let production = session
        .as_deref()
        .zip(frame.as_deref())
        .and_then(|(session, frame)| frame.for_session(session)?.production.as_ref());
    let result = turn.result().map(|result| match (result, production) {
        (Ok(money), Some(production)) => Reading::of(money, production),
        (Ok(_), None) => Err(Refusal::Books(ObserverEconomyError::InvalidProjection)),
        (Err(refusal), _) => Err(*refusal),
    });
    *current = Current {
        words: match &result {
            Some(Err(refusal)) => Some(refusal.words()),
            _ => turn.words(),
        },
        period: turn.period(),
        result,
    };
}

pub(super) fn install(app: &mut App) {
    turn_money::install(app);
    app.init_resource::<Current>().add_systems(
        Update,
        stand
            .after(TurnMoneyRead)
            .before(ObserverSet::Paint)
            .run_if(in_state(WorldLive)),
    );
}
