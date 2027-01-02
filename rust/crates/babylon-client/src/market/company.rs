//! What the page of one company says, with no system in it (ADR570 S8).
//!
//! Three things stand on it: what moved the price, where the company's people work, and what a call at one of those
//! workplaces would bring. The first is in the papers. The second is whole in the full view, and in the organization's
//! own view it holds the workplaces that we know from the inside (UI-09). The third is the forecast of "Where to
//! strike".

use std::cmp::Reverse;
use std::collections::BTreeMap;

use babylon_interface::theme::ColorToken;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::money_journal::{
    ShareLineKind, ShareMarketReading, ShareMoved, ShareQuote,
};
use babylon_persistence::observer_reader::ObserverEconomySnapshot;

use super::words::{self, Moved};
use crate::atlas::CountyAtlas;
use crate::class_graph::read;
use crate::dossier;
use crate::glance::{Known, Owner};
use crate::human_numbers;
use crate::observer_map3d::money_map::rail;
use crate::organizer::call_there::{AskThere, CallThere};
use crate::organizer::OurCounty;
use crate::selection::{self, Selection};

/// One of the six things that a price moves by. Together they are the whole of its change.
pub(super) struct Cause {
    pub(super) name: &'static str,
    of: fn(&ShareMoved) -> i128,
}

pub(super) const CAUSES: [Cause; 6] = [
    Cause {
        name: "What it sold",
        of: |moved| moved.sales,
    },
    Cause {
        name: "What it spent",
        of: |moved| moved.costs,
    },
    Cause {
        name: "Taxes and bad bills",
        of: |moved| moved.other,
    },
    Cause {
        name: "Its plants, sold off",
        of: |moved| moved.sold_off,
    },
    Cause {
        name: "What buyers expect",
        of: |moved| moved.hope,
    },
    Cause {
        name: "Its region",
        of: |moved| moved.region,
    },
];

impl Cause {
    /// How far it moved the price, and which part that is of the farthest of the six.
    pub(super) fn moved(&self, line: &ShareQuote) -> (i128, i128) {
        let farthest = CAUSES
            .iter()
            .map(|cause| (cause.of)(&line.moved).abs())
            .max()
            .unwrap_or(0);
        ((self.of)(&line.moved), farthest)
    }
}

/// An amount that was added or taken away: "+$1.2bn".
pub(super) fn signed(micros: i128) -> (String, ColorToken) {
    match micros.signum() {
        1 => (format!("+{}", words::dollars(micros)), ColorToken::Ink),
        -1 => (words::dollars(micros), ColorToken::CrimsonInk),
        _ => ("0".to_owned(), ColorToken::InkFaint),
    }
}

/// `part` of `whole` in percent with one decimal: "0.5%".
fn share(part: u128, whole: u128) -> Option<String> {
    let permille = (1_000 * part + whole / 2).checked_div(whole)?;
    Some(if permille == 0 && part > 0 {
        "less than 0.1%".to_owned()
    } else {
        format!(
            "{}.{}%",
            human_numbers::grouped(permille / 10),
            permille % 10
        )
    })
}

/// A workplace of the company.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Workplace {
    pub(super) site: [u8; 32],
    /// The county it stands in; `None` abroad.
    pub(super) county: Option<CountyGeoid>,
    pub(super) name: String,
    pub(super) at_work: Option<u64>,
    /// What it made in the turn, where the view may know it.
    pub(super) profit: Option<i128>,
    /// Who of ours is there, or how we know the place; empty where it is none of ours.
    pub(super) ours: String,
    /// Whether a call can be put there.
    calls: bool,
}

/// What the page reads.
#[derive(Clone, Copy)]
pub(super) struct Sources<'a> {
    pub(super) line: Option<&'a ShareQuote>,
    pub(super) owner: &'a Owner,
    /// The full view's readings; `None` in the organization's own.
    pub(super) snapshot: Option<&'a ObserverEconomySnapshot>,
    pub(super) full: bool,
    pub(super) ours: Option<OurCounty<'a>>,
    pub(super) calls: &'a [CallThere],
    pub(super) selection: &'a Selection,
    pub(super) atlas: Option<&'a CountyAtlas>,
    /// The whole market of the turn, which is in the papers.
    pub(super) market: Option<&'a ShareMarketReading>,
}

/// What an hour of work makes the owners, of one company or of many together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AnHour {
    pub(super) name: String,
    /// The company it is of, which a press opens. `None` for many together.
    pub(super) company: Option<ShareLineKind>,
    /// Whether it is the company of the page.
    pub(super) here: bool,
    /// `None` where nobody works.
    pub(super) profit: Option<i128>,
}

/// The people at work at each workplace.
fn crews(snapshot: &ObserverEconomySnapshot) -> BTreeMap<&str, u64> {
    let mut crews = BTreeMap::new();
    let production = snapshot.production.iter();
    for account in production.flat_map(|production| &production.staffing_accounts) {
        let people: u64 = account.members.iter().map(|crew| crew.employed).sum();
        *crews.entry(account.site_id.as_str()).or_default() += people;
    }
    crews
}

impl<'a> Sources<'a> {
    fn place(self, place: EconomicLocation) -> String {
        if let EconomicLocation::County(county) = place {
            return self.county(county.geoid());
        }
        let key = place.to_string();
        match self.atlas {
            Some(atlas) => rail::location(Some(&key), atlas),
            None => key,
        }
    }

    fn county(self, county: CountyGeoid) -> String {
        let drawn = self.atlas.and_then(|atlas| selection::drawn(atlas, county));
        drawn.map_or_else(
            || format!("county:{county}"),
            |county| county.name.to_owned(),
        )
    }

    /// What an hour makes the owners over the whole market, over the trade, and at each company of the trade with the
    /// most first: `room` of them in all. The company of the page always shows.
    pub(super) fn an_hour(self, room: usize) -> Vec<AnHour> {
        let (Some(line), Some(market)) = (self.line, self.market) else {
            return Vec::new();
        };
        let many = |name: String, profit| AnHour {
            name,
            company: None,
            here: false,
            profit,
        };
        let all = words::profit_an_hour_of(market.lines.iter());
        let mut rows = vec![many("The whole market".to_owned(), all)];
        let trade = words::trade(line);
        // The US-owned plants abroad have no trade, so they stand beside each other, region by region.
        let in_it = market
            .lines
            .iter()
            .filter(|other| words::trade(other) == trade);
        let mut beside: Vec<&ShareQuote> = in_it.collect();
        rows.push(many(
            trade.map_or_else(
                || "US-owned plants abroad".to_owned(),
                |trade| format!("All of {}", trade.to_lowercase()),
            ),
            words::profit_an_hour_of(beside.iter().copied()),
        ));
        beside.sort_by_key(|other| Reverse(words::profit_an_hour(other)));
        let room = room.saturating_sub(rows.len()).max(1);
        if beside.len() > room {
            let here = beside.iter().position(|other| other.kind == line.kind);
            let here = here.filter(|at| *at >= room).map(|at| beside[at]);
            beside.truncate(room);
            if let (Some(here), Some(last)) = (here, beside.last_mut()) {
                *last = here;
            }
        }
        // The row over them says already that they are the US-owned plants.
        let name = |other: &ShareQuote| match other.kind {
            ShareLineKind::PlantsAbroad(region) => rail::region_name(region).to_owned(),
            ShareLineKind::Company(_) => words::name(other),
        };
        rows.extend(beside.into_iter().map(|other| AnHour {
            name: name(other),
            company: Some(other.kind),
            here: other.kind == line.kind,
            profit: words::profit_an_hour(other),
        }));
        rows
    }

    /// The company's workplaces that the view may know: ours first, then by the people at work there.
    pub(super) fn workplaces(self) -> Vec<Workplace> {
        let Some(line) = self.line else {
            return Vec::new();
        };
        let calls = |site: &[u8; 32]| self.calls.iter().any(|call| call.site == *site);
        let mut places: Vec<Workplace> = if self.full {
            let crews = self.snapshot.map(crews).unwrap_or_default();
            let company = self.owner.company().filter(|of| of.line == line.kind);
            let plants = company.into_iter().flat_map(|company| &company.plants);
            plants
                .map(|plant| {
                    let id = dossier::hex_bytes(plant.site_id);
                    let known = self.ours.and_then(|ours| ours.workplace(&id));
                    Workplace {
                        site: plant.site_id,
                        county: match plant.place {
                            EconomicLocation::County(county) => Some(county.geoid()),
                            _ => None,
                        },
                        name: self.place(plant.place),
                        at_work: crews.get(id.as_str()).copied(),
                        profit: Some(plant.profit),
                        ours: known.map(|known| known.ours).unwrap_or_default(),
                        calls: calls(&plant.site_id),
                    }
                })
                .collect()
        } else {
            let known = self.ours.map(|ours| ours.places_of(line.kind));
            known
                .into_iter()
                .flatten()
                .map(|(site, known)| Workplace {
                    site,
                    county: Some(read::wayne()),
                    name: self.county(read::wayne()),
                    at_work: known.at_work,
                    profit: None,
                    ours: known.ours,
                    calls: calls(&site),
                })
                .collect()
        };
        places.sort_by_key(|place| {
            (
                !place.calls,
                place.ours.is_empty(),
                Reverse(place.at_work),
                place.site,
            )
        });
        places
    }

    /// The call that the page tells of: at the picked workplace, or at the first of ours that the company holds.
    pub(super) fn call(self, places: &[Workplace]) -> Option<&'a CallThere> {
        let of_company = |call: &&CallThere| places.iter().any(|place| place.site == call.site);
        let here = self.calls.iter().filter(of_company);
        let picked = |call: &&CallThere| self.selection.is_site(&dossier::hex_bytes(call.site));
        here.clone().find(picked).or_else(|| here.min_by_key(|_| 0))
    }

    /// What leads the list of workplaces: how much of it the view knows, and who owns the company.
    pub(super) fn about_the_places(self, places: &[Workplace]) -> String {
        let Some(line) = self.line else {
            return String::new();
        };
        if let ShareLineKind::PlantsAbroad(_) = line.kind {
            return "Its books are kept abroad, so nobody here lists its workplaces.".to_owned();
        }
        if !self.full {
            let known = match places.len() {
                0 => "We don't know any of its workplaces from the inside.".to_owned(),
                1 => "We know 1 of its workplaces from the inside.".to_owned(),
                many => format!("We know {many} of its workplaces from the inside."),
            };
            return format!("{known} Where the others stand and who owns it aren't in the papers.");
        }
        match self.owner.known() {
            Known::Reading => "Reading its workplaces…".to_owned(),
            Known::Refused => "Its workplaces could not be read.".to_owned(),
            Known::Not | Known::Nobody => String::new(),
            Known::Company(_) => self.owners(),
        }
    }

    /// Where the households live that own the most of it.
    fn owners(self) -> String {
        let owners = self.owner.company().map_or(&[][..], |of| &of.owners);
        let whole: u128 = owners.iter().map(|owner| owner.weight).sum();
        let most: Vec<String> = owners
            .iter()
            .take(3)
            .filter_map(|owner| {
                let part = share(owner.weight, whole)?;
                Some(format!("{} ({part})", self.place(owner.place)))
            })
            .collect();
        match most.as_slice() {
            [] => String::new(),
            [one] => format!("Its owners live in {one}."),
            [first @ .., last] => format!(
                "Its owners live in {} places, the largest parts in {} and {last}.",
                human_numbers::grouped(owners.len() as u128),
                first.join(", ")
            ),
        }
    }

    /// What we know of the place of a call, in sentences: who of ours is there, how much of the company it is, and how
    /// long its stock lasts.
    pub(super) fn facts(self, call: Option<&CallThere>) -> String {
        let Some(call) = call else {
            return if self.calls.is_empty() {
                "There's nowhere to put a call this period.".to_owned()
            } else {
                "None of our members works for it, as far as we know. A strike is called where one does.".to_owned()
            };
        };
        let part = self
            .line
            .zip(call.hours)
            .and_then(|(line, hours)| share(hours.into(), line.crew_hours.into()));
        let mut facts = call.facts.clone();
        if let Some(part) = part {
            facts.insert(
                facts.len().min(1),
                format!("It's {part} of the company's hours of work."),
            );
        }
        facts.join(" ")
    }
}

/// One of the columns that say what an ask brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AskColumn {
    Raise,
    Out,
    Costs,
    End,
}

impl AskColumn {
    pub(super) const ALL: [Self; 4] = [Self::Raise, Self::Out, Self::Costs, Self::End];

    pub(super) const fn heading(self) -> &'static str {
        match self {
            Self::Raise => "Ask for",
            Self::Out => "They're out",
            Self::Costs => "It costs the owner",
            Self::End => "So",
        }
    }

    pub(super) fn says(self, ask: AskThere) -> (String, ColorToken) {
        let turns = |count: u32| match count {
            1 => "1 period".to_owned(),
            count => format!("{count} periods"),
        };
        match self {
            Self::Raise => (ask.raise(), ColorToken::Ink),
            Self::Out if ask.turns_out == 0 => ("nobody".to_owned(), ColorToken::InkFaint),
            Self::Out => (turns(ask.turns_out), ColorToken::Ink),
            Self::Costs => (
                format!(
                    "{} of {}",
                    words::dollars(ask.cost),
                    words::dollars(ask.limit)
                ),
                ColorToken::InkMuted,
            ),
            Self::End => match ask.wins_after {
                Some(after) => (format!("we win in {}", turns(after)), ColorToken::Gold),
                None if ask.turns_out == 0 => ("no strike".to_owned(), ColorToken::InkFaint),
                None => ("the owner holds out".to_owned(), ColorToken::InkMuted),
            },
        }
    }
}

/// The figures of the head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Figure {
    AnHour,
    Hours,
    Sold,
    Made,
    Yields,
}

impl Figure {
    pub(super) const ALL: [Self; 5] = [
        Self::AnHour,
        Self::Hours,
        Self::Sold,
        Self::Made,
        Self::Yields,
    ];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::AnHour => "Profit in an hour of work",
            Self::Hours => "Hours its crews gave",
            Self::Sold => "Sold this period",
            Self::Made => "Profit this period",
            Self::Yields => "A year's profit, of the price",
        }
    }

    pub(super) fn of(self, line: &ShareQuote) -> String {
        match self {
            Self::AnHour => words::profit_an_hour(line)
                .map_or_else(|| "nobody works".to_owned(), human_numbers::money),
            Self::Hours => {
                human_numbers::hours_at_a_glance(u128::from(line.crew_hours) * 1_000_000)
            }
            Self::Sold => line.turn.map_or_else(
                || "not kept here".to_owned(),
                |turn| words::dollars(turn.sales),
            ),
            Self::Made => words::dollars(line.profit),
            Self::Yields => words::yields(words::yearly_profit(line), line.price)
                .unwrap_or_else(|| "none".to_owned()),
        }
    }
}

/// The change of the price in all, beside the percentage.
pub(super) fn change(line: &ShareQuote) -> (String, ColorToken) {
    if line.price_before.is_none() {
        return ("first price".to_owned(), ColorToken::InkFaint);
    }
    let (amount, _) = signed(line.moved.change());
    let moved = Moved::of(line);
    (format!("{amount}, {}", moved.words), moved.ink)
}

#[cfg(test)]
mod tests {
    use babylon_persistence::money_journal::{CompanyOwners, CompanyPlant};
    use babylon_persistence::runtime_session::{CompanyThere, OrganizerView, PeopleThere};
    use babylon_practice_contract::OrganizerStrikeTerms;

    use super::super::words::support;
    use super::*;
    use crate::glance::Company;
    use crate::organizer;
    use crate::organizer::call_there::Offer;

    const BREAD: ShareLineKind = ShareLineKind::Company([1; 32]);
    const HOME: [u8; 32] = [7; 32];

    fn plant(site: u8, place: &str, profit: i128) -> CompanyPlant {
        CompanyPlant {
            site_id: [site; 32],
            place: place.parse().expect("a place"),
            sales: 0,
            profit: profit * 1_000_000_000_000,
            books: 0,
            price: 0,
        }
    }

    fn owned(place: &str, weight: u128) -> CompanyOwners {
        CompanyOwners {
            place: place.parse().expect("a place"),
            weight,
            groups: 1,
        }
    }

    fn bread() -> Owner {
        Owner::of_company(Company {
            line: BREAD,
            plants: vec![
                plant(8, "county:17031", 4),
                plant(7, "county:26163", -9),
                plant(9, "foreign:canada", 1),
            ],
            owners: vec![
                owned("county:06037", 600),
                owned("county:17031", 399),
                owned("county:26163", 1),
            ],
        })
    }

    fn call() -> CallThere {
        CallThere::at_our_own(
            HOME,
            Some(500_000),
            vec!["2 households there are with us.".to_owned()],
            vec![Offer {
                steps: 4,
                available: true,
            }],
        )
    }

    /// The organization's own workplace, and whose it is.
    struct Ours {
        view: OrganizerView,
        people: Vec<PeopleThere>,
        companies: Vec<CompanyThere>,
    }

    fn ours() -> Ours {
        let workplace = OrganizerStrikeTerms {
            site_id: HOME,
            unit_id: [1; 32],
        };
        Ours {
            view: organizer::new_organization(),
            people: vec![PeopleThere {
                workplace,
                at_work: 5_736,
                left_out: 0,
                met: 0,
                came_over: 0,
            }],
            companies: vec![CompanyThere {
                workplace,
                company: [1; 32],
            }],
        }
    }

    fn told<T>(full: bool, call: Option<CallThere>, then: impl FnOnce(Sources) -> T) -> T {
        let market = support::market();
        let (owner, ours) = (bread(), ours());
        let calls: Vec<CallThere> = call.into_iter().collect();
        let nothing_read = Owner::default();
        then(Sources {
            line: market.lines.iter().find(|line| line.kind == BREAD),
            owner: if full { &owner } else { &nothing_read },
            snapshot: None,
            full,
            ours: Some(OurCounty::over(&ours.view, &ours.people, &ours.companies)),
            calls: &calls,
            selection: &Selection::default(),
            atlas: None,
            market: Some(&market),
        })
    }

    #[test]
    fn the_six_causes_are_the_whole_of_a_prices_change() {
        let market = support::market();
        for line in &market.lines {
            let sum: i128 = CAUSES.iter().map(|cause| cause.moved(line).0).sum();
            assert_eq!(sum, line.moved.change());
        }
        let bread = &market.lines[0];
        let (moved, farthest) = CAUSES[0].moved(bread);
        assert!(moved < 0 && farthest == -moved);
        assert_eq!(signed(moved).1, ColorToken::CrimsonInk);
        assert_eq!(signed(1_500_000_000).0, "+$1,500");
        assert_eq!(signed(0).0, "0");
        assert!(change(bread).0.contains("▼"));
    }

    #[test]
    fn the_full_view_lists_every_workplace_with_ours_first_and_says_who_owns_the_company() {
        told(true, Some(call()), |sources| {
            let places = sources.workplaces();
            assert_eq!(places.len(), 3);
            assert_eq!(places[0].site, HOME, "where we can put a call");
            assert_eq!(places[0].ours, "our workplace");
            assert_eq!(places[0].profit, Some(-9_000_000_000_000));
            assert_eq!(places[1].ours, "");
            assert!(places.iter().any(|place| place.county.is_none()), "abroad");
            assert_eq!(
                sources.about_the_places(&places),
                "Its owners live in 3 places, the largest parts in county:06037 (60.0%), county:17031 (39.9%) and county:26163 (0.1%)."
            );
        });
    }

    #[test]
    fn our_own_view_lists_what_we_know_from_the_inside_and_says_that_it_is_not_all() {
        told(false, None, |sources| {
            let places = sources.workplaces();
            assert_eq!(places.len(), 1);
            assert_eq!(
                (places[0].at_work, places[0].profit),
                (Some(5_736), None),
                "a workplace's books aren't in the papers"
            );
            let words = sources.about_the_places(&places);
            assert!(words.starts_with("We know 1 of its workplaces from the inside."));
            assert!(words.ends_with("aren't in the papers."));
            assert!(sources.call(&places).is_none());
            assert_eq!(
                sources.facts(None),
                "There's nowhere to put a call this period."
            );
        });
    }

    /// Three bakers and the rest of the market. What an hour makes over many companies is all of their profit over all
    /// of their hours, and not the middle of what each one makes.
    #[test]
    fn an_hour_is_set_beside_the_trade_and_the_whole_market() {
        let mut market = support::market();
        for (id, profit, hours) in [(51, 30, 1), (52, 10, 4), (53, -5, 5)] {
            let mut baker = support::quote(id, &format!("Bread · National {id}"), 100, 100);
            baker.profit = profit * 1_000_000;
            baker.crew_hours = hours;
            market.lines.push(baker);
        }
        market.lines[0].profit = 0;
        market.lines[0].crew_hours = 0;
        let owner = Owner::default();
        let hours = |room| {
            let sources = Sources {
                line: market.lines.iter().find(|line| line.kind == BREAD),
                owner: &owner,
                snapshot: None,
                full: true,
                ours: None,
                calls: &[],
                selection: &Selection::default(),
                atlas: None,
                market: Some(&market),
            };
            let rows = sources.an_hour(room);
            rows.into_iter()
                .map(|row| (row.name, row.here, row.profit))
                .collect::<Vec<_>>()
        };
        let all = hours(10);
        assert_eq!(all[0].0, "The whole market");
        let row = |name: &str, here, profit| (name.to_owned(), here, profit);
        assert_eq!(
            all[1..],
            [
                row("All of bread", false, Some(3_500_000)),
                row("Bread · National 51", false, Some(30_000_000)),
                row("Bread · National 52", false, Some(2_500_000)),
                row("Bread · National 53", false, Some(-1_000_000)),
                row("Bread · National 1", true, None),
            ]
        );
        assert_eq!(
            hours(4)[2..],
            [
                row("Bread · National 51", false, Some(30_000_000)),
                row("Bread · National 1", true, None),
            ],
            "the company of the page always shows"
        );
    }

    #[test]
    fn a_call_says_how_much_of_the_company_it_is() {
        told(true, Some(call()), |sources| {
            let places = sources.workplaces();
            let call = sources.call(&places).expect("our own workplace");
            // Half a million hours of a hundred million.
            assert_eq!(
                sources.facts(Some(call)),
                "2 households there are with us. It's 0.5% of the company's hours of work."
            );
            // Another company holds none of them.
            assert!(sources.call(&places[1..]).is_none());
        });
        assert_eq!(share(1, 1_000_000).as_deref(), Some("less than 0.1%"));
        assert_eq!(share(1, 0), None);
    }

    #[test]
    fn an_ask_says_who_is_out_what_it_costs_and_how_it_ends() {
        let ask = |turns_out, wins_after| AskThere {
            steps: 4,
            turns_out,
            cost: 3_100_000 * 1_000_000,
            limit: 30_500_000 * 1_000_000,
            wins_after,
        };
        let says = |ask: AskThere| AskColumn::ALL.map(|column| column.says(ask).0);
        assert_eq!(
            says(ask(1, None)),
            ["10%", "1 period", "$3.1m of $30.5m", "the owner holds out"]
        );
        assert_eq!(says(ask(3, Some(2)))[3], "we win in 2 periods");
        assert_eq!(
            says(ask(0, None))[1..],
            ["nobody", "$3.1m of $30.5m", "no strike"]
        );
    }
}
