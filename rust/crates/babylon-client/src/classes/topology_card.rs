//! What the plate says of the thing picked on it: a group, a workplace, a tie or the organization (ADR573).
//!
//! The card is words and names over the same reading as the picture. A name on it picks what it names, so the card is
//! also the way from a group to its workplaces, to whoever it is tied to, and to the hours behind a tie. It orders
//! nothing: a key on it opens the page of the organization where that order is given.

use std::collections::{BTreeMap, BTreeSet};

use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::kit::{card_table as lay_out, link};
use babylon_interface::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_2, SPACE_24, SPACE_4, SPACE_8,
};
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_persistence::observer_reader::{
    ActPart, CrewSide, PullSource, SocialAct, SocialTie, TieEnd, TieKind,
};
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::plugin::ClassesCommand;
use super::things::Asked;
use super::topology::{self, Board, Hub, Spot, TieSeen, Topology};
use super::{day, labels, mapping, scene, with_us};
use crate::cli;
use crate::dossier;
use crate::glance::named::{self, Names};
use crate::human_numbers;
use crate::navigation::{ClassesPlate, Navigation, OrganizerInspector};
use crate::observer_theme as theme;
use crate::organizer::{self, OnTheRoll, OrganizerAction, OurHomes};
use crate::selection::{Selection, Thing};
use crate::tooltip;

/// The width of the card, and what it leaves free under it for the way to the reading.
const CARD_WIDTH: f32 = 372.0;
const CARD_CLEARS: f32 = labels::PLATE_MARGIN + SPACE_24;
/// How much paper the card has around its words, and where that leaves its corner: the words stand on the plate's margin.
const CARD_PADDING: f32 = SPACE_8;
pub(super) const CARD_CORNER: f32 = labels::PLATE_MARGIN - CARD_PADDING;

/// How many workplaces, groups, ties and acts a card lists before it says how many more there are.
const PLACES: usize = 3;
const GROUPS: usize = 6;
const TIES: usize = 4;
const ACTS: usize = 3;

/// What the card of a group that began with nobody paid says once somebody there has a job.
const HIRED_SINCE: &str =
    "Nobody in these homes was paid when the game began. Whoever has a job here was hired since.";

/// A question to the whole plate, which one press asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
pub(crate) enum Question {
    /// Where some of the hours are given by people of ours: the workplaces that ∃ reaches.
    Someone,
    /// Where every hour would be held back: those that ∀ keeps.
    Everybody,
}

impl Question {
    pub(crate) const ALL: [Self; 2] = [Self::Someone, Self::Everybody];

    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Someone => "Where do we have someone?",
            Self::Everybody => "Where would everybody walk out?",
        }
    }

    /// Whether `place` answers it.
    pub(crate) const fn answers(self, place: &OnTheRoll) -> bool {
        match self {
            Self::Someone => place.has_someone(),
            Self::Everybody => place.has_everybody(),
        }
    }
}

/// Where one of the organization's orders is given: a page of its own, or the sheet of everybody's day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
pub(crate) enum Way {
    Meet,
    Collect,
    Feed,
    Strike,
    /// The hours that its members give.
    Hours,
}

impl Way {
    /// What the organization can do about a crew.
    pub(crate) const ALL: [Self; 4] = [Self::Meet, Self::Collect, Self::Feed, Self::Strike];

    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Meet => "Meet",
            Self::Collect => "Collect",
            Self::Feed => "Feed",
            Self::Strike => "Strike",
            Self::Hours => "Set their hours",
        }
    }

    /// `None` for the sheet of everybody's day.
    pub(crate) const fn page(self) -> Option<OrganizerInspector> {
        match self {
            Self::Meet => Some(OrganizerInspector::OrganizeSites),
            Self::Collect => Some(OrganizerInspector::StrikeFund),
            Self::Feed => Some(OrganizerInspector::FoodRun),
            Self::Strike => Some(OrganizerInspector::StrikeSites),
            Self::Hours => None,
        }
    }
}

/// One line of a card.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Part {
    Says(String),
    /// The name of what the rows under it are.
    Head(&'static str),
    Row {
        /// The ink that the picture draws it with.
        ink: Option<Color>,
        name: String,
        /// What a press on the name picks.
        names: Option<Names>,
        figure: String,
    },
    /// The keys to the pages where the organization gives its orders.
    Ways(Vec<Way>),
}

/// What the card holds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Card {
    pub(crate) heading: String,
    pub(crate) parts: Vec<Part>,
    /// Whether it is of something picked, which a press can let go.
    pub(crate) of_a_pick: bool,
}

/// What a card is made of.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    pub(crate) board: &'a Board,
    pub(crate) topology: &'a Topology,
    /// Every workplace that the organization has heard of. Empty outside its own live period.
    pub(crate) roll: &'a [OnTheRoll],
    /// The households of each group that are the organization's.
    pub(crate) homes: &'a BTreeMap<FinalDemandPrincipalId, OurHomes>,
    /// What the organization's hours went to.
    pub(crate) spent: &'a [(&'static str, u64)],
    /// The hours a turn that each member household gives, in a game where the organization sets them.
    pub(crate) members_give: Option<u64>,
    pub(crate) county: CountyGeoid,
}

fn hours(count: u64) -> String {
    tooltip::counted(count.into(), "hour", "hours")
}

/// The ink of a kind of tie, on the plate and on the card.
pub(crate) const fn tie_ink(kind: TieKind) -> Color {
    match kind {
        TieKind::SideBySide => theme::PRINT_MUTED,
        TieKind::Solidarity => theme::PRINT_RED,
        TieKind::Against => theme::PRINT,
        TieKind::BoughtOff | TieKind::Extraction => theme::CLASS_OWNER,
    }
}

pub(super) fn row(ink: Option<Color>, name: impl Into<String>, figure: impl Into<String>) -> Part {
    Part::Row {
        ink,
        name: name.into(),
        names: None,
        figure: figure.into(),
    }
}

/// How many more a list holds than it shows.
fn more(all: usize, shown: usize, one: &str, many: &str) -> Option<Part> {
    let left = all.checked_sub(shown).filter(|left| *left > 0)?;
    let left = u128::try_from(left).unwrap_or(u128::MAX);
    Some(Part::Says(format!(
        "And {}.",
        tooltip::counted(left, one, many)
    )))
}

/// The periods of an act at a workplace: "period 21" or "periods 21 to 22".
fn when(began: u64, periods: u64) -> String {
    let last = began.saturating_add(periods.saturating_sub(1));
    if last <= began {
        format!("period {began}")
    } else {
        format!("periods {began} to {last}")
    }
}

impl Sources<'_> {
    /// The card of what is picked or asked, or the key of the plate where nothing is.
    pub(crate) fn card(self, selection: &Selection, question: Option<Question>) -> Card {
        if let Some(question) = question {
            return self.answer(question);
        }
        let picked = match selection.thing() {
            Some(Thing::Group(home)) => selection
                .tied()
                .and_then(|ends| self.tie(ends))
                .or_else(|| self.group(*home)),
            Some(Thing::Site(id)) => {
                cli::identity_bytes(id).map(|site| self.workplace(SiteId::from_bytes(site)))
            }
            Some(Thing::Organization) => Some(self.organization()),
            None => None,
        };
        picked.unwrap_or_else(|| self.key())
    }

    fn name_of(self, home: FinalDemandPrincipalId) -> String {
        self.board.group(home).map_or_else(
            || "People from another county".to_owned(),
            |index| self.board.groups[index].name.clone(),
        )
    }

    fn place_name(self, site: SiteId) -> String {
        let hubs = self.board.hubs_at(site);
        let known = hubs.first().map(|hub| &self.board.hubs[*hub]);
        known.map_or_else(
            || "a workplace in another county".to_owned(),
            |hub| hub.name.clone(),
        )
    }

    fn group_names(self, home: FinalDemandPrincipalId) -> Option<Names> {
        self.board
            .group(home)
            .map(|_| Names::of(Thing::Group(home), self.county))
    }

    fn site_names(self, site: SiteId) -> Names {
        Names::workplace(site.as_bytes(), self.county)
    }

    /// The keys of the pages where the organization can act on a crew.
    fn ways(self) -> Option<Part> {
        (!self.roll.is_empty()).then(|| Part::Ways(Way::ALL.to_vec()))
    }

    /// What the picture is of, and the ink of each line on it.
    fn key(self) -> Card {
        let totals = self.board.totals;
        let mut parts = vec![
            row(Some(theme::HOURS_AT_WORK), "At work", hours(totals.at_work)),
            row(
                Some(theme::HOURS_AT_HOME),
                "At home, unpaid",
                hours(totals.at_home),
            ),
        ];
        if self.board.hubs.iter().any(|hub| hub.spot == Spot::Ours) {
            parts.push(row(
                Some(theme::PRINT_RED),
                "To your organization",
                hours(totals.given),
            ));
        }
        if totals.held_back > 0 {
            parts.push(row(
                Some(theme::PRINT_RED),
                "Held back by strikes",
                hours(totals.held_back),
            ));
        }
        if matches!(self.topology, Topology::Known(_)) {
            let inside = self.roll.iter().filter(|place| place.inside).count();
            parts.push(Part::Says(format!(
                "We know {inside} of its {} workplaces from the inside. Each of the others is a ring.",
                self.roll.len()
            )));
        }
        Card {
            heading: "Where the hours of Wayne County went".to_owned(),
            parts,
            of_a_pick: false,
        }
    }

    fn group(self, home: FinalDemandPrincipalId) -> Option<Card> {
        let index = self.board.group(home)?;
        let group = &self.board.groups[index];
        let given = self.board.hours_of(index);
        let to = |want: fn(Spot) -> bool| -> u64 {
            let lines = given
                .iter()
                .filter(|line| want(self.board.hubs[line.hub].spot));
            lines.map(|line| line.hours).sum()
        };
        let at_work = to(|spot| matches!(spot, Spot::Workplace(_) | Spot::Elsewhere));
        let whole = matches!(self.topology, Topology::Full(_));
        let mut parts: Vec<Part> = group
            .classes
            .iter()
            .map(|(class, count)| {
                row(
                    Some(scene::class_colour(*class)),
                    mapping::people_name(*class),
                    human_numbers::people(*count),
                )
            })
            .collect();
        let ours = self.homes.get(&home).copied().unwrap_or_default();
        parts.extend(self.who_has_a_job(home));
        parts.extend(with_us::says_of_the_movement(self.topology, group, ours));
        if !parts.is_empty() {
            parts.push(Part::Head("What they gave their hours to"));
        }
        parts.push(row(
            Some(theme::HOURS_AT_WORK),
            if whole {
                "At work"
            } else {
                "At work, where we know it"
            },
            hours(at_work),
        ));
        if let Some(at_home) = group.at_home {
            parts.push(row(
                Some(theme::HOURS_AT_HOME),
                "At home, unpaid",
                hours(at_home),
            ));
        }
        parts.push(row(
            Some(theme::PRINT_RED),
            "To your organization",
            hours(to(|spot| spot == Spot::Ours)),
        ));
        let held_back = to(|spot| matches!(spot, Spot::Strike(_)));
        if held_back > 0 {
            parts.push(row(
                Some(theme::PRINT_RED),
                "Held back by strikes",
                hours(held_back),
            ));
        }
        self.where_it_works(&mut parts, index);
        self.whom_it_is_tied_to(&mut parts, home);
        self.what_reaches(&mut parts, home);
        parts.extend(self.ways());
        Some(Card {
            heading: group.name.clone(),
            parts,
            of_a_pick: true,
        })
    }

    /// How many of a group have a job. A group keeps the name it had as the game opened, so one that began with nobody
    /// paid says that whoever works there now was hired since. The full view reads it in the books.
    fn who_has_a_job(self, home: FinalDemandPrincipalId) -> Vec<Part> {
        let Topology::Full(full) = self.topology else {
            return Vec::new();
        };
        let Some(group) = full.social.groups.iter().find(|group| group.home == home) else {
            return Vec::new();
        };
        let workers = group.workers.amount;
        let mut parts = vec![row(None, "With a job", human_numbers::people(workers))];
        let mut homes = full.day.groups.iter();
        let kind = homes.find(|group| group.principal == home);
        if workers > 0
            && kind
                .and_then(|group| group.budget)
                .is_some_and(day::began_unpaid)
        {
            parts.push(Part::Says(HIRED_SINCE.to_owned()));
        }
        parts
    }

    fn where_it_works(self, parts: &mut Vec<Part>, index: usize) {
        let given = self.board.hours_of(index);
        let places: Vec<_> = given
            .into_iter()
            .map(|line| (&self.board.hubs[line.hub], line.hours))
            .filter(|(hub, _)| matches!(hub.spot, Spot::Workplace(_) | Spot::Elsewhere))
            .collect();
        if places.is_empty() {
            return;
        }
        parts.push(Part::Head("Where they work"));
        parts.extend(places.iter().take(PLACES).map(|(hub, given)| Part::Row {
            ink: None,
            name: hub.name.clone(),
            names: hub.sites.first().map(|site| self.site_names(*site)),
            figure: hours(*given),
        }));
        parts.extend(more(places.len(), PLACES, "more place", "more places"));
    }

    fn whom_it_is_tied_to(self, parts: &mut Vec<Part>, home: FinalDemandPrincipalId) {
        // Whoever lives off another's work also works beside them, so a pair can have two ties. The row of a pair is of the
        // first in the order of the kinds that says more than that they work side by side.
        let mut pairs: Vec<TieSeen<'_>> = Vec::new();
        for seen in self.topology.ties_of(home) {
            match pairs.iter_mut().find(|kept| kept.other == seen.other) {
                Some(kept) if kept.tie.kind == TieKind::SideBySide => *kept = seen,
                Some(_) => {}
                None => pairs.push(seen),
            }
        }
        if pairs.is_empty() {
            return;
        }
        parts.push(Part::Head("Who they're tied to"));
        parts.extend(pairs.iter().take(TIES).map(|seen| Part::Row {
            ink: Some(tie_ink(seen.tie.kind)),
            name: self.name_of(seen.other),
            names: Some(Names::tie([home, seen.other], self.county)),
            figure: Self::kind_seen(*seen).to_owned(),
        }));
        parts.extend(more(pairs.len(), TIES, "more group", "more groups"));
    }

    /// A tie's kind as this end of it says it.
    const fn kind_seen(seen: TieSeen<'_>) -> &'static str {
        match (seen.tie.kind, seen.draws) {
            (TieKind::Extraction, false) => "Live off their work",
            (kind, _) => topology::tie_name(kind),
        }
    }

    /// What pulls on a group beside its own hours: the full view reads it in the books.
    fn what_reaches(self, parts: &mut Vec<Part>, home: FinalDemandPrincipalId) {
        let Topology::Full(full) = self.topology else {
            return;
        };
        let sum = |want: fn(PullSource) -> bool| -> i128 {
            let pulls = full.social.pulls.iter();
            pulls
                .filter(|pull| pull.to == home && want(pull.from))
                .map(|pull| i128::from(pull.figure.amount))
                .sum()
        };
        // What the order pays a group past its own labor is the pay past its hours and its profit. The profit has a line of
        // its own here, so that no dollar shows twice.
        let profit = sum(|from| matches!(from, PullSource::Company(_)));
        let past_their_labor = sum(|from| from == PullSource::OrderBeyondLabour);
        let pulls = [
            (
                "Pay past their own labor",
                past_their_labor.saturating_sub(profit).max(0),
            ),
            ("Profit from companies", profit),
            ("Public money", sum(|from| from == PullSource::State)),
        ];
        if pulls.iter().all(|(_, money)| *money == 0) {
            return;
        }
        parts.push(Part::Head("What reaches them"));
        parts.extend(
            pulls
                .into_iter()
                .filter(|(_, money)| *money != 0)
                .map(|(name, money)| {
                    row(
                        Some(theme::CLASS_OWNER),
                        name,
                        human_numbers::currency_at_a_glance(money),
                    )
                }),
        );
    }

    fn tie(self, ends: [FinalDemandPrincipalId; 2]) -> Option<Card> {
        let ties = self.topology.between(ends);
        let first = ties.first()?;
        let [one, other] = ends.map(|home| self.name_of(home));
        let mut parts = Vec::new();
        for (home, name) in ends.into_iter().zip([&one, &other]) {
            parts.push(Part::Row {
                ink: None,
                name: name.clone(),
                names: self.group_names(home),
                figure: String::new(),
            });
        }
        for seen in &ties {
            Self::says_of_a_tie(&mut parts, *seen, [&one, &other]);
        }
        let acts: Vec<&SocialAct> = self
            .topology
            .acts()
            .iter()
            .filter(|act| {
                let of = |home| {
                    act.parts
                        .iter()
                        .any(|part| part.home == home && took_part(part))
                };
                ends.into_iter().all(of)
            })
            .collect();
        if first.tie.common.is_some() && !acts.is_empty() {
            parts.push(Part::Head("The hours behind it"));
            for act in acts.iter().rev().take(ACTS) {
                self.says_of_an_act(&mut parts, act, ends);
            }
            parts.extend(more(acts.len(), ACTS, "more strike", "more strikes"));
        }
        Some(Card {
            heading: Self::kind_seen(*first).to_owned(),
            parts,
            of_a_pick: true,
        })
    }

    fn says_of_a_tie(parts: &mut Vec<Part>, seen: TieSeen<'_>, [one, other]: [&str; 2]) {
        let places = workplaces(seen.tie);
        if seen.tie.kind == TieKind::Extraction {
            let (owner, worker) = if seen.draws {
                (one, other)
            } else {
                (other, one)
            };
            let drew = seen.tie.drawn.map_or_else(String::new, |drawn| {
                let sum = human_numbers::currency_at_a_glance(drawn.amount.into());
                format!(" They drew {sum} of profit from them this period.")
            });
            parts.push(Part::Says(format!(
                "{owner} own part of the companies where {} work, at {places}.{drew}",
                worker.to_lowercase()
            )));
            return;
        }
        if let Some(common) = seen.tie.common {
            parts.push(row(
                Some(tie_ink(TieKind::Solidarity)),
                "Given together",
                hours(common.together.amount),
            ));
            parts.push(row(
                Some(tie_ink(TieKind::Against)),
                "Given against each other",
                hours(common.against.amount),
            ));
            parts.push(Part::Says(
                "These are the hours of their strikes over the past year. An hour held back is together with whoever \
                 else was out, and against whoever worked through it."
                    .to_owned(),
            ));
        } else {
            parts.push(Part::Says(format!(
                "They work beside each other at {places}, and no strike of the past year had both of them in it."
            )));
        }
    }

    fn says_of_an_act(
        self,
        parts: &mut Vec<Part>,
        act: &SocialAct,
        ends: [FinalDemandPrincipalId; 2],
    ) {
        let Some(first) = act.places.first() else {
            return;
        };
        let place = self.place_name(first.place.site);
        let and = match act.places.len() {
            1 => String::new(),
            many => format!(" and {} more", many - 1),
        };
        let when = when(first.began, first.periods.amount);
        parts.push(Part::Says(format!("Strike at {place}{and}, {when}")));
        for home in ends {
            let theirs = || act.parts.iter().filter(|part| part.home == home);
            let struck: u64 = theirs().map(|part| part.hours.amount).sum();
            let helped: u64 = theirs().map(|part| part.helped.amount).sum();
            let through: u64 = theirs().map(|part| part.through.amount).sum();
            let did: Vec<String> = [
                (struck, "held back"),
                (helped, "given in help"),
                (through, "worked through it"),
            ]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, what)| format!("{} {what}", human_numbers::grouped(count.into())))
            .collect();
            parts.push(row(None, self.name_of(home), did.join(", ")));
        }
    }

    fn workplace(self, site: SiteId) -> Card {
        let hubs = self.board.hubs_at(site);
        let at = |want: fn(&Hub) -> bool| {
            hubs.iter()
                .copied()
                .find(|hub| want(&self.board.hubs[*hub]))
        };
        let place = at(|hub| matches!(hub.spot, Spot::Workplace(_)));
        let strike = at(|hub| matches!(hub.spot, Spot::Strike(_)));
        let on_the_roll = self.roll.iter().find(|row| row.site == site.as_bytes());
        let Some(place) = place else {
            return Card {
                heading: "Not on this plate".to_owned(),
                parts: vec![Part::Says(
                    "Nobody who lives in Wayne County gave an hour to that workplace in this period."
                        .to_owned(),
                )],
                of_a_pick: true,
            };
        };
        let hub = &self.board.hubs[place];
        let mut parts = Vec::new();
        let Some(given) = hub.hours else {
            parts.push(Part::Says(
                "Nobody of ours works there and we haven't looked into it, so we don't know its hours.".to_owned(),
            ));
            parts.extend(self.ways().map(|_| Part::Ways(vec![Way::Meet])));
            return Card {
                heading: hub.name.clone(),
                parts,
                of_a_pick: true,
            };
        };
        parts.push(row(Some(theme::HOURS_AT_WORK), "Given to it", hours(given)));
        if hub.held_back > 0 {
            parts.push(row(
                Some(theme::PRINT_RED),
                "Held back by a strike",
                hours(hub.held_back),
            ));
        }
        self.crew(&mut parts, "Who gives them", place);
        if let Some(strike) = strike {
            self.crew(&mut parts, "Who is out", strike);
        }
        parts.extend(self.line_between(site));
        parts.extend(on_the_roll.map(|place| Part::Says(who_is_ours(place))));
        if on_the_roll.is_some() {
            parts.extend(self.ways());
        }
        Card {
            heading: hub.name.clone(),
            parts,
            of_a_pick: true,
        }
    }

    fn crew(self, parts: &mut Vec<Part>, head: &'static str, hub: usize) {
        let crew = self.board.crew(hub);
        if crew.is_empty() {
            return;
        }
        parts.push(Part::Head(head));
        parts.extend(crew.iter().take(GROUPS).map(|line| {
            let group = &self.board.groups[line.group];
            Part::Row {
                ink: None,
                name: group.name.clone(),
                names: self.group_names(group.home),
                figure: hours(line.hours),
            }
        }));
        parts.extend(more(crew.len(), GROUPS, "more group", "more groups"));
    }

    /// Who at a workplace gains from the order and who doesn't, where it has both.
    fn line_between(self, site: SiteId) -> Option<Part> {
        let tie = self.topology.ties().iter().find(|tie| {
            let at = |end: &TieEnd| matches!(end, TieEnd::Crew { site: at, side: CrewSide::Gains } if *at == site);
            tie.kind == TieKind::BoughtOff && tie.ends.iter().any(at)
        })?;
        let [gain, missed] = tie
            .people
            .map(|figure| figure.map_or(0, |figure| figure.amount));
        Some(Part::Says(format!(
            "Bought off: an hour's pay buys {} there more than an hour of other people's work, and {} no more than they give.",
            human_numbers::people(gain),
            human_numbers::people(missed)
        )))
    }

    fn organization(self) -> Card {
        let ours = self
            .board
            .hubs
            .iter()
            .position(|hub| hub.spot == Spot::Ours);
        let totals = self.board.totals;
        let mut parts = vec![
            row(Some(theme::PRINT_RED), "Given to it", hours(totals.given)),
            row(
                Some(theme::HOURS_AT_WORK),
                "The county's hours at work",
                hours(totals.at_work),
            ),
        ];
        if let Topology::Full(full) = self.topology {
            parts.extend(full.social.movement.map(|movement| {
                row(
                    Some(theme::PRINT),
                    "The police's hours against it",
                    hours(movement.against.amount),
                )
            }));
        }
        if let Some(ours) = ours {
            self.crew(&mut parts, "Who gives them", ours);
        }
        if !self.spent.is_empty() {
            parts.push(Part::Head("What your organizers did"));
            let spent = self.spent.iter().take(GROUPS);
            parts.extend(spent.map(|(act, count)| row(None, *act, hours(*count))));
        }
        parts.extend(self.ways());
        if let Some(give) = self.members_give {
            parts.push(Part::Head("What you ask of your members"));
            parts.push(row(None, "Each member household, a turn", hours(give)));
            parts.push(Part::Ways(vec![Way::Hours]));
        }
        Card {
            heading: "Your organization".to_owned(),
            parts,
            of_a_pick: true,
        }
    }

    fn answer(self, question: Question) -> Card {
        let lit: Vec<&OnTheRoll> = self
            .roll
            .iter()
            .filter(|place| question.answers(place))
            .collect();
        let mut parts = Vec::new();
        if self.roll.is_empty() {
            parts.push(Part::Says(
                "Only our own books tell that, and we read them for the live period alone."
                    .to_owned(),
            ));
        } else if lit.is_empty() {
            parts.push(Part::Says("Nowhere yet.".to_owned()));
        }
        parts.extend(lit.iter().map(|place| Part::Row {
            ink: None,
            name: place.name.clone(),
            names: Some(self.site_names(SiteId::from_bytes(place.site))),
            figure: match question {
                Question::Someone => tooltip::counted(place.with_us, "household", "households"),
                Question::Everybody => place.everybody_at.map_or_else(String::new, |steps| {
                    format!("for {}", organizer::asked_percent(steps))
                }),
            },
        }));
        if question == Question::Everybody && !self.roll.is_empty() {
            parts.push(Part::Says(
                "One of ours can start a walkout, but only everybody can close a workplace. This is what the forecast says of \
                 each place where we have someone."
                    .to_owned(),
            ));
        }
        Card {
            heading: question.words().to_owned(),
            parts,
            of_a_pick: true,
        }
    }
}

/// Whether a group did anything in an act: struck, helped or worked through it.
const fn took_part(part: &ActPart) -> bool {
    part.hours.amount > 0 || part.helped.amount > 0 || part.through.amount > 0
}

/// The workplaces a tie runs through, counted.
fn workplaces(tie: &SocialTie) -> String {
    let places: BTreeSet<SiteId> = tie.through.iter().map(|crew| crew.place.site).collect();
    let count = u128::try_from(places.len()).unwrap_or(u128::MAX);
    tooltip::counted(count, "workplace", "workplaces")
}

/// Who of ours is at a workplace, and what it would take for everybody to walk out.
fn who_is_ours(place: &OnTheRoll) -> String {
    let ours = match place.with_us {
        0 if place.inside => "We've looked into it, and nobody there is with us yet.".to_owned(),
        0 => return "Nobody there is with us, and we haven't looked into it.".to_owned(),
        households => format!(
            "{} there with us.",
            tooltip::counted(households, "household is", "households are")
        ),
    };
    let everybody = place.everybody_at.map_or_else(
        || " No raise we may ask brings everybody out.".to_owned(),
        |steps| {
            format!(
                " Everybody would walk out for {}.",
                organizer::asked_percent(steps)
            )
        },
    );
    if place.has_someone() {
        ours + &everybody
    } else {
        ours
    }
}

/// The identity that the selection knows a workplace by.
pub(crate) fn site_id(site: SiteId) -> String {
    dossier::hex_bytes(site.as_bytes())
}

/// Lets go of what the card is of.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LetGo;

/// Lays `card` at the upper left of the plate. Answers the room that it may grow into, and the card.
pub(super) fn lay(
    commands: &mut Commands,
    root: Entity,
    card: &Card,
    theme: Theme,
    fonts: &InterfaceFonts,
) -> [Entity; 2] {
    let mut frame = lay_out::headed(
        lay_out::wide(lay_out::file(0.0), CARD_WIDTH + 2.0 * CARD_PADDING),
        CARD_CORNER,
    );
    frame.bottom = px(CARD_CLEARS);
    let frame = commands
        .spawn((frame, Pickable::IGNORE, ChildOf(root)))
        .id();
    let mut place = lay_out::file(SPACE_2);
    place.padding = UiRect::all(px(CARD_PADDING));
    place.max_height = percent(100);
    place.overflow = Overflow::scroll_y();
    let sheet = commands
        .spawn((
            place,
            ScrollPosition::default(),
            themed::background(&theme, ColorToken::Paper),
            ChildOf(frame),
        ))
        .id();
    let mut print = Print {
        commands,
        theme,
        fonts,
    };
    // A card with more than it has room for scrolls. Its heading keeps its height.
    let mut heading = lay_out::spread(SPACE_8);
    heading.flex_shrink = 0.0;
    let head = print.place(sheet, heading);
    print.words(
        head,
        TypeStyle::CardHeading,
        ColorToken::Print,
        &card.heading,
    );
    if card.of_a_pick {
        let close = print.words(head, TypeStyle::Caption, ColorToken::Print, "Close");
        print
            .commands
            .entity(close)
            .insert((LetGo, link::link(ColorToken::Print, ColorToken::PrintRed)))
            .observe(let_go);
    }
    for part in &card.parts {
        print.part(sheet, part);
    }
    [frame, sheet]
}

/// Prints the parts of a card.
struct Print<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    theme: Theme,
    fonts: &'a InterfaceFonts,
}

impl Print<'_, '_, '_> {
    fn place(&mut self, under: Entity, node: Node) -> Entity {
        self.commands.spawn((node, ChildOf(under))).id()
    }

    fn words(&mut self, under: Entity, style: TypeStyle, ink: ColorToken, words: &str) -> Entity {
        self.commands
            .spawn((
                text::text(&self.theme, self.fonts, style, ink, words),
                ChildOf(under),
            ))
            .id()
    }

    fn part(&mut self, sheet: Entity, part: &Part) {
        match part {
            Part::Says(words) => {
                self.words(sheet, TypeStyle::Caption, ColorToken::PrintMuted, words);
            }
            Part::Head(words) => {
                self.words(sheet, TypeStyle::BodySmStrong, ColorToken::PrintRed, words);
            }
            Part::Row {
                ink,
                name,
                names,
                figure,
            } => {
                let row = self.place(sheet, lay_out::rank(SPACE_8));
                if let Some(ink) = ink {
                    let swatch = lay_out::high(
                        lay_out::wide(Node::default(), labels::KEY_WIDTH),
                        labels::KEY_HEIGHT,
                    );
                    self.commands
                        .spawn((swatch, BackgroundColor(*ink), ChildOf(row)));
                }
                let room = self.place(row, lay_out::filling(lay_out::file(0.0)));
                let words = self.words(room, TypeStyle::Caption, ColorToken::Print, name);
                if let Some(names) = names {
                    self.commands
                        .entity(words)
                        .insert(named::on_paper(names.clone()));
                }
                self.words(row, TypeStyle::Caption, ColorToken::Print, figure);
            }
            Part::Ways(ways) => {
                let row = self.place(sheet, lay_out::rank(SPACE_4));
                for way in ways {
                    let key = key::key(
                        self.commands,
                        &self.theme,
                        self.fonts,
                        KeyKind::Plain,
                        way.words(),
                    );
                    self.commands
                        .entity(key)
                        .insert((*way, ChildOf(row)))
                        .observe(go);
                }
            }
        }
    }
}

/// Goes to where the order is given.
fn go(
    event: On<Activate>,
    ways: Query<&Way>,
    position: Navigation,
    mut actions: MessageWriter<OrganizerAction>,
    mut plate: MessageWriter<ClassesCommand>,
) {
    let Ok(way) = ways.get(event.entity) else {
        return;
    };
    if !position.world_takes_input() {
        return;
    }
    if let Some(page) = way.page() {
        actions.write_batch([OrganizerAction::Open, OrganizerAction::Inspect(page)]);
    } else {
        plate.write(ClassesCommand::Show(ClassesPlate::Day));
    }
}

/// Takes back the question, or lets go of what is picked one step at a time: the tie, then the thing.
fn let_go(_: On<Activate>, mut asked: ResMut<Asked>, mut selection: ResMut<Selection>) {
    if asked.0.take().is_none() && !selection.unfollow() {
        selection.let_go();
    }
}

#[cfg(test)]
#[path = "topology_card_tests.rs"]
mod tests;
