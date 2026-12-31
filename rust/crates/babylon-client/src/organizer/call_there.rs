//! What a call at one workplace would bring, for a screen that isn't ours: the page of its company (ADR570 S8).
//!
//! Every figure is the one that "Where to strike" shows (ADR349 R5, R6): the world's forecast, which the client reads
//! and never works out. The call that a press drafts is the one its cards draft, and it waits in the plan like any
//! other act.

use super::ui::OrganizerAction;
use super::{
    organize_sites, presentation, strike_cards, strike_fund, strike_sites, workspace,
    OrganizerClient, OrganizerInspector, OurCounty,
};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    OrganizerChoice, OrganizerStrikeForecast, OrganizerStrikeTerms, ORGANIZER_MAX_ASKED_STEPS,
};
use bevy::prelude::MessageWriter;

/// What the forecast says of one ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AskThere {
    pub(crate) steps: u16,
    /// The turns that any crew stays out, with our strike fund behind it.
    pub(crate) turns_out: u32,
    /// The most that strikes there come to cost the owner within a year, in millionths of a dollar.
    pub(crate) cost: i128,
    /// What the owner takes before giving in: a year of the raise.
    pub(crate) limit: i128,
    /// The turns until the owner gives in; `None` where the owner doesn't.
    pub(crate) wins_after: Option<u32>,
}

impl AskThere {
    /// The raise it asks for: "10%".
    pub(crate) fn raise(self) -> String {
        presentation::asked_percent(self.steps)
    }
}

/// A call that a key may draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) steps: u16,
    /// Whether it can go in the plan now.
    pub(crate) available: bool,
}

/// A workplace where we may put a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CallThere {
    /// The workplace as a call names it: our own is `None`.
    workplace: Option<OrganizerStrikeTerms>,
    pub(crate) site: [u8; 32],
    pub(crate) name: String,
    /// The hours a turn on its rolls for a wage; `None` without a forecast.
    pub(crate) hours: Option<u64>,
    /// Who of ours is there, how long its stock lasts and what stands in the way, a sentence each.
    pub(crate) facts: Vec<String>,
    /// Every ask that the forecast weighs, the least first.
    pub(crate) asks: Vec<AskThere>,
    pub(crate) offers: Vec<Offer>,
}

fn asks(row: &OrganizerStrikeForecast) -> Vec<AskThere> {
    let mut asks: Vec<_> = row
        .asks
        .iter()
        .map(|ask| AskThere {
            steps: ask.asked_steps,
            turns_out: ask.struck_with_fund,
            cost: strike_cards::cost(ask),
            limit: ask.year_of_ask_micros,
            wins_after: ask.wins_after,
        })
        .collect();
    asks.sort_by_key(|ask| ask.steps);
    asks
}

fn facts(
    view: &OrganizerView,
    terms: OrganizerStrikeTerms,
    row: Option<&OrganizerStrikeForecast>,
) -> Vec<String> {
    let mut facts = Vec::new();
    facts.extend(organize_sites::members_at(view, terms).map(organize_sites::with_us));
    if let Some(contract) = strike_sites::contract_at(view, terms) {
        facts.push(strike_cards::won_words(contract));
        return facts;
    }
    let Some(row) = row else {
        facts.push(strike_sites::no_forecast(view).to_owned());
        return facts;
    };
    facts.extend(row.finished_goods_bps.map(strike_cards::stock_words));
    if strike_sites::call_stands(view) {
        facts.push("We have a call out, and we hold one at a time.".to_owned());
    } else if strike_sites::ready_steps(view).is_some_and(|ready| ready < ORGANIZER_MAX_ASKED_STEPS)
    {
        facts.push(strike_sites::ready_words(view));
    }
    facts
}

/// The workplaces where we may put a call, our own first.
pub(crate) fn calls(client: &OrganizerClient, session: &ObserverSession) -> Vec<CallThere> {
    let Some(view) = strike_fund::live_view(client, session) else {
        return Vec::new();
    };
    let places = strike_sites::places(view).into_iter();
    places
        .filter_map(|workplace| {
            let row = strike_sites::forecast_at(view, workplace);
            // A call at our own names no site. Its forecast and the people there do.
            let terms = workplace
                .or_else(|| row.map(|row| row.workplace))
                .or_else(|| OurCounty::of(client, session)?.own())?;
            let held = strike_sites::contract_at(view, terms).is_some();
            let offers = strike_sites::offered_asks(row).into_iter().map(|steps| {
                let choice = OrganizerChoice::CallStrike {
                    asked_steps: steps,
                    workplace,
                };
                Offer {
                    steps,
                    available: workspace::reviewable(client, session, choice),
                }
            });
            Some(CallThere {
                workplace,
                site: terms.site_id,
                name: strike_sites::workplace_name(view, workplace),
                hours: row.map(|row| row.hours),
                facts: facts(view, terms, row),
                asks: row.map_or_else(Vec::new, asks),
                offers: if held { Vec::new() } else { offers.collect() },
            })
        })
        .collect()
}

impl CallThere {
    /// Test support: a call at our own workplace.
    #[cfg(test)]
    pub(crate) fn at_our_own(
        site: [u8; 32],
        hours: Option<u64>,
        facts: Vec<String>,
        offers: Vec<Offer>,
    ) -> Self {
        Self {
            workplace: None,
            site,
            name: "Our own".to_owned(),
            hours,
            facts,
            asks: Vec::new(),
            offers,
        }
    }

    /// Puts the call in the plan, as its card on "Where to strike" does, and leaves the player there to look it over.
    pub(crate) fn draft(&self, steps: u16, actions: &mut MessageWriter<OrganizerAction>) {
        actions.write_batch([
            OrganizerAction::Open,
            OrganizerAction::Inspect(OrganizerInspector::StrikeSites),
            OrganizerAction::Choose(OrganizerChoice::CallStrike {
                asked_steps: steps,
                workplace: self.workplace,
            }),
        ]);
    }
}
