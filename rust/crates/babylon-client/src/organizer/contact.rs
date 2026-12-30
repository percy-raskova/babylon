//! Contact, the card table of an engagement at the street, with the State or with the militia that comes for us
//! (ADR481).
//!
//! The runtime deals the table in the organizer's snapshot: the movement's deck, the State's side of
//! the county and the period's dice key. The player loads a hand of at most six cards, seals it, and
//! plays it round by round against the State's seeded dice, or leaves the whole fight to the engine.
//! The table replays the duel here with the same rules the tick runs, so what it shows is the fight
//! the tick will record. Drafting the engagement then goes through review and confirmation like every
//! other ruling; the tick recomputes the deck and refuses a hand sealed against a deck that changed.

use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    OrganizerChoice, OrganizerEngagementOffer, OrganizerFight, OrganizerView,
};
use babylon_practice_contract::{
    EngagementAct, EngagementCard, EngagementCardKind, EngagementFaction, EngagementFate,
    EngagementLane, EngagementOutcome, EngagementProgress, EngagementResult, EngagementSide,
    EngagementStatus, EngagementWord, FactionTarget, ForceKind, OrganizerEngagement,
    ENGAGEMENT_CADRE_PATROLS_MAX, ENGAGEMENT_HAND_MAX, ENGAGEMENT_OUTSIDE_CARDS_MAX,
    ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_PASS, ENGAGEMENT_PATROL_OFFICERS, ENGAGEMENT_PLAY_MAX,
    ENGAGEMENT_RESERVE_PEOPLE_MAX, ENGAGEMENT_UNUSED,
};
use std::fmt::Write as _;

/// The reading's title, as the board's control names it.
pub(super) const TITLE: &str = "Meet them in the street";

/// The question the table answers (UI-10).
pub(super) const QUESTION: &str =
    "Do we meet them in the street now, with which cards, and what will it cost us?";

/// Who is on the other side of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Them {
    State,
    /// The militia, where it comes for us this period (ADR481) or we go to it (ADR507).
    Militia,
}

impl Them {
    pub(super) const fn of(offer: &OrganizerEngagementOffer) -> Self {
        if offer.state.faction.is_some() {
            Self::Militia
        } else {
            Self::State
        }
    }

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::State => "the State",
            Self::Militia => "the militia",
        }
    }

    /// The name where a sentence begins with it.
    pub(super) const fn leads(self) -> &'static str {
        match self {
            Self::State => "The State",
            Self::Militia => "The militia",
        }
    }

    /// Whom we stand against, as the table heads it.
    pub(super) const fn faced(self) -> &'static str {
        match self {
            Self::State => "City PD",
            Self::Militia => self.name(),
        }
    }
}

/// Where the table stands: loading the hand, or playing it out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ContactStage {
    /// Loading: a card of the deck goes into the hand, or comes out.
    #[default]
    Loading,
    /// The hand is sealed: a card of the hand is played.
    Fighting,
}

/// One control of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ContactControl {
    /// Take the card at this position: of the deck while loading, into the hand or out of it; of the
    /// sealed hand while fighting, to play it.
    Pick(u8),
    /// Seal the loaded hand and play it out here.
    Seal,
    /// Pass: end our plays for the round. A pass in Approach refuses battle.
    Pass,
    /// Leave the fight to the engine with the loaded hand: same deck, same dice.
    Engine,
    /// Draft the engagement as played for review.
    Draft,
    /// Clear the table and start again.
    Reset,
    /// Go to this side instead of the other, where the militia is there to be found and does not come for us itself.
    Face(Them),
}

/// The table: what the player has loaded and played, for the offer it was set from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ContactTable {
    /// The period and deck the table was set for; a new offer clears it.
    dealt: Option<(u64, [u8; 32])>,
    pub(super) stage: ContactStage,
    /// Deck positions of the loaded hand, in the order loaded.
    pub(super) hand: Vec<u8>,
    /// Our acts so far, as hand positions or [`ENGAGEMENT_PASS`].
    plays: Vec<u8>,
    /// Whether we go to the militia and not to the State (ADR507).
    seeks: bool,
}

/// Whether the other side of `offer` is the militia we go to.
fn seeks(offer: &OrganizerEngagementOffer) -> bool {
    matches!(&offer.state.faction, Some(faction) if faction.target == FactionTarget::Sought)
}

/// Turns `offer` to the side we face now, and leaves the other where it can be turned back to.
fn turn(offer: &mut OrganizerEngagementOffer) {
    std::mem::swap(&mut offer.state.faction, &mut offer.sought);
}

impl ContactTable {
    /// Keeps the table where the new offer is the same deal, facing whom we faced, and clears it otherwise.
    pub(super) fn follow(&mut self, offer: Option<&mut OrganizerEngagementOffer>) {
        let dealt = offer
            .as_ref()
            .map(|offer| (offer.period, offer.deck_digest));
        if self.dealt != dealt {
            *self = Self {
                dealt,
                ..Self::default()
            };
        }
        if let Some(offer) = offer.filter(|offer| self.seeks && offer.sought.is_some()) {
            turn(offer);
        }
    }

    fn sealed(&self, offer: &OrganizerEngagementOffer, auto: bool) -> OrganizerEngagement {
        let mut hand = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
        for (slot, position) in hand.iter_mut().zip(&self.hand) {
            *slot = *position;
        }
        let mut plays = [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX];
        if !auto {
            for (slot, play) in plays.iter_mut().zip(&self.plays) {
                *slot = *play;
            }
        }
        OrganizerEngagement {
            site: offer.site,
            deck: offer.deck_digest,
            hand,
            plays,
            auto,
            seeks_faction: seeks(offer),
        }
    }

    pub(super) fn progress(
        &self,
        offer: &OrganizerEngagementOffer,
        auto: bool,
    ) -> Option<EngagementProgress> {
        if self.hand.is_empty() {
            return None;
        }
        let engagement = self.sealed(offer, auto);
        let setup = babylon_practice_contract::engagement_setup(
            &engagement,
            &offer.deck,
            &offer.state,
            offer.key,
        )
        .ok()?;
        let plays: &[u8] = if auto { &[] } else { &self.plays };
        babylon_practice_contract::replay_engagement(&setup, plays, auto).ok()
    }

    /// The positions that can be picked now: of the deck while loading, of the hand while fighting.
    fn stops(&self, offer: &OrganizerEngagementOffer) -> Vec<u8> {
        match self.stage {
            ContactStage::Loading => (0..offer.deck.len())
                .filter_map(|position| u8::try_from(position).ok())
                .collect(),
            ContactStage::Fighting => match self.progress(offer, false).map(|p| p.status) {
                Some(EngagementStatus::AwaitingMovement { open, .. }) => open,
                _ => Vec::new(),
            },
        }
    }

    fn awaiting(&self, offer: &OrganizerEngagementOffer) -> bool {
        self.stage == ContactStage::Fighting
            && matches!(
                self.progress(offer, false).map(|p| p.status),
                Some(EngagementStatus::AwaitingMovement { .. })
            )
    }

    /// Records one act of ours: a card of the hand, or a pass.
    fn act(&mut self, offer: &OrganizerEngagementOffer, play: u8) -> bool {
        if !self.awaiting(offer) || self.plays.len() >= ENGAGEMENT_PLAY_MAX {
            return false;
        }
        self.plays.push(play);
        true
    }

    fn finished(&self, offer: &OrganizerEngagementOffer) -> bool {
        self.stage == ContactStage::Fighting
            && self
                .progress(offer, false)
                .is_some_and(|progress| progress.result().is_some())
    }
}

/// The offer the live period deals, if the organizer can fight now.
pub(super) fn live_offer<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a OrganizerEngagementOffer> {
    client
        .view
        .as_ref()
        .filter(|view| {
            client.campaign == Some(*session.campaign.as_uuid())
                && view.period == session.durable_tick
                && session.viewed_tick == session.durable_tick
        })
        .and(client.engagement.as_ref())
}

/// Whether the board offers the table: the live period deals an engagement.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    live_offer(client, session).is_some()
}

/// The name of the hex an engagement is fought at, as the organizer knows it.
pub(super) fn site_name(view: &OrganizerView, site: u64) -> &'static str {
    match view.agitation {
        Some(notice) if site == notice.workplace_cell => "At our workplace",
        Some(notice) if site == notice.neighbourhood_cell => "In our neighborhood",
        _ => "Elsewhere in our county",
    }
}

/// The sealed hand in a line: how many cards, and who plays them.
pub(super) fn hand_line(engagement: &OrganizerEngagement) -> String {
    let cards = engagement
        .hand
        .iter()
        .filter(|slot| **slot != ENGAGEMENT_UNUSED)
        .count();
    let who = if engagement.auto {
        "played for us"
    } else {
        "played card by card"
    };
    format!("{cards} cards sealed · {who}")
}

/// A card in the words the table uses: strength as a word, people as a number.
pub(super) fn card_words(card: &EngagementCard) -> String {
    let people = match card.people {
        0 => String::new(),
        1 => " · 1 person".into(),
        count => format!(" · {count} people"),
    };
    let name = card
        .member
        .map_or_else(String::new, |member| format!("{} · ", member.party_name()));
    format!(
        "{name}{} · {} · {}{people}",
        card.kind.label(),
        card.lane().label(),
        card.strength.label()
    )
}

/// A count and its noun, "1 file" or "2 files".
fn counted<N: std::fmt::Display + PartialEq + From<u8>>(count: N, noun: &str) -> String {
    let plural = if count == N::from(1) { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// Who the State can bring to a fight: the officers it draws from, and what more it holds for certain.
pub(super) fn state_words(offer: &OrganizerEngagementOffer) -> String {
    let state = &offer.state;
    if let Some(faction) = &state.faction {
        return super::militia::who_is_there(faction);
    }
    let city: u64 = babylon_practice_contract::state_deck(state)
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Patrol)
        .map(|card| card.people)
        .sum();
    let paid = state.paid_bps.min(ENGAGEMENT_PAID_WHOLE_BPS);
    let mut sides = Vec::new();
    if city > 0 {
        sides.push(format!("{} of City PD", counted(city, "officer")));
    }
    sides.push(counted(state.investigators.max(1), "investigator"));
    sides.extend(state.outside.iter().map(|sent| {
        let officers = sent.cards * sent.positions.min(ENGAGEMENT_RESERVE_PEOPLE_MAX);
        format!(
            "{} of the {}",
            counted(officers, "officer"),
            force_words(sent.force)
        )
    }));
    let last = sides.pop().unwrap_or_default();
    let mut text = if sides.is_empty() {
        format!("The State: {last}.")
    } else {
        format!("The State: {} and {last}.", sides.join(", "))
    };
    if city > 0 {
        let _ = write!(
            text,
            " City PD sends {ENGAGEMENT_PATROL_OFFICERS} more for each of the first {ENGAGEMENT_CADRE_PATROLS_MAX} cadre we bring."
        );
    }
    if paid == 0 {
        text.push_str("\nThe city isn't paying City PD, and none of its officers comes.");
    } else if paid < ENGAGEMENT_PAID_WHOLE_BPS {
        let unpaid = (ENGAGEMENT_PAID_WHOLE_BPS - paid).div_ceil(100);
        let _ = write!(
            text,
            "\nThe city pays City PD for {} in 100 of its hours: in {unpaid} of 100 fights none of its officers comes.",
            100 - unpaid
        );
    }
    if state.patrols_away > 0 {
        let _ = write!(
            text,
            "\n{} of City PD that we beat {} off the street this period.",
            counted(state.patrols_away, "patrol"),
            if state.patrols_away == 1 { "is" } else { "are" }
        );
    }
    if let Some(faction) = &offer.sought {
        text.push('\n');
        text.push_str(&super::militia::to_be_found(faction));
    }
    if state.ultra_left {
        text.push_str(
            "\nWe have attacked more than we have organized lately: the county's Word opens against us.",
        );
    }
    text
}

const fn force_words(force: ForceKind) -> &'static str {
    match force {
        ForceKind::CityPd => "city police",
        ForceKind::StatePolice => "state police",
        ForceKind::Federal => "federal agents",
    }
}

/// What City PD holds on us, the latest first, and the last period each thing counts (ADR504 R1).
pub(super) fn file_words(offer: &OrganizerEngagementOffer) -> Vec<String> {
    if offer.state.faction.is_some() {
        return vec![
            "It is a street fight all the same, and it goes on our police file. For a year it brings officers from outside the city to our fights with the State.".into(),
        ];
    }
    let mut cases = offer.state.cases.clone();
    cases.sort_by_key(|case| (std::cmp::Reverse(case.observed_period), case.case_id));
    if cases.is_empty() {
        return vec!["Nothing on our file counts now.".into()];
    }
    let acts = match cases.iter().filter(|case| case.observed_receipt).count() {
        0 => "no act of ours".to_owned(),
        1 => "one act of ours".to_owned(),
        acts => format!("{acts} acts of ours"),
    };
    let answered = cases.iter().filter(|case| case.brings_officers).count();
    let who_comes = match answered {
        0 => "No fight or strike is among it, so no officers come from outside the city.".into(),
        1 => "One is a fight or a strike, and it brings officers from outside the city.".into(),
        answered if answered <= ENGAGEMENT_OUTSIDE_CARDS_MAX => {
            format!("{answered} are fights or strikes, and each brings officers from outside the city.")
        }
        answered => format!(
            "{answered} are fights or strikes. {ENGAGEMENT_OUTSIDE_CARDS_MAX} of them bring officers from outside the city, and more bring no one else."
        ),
    };
    let mut lines = vec![format!("On our file: {acts}. {who_comes}")];
    if answered > 0 && offer.state.outside.is_empty() {
        lines.push("We beat those officers in the last fight, and they are off the street.".into());
    }
    lines.extend(cases.iter().map(|case| {
        let what = match (case.brings_officers, case.observed_receipt) {
            (true, _) => "A fight or strike of ours",
            (false, true) => "Another act of ours",
            (false, false) => "A notice about us",
        };
        let closed = if case.open { "" } else { ", case closed," };
        format!(
            "{what}{closed} from period {}. It counts through period {}.",
            case.observed_period,
            case.last_period()
        )
    }));
    lines
}

/// How the fight is decided, and what sealing the hand does.
pub(super) const RULES: &str = "Street is force, Word is how the county reads it, Eyes is who sees whom. Approach is decided on Eyes, Contact on Street, Break on both; Word is scored over the whole fight. Seal the hand to play it here; a sealed hand is final, with no starting over. Or have it played for you, with the same dice.";

fn append_deck(text: &mut String, table: &ContactTable, offer: &OrganizerEngagementOffer) {
    let _ = writeln!(
        text,
        "\nOur deck · loaded {} of {ENGAGEMENT_HAND_MAX}",
        table.hand.len()
    );
    for (position, card) in offer.deck.iter().enumerate() {
        let loaded = if u8::try_from(position).is_ok_and(|p| table.hand.contains(&p)) {
            " · LOADED"
        } else {
            ""
        };
        let _ = writeln!(text, "{}. {}{loaded}", position + 1, card_words(card));
    }
    text.push('\n');
    text.push_str(RULES);
}

fn lane_line(progress: &EngagementProgress, lane: EngagementLane, them: Them) -> String {
    let words = |side| {
        let cards: Vec<&str> = progress
            .table(side, lane)
            .map(|card| card.strength.label())
            .collect();
        if cards.is_empty() {
            "nothing".into()
        } else {
            cards.join(", ")
        }
    };
    format!(
        "{} · us: {} · {}: {}",
        lane.label(),
        words(EngagementSide::Movement),
        them.name(),
        words(EngagementSide::State)
    )
}

pub(super) fn append_last_draw(text: &mut String, progress: &EngagementProgress, them: Them) {
    let Some(draw) = progress
        .turns
        .iter()
        .rev()
        .find_map(|turn| turn.draw.as_ref())
    else {
        return;
    };
    let shares: Vec<String> = draw
        .odds
        .iter()
        .map(|odds| {
            let act = match odds.act {
                EngagementAct::Pass => "wait".to_owned(),
                EngagementAct::Play(position) => progress
                    .state_hand
                    .get(usize::from(position))
                    .map_or_else(|| "a card".into(), |card| card.kind.label().to_lowercase()),
            };
            format!("{act} {} in {}", odds.weight, draw.total)
        })
        .collect();
    let _ = writeln!(text, "{}'s last draw: {}", them.leads(), shares.join(" · "));
}

/// What the fight means for the class orientation: whether the organization came through the
/// State's action, which proves the provision it brings its members' households (ADR366 R5). The
/// Word lane decides only whether a survival the street already showed is read as one.
pub(super) fn proof_line(
    result: &EngagementResult,
    faction: Option<&EngagementFaction>,
) -> &'static str {
    if let Some(faction) = faction {
        return super::militia::proof_line(result, faction.target);
    }
    if result.came_through() {
        "The State failed here and the county saw it: this proves what we provide, so our members' households can count on it."
    } else if matches!(
        result.outcome,
        EngagementOutcome::Clean | EngagementOutcome::Costly
    ) {
        "We held the street, but the county reads it the State's way: it proves nothing about what we provide."
    } else if result.outcome == EngagementOutcome::Blown {
        "The State held the street: this proves nothing about what we provide."
    } else {
        "We refused battle: this proves nothing about what we provide."
    }
}

/// How the county reads the fight, and what each side lost by it.
pub(super) fn outcome_lines(result: &EngagementResult, them: Them) -> String {
    let mut text = match result.word {
        EngagementWord::Won => "the county reads it our way".to_owned(),
        EngagementWord::Even => "neither story carries".to_owned(),
        EngagementWord::Lost => format!("the county reads it {}'s way", them.name()),
    };
    if !result.lost.is_empty() {
        let lost: Vec<String> = result
            .lost
            .iter()
            .map(|loss| card_words(&loss.card))
            .collect();
        let _ = write!(text, "\nWe lose: {}", lost.join("; "));
    }
    if !result.captured.is_empty() {
        let _ = write!(
            text,
            "\nWe take {} of the State's materiel",
            counted(result.captured.len(), "piece")
        );
    }
    text
}

/// How a fight ended, for the period's news: who held the street, how the county reads it, and what each side lost.
/// `place` is where, as [`site_name`] names it.
pub(super) fn fight_news(place: &str, fight: &OrganizerFight) -> String {
    let place = place.to_lowercase();
    let result = &fight.result;
    let them = if fight.militia {
        Them::Militia
    } else {
        Them::State
    };
    let mut news = match result.outcome {
        EngagementOutcome::Clean | EngagementOutcome::Costly => {
            format!("WE HELD THE STREET. The fight was {place}.")
        }
        EngagementOutcome::Blown => {
            format!(
                "{} HELD THE STREET. The fight was {place}.",
                them.name().to_uppercase()
            )
        }
        EngagementOutcome::Aborted => {
            format!("NO FIGHT. We refused battle {place}.")
        }
    };
    if result.outcome != EngagementOutcome::Aborted {
        match result.word {
            EngagementWord::Won => news.push_str(" The county reads the fight our way."),
            EngagementWord::Even => news.push_str(" Neither side's story of the fight carries."),
            EngagementWord::Lost => {
                let _ = write!(news, " The county reads the fight {}'s way.", them.name());
            }
        }
    }
    // What the militia came for says whether beating it off proves anything; its own news tells that.
    if result.came_through() && them == Them::State {
        news.push_str(" Our members' households can count on what we provide.");
    }
    let fate = |fate| {
        result
            .lost
            .iter()
            .filter(|loss| loss.fate == Some(fate))
            .count()
    };
    let were = |count: usize, what: &str| match count {
        0 => None,
        1 => Some(format!("1 of us was {what}")),
        count => Some(format!("{count} of us were {what}")),
    };
    let people: Vec<_> = [
        were(fate(EngagementFate::Killed), "killed"),
        were(
            fate(EngagementFate::Captured),
            if fight.militia { "hurt" } else { "taken" },
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !people.is_empty() {
        let _ = write!(news, " {}.", people.join(" and "));
    }
    let left = |kind| {
        result
            .lost
            .iter()
            .filter(|loss| loss.card.kind == kind)
            .count()
    };
    if left(EngagementCardKind::Organizer) > 0 {
        news.push_str(" Our organizer got away.");
    }
    let materiel = left(EngagementCardKind::Captured);
    if materiel > 0 {
        let pieces = counted(materiel, "piece");
        let _ = match them {
            Them::State => write!(news, " The State took back {pieces} of its materiel."),
            Them::Militia => write!(news, " The militia took {pieces} of our materiel."),
        };
    }
    if !result.captured.is_empty() {
        let _ = write!(
            news,
            " We took {} of the State's materiel.",
            counted(result.captured.len(), "piece")
        );
    }
    news
}

fn append_fight(
    text: &mut String,
    table: &ContactTable,
    offer: &OrganizerEngagementOffer,
    progress: &EngagementProgress,
) {
    let them = Them::of(offer);
    for (round, won) in &progress.rounds {
        let _ = if *won {
            writeln!(text, "{} · ours", round.label())
        } else {
            writeln!(text, "{} · {}'s", round.label(), them.name())
        };
    }
    for lane in EngagementLane::ALL {
        let _ = writeln!(text, "{}", lane_line(progress, lane, them));
    }
    append_last_draw(text, progress, them);
    if progress.state_hand_visible() {
        let cards: Vec<String> = progress.state_hand.iter().map(card_words).collect();
        let _ = writeln!(
            text,
            "We hold Eyes, so we see {}'s hand: {}",
            them.name(),
            cards.join("; ")
        );
    } else {
        let _ = writeln!(
            text,
            "{}'s hand is face down: {} cards",
            them.leads(),
            progress.state_hand.len()
        );
    }
    match &progress.status {
        EngagementStatus::AwaitingMovement { round, open } => {
            let _ = writeln!(text, "\n{} · our move", round.label());
            for position in open {
                let card = table
                    .hand
                    .get(usize::from(*position))
                    .and_then(|deck| offer.deck.get(usize::from(*deck)));
                if let Some(card) = card {
                    let _ = writeln!(text, "{}", card_words(card));
                }
            }
            text.push_str("Pass to wait out the round. A pass in Approach refuses battle.");
        }
        EngagementStatus::Finished(result) => {
            let _ = write!(text, "\nOutcome: {} · ", result.outcome.label());
            let _ = write!(
                text,
                "{}\n{}",
                outcome_lines(result, them),
                proof_line(result, offer.state.faction.as_ref())
            );
            let _ = write!(
                text,
                "\nDraft the engagement to review it. Who is killed and who is {} is drawn when the period resolves.",
                if them == Them::Militia { "hurt" } else { "taken" }
            );
        }
    }
}

/// The body of the reading.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let (Some(view), Some(offer)) = (client.view.as_ref(), live_offer(client, session)) else {
        return "No engagement is dealt at the live period. Return Live, in a campaign that plays agitation.".into();
    };
    let table = &client.contact;
    let mut text = format!(
        "{QUESTION}\n\n{} · period {} · against {}\n{}\n{}\n",
        site_name(view, offer.site),
        offer.period,
        Them::of(offer).faced(),
        state_words(offer),
        file_words(offer).join("\n")
    );
    match (table.stage, table.progress(offer, false)) {
        (ContactStage::Fighting, Some(progress)) => {
            append_fight(&mut text, table, offer, &progress);
        }
        _ => append_deck(&mut text, table, offer),
    }
    text
}

/// Whether one of the table's controls is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Contact) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Contact(control) => Some(
            open == OrganizerInspector::Contact
                && live_offer(client, session).is_some_and(|offer| {
                    let table = &client.contact;
                    match control {
                        ContactControl::Pick(position) => table.stops(offer).contains(&position),
                        ContactControl::Seal | ContactControl::Engine => {
                            table.stage == ContactStage::Loading
                        }
                        ContactControl::Pass => table.awaiting(offer),
                        ContactControl::Draft => table.finished(offer),
                        // A sealed hand is locked: only a hand still loading can start over.
                        ContactControl::Reset => table.stage == ContactStage::Loading,
                        ContactControl::Face(them) => can_face(table, offer, them),
                    }
                }),
        ),
        _ => None,
    }
}

/// Whether we can turn to `them` from whom we face now: only while we load.
fn can_face(table: &ContactTable, offer: &OrganizerEngagementOffer, them: Them) -> bool {
    table.stage == ContactStage::Loading
        && match them {
            Them::Militia => offer.sought.is_some(),
            Them::State => seeks(offer),
        }
}

/// Whether a table control can be used now.
pub(super) fn control_enabled(
    control: ContactControl,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> bool {
    let Some(offer) = live_offer(client, session) else {
        return false;
    };
    let table = &client.contact;
    match control {
        ContactControl::Pick(position) => {
            table.stops(offer).contains(&position)
                && match table.stage {
                    ContactStage::Loading => {
                        table.hand.contains(&position) || table.hand.len() < ENGAGEMENT_HAND_MAX
                    }
                    ContactStage::Fighting => table.awaiting(offer),
                }
        }
        ContactControl::Seal => table.progress(offer, false).is_some(),
        ContactControl::Pass => table.awaiting(offer),
        ContactControl::Engine => {
            table.progress(offer, true).is_some()
                && super::workspace::reviewable(
                    client,
                    session,
                    engagement_choice(table, offer, true),
                )
        }
        ContactControl::Draft => {
            table.finished(offer)
                && super::workspace::reviewable(
                    client,
                    session,
                    engagement_choice(table, offer, false),
                )
        }
        ContactControl::Reset => table.stage == ContactStage::Loading && !table.hand.is_empty(),
        ContactControl::Face(them) => can_face(table, offer, them),
    }
}

fn engagement_choice(
    table: &ContactTable,
    offer: &OrganizerEngagementOffer,
    auto: bool,
) -> OrganizerChoice {
    OrganizerChoice::Engage(table.sealed(offer, auto))
}

/// Acts on the table. Drafting goes through `choose`, like every other ruling.
pub(super) fn perform(
    control: ContactControl,
    client: &mut OrganizerClient,
    session: &ObserverSession,
    choose: impl FnOnce(&mut OrganizerClient, OrganizerChoice),
) -> bool {
    let Some(offer) = live_offer(client, session).cloned() else {
        return false;
    };
    let table = &mut client.contact;
    match control {
        ContactControl::Pick(position) => {
            if !table.stops(&offer).contains(&position) {
                return false;
            }
            if table.stage == ContactStage::Fighting {
                return table.act(&offer, position);
            }
            if let Some(index) = table.hand.iter().position(|loaded| *loaded == position) {
                table.hand.remove(index);
            } else if table.hand.len() < ENGAGEMENT_HAND_MAX {
                table.hand.push(position);
            } else {
                return false;
            }
        }
        ContactControl::Seal => {
            if table.progress(&offer, false).is_none() {
                return false;
            }
            table.stage = ContactStage::Fighting;
        }
        ContactControl::Pass => return table.act(&offer, ENGAGEMENT_PASS),
        ContactControl::Engine | ContactControl::Draft => {
            let auto = control == ContactControl::Engine;
            if table.progress(&offer, auto).is_none() {
                return false;
            }
            let choice = engagement_choice(table, &offer, auto);
            choose(client, choice);
        }
        ContactControl::Reset => {
            if table.stage != ContactStage::Loading {
                return false;
            }
            let (dealt, seeks) = (table.dealt, table.seeks);
            *table = ContactTable {
                dealt,
                seeks,
                ..ContactTable::default()
            };
        }
        ContactControl::Face(them) => {
            if !can_face(table, &offer, them) {
                return false;
            }
            table.seeks = them == Them::Militia;
            if let Some(offer) = client.engagement.as_mut() {
                turn(offer);
            }
        }
    }
    true
}

/// A deal of four cards at `site` for `period`, for the tests.
#[cfg(test)]
pub(super) fn dealt(period: u64, site: u64) -> OrganizerEngagementOffer {
    use babylon_practice_contract::{EngagementCardKind, EngagementStateSide, EngagementStrength};
    let deck: Vec<EngagementCard> = [
        (EngagementCardKind::Organizer, EngagementStrength::Solid, 1),
        (EngagementCardKind::Supporter, EngagementStrength::Heavy, 6),
        (
            EngagementCardKind::Investigation,
            EngagementStrength::Solid,
            0,
        ),
        (EngagementCardKind::Readiness, EngagementStrength::Thin, 0),
    ]
    .into_iter()
    .zip(0_u8..)
    .map(|((kind, strength, people), index)| {
        EngagementCard::derive(kind, &[index], strength, people)
    })
    .collect();
    OrganizerEngagementOffer {
        period,
        site,
        deck_digest: babylon_practice_contract::engagement_deck_digest(&deck),
        deck,
        state: EngagementStateSide {
            county: *b"26163",
            period,
            investigators: 1,
            cases: Vec::new(),
            outside: Vec::new(),
            paid_bps: ENGAGEMENT_PAID_WHOLE_BPS,
            patrols_away: 0,
            ultra_left: false,
            informants: Vec::new(),
            faction: None,
        },
        sought: None,
        key: [7; 32],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_practice_contract::EngagementLoss;

    fn offer() -> OrganizerEngagementOffer {
        dealt(4, 9)
    }

    fn loaded(offer: &OrganizerEngagementOffer, positions: &[u8]) -> ContactTable {
        let mut table = ContactTable::default();
        table.follow(Some(&mut offer.clone()));
        table.hand = positions.to_vec();
        table
    }

    /// The table says who comes from outside for our acts, and of each thing on file the last period it counts.
    #[test]
    fn the_table_says_what_is_on_file_and_how_long_it_counts() {
        use babylon_practice_contract::EngagementFileCase;
        let mut offer = dealt(20, 9);
        assert_eq!(file_words(&offer), ["Nothing on our file counts now."]);
        let case =
            |id: u8, observed_receipt, brings_officers, observed_period| EngagementFileCase {
                case_id: [id; 32],
                observed_receipt,
                brings_officers,
                open: true,
                observed_period,
            };
        offer.state.cases = vec![case(1, false, false, 12), case(3, true, false, 13)];
        assert_eq!(
            file_words(&offer)[0],
            "On our file: one act of ours. No fight or strike is among it, so no officers come from outside the city."
        );
        offer.state.cases.push(case(2, true, true, 14));
        offer.state.outside = babylon_practice_contract::outside_forces(
            &[(ForceKind::StatePolice, 3_856), (ForceKind::Federal, 900)],
            1,
            |_| 0,
        );
        assert_eq!(
            file_words(&offer),
            [
                "On our file: 2 acts of ours. One is a fight or a strike, and it brings officers from outside the city.",
                "A fight or strike of ours from period 14. It counts through period 26.",
                "Another act of ours from period 13. It counts through period 25.",
                "A notice about us from period 12. It counts through period 24.",
            ]
        );
        assert_eq!(
            state_words(&offer),
            "The State: 6 officers of City PD, 1 investigator and 12 officers of the state police. City PD sends 2 more for each of the first 2 cadre we bring."
        );
    }

    /// Beating the militia is a fight like any other to City PD, and the table says what it brings before we pick one.
    #[test]
    fn the_table_says_a_fight_with_the_militia_goes_on_file() {
        use babylon_practice_contract::{EngagementFaction, FactionChance, FactionTarget};
        let mut offer = offer();
        offer.state.faction = Some(EngagementFaction {
            target: FactionTarget::Sought,
            program_pays: false,
            chance: FactionChance::Thins,
            crews: Vec::new(),
        });
        assert_eq!(
            file_words(&offer),
            ["It is a street fight all the same, and it goes on our police file. For a year it brings officers from outside the city to our fights with the State."]
        );
    }

    /// Police paid for a part of their hours come to that part of the fights, and the table says so before we load a hand.
    #[test]
    fn the_table_says_how_often_unpaid_police_stay_away() {
        let words = |paid_bps| {
            let mut offer = offer();
            offer.state.paid_bps = paid_bps;
            state_words(&offer)
        };
        let whole = "The State: 6 officers of City PD and 1 investigator. City PD sends 2 more for each of the first 2 cadre we bring.";
        assert_eq!(words(ENGAGEMENT_PAID_WHOLE_BPS), whole);
        assert_eq!(
            words(4_700),
            format!("{whole}\nThe city pays City PD for 47 in 100 of its hours: in 53 of 100 fights none of its officers comes.")
        );
        assert_eq!(
            words(0),
            "The State: 1 investigator.\nThe city isn't paying City PD, and none of its officers comes."
        );
    }

    #[test]
    fn a_new_deal_clears_the_table_and_the_same_deal_keeps_it() {
        let offer = offer();
        let mut table = loaded(&offer, &[0, 1]);
        table.follow(Some(&mut offer.clone()));
        assert_eq!(table.hand, vec![0, 1]);
        let mut next = offer.clone();
        next.period = 5;
        table.follow(Some(&mut next.clone()));
        assert_eq!(table.hand, Vec::<u8>::new());
    }

    /// Beating City PD's patrols shows on the next table: fewer officers, and why.
    #[test]
    fn the_table_says_which_patrols_we_beat_are_off_the_street() {
        let mut offer = offer();
        assert!(!state_words(&offer).contains("off the street"));
        offer.state.patrols_away = 2;
        let words = state_words(&offer);
        assert!(words.contains("2 officers of City PD"), "{words}");
        assert!(
            words.contains("2 patrols of City PD that we beat are off the street this period."),
            "{words}"
        );
    }

    /// The news of a fight says first who held the street, then how the county reads it and what it cost.
    #[test]
    fn the_news_of_a_fight_says_who_held_the_street() {
        let news = |outcome, word| {
            fight_news(
                "At our workplace",
                &OrganizerFight {
                    period: 3,
                    site: 1,
                    result: finished(outcome, word),
                    militia: false,
                    sought: false,
                },
            )
        };
        assert_eq!(
            news(EngagementOutcome::Clean, EngagementWord::Won),
            "WE HELD THE STREET. The fight was at our workplace. The county reads the fight our way. Our members' households can count on what we provide."
        );
        assert_eq!(
            news(EngagementOutcome::Costly, EngagementWord::Lost),
            "WE HELD THE STREET. The fight was at our workplace. The county reads the fight the State's way."
        );
        assert_eq!(
            news(EngagementOutcome::Blown, EngagementWord::Even),
            "THE STATE HELD THE STREET. The fight was at our workplace. Neither side's story of the fight carries."
        );
        assert_eq!(
            news(EngagementOutcome::Aborted, EngagementWord::Even),
            "NO FIGHT. We refused battle at our workplace."
        );

        let card = offer().deck[0];
        let mut result = finished(EngagementOutcome::Blown, EngagementWord::Even);
        result.lost = [
            (EngagementCardKind::Supporter, Some(EngagementFate::Killed)),
            (EngagementCardKind::Cadre, Some(EngagementFate::Captured)),
            (
                EngagementCardKind::Supporter,
                Some(EngagementFate::Captured),
            ),
            (EngagementCardKind::Organizer, None),
            (EngagementCardKind::Captured, None),
            (EngagementCardKind::Readiness, None),
        ]
        .map(|(kind, fate)| EngagementLoss {
            card: EngagementCard { kind, ..card },
            fate,
            draw: None,
        })
        .into();
        let news = fight_news(
            "At our workplace",
            &OrganizerFight {
                period: 3,
                site: 1,
                result,
                militia: false,
                sought: false,
            },
        );
        assert!(
            news.ends_with(
                "1 of us was killed and 2 of us were taken. Our organizer got away. The State took back 1 piece of its materiel."
            ),
            "{news}"
        );
    }

    #[test]
    fn the_sealed_hand_is_the_fight_the_tick_replays() {
        let offer = offer();
        let mut table = loaded(&offer, &[1, 0, 2]);
        table.stage = ContactStage::Fighting;
        // Play the first open card at every turn until the duel ends.
        while let Some(EngagementStatus::AwaitingMovement { open, .. }) = table
            .progress(&offer, false)
            .map(|progress| progress.status)
        {
            table
                .plays
                .push(open.first().copied().unwrap_or(ENGAGEMENT_PASS));
        }
        let engagement = table.sealed(&offer, false);
        assert_eq!(&engagement.hand[..3], &[1, 0, 2]);
        let setup = babylon_practice_contract::engagement_setup(
            &engagement,
            &offer.deck,
            &offer.state,
            offer.key,
        )
        .expect("the deck the table was dealt");
        let replayed = babylon_practice_contract::replay_engagement(
            &setup,
            &babylon_practice_contract::engagement_plays(&engagement),
            false,
        )
        .expect("a fight the table played");
        assert_eq!(Some(replayed), table.progress(&offer, false));
        assert!(table.finished(&offer));
    }

    #[test]
    fn the_engine_takes_the_hand_and_no_plays() {
        let offer = offer();
        let mut table = loaded(&offer, &[0, 1]);
        table.plays.push(ENGAGEMENT_PASS);
        let engagement = table.sealed(&offer, true);
        assert!(engagement.auto);
        assert!(engagement
            .plays
            .iter()
            .all(|play| *play == ENGAGEMENT_UNUSED));
        assert!(table
            .progress(&offer, true)
            .is_some_and(|progress| progress.result().is_some()));
    }

    #[test]
    fn an_empty_hand_cannot_be_sealed() {
        let offer = offer();
        let table = loaded(&offer, &[]);
        assert!(table.progress(&offer, false).is_none());
        assert!(table.progress(&offer, true).is_none());
    }

    #[test]
    fn the_reading_names_strength_in_words_and_people_in_numbers() {
        let offer = offer();
        let table = loaded(&offer, &[1]);
        let mut text = String::new();
        append_deck(&mut text, &table, &offer);
        assert!(text.contains("Supporters · Word · heavy · 6 people · LOADED"));
        assert!(text.contains("loaded 1 of 6"));
    }

    fn finished(outcome: EngagementOutcome, word: EngagementWord) -> EngagementResult {
        EngagementResult {
            outcome,
            approach_won: true,
            decisive: false,
            escaped: true,
            word,
            lost: Vec::new(),
            captured: Vec::new(),
            reserves_spent: Vec::new(),
            readiness_played: 0,
        }
    }

    #[test]
    fn the_outcome_says_whether_the_fight_proves_the_movement_provision() {
        let proven = |outcome, word| proof_line(&finished(outcome, word), None);
        for word in [EngagementWord::Won, EngagementWord::Even] {
            for outcome in [EngagementOutcome::Clean, EngagementOutcome::Costly] {
                assert!(proven(outcome, word).contains("proves what we provide"));
            }
        }
        assert!(proven(EngagementOutcome::Clean, EngagementWord::Lost)
            .contains("the county reads it the State's way"));
        assert!(proven(EngagementOutcome::Blown, EngagementWord::Won).contains("proves nothing"));
        assert!(proven(EngagementOutcome::Aborted, EngagementWord::Even).contains("proves nothing"));
    }
}
