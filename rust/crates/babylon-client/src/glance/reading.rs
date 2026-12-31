//! What the bar says: the name of what is picked, and one number of it from each screen.
//!
//! Every number is one the screen itself shows, out of the same reading. Where a screen has none, the words say why,
//! and no zero stands in for it. The thing nearest to the player leads: the picked plant, else the company they
//! follow, else the county they stand in, else the whole country.

use babylon_interface::theme::ColorToken;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::money_journal::{CompanyPlant, ShareLineKind, ShareQuote};
use babylon_persistence::observer_reader::{ClassNode, Everybody, ObserverEconomySnapshot};
use babylon_persistence::production_observation::{ProductionLaborCompensation, ProductionSite};
use babylon_persistence::runtime_session::AbroadPage;

use super::owner::{self, Known, Owner};
use crate::atlas::CountyAtlas;
use crate::class_graph::read::{self, ClassGraph, ClassGraphReading, ClassGraphRefusal};
use crate::classes::day;
use crate::classes::topology::{self, Board, Spot, Topology};
use crate::cli;
use crate::human_numbers;
use crate::map_economy_lens::{self, MapLens, WorkforceMetric};
use crate::market::words::{self, Moved};
use crate::market::Current;
use crate::navigation::{Perspective, Workspace};
use crate::observer_map3d::money_map::rail;
use crate::organizer::{KnownWorkplace, OurCounty};
use crate::production;
use crate::selection::{self, Selection, Thing};
use crate::turn_money::{Money, TurnMoney};

/// A screen that the bar goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    Market,
    Map,
    Production,
    Money,
    Classes,
    Day,
}

impl Stop {
    pub(super) const ALL: [Self; 6] = [
        Self::Market,
        Self::Map,
        Self::Production,
        Self::Money,
        Self::Classes,
        Self::Day,
    ];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Market => "Market",
            Self::Map => "Map",
            Self::Production => "Work",
            Self::Money => "Money",
            Self::Classes => "Topology",
            Self::Day => "The day",
        }
    }

    pub(super) const fn workspace(self) -> Workspace {
        match self {
            Self::Market => Workspace::Market,
            Self::Map => Workspace::Map,
            Self::Production => Workspace::Production,
            Self::Money => Workspace::Circulation,
            Self::Classes | Self::Day => Workspace::Classes,
        }
    }
}

/// A cell's words and their ink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Said {
    pub(super) words: String,
    pub(super) ink: ColorToken,
}

impl Said {
    pub(super) fn number(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            ink: ColorToken::Ink,
        }
    }

    /// Words in place of a number.
    pub(super) fn why(words: &str) -> Self {
        Self {
            words: words.to_owned(),
            ink: ColorToken::InkMuted,
        }
    }
}

pub(super) const NOT_KNOWN: &str = "not known to us";
/// The full view has it counted for every place but this one.
pub(super) const NOT_COUNTED: &str = "not counted here";
const READING: &str = "reading…";
const NOT_READ: &str = "not read";

/// What the bar makes its words out of: what is picked, and what the screens have read of the turn.
#[derive(Clone, Copy)]
pub(super) struct Sources<'a> {
    pub(super) selection: &'a Selection,
    pub(super) atlas: Option<&'a CountyAtlas>,
    pub(super) view: Perspective,
    /// The turn on screen.
    pub(super) period: u64,
    pub(super) snapshot: Option<&'a ObserverEconomySnapshot>,
    pub(super) market: &'a Current,
    pub(super) owner: &'a Owner,
    pub(super) money: &'a TurnMoney,
    pub(super) classes: &'a ClassGraphReading,
    /// Where the hours of the county whose classes are drawn went.
    pub(super) board: &'a Board,
    /// What the organization knows of its county's workplaces.
    pub(super) ours: Option<OurCounty<'a>>,
    /// What the country gets from each region abroad in the turn on screen.
    pub(super) abroad: Option<&'a AbroadPage>,
}

/// The county as an end of a payment.
fn place_of(county: CountyGeoid) -> Option<EconomicLocation> {
    EconomicLocation::domestic_county(county).ok()
}

/// Which of two words a sum takes by its sign, and the sum without it.
fn by_sign(micros: i128, [up, down]: [&'static str; 2]) -> (&'static str, String) {
    let which = if micros < 0 { down } else { up };
    (which, words::dollars(micros.saturating_abs()))
}

pub(super) fn counted(count: usize, [one, many]: [&str; 2]) -> String {
    let word = if count == 1 { one } else { many };
    let count = u128::try_from(count).unwrap_or(u128::MAX);
    format!("{} {word}", human_numbers::grouped(count))
}

impl<'a> Sources<'a> {
    pub(super) fn full(self) -> bool {
        self.view == Perspective::FullObserver
    }

    pub(super) fn sites(self) -> Option<&'a [ProductionSite]> {
        Some(self.snapshot?.production.as_ref()?.sites.as_slice())
    }

    /// The picked plant, where the turn's books hold it.
    pub(super) fn site(self) -> Option<&'a ProductionSite> {
        let id = self.selection.site()?;
        self.sites()?.iter().find(|site| site.id == id)
    }

    /// The picked workplace as the organization knows it, in its own view.
    fn known(self) -> Option<KnownWorkplace> {
        self.ours
            .filter(|_| !self.full())?
            .workplace(self.selection.site()?)
    }

    fn county_name(self, county: CountyGeoid) -> String {
        selection::name(self.atlas, county)
    }

    /// The company the bar tells of.
    pub(super) fn line(self) -> Option<ShareLineKind> {
        owner::line(self.owner, self.ours, self.selection)
    }

    /// The company whose page the market opens. A region where owners here hold no plants has none.
    pub(super) fn listed(self) -> Option<ShareLineKind> {
        self.line()
            .filter(|_| self.selection.region().is_none() || self.quote().is_some())
    }

    /// What the market has of that company in the turn on screen.
    fn quote(self) -> Option<&'a ShareQuote> {
        let line = self.line()?;
        let (_, market) = self.market.reading()?;
        market.lines.iter().find(|quote| quote.kind == line)
    }

    /// What the picked plant sold and made, out of its company's plants.
    fn plant(self) -> Option<&'a CompanyPlant> {
        let site = cli::identity_bytes(self.selection.site()?)?;
        let plants = &self.owner.company()?.plants;
        plants.iter().find(|plant| plant.site_id == site)
    }

    /// Why nothing is told of a company's plants, or of the company of a plant.
    fn no_plants(self) -> &'static str {
        match self.owner.known() {
            Known::Not => NOT_KNOWN,
            Known::Reading => READING,
            Known::Refused => NOT_READ,
            Known::Nobody | Known::Company(_) => "no company",
        }
    }

    /// The name of the picked group, of the two whose tie is open, of the organization or of a region.
    fn picked_on_the_picture(self) -> Option<Said> {
        let name = |home| {
            let group = self.board.groups.get(self.board.group(home)?)?;
            Some(group.name.clone())
        };
        let picked = match self.selection.thing()? {
            Thing::Site(_) => return None,
            Thing::Organization => "Your organization".to_owned(),
            Thing::Region(region) => rail::region_name(*region).to_owned(),
            Thing::Group(home) => match (name(*home), self.selection.tied()) {
                (Some(one), Some([_, other])) => {
                    let other = name(other).unwrap_or_else(|| "another group".to_owned());
                    format!("{one} and {}", other.to_lowercase())
                }
                (Some(one), None) => one,
                (None, _) => "A household group".to_owned(),
            },
        };
        Some(Said::number(picked))
    }

    /// The name of what is picked.
    pub(super) fn picked(self) -> Said {
        if let Some(said) = self.picked_on_the_picture() {
            return said;
        }
        let place = self
            .selection
            .county()
            .map(|county| self.county_name(county));
        if self.selection.site().is_some() {
            return Said::number(match (self.site(), self.known(), place) {
                (Some(site), _, _) => production::site_subject(site),
                (None, Some(known), _) => known.name,
                (None, None, Some(place)) => format!("A workplace in {place}"),
                (None, None, None) => "A workplace abroad".to_owned(),
            });
        }
        let company = self.quote().map(words::name);
        match (company, place) {
            (Some(company), Some(place)) => Said::number(format!("{company}, seen from {place}")),
            (Some(name), None) | (None, Some(name)) => Said::number(name),
            (None, None) => Said::why("Nothing: press a name"),
        }
    }

    pub(super) fn at(self, stop: Stop) -> Said {
        let region = self.selection.region();
        if let Some(said) = region.and_then(|region| self.of_the_region(region, stop)) {
            return said;
        }
        match stop {
            Stop::Market => self.market_says(),
            Stop::Map => self.map_says(),
            Stop::Production => self.production_says(),
            Stop::Money => self.money_says(),
            Stop::Classes => self.classes_say(),
            Stop::Day => self.day_says(),
        }
    }

    /// How the shares of the company moved, or those of the hundred dearest where none is picked.
    fn market_says(self) -> Said {
        let Some((_, market)) = self.market.reading().filter(|_| self.market.has_prices()) else {
            return Said::why(if self.market.is_out() {
                READING
            } else {
                "no prices yet"
            });
        };
        let (name, moved, price) = if let Some(quote) = self.quote() {
            let price = words::dollars(quote.price);
            // A picked company is named at the left. A workplace says here whose it is.
            let name = match self.selection.thing() {
                Some(Thing::Site(_)) => words::short_name(quote),
                Some(Thing::Region(_)) => "US-owned plants".to_owned(),
                _ => "shares".to_owned(),
            };
            (name, Moved::of(quote), price)
        } else if self.selection.site().is_some() {
            return Said::why(match self.owner.known() {
                Known::Not => "owner not known to us",
                _ => self.no_plants(),
            });
        } else if self.selection.region().is_some() {
            return Said::why("no US-owned plants");
        } else {
            let price = market.history.last().map_or(0, |close| close.index);
            let name = "Babylon 100".to_owned();
            (name, Moved::of_index(market), words::points(price))
        };
        // The first price has moved from none.
        if moved.words.is_empty() {
            return Said::number(format!("{name} at {price}"));
        }
        Said {
            words: format!("{name} {}", moved.words),
            ink: moved.ink,
        }
    }

    /// How many places the company stands in, or how many people work in the county.
    fn map_says(self) -> Said {
        if let Some(company) = self.owner.company() {
            let here = self
                .selection
                .county()
                .and_then(place_of)
                .is_some_and(|here| company.plants.iter().any(|plant| plant.place == here));
            let places = counted(company.plants.len(), ["place", "places"]);
            return Said::number(if here {
                format!("1 of its {places}")
            } else {
                places
            });
        }
        if self.selection.site().is_none() && self.selection.company().is_some() {
            return Said::why(self.no_plants());
        }
        if let Some(at_work) = self.known().and_then(|known| known.at_work) {
            let people = human_numbers::grouped(u128::from(at_work));
            return Said::number(format!("{people} at work there"));
        }
        match self.selection.county() {
            Some(county) => self.at_work(county),
            None => Said::why("the whole country"),
        }
    }

    /// The people who work in a county in the full view. The public statistics count those who live there and work,
    /// there or elsewhere.
    fn at_work(self, county: CountyGeoid) -> Said {
        if !self.full() {
            return self.public_total(
                |class| match class.relation {
                    relation if read::SELL_THEIR_HOURS.contains(&relation) => class.persons,
                    _ => 0,
                },
                |people| format!("{} residents at work", human_numbers::grouped(people)),
            );
        }
        let lens = MapLens::Workforce(WorkforceMetric::Employed);
        let projection = map_economy_lens::project_map_lens(self.snapshot, &lens);
        projection.county(county.as_str()).value().map_or_else(
            || self.not_counted(),
            |people| {
                let people = human_numbers::grouped(u128::from(people));
                Said::number(format!("{people} at work here"))
            },
        )
    }

    /// Why the full view, which has everything, hasn't got this.
    pub(super) fn not_counted(self) -> Said {
        Said::why(match self.snapshot {
            None => READING,
            Some(_) => NOT_COUNTED,
        })
    }

    /// The classes of the county the player looks into, or why they aren't there. One county's are read today.
    fn classes_here(self) -> Result<&'a ClassGraph, Said> {
        if self.selection.place() != read::wayne() {
            return Err(Said::why("Wayne County alone"));
        }
        self.classes.graph_at(self.period).ok_or_else(|| {
            Said::why(match self.classes.refusal() {
                None => READING,
                Some(ClassGraphRefusal::NoPeriodClosed) => "no period has closed",
                Some(ClassGraphRefusal::NotKept) => "kept for two periods",
                Some(_) => NOT_READ,
            })
        })
    }

    /// A total of the county that is in the public statistics: all the organization has of what goes on there.
    fn public_total(self, of: impl Fn(&ClassNode) -> u64, say: impl Fn(u128) -> String) -> Said {
        if self.selection.county().is_none() {
            return Said::why(NOT_KNOWN);
        }
        match self.classes_here() {
            Ok(ClassGraph::Public(graph)) if graph.withheld_classes.is_empty() => {
                Said::number(say(graph
                    .classes
                    .iter()
                    .map(|class| u128::from(of(class)))
                    .sum()))
            }
            Ok(_) => Said::why(NOT_KNOWN),
            Err(_) if self.selection.place() != read::wayne() => Said::why(NOT_KNOWN),
            Err(why) => why,
        }
    }

    /// What the plant or the company sold, or how many workplaces the county has.
    fn production_says(self) -> Said {
        if let Some(plant) = self.plant() {
            return Said::number(format!("sold {}", words::dollars(plant.sales)));
        }
        if let Some(site) = self.selection.site() {
            return self.crew(site);
        }
        if let Some(quote) = self.quote() {
            return match quote.turn {
                Some(turn) => Said::number(format!("sold {}", words::dollars(turn.sales))),
                None => Said::why("its books are abroad"),
            };
        }
        if !self.full() {
            return self.public_total(
                |class| class.hours,
                |hours| human_numbers::hours_at_a_glance(hours.saturating_mul(1_000_000)),
            );
        }
        let Some(sites) = self.sites() else {
            return self.not_counted();
        };
        let count = self.selection.county().map_or(sites.len(), |county| {
            sites
                .iter()
                .filter(|site| site.is_in_county(county.as_str()))
                .count()
        });
        Said::number(counted(count, ["workplace", "workplaces"]))
    }

    /// The people on the rolls of a workplace that no company holds. In the organization's view, who of ours is there.
    fn crew(self, site: &str) -> Said {
        if let Some(known) = self.known() {
            return Said::number(known.ours);
        }
        let production = self
            .snapshot
            .and_then(|snapshot| snapshot.production.as_ref());
        let Some(production) = production else {
            return Said::why(NOT_KNOWN);
        };
        let crews = || {
            production
                .staffing_accounts
                .iter()
                .filter(|account| account.site_id == site)
        };
        if crews().next().is_none() {
            return Said::why("no crew");
        }
        let people = crews()
            .map(|account| u128::from(account.employed))
            .sum::<u128>();
        Said::number(format!("{} at work", human_numbers::grouped(people)))
    }

    /// What an hour's work is paid at a workplace that has no books of a company. Where its people
    /// don't all have one rate it's the mean over the hours that they are on its rolls for.
    fn pay_at(self, site: &str) -> Said {
        let say = |rate| Said::number(format!("pays {} an hour", human_numbers::money(rate)));
        if !self.full() {
            let pays = self.known().and_then(|known| known.pays);
            return pays.map_or_else(|| Said::why(NOT_KNOWN), say);
        }
        let production = self
            .snapshot
            .and_then(|snapshot| snapshot.production.as_ref());
        let Some(production) = production else {
            return self.not_counted();
        };
        let crews = production
            .staffing_accounts
            .iter()
            .filter(|account| account.site_id == site)
            .flat_map(|account| &account.members);
        let (mut paid, mut hours) = (0_i128, 0_i128);
        for crew in crews {
            if let Some(ProductionLaborCompensation::Wage { hourly_micro_units }) =
                crew.compensation
            {
                let worked = i128::from(crew.next_opening_hours);
                paid = paid.saturating_add(hourly_micro_units.saturating_mul(worked));
                hours += worked;
            }
        }
        match paid.checked_div(hours) {
            Some(rate) => say(rate),
            None => Said::why("pays no wage"),
        }
    }

    /// What the plant made, what the company paid its owners, or what the county's money came to.
    fn money_says(self) -> Said {
        if let Some(plant) = self.plant() {
            let (made, profit) = by_sign(plant.profit, ["made", "lost"]);
            return Said::number(format!("{made} {profit}"));
        }
        if let Some(site) = self.selection.site() {
            return self.pay_at(site);
        }
        if let Some(turn) = self.quote().and_then(|quote| quote.turn) {
            return Said::number(format!("paid its owners {}", words::dollars(turn.paid_out)));
        }
        if !self.full() {
            return self.public_total(
                |class| class.income_micros,
                |income| {
                    let income = i128::try_from(income).unwrap_or(i128::MAX);
                    format!("{} income", words::dollars(income))
                },
            );
        }
        let money = match self.payments() {
            Ok(money) => money,
            Err(why) => return why,
        };
        let Some(county) = self.selection.county() else {
            return money.flows.all().map_or_else(
                |_| Said::why(NOT_READ),
                |all| {
                    let all = i128::try_from(all).unwrap_or(i128::MAX);
                    Said::number(format!("{} paid", words::dollars(all)))
                },
            );
        };
        let place = place_of(money.books.place_of(county).unwrap_or(county));
        let ways = money.flows.touching(&place).both_ways();
        let Some(ways) = ways.ok().and_then(|ways| ways.get(&place).copied()) else {
            return Said::why("no payments");
        };
        let sum = |amount| i128::try_from(amount).unwrap_or(i128::MAX);
        // Everybody's money, so nobody's gain: the pool on Money's own page is the money of the businesses alone.
        let (way, more) = by_sign(sum(ways.into) - sum(ways.out), ["came in", "went out"]);
        Said::number(format!("{more} more {way}"))
    }

    /// Who paid whom in the turn, or why it isn't told.
    pub(super) fn payments(self) -> Result<&'a Money, Said> {
        self.money.money().ok_or_else(|| {
            Said::why(match self.money.result() {
                Some(_) => NOT_READ,
                None => READING,
            })
        })
    }

    /// The hours of what is picked, or what two groups did to each other.
    fn hours_say(self) -> Option<Said> {
        let at_a_glance =
            |hours: u64| human_numbers::hours_at_a_glance(u128::from(hours) * 1_000_000);
        match self.selection.thing()? {
            Thing::Site(site) => {
                let site = SiteId::from_bytes(cli::identity_bytes(site)?);
                let hubs = &self.board.hubs;
                let there = hubs.iter().find(|hub| hub.spot == Spot::Workplace(site))?;
                Some(Said::number(if there.held_back > 0 {
                    format!("{} on strike", at_a_glance(there.held_back))
                } else {
                    format!("{} there", at_a_glance(there.hours?))
                }))
            }
            // Of a region the bar says who holds it.
            Thing::Region(_) => None,
            Thing::Organization => {
                let given = at_a_glance(self.board.totals.given);
                Some(Said::number(format!("{given} given to you")))
            }
            Thing::Group(home) => {
                if let Some(ends) = self.selection.tied() {
                    let tie = self.classes.topology()?.between(ends).first()?.tie.kind;
                    return Some(Said::number(topology::tie_name(tie)));
                }
                let lines = self.board.hours_of(self.board.group(*home)?);
                let at_work = lines.into_iter().filter(|line| {
                    let hub = self.board.hubs.get(line.hub);
                    hub.is_some_and(|hub| matches!(hub.spot, Spot::Workplace(_) | Spot::Elsewhere))
                });
                let at_work = at_a_glance(at_work.map(|line| line.hours).sum());
                Some(Said::number(format!("{at_work} at work")))
            }
        }
    }

    /// Everybody's hours of the turn, or why they aren't told.
    pub(super) fn everybody(self) -> Result<&'a Everybody, Said> {
        self.classes
            .topology()
            .map(Topology::everybody)
            .ok_or_else(|| {
                Said::why(match self.classes.refusal() {
                    None => READING,
                    Some(_) => NOT_READ,
                })
            })
    }

    /// What people give the world's work in a turn, and what their pay buys back of it: the picked group, else the
    /// county, else the whole country. Of a picked workplace or company, what an hour of its work gets in dollars.
    fn day_says(self) -> Said {
        let everybody = match self.everybody() {
            Ok(everybody) => everybody,
            Err(why) => return why,
        };
        if let Some(gets) = self.an_hour_gets(everybody) {
            return gets;
        }
        let day = match (self.selection.group(), self.classes.topology()) {
            (Some(home), Some(Topology::Full(read))) => {
                let mut groups = read.day.groups.iter();
                groups
                    .find(|group| group.principal == home)
                    .map(|group| group.day)
            }
            (Some(_), _) => return Said::why(NOT_KNOWN),
            (None, _) => match self.selection.county() {
                Some(county) => everybody.counties.get(&county).copied(),
                None => Everybody::sum(everybody.counties.values()).ok(),
            },
        };
        let Some((day, back)) = day.and_then(|day| Some((day, everybody.buys_back(None, &day)?)))
        else {
            return Said::why(NOT_COUNTED);
        };
        let each = |hours| day::each(hours, day.adults);
        Said::number(format!(
            "give {} h, buy back {}",
            each(day.worked()),
            each(back)
        ))
    }

    /// The dollars that an hour's work gets at the picked workplace or company, against the whole world's (ADR461). Nothing
    /// where no price pays for the work, or where the view doesn't know the workplace. A household group that is picked
    /// over a company leads.
    fn an_hour_gets(self, everybody: &Everybody) -> Option<Said> {
        if self.selection.group().is_some() {
            return None;
        }
        let prices = everybody.prices.as_ref()?;
        let work = match (self.selection.site(), self.line()) {
            (Some(site), _) => {
                let site = SiteId::from_bytes(cli::identity_bytes(site)?);
                prices.sites.get(&site)
            }
            (None, Some(ShareLineKind::Company(company))) => {
                prices.companies.get(&CompanyId::from_bytes(company))
            }
            _ => None,
        }?;
        let gets = work
            .money_micros
            .checked_mul(1_000_000)?
            .checked_div(i128::from(work.micro_hours))?;
        Some(Said::number(format!(
            "gets {} an hour, world {}",
            human_numbers::money(gets),
            human_numbers::money(everybody.an_hour_stands_for()?)
        )))
    }

    /// The hours of what is picked. Where they aren't known, imperial rent to the county whose classes are drawn: one
    /// county's are today.
    fn classes_say(self) -> Said {
        let graph = match self.classes_here() {
            Ok(graph) => graph,
            Err(why) => return why,
        };
        if let Some(hours) = self.hours_say() {
            return hours;
        }
        graph.wage_workers().map_or_else(
            || Said::why(NOT_KNOWN),
            |wages| {
                let rent = human_numbers::hours_at_a_glance(u128::from(wages.rent));
                // The other cells tell of the whole country then, and this one is of the county that is drawn.
                let whose = match self.selection.county() {
                    Some(_) => "",
                    None => " in Wayne",
                };
                Said::number(format!("Φ {rent}{whose}"))
            },
        )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use babylon_persistence::observer_reader::{
        ClassOrientation, ClassRelation, ObserverVisibility, Prices, PublicClassGraph,
    };
    use babylon_persistence::runtime_session::{CompanyThere, OrganizerView, PeopleThere};
    use babylon_practice_contract::{
        OrganizerCountyWorkplace, OrganizerPayCut, OrganizerPayCuts, OrganizerStrikeTerms,
    };
    use babylon_tick::value_price::LabourAndMoney;

    use super::super::owner::{Asked, Company};
    use super::*;
    use crate::circulation::support as payments;
    use crate::class_graph::read::{ClassGraphKey, CountyRead};
    use crate::classes::topology::tests as hours;
    use crate::market::support as prices;
    use crate::organizer;
    use crate::selection::support as counties;
    use crate::turn_money::Refusal;
    use crate::turn_on_screen::TurnOnScreen;

    const PERIOD: u64 = 3;
    const PLANT: [u8; 32] = [7; 32];
    const BREAD: ShareLineKind = ShareLineKind::Company([1; 32]);

    /// Everything the screens have read of a turn.
    pub(in super::super) struct Turn {
        pub(in super::super) selection: Selection,
        view: Perspective,
        pub(in super::super) snapshot: ObserverEconomySnapshot,
        market: Current,
        owner: Owner,
        pub(in super::super) money: TurnMoney,
        classes: ClassGraphReading,
        board: Board,
        /// The organization, and the people at each workplace of its county.
        ours: Option<(OrganizerView, Vec<PeopleThere>)>,
        /// Whose the workplaces are that the organization knows from the inside.
        companies: Vec<CompanyThere>,
        pub(in super::super) abroad: Option<AbroadPage>,
    }

    fn class(relation: ClassRelation, given: u64, worth: u64, rent: u64) -> ClassNode {
        const MILLION_HOURS: u64 = 1_000_000 * 1_000_000;
        ClassNode {
            relation,
            households: 2,
            persons: 600_000,
            hours: given * 1_000_000,
            income_micros: worth * 1_000_000 * 20_000_000,
            hours_commanded_micros: worth * MILLION_HOURS,
            hours_given_micros: Some(given * MILLION_HOURS),
            imperial_rent_micros: Some(rent * MILLION_HOURS),
            survival: None,
            banded: None,
            orientation: ClassOrientation::default(),
        }
    }

    fn wayne() -> ClassGraph {
        ClassGraph::Public(PublicClassGraph {
            county: read::wayne(),
            households: 4,
            classes: vec![
                class(ClassRelation::Proletariat, 10, 7, 0),
                class(ClassRelation::LabourAristocracy, 180, 400, 220),
                // Out of work: counted among the people of the county, and never at work.
                class(ClassRelation::LabourReserve, 0, 0, 0),
            ],
            withheld_classes: Vec::new(),
            workforces: Vec::new(),
            withheld_groups: 0,
            owners: None,
            withheld_owners: 0,
            links: Vec::new(),
        })
    }

    fn key() -> ClassGraphKey {
        ClassGraphKey {
            turn: TurnOnScreen::at(PERIOD),
            county: read::wayne(),
            inside: BTreeSet::new(),
        }
    }

    fn plant(site_id: [u8; 32], place: &str, profit: i128) -> CompanyPlant {
        let billion = payments::BILLION.cast_signed();
        CompanyPlant {
            site_id,
            place: payments::place(place),
            sales: 2 * billion,
            profit: profit * billion / 10,
            books: 0,
            price: 0,
        }
    }

    fn bread() -> Company {
        Company {
            line: BREAD,
            plants: vec![
                plant(PLANT, "county:26163", -9),
                plant([8; 32], "county:17031", 4),
            ],
            owners: Vec::new(),
        }
    }

    impl Turn {
        pub(in super::super) fn full() -> Self {
            let mut production = crate::production_freight::tests::fixture();
            production.sites[0].id = "07".repeat(32);
            production.sites[0].name = "Steel mill, Wayne County".to_owned();
            production.sites[3].location = payments::place("county:17031");
            Self {
                selection: Selection::default(),
                view: Perspective::FullObserver,
                snapshot: ObserverEconomySnapshot {
                    campaign_id: String::new(),
                    resolve_tick: PERIOD,
                    foundation_digest: String::new(),
                    nominal_world_hash: None,
                    tick_content_hash: None,
                    envelope_digest: None,
                    visibility: ObserverVisibility::FullObserver,
                    counties: Vec::new(),
                    production: Some(production),
                },
                market: Current::already_read(prices::market()),
                owner: Owner::default(),
                money: TurnMoney::read(None, Ok(payments::money())),
                classes: ClassGraphReading::of(key(), Ok(wayne())),
                board: Board::default(),
                ours: None,
                companies: Vec::new(),
                abroad: None,
            }
        }

        /// The turn as the organization knows it.
        pub(in super::super) fn known() -> Self {
            let mut turn = Self::full();
            turn.view = Perspective::PlayerKnowledge;
            turn.snapshot.production = None;
            turn.snapshot.visibility = ObserverVisibility::KnownPreview;
            turn.money = TurnMoney::read(None, Err(Refusal::Withheld));
            turn
        }

        pub(in super::super) fn sources(&self) -> Sources<'_> {
            Sources {
                selection: &self.selection,
                atlas: None,
                view: self.view,
                period: PERIOD,
                snapshot: Some(&self.snapshot),
                market: &self.market,
                owner: &self.owner,
                money: &self.money,
                classes: &self.classes,
                board: &self.board,
                ours: self
                    .ours
                    .as_ref()
                    .map(|(view, people)| OurCounty::over(view, people, &self.companies)),
                abroad: self.abroad.as_ref(),
            }
        }

        /// The same turn, where everybody spent their hours as `topology` has them.
        pub(in super::super) fn with_hours(mut self, topology: Topology) -> Self {
            self.classes = ClassGraphReading::of(
                key(),
                Ok(CountyRead {
                    graph: wayne(),
                    topology: Some(topology),
                }),
            );
            self
        }

        fn says(&self) -> [String; 6] {
            let sources = self.sources();
            let [market, map, production, money, classes, _] =
                Stop::ALL.map(|stop| sources.at(stop).words);
            [
                sources.picked().words,
                market,
                map,
                production,
                money,
                classes,
            ]
        }
    }

    #[test]
    fn with_nothing_picked_the_bar_tells_of_the_whole_country() {
        assert_eq!(
            Turn::full().says(),
            [
                "Nothing: press a name",
                "Babylon 100 ▼ 3.4%",
                "the whole country",
                "4 workplaces",
                "$37bn paid",
                "Φ 220 million hours in Wayne",
            ]
        );
    }

    #[test]
    fn a_company_is_told_by_its_price_its_places_and_its_books() {
        let mut turn = Turn::full();
        turn.selection.pick_company(Some(BREAD));
        turn.owner = Owner::read(Asked::Company(BREAD), Ok(Some(bread())));
        assert_eq!(
            turn.says()[..5],
            [
                "Bread · National 1",
                "shares ▼ 25.0%",
                "2 places",
                "sold $7bn",
                "paid its owners $200m",
            ]
        );
        turn.selection.stand_in(Some(counties::county("17031")));
        let says = turn.says();
        assert_eq!(says[2], "1 of its 2 places", "one of its plants is there");
        assert_eq!(says[5], "Wayne County alone");
    }

    #[test]
    fn a_first_price_has_moved_from_none_and_is_told_whole() {
        let mut turn = Turn::full();
        let mut market = prices::market();
        market.history.truncate(1);
        market.lines[0].price_before = None;
        turn.market = Current::already_read(market);
        assert_eq!(turn.says()[1], "Babylon 100 at 10,000");
        turn.selection.pick_company(Some(BREAD));
        assert_eq!(turn.says()[1], "shares at $300bn");
    }

    #[test]
    fn a_plant_is_told_by_its_own_books_and_its_owners_price() {
        let mut turn = Turn::full();
        // The player follows another company, and the plant leads.
        turn.selection
            .pick_company(Some(ShareLineKind::Company([2; 32])));
        turn.selection.stand_in(Some(read::wayne()));
        turn.selection.pick_here(&"07".repeat(32));
        turn.owner = Owner::read(Asked::Plant(PLANT), Ok(Some(bread())));
        assert_eq!(turn.sources().line(), Some(BREAD));
        assert_eq!(
            turn.says(),
            [
                "Steel mill, Wayne County · Manufacturing",
                "Bread · National 1 ▼ 25.0%",
                "1 of its 2 places",
                "sold $2bn",
                "lost $900m",
                "Φ 220 million hours",
            ]
        );
    }

    #[test]
    fn a_workplace_that_no_company_holds_shows_its_crew_and_its_countys_money() {
        let mut turn = Turn::full();
        turn.selection.stand_in(Some(read::wayne()));
        turn.selection.pick_here(&"07".repeat(32));
        turn.owner = Owner::read(Asked::Plant(PLANT), Ok(None));
        assert_eq!(
            turn.says()[1..5],
            ["no company", NOT_COUNTED, "no crew", "pays no wage"].map(str::to_owned)
        );
    }

    #[test]
    fn a_county_is_told_by_its_work_and_by_the_books_that_hold_it() {
        let mut turn = Turn::full();
        turn.selection.stand_in(Some(read::wayne()));
        assert_eq!(
            turn.says()[3..5],
            ["3 workplaces", "$3bn more came in"].map(str::to_owned)
        );
        // Macomb shares Wayne's books.
        turn.selection.stand_in(Some(counties::macomb()));
        assert_eq!(turn.says()[4], "$3bn more came in");
        turn.selection.stand_in(Some(counties::washtenaw()));
        assert_eq!(turn.says()[4], "no payments");
    }

    #[test]
    fn the_organization_reads_the_papers_and_nothing_of_a_companys_plants() {
        let mut turn = Turn::known();
        turn.selection.pick_company(Some(BREAD));
        assert_eq!(
            turn.says()[1..5],
            [
                "shares ▼ 25.0%",
                NOT_KNOWN,
                "sold $7bn",
                "paid its owners $200m"
            ]
            .map(str::to_owned)
        );
        turn.selection.stand_in(Some(read::wayne()));
        assert_eq!(
            turn.says()[2],
            NOT_KNOWN,
            "the company leads, and not the county it is seen from"
        );
        turn.selection.pick_company(None);
        assert_eq!(
            turn.says()[2..],
            [
                "1,200,000 residents at work",
                "190 million hours",
                "$8.1bn income",
                "Φ 220 million hours"
            ],
            "the county's totals are in the public statistics"
        );
        turn.selection.pick_here(&"07".repeat(32));
        let says = turn.says();
        assert_eq!(says[0], "A workplace in County 26163");
        assert_eq!(
            says[1..4],
            [
                "owner not known to us",
                "1,200,000 residents at work",
                NOT_KNOWN
            ]
            .map(str::to_owned)
        );
        // Of another county, and of the whole country, the organization has no totals.
        for elsewhere in [Some(counties::macomb()), None] {
            turn.selection.stand_in(elsewhere);
            assert_eq!(turn.says()[3..5], [NOT_KNOWN; 2].map(str::to_owned));
        }
    }

    #[test]
    fn a_workplace_that_the_organization_may_organize_at_is_told_as_it_knows_it() {
        let workplace = OrganizerStrikeTerms {
            site_id: PLANT,
            unit_id: [1; 32],
        };
        let mut view = organizer::new_organization();
        view.county_workplaces = vec![OrganizerCountyWorkplace {
            workplace,
            label: "Wayne County: Steel (private)".to_owned(),
        }];
        let people = vec![PeopleThere {
            workplace,
            at_work: 4_100,
            left_out: 0,
            met: 0,
            came_over: 0,
        }];
        let mut turn = Turn::known();
        turn.ours = Some((view, people));
        // The player follows a company, which is not told as the owner of the workplace.
        turn.selection.pick_company(Some(BREAD));
        turn.selection.stand_in(Some(read::wayne()));
        turn.selection.pick_here(&"07".repeat(32));
        assert_eq!(
            turn.says()[..5],
            [
                "Wayne County: Steel (private)",
                "owner not known to us",
                "4,100 at work there",
                "not looked into yet",
                NOT_KNOWN,
            ]
        );
        // A cut in pay is in the papers.
        let (view, _) = turn.ours.as_mut().expect("the organization");
        view.pay_cuts = Some(OrganizerPayCuts {
            county: vec![OrganizerPayCut {
                workplace,
                workers: 4_100,
                old_rate_micros_per_hour: 30_000_000,
                new_rate_micros_per_hour: 28_500_000,
                opening_rate_micros_per_hour: 30_000_000,
            }],
            ..OrganizerPayCuts::default()
        });
        assert_eq!(turn.says()[4], "pays $28.50 an hour");
        // Once a member works there or we've looked into it, we know whose it is.
        turn.companies = vec![CompanyThere {
            workplace,
            company: [1; 32],
        }];
        assert_eq!(turn.says()[1], "Bread · National 1 ▼ 25.0%");
        turn.selection.pick_here(&"08".repeat(32));
        assert_eq!(turn.says()[1], "owner not known to us");
        // Another workplace stays unnamed, and the full view tells the plant's own books.
        turn.selection.pick_here(&"08".repeat(32));
        assert_eq!(turn.says()[0], "A workplace in County 26163");
        turn.view = Perspective::FullObserver;
        turn.selection.pick_here(&"07".repeat(32));
        assert_eq!(turn.says()[0], "A workplace in County 26163");
    }

    /// The bar names what is picked on the topology, and its last cell reads the hours of it.
    #[test]
    fn a_group_a_tie_and_the_organization_are_told_by_their_hours() {
        let mut turn = Turn::full();
        turn.classes = ClassGraphReading::of(
            key(),
            Ok(CountyRead {
                graph: wayne(),
                topology: Some(Topology::Full(Box::new(hours::whole()))),
            }),
        );
        turn.board = hours::full_board();
        let mut says = |change: &dyn Fn(&mut Selection)| {
            change(&mut turn.selection);
            let [picked, .., classes] = turn.says();
            [picked, classes]
        };
        let group = |home: u8| Thing::Group(hours::home(home));
        assert_eq!(
            says(&|selection| selection.pick(group(hours::LOWER), Some(read::wayne()))),
            ["The lower-paid half", "950 hours at work"]
        );
        assert_eq!(
            says(&|selection| selection.follow(hours::home(hours::BETTER))),
            ["The lower-paid half and better", "Against each other"]
        );
        assert_eq!(
            says(&|selection| selection.pick(Thing::Organization, None)),
            ["Your organization", "5 hours given to you"]
        );
        let food = Thing::Site(format!("{:02x}", hours::FOOD).repeat(32));
        assert_eq!(
            says(&|selection| selection.pick(food.clone(), Some(read::wayne())))[1],
            "70 hours on strike"
        );
        let power = Thing::Site(format!("{:02x}", hours::POWER).repeat(32));
        assert_eq!(
            says(&|selection| selection.pick(power.clone(), Some(read::wayne())))[1],
            "400 hours there"
        );
    }

    /// Value against price in one line: what an hour gets there, against the whole world's. Where no price pays for the
    /// work, the cell tells the county's day.
    #[test]
    fn a_picked_workplace_or_company_says_what_an_hour_of_its_work_gets() {
        let mut whole = hours::whole();
        let work = |hours: u64, dollars: i128| LabourAndMoney {
            micro_hours: hours * 1_000_000,
            money_micros: dollars * 1_000_000,
        };
        let everybody = std::mem::take(&mut whole.day.everybody);
        let at_home: u64 = everybody
            .counties
            .values()
            .chain(everybody.abroad.values())
            .map(|day| day.at_home)
            .sum();
        // An hour of the world's work stands for three dollars.
        let everything = work(1_000, 3 * (1_000 + i128::from(at_home)));
        whole.day.everybody = everybody.with_prices(Some(Prices {
            places: BTreeMap::from([(
                EconomicLocation::domestic_county(read::wayne()).expect("Wayne"),
                everything,
            )]),
            companies: BTreeMap::from([(CompanyId::from_bytes([1; 32]), work(10, 380))]),
            sites: BTreeMap::from([(SiteId::from_bytes([hours::FOOD; 32]), work(20, 25))]),
            ..Prices::default()
        }));
        let mut turn = Turn::full();
        turn.classes = ClassGraphReading::of(
            key(),
            Ok(CountyRead {
                graph: wayne(),
                topology: Some(Topology::Full(Box::new(whole))),
            }),
        );
        let site = |id: u8| Thing::Site(format!("{id:02x}").repeat(32));
        let day = |turn: &Turn| turn.sources().at(Stop::Day).words;
        turn.selection.pick(site(hours::FOOD), Some(read::wayne()));
        assert_eq!(day(&turn), "gets $1.25 an hour, world $3.00");
        turn.selection.pick(site(hours::POWER), Some(read::wayne()));
        assert!(day(&turn).starts_with("give "), "{}", day(&turn));
        turn.selection.let_go();
        turn.selection.pick_company(Some(BREAD));
        turn.owner = Owner::read(Asked::Company(BREAD), Ok(Some(bread())));
        assert_eq!(day(&turn), "gets $38.00 an hour, world $3.00");
        // A group that is picked over the company leads, and its day is told.
        let group = Thing::Group(hours::home(hours::LOWER));
        turn.selection.pick(group, Some(read::wayne()));
        assert!(day(&turn).starts_with("give "), "{}", day(&turn));
    }

    #[test]
    fn what_has_not_been_read_shows_no_number() {
        let mut turn = Turn::full();
        turn.market = Current::default();
        turn.money = TurnMoney::default();
        turn.classes = ClassGraphReading::default();
        turn.selection.stand_in(Some(read::wayne()));
        let unread = Sources {
            snapshot: None,
            ..turn.sources()
        };
        let being_read = Current::being_read();
        let out = Sources {
            market: &being_read,
            ..unread
        };
        assert_eq!(out.at(Stop::Market).words, READING);
        assert_eq!(
            Stop::ALL.map(|stop| unread.at(stop).words),
            ["no prices yet", READING, READING, READING, READING, READING,].map(str::to_owned)
        );
        for (refusal, words) in [
            (ClassGraphRefusal::NotKept, "kept for two periods"),
            (ClassGraphRefusal::NoPeriodClosed, "no period has closed"),
            (ClassGraphRefusal::SourceChanged, NOT_READ),
        ] {
            turn.classes = ClassGraphReading::of::<ClassGraph>(key(), Err(refusal));
            assert_eq!(turn.says()[5], words);
        }
        turn.money = TurnMoney::read(None, Err(Refusal::NoPeriodClosed));
        assert_eq!(turn.says()[4], NOT_READ);
        for stop in Stop::ALL {
            let said = turn.sources().at(stop);
            let number = said.words.chars().any(|letter| letter.is_ascii_digit());
            assert_eq!(said.ink == ColorToken::InkMuted, !number, "{said:?}");
        }
    }
}
