//! Homes, landlords and rent, through the real tick and the shipped rules (ADR430).
//!
//! One group of 100 households owns 44 homes and rents 56 at one dollar a period: 36 from a property company and
//! 20 from an owner who lets their own. Each test plays whole periods as a campaign plays them: `homes.bsl`
//! decides, the close collects the rent, the homes step moves the law along, and the organization's order of one
//! period is done as the next one's rent falls due.

use crate::organizer_aid_fixture as fixture;
use crate::support::{self as country, Additions, Session, SCOPE};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_circuit_worlds::{Household, Kind, Place as At, Workplace};
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::{CashTransferPurpose, MoneyTransferPurpose};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerConfig, OrganizerCountyLandlord, OrganizerRentStrikeEnd,
};
use babylon_tick::homes;
use babylon_tick::material_world;
use std::fmt::Write as _;

const RULES: &str = include_str!("../../../../../content/scenarios/national/homes.bsl");
const FIELDS: &str =
    include_str!("../../../../../content/scenarios/national/structure-homes-fields.bscn");
const DOLLAR: i128 = 1_000_000;
/// The rent of a home a period, in dollars.
const RENT: i128 = 1;
/// What the company keeps in hand before its owners take the rest, in dollars.
const RESERVE: i128 = 5;
/// The workplace of the tenants: twelve people at $100 a period each.
const PLANT: Workplace = Workplace {
    place: At::A,
    kind: Kind::Utility,
};
const TENANTS: Household = Household::Workers(PLANT);
const OWNERS: Household = Household::Owner(At::A);
/// The property company and the owner who lets their own homes.
const COMPANY: &str = "tower";
const OWNER: &str = "terrace";

/// What losing a home does afterwards, in the order of [`homes::AFTER_COUNTS`]: a record that lasts seven years,
/// tenants who never move by themselves, no shelter, and members who take someone in for two hours a period.
const AFTER: [u64; 5] = [91, 0, 0, 0, 2];

/// What a test sets apart from the usual place.
struct Place {
    /// The people of the retail workplace who look for work, beside the four who have it.
    looking: u64,
    /// What the company owes its lender a period, in dollars.
    mortgage: i128,
    court_periods: u64,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            looking: 0,
            mortgage: 0,
            court_periods: 2,
        }
    }
}

fn identity(landlord: &str) -> u64 {
    homes::landlord_actor(&country::node(landlord)).expect("a landlord's identity")
}

/// The place's landlords, its tenancies and its court.
fn elements(place: &Place) -> String {
    let landlord = |name: &str, company: u8, let_homes: u64, mortgage: i128, reserve: i128| {
        let mut row = format!("(node {name} NodeType/LANDLORD ({} 0)", homes::STRIKE_END);
        for field in homes::LANDLORD_COUNTS {
            let value = match field {
                "landlord/county-fips" => 26_163,
                "landlord/company" => u64::from(company),
                "landlord/homes" | "landlord/let" => let_homes,
                _ => 0,
            };
            write!(row, " ({field} {value})").expect("a string takes text");
        }
        for field in homes::LANDLORD_MONEY {
            let value = match field {
                "landlord/asking-rent" | "landlord/sitting-rent" => RENT,
                "landlord/mortgage-due" => mortgage,
                "landlord/reserve" => reserve,
                _ => 0,
            };
            write!(row, " ({field} {value}$)").expect("a string takes text");
        }
        row + ")\n"
    };
    let tenancy = |name: &str, let_homes: u64| {
        let mut row = format!(
            "(hyperedge tenancy-{name} HyperedgeType/TENANCY (members (member NodeType/LANDLORD {name})
             (member NodeType/HOUSEHOLD {}",
            country::household_name(TENANTS)
        );
        for field in homes::TENANCY_COUNTS {
            let value = if field == "tenancy/homes" {
                let_homes
            } else {
                0
            };
            write!(row, " ({field} {value})").expect("a string takes text");
        }
        for field in homes::TENANCY_MONEY {
            write!(row, " ({field} 0$)").expect("a string takes text");
        }
        format!(
            "{row}))) (hyperedge holders-{name} HyperedgeType/HOLDERS (members
             (member NodeType/LANDLORD {name}) (member NodeType/HOUSEHOLD {} ({} 1))))\n",
            country::household_name(OWNERS),
            homes::SHARE
        )
    };
    [
        landlord(COMPANY, 1, 36, place.mortgage, RESERVE),
        landlord(OWNER, 0, 20, 0, 0),
        format!(
            "(node court NodeType/HOUSING_COURT (housing-court/removals 3) (housing-court/rent-share-bps 5000)
    (housing-court/catch-up-bps 0) (housing-court/strike-cut-bps 1000) (housing-court/court-periods {})
    (housing-court/lender-periods 3) (housing-court/meeting-homes 12) (housing-court/officer-hours 4)
    (housing-court/neighbor-hours 2){})\n",
            place.court_periods,
            homes::AFTER_COUNTS
                .iter()
                .zip(AFTER)
                .chain(homes::SPREAD.iter().map(|field| (field, 0)))
                .fold(String::new(), |mut row, (field, value)| {
                    write!(row, " ({field} {value})").expect("a string takes text");
                    row
                })
        ),
        tenancy(COMPANY, 36),
        tenancy(OWNER, 20),
    ]
    .concat()
}

/// Every group owns 44 homes and nobody is without one. No lender has a loan on them.
fn household_fields() -> String {
    let mut row = format!(
        "({} 44) ({} 0) ({} 0$) ({} 0$)",
        homes::OWNED_HOMES,
        homes::UNHOUSED,
        homes::EQUITY,
        homes::EQUITY_BEFORE
    );
    for field in homes::STAKE_COUNTS
        .into_iter()
        .chain(homes::LOOKING)
        .chain(homes::PRICED_OUT)
        .chain(homes::WAIT_COUNTS)
    {
        write!(row, " ({field} 0)").expect("a string takes text");
    }
    row
}

fn organizer() -> OrganizerConfig {
    let mut config = country::organizer();
    config.county_landlords = [COMPANY, OWNER]
        .map(|landlord| OrganizerCountyLandlord {
            landlord: identity(landlord),
            label: landlord.to_owned(),
            many: false,
        })
        .to_vec();
    config.county_landlords.sort_by_key(|row| row.landlord);
    config
}

/// A country being played, with the rent of the last period.
struct Country {
    live: Session,
    sink: CollectingSink,
    rent: Rent,
}

/// What the period's housing payments of each purpose came to, in micro-units.
#[derive(Debug, Default, PartialEq, Eq)]
struct Rent {
    paid: i128,
    withheld: i128,
    returned: i128,
    released: i128,
    taken: i128,
}

impl Country {
    fn open(place: &Place) -> Self {
        let accounts = [COMPANY, OWNER]
            .into_iter()
            .flat_map(|name| {
                [
                    homes::landlord_account(SCOPE, name),
                    homes::strike_account(SCOPE, name),
                ]
            })
            .collect();
        let live = country::open(
            &Additions {
                node_types: "LANDLORD HOUSING_COURT HOME_MARKET",
                hyperedge_types: "TENANCY HOLDERS MORTGAGE HOME_LOAN",
                fields: FIELDS,
                household_fields: &household_fields(),
                elements: &elements(place),
                rules: RULES,
                accounts,
                looking: vec![(PLANT, place.looking)],
                abroad: None,
                growing_up: false,
            },
            organizer(),
        );
        Self {
            live,
            sink: CollectingSink::default(),
            rent: Rent::default(),
        }
    }

    /// Play one period, with the organization's order for it.
    fn play(&mut self, choice: Option<OrganizerChoice>) {
        let accepted = choice.map(|choice| fixture::commitment(&self.live, choice));
        let candidate = fixture::prepare(&self.live, accepted.as_ref());
        let receipts =
            material_world::decode_material_receipts(candidate.material().receipt_bytes())
                .expect("the period's receipts decode");
        let total = |purpose: CashTransferPurpose| -> i128 {
            receipts
                .money_transfers
                .iter()
                .filter(|row| row.purpose == MoneyTransferPurpose::Cash(purpose))
                .map(|row| row.credit.delta.micro_units())
                .sum()
        };
        self.rent = Rent {
            paid: total(CashTransferPurpose::Rent),
            withheld: total(CashTransferPurpose::RentWithheld),
            returned: total(CashTransferPurpose::RentReturned),
            released: total(CashTransferPurpose::RentReleased),
            taken: total(CashTransferPurpose::RentTake),
        };
        fixture::commit(&mut self.live, &mut self.sink, candidate);
    }

    fn node(&self, name: &str) -> NodeId {
        self.live
            .graph_session()
            .stable_resolver()
            .node_handle_by_local_name(name)
            .expect("the node is on the graph")
    }

    fn count(&self, name: &str, field: &str) -> f64 {
        self.live
            .graph_session()
            .graph()
            .node_attribute(self.node(name), field)
            .expect("a count")
    }

    fn micros(&self, name: &str, field: &str) -> i128 {
        self.live
            .graph_session()
            .graph()
            .node_attribute_currency(self.node(name), field)
            .expect("money")
            .micro_units()
    }

    fn tenancy(&self, landlord: &str, field: &str) -> f64 {
        let graph = self.live.graph_session().graph();
        let landlord = self.node(landlord);
        let edge: HyperedgeId = graph
            .hyperedges(homes::TENANCY)
            .into_iter()
            .find(|edge| {
                graph
                    .members_of(*edge)
                    .expect("members")
                    .contains(&landlord)
            })
            .expect("the landlord's tenancy");
        graph
            .membership_attribute(edge, self.node(&country::household_name(TENANTS)), field)
            .expect("a tenancy's count")
    }
}

/// What the landlord's tenancy holds: homes, then those late, filed on and ordered out, then those put out and
/// those taken this period.
fn steps(country: &Country, landlord: &str) -> [f64; 6] {
    [
        "tenancy/homes",
        "tenancy/late",
        "tenancy/filed",
        "tenancy/ordered",
        "tenancy/evicted",
        "tenancy/moved-in",
    ]
    .map(|field| country.tenancy(landlord, field))
}

/// Meet the company's tenants, then call the strike, and play the period it begins in.
fn on_strike(place: &Place) -> Country {
    let mut country = Country::open(place);
    let landlord = identity(COMPANY);
    country.play(Some(OrganizerChoice::MeetTenants { landlord }));
    assert_eq!(country.tenancy(COMPANY, "tenancy/committee"), 0.0);
    country.play(None);
    assert_eq!(country.tenancy(COMPANY, "tenancy/committee"), 12.0);
    assert_eq!(country.tenancy(OWNER, "tenancy/committee"), 0.0);
    country.play(Some(OrganizerChoice::CallRentStrike { landlord }));
    assert_eq!(country.rent.withheld, 0);
    country.play(None);
    assert_eq!(country.tenancy(COMPANY, "tenancy/striking"), 12.0);
    assert_eq!(country.tenancy(OWNER, "tenancy/striking"), 0.0);
    assert_eq!(country.rent.withheld, 12 * company_rent(&country));
    assert_eq!(country.rent.paid, 24 * company_rent(&country) + 20 * DOLLAR);
    country
}

/// What a tenant of the company pays a period. The company has no home standing empty, so it asks a hundredth more
/// each period (ADR431), and those who live there pay a thirteenth of the way to it, until they strike.
fn company_rent(country: &Country) -> i128 {
    let rent = country.micros(COMPANY, "landlord/sitting-rent");
    assert!((DOLLAR..DOLLAR * 11 / 10).contains(&rent), "{rent}");
    rent
}

/// How the company's strike ended this period, as the organization reads it and as the graph holds it.
fn strike_end(country: &Country) -> Option<OrganizerRentStrikeEnd> {
    let state = country
        .live
        .material()
        .organizer_state()
        .expect("the organizer");
    let row = state
        .landlords
        .iter()
        .find(|row| row.landlord == identity(COMPANY))
        .expect("the company is on the organization's list");
    let held = country.count(COMPANY, homes::STRIKE_END);
    let known = match row.strike_end {
        None => 0.0,
        Some(OrganizerRentStrikeEnd::Won) => 1.0,
        Some(OrganizerRentStrikeEnd::Lost) => 2.0,
        Some(OrganizerRentStrikeEnd::Ended) => 3.0,
    };
    assert_eq!(held, known, "the organization reads what the graph holds");
    row.strike_end
}

#[test]
fn everyone_at_work_pays_and_the_rent_goes_to_the_owners() {
    let mut country = Country::open(&Place::default());
    country.play(None);
    let whole = Rent {
        paid: 56 * DOLLAR,
        taken: (56 - RESERVE) * DOLLAR,
        ..Rent::default()
    };
    assert_eq!(country.rent, whole);
    assert_eq!(country.micros(COMPANY, "landlord/cash"), RESERVE * DOLLAR);
    for landlord in [COMPANY, OWNER] {
        assert_eq!(country.count(landlord, "landlord/late"), 0.0);
        assert_eq!(country.count(landlord, "landlord/files"), 0.0);
    }
}

/// Five of the tenants' seventeen people look for work and the group lives on wages, so five homes in seventeen
/// cannot pay: 16 of 56, the company's ten and the owner's six.
#[test]
fn a_company_puts_out_those_who_cannot_pay_and_an_owner_waits() {
    let mut country = Country::open(&Place {
        looking: 5,
        ..Place::default()
    });
    country.play(None);
    assert_eq!(country.rent.paid, 40 * DOLLAR);
    assert_eq!(steps(&country, COMPANY), [36.0, 10.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(steps(&country, OWNER), [20.0, 6.0, 0.0, 0.0, 0.0, 0.0]);
    // A dollar owed each: worth a filing to a company, far below what an eviction costs an owner of a few homes.
    assert_eq!(country.count(COMPANY, "landlord/files"), 1.0);
    assert_eq!(country.count(OWNER, "landlord/files"), 0.0);

    // Who still owes a period later has a case (ADR432), and the court orders them out in the period after that.
    country.play(None);
    assert_eq!(country.count(COMPANY, "landlord/filings"), 10.0);
    assert_eq!(steps(&country, COMPANY), [36.0, 0.0, 10.0, 0.0, 0.0, 0.0]);
    country.play(None);
    assert_eq!(country.count(COMPANY, "landlord/orders"), 10.0);
    assert_eq!(steps(&country, COMPANY), [36.0, 0.0, 0.0, 10.0, 0.0, 0.0]);

    // The court's officers clear three homes a period. Their households have none.
    country.play(None);
    assert_eq!(steps(&country, COMPANY), [33.0, 0.0, 0.0, 7.0, 3.0, 0.0]);
    assert_eq!(country.count(COMPANY, "landlord/empty"), 3.0);
    let tenants = country::household_name(TENANTS);
    assert_eq!(country.count(&tenants, homes::UNHOUSED), 3.0);
    assert_eq!(steps(&country, OWNER), [20.0, 6.0, 0.0, 0.0, 0.0, 0.0]);

    // Homes stand empty, but who was put out has to save what a landlord asks first (ADR432), and the officers clear
    // the next three.
    country.play(None);
    let [homes, .., evicted, moved_in] = steps(&country, COMPANY);
    assert_eq!([homes, evicted, moved_in], [30.0, 3.0, 0.0]);
    assert_eq!(country.count(&tenants, homes::UNHOUSED), 6.0);
}

/// The company owes its lender more a period than it has in hand.
#[test]
fn a_rent_strike_wins_against_a_landlord_in_debt() {
    let mut country = on_strike(&Place {
        mortgage: 30,
        ..Place::default()
    });
    assert_eq!(country.count(COMPANY, "landlord/gives-way"), 1.0);
    let rent = company_rent(&country);
    assert_eq!(country.micros(COMPANY, "landlord/withheld"), 12 * rent);
    assert_eq!(strike_end(&country), None);
    country.play(None);
    assert_eq!(strike_end(&country), Some(OrganizerRentStrikeEnd::Won));
    // A tenth of the rent held comes back, and the rent of all 36 homes falls by a tenth.
    let lower = rent - rent / 10;
    assert_eq!(country.rent.returned, 12 * rent / 10);
    assert_eq!(country.rent.released, 12 * rent - 12 * rent / 10);
    assert_eq!(country.rent.paid, 36 * lower + 20 * DOLLAR);
    // With no home empty the company asks a hundredth more again, a thirteenth of it from who lives there.
    let after = country.micros(COMPANY, "landlord/sitting-rent");
    assert!((lower..=lower + lower / 1_300).contains(&after), "{after}");
    assert_eq!(country.micros(OWNER, "landlord/sitting-rent"), DOLLAR);
    assert_eq!(country.tenancy(COMPANY, "tenancy/striking"), 0.0);
}

/// The company owes nobody, so it waits for the court, which gives a strike two periods here.
#[test]
fn a_rent_strike_loses_in_court_against_a_landlord_that_owes_nothing() {
    let mut country = on_strike(&Place::default());
    assert_eq!(country.count(COMPANY, "landlord/gives-way"), 0.0);
    let rent = company_rent(&country);
    country.play(None);
    assert_eq!(country.micros(COMPANY, "landlord/withheld"), 24 * rent);
    assert_eq!(strike_end(&country), None);
    country.play(None);
    assert_eq!(strike_end(&country), Some(OrganizerRentStrikeEnd::Lost));
    assert_eq!(country.rent.released, 24 * rent);
    assert_eq!(country.rent.returned, 0);
    assert_eq!(country.rent.paid, 36 * rent + 20 * DOLLAR);
    // The strike is over and the committee stands.
    assert_eq!(country.tenancy(COMPANY, "tenancy/committee"), 12.0);
}

#[test]
fn the_tenants_can_end_their_strike() {
    let mut country = on_strike(&Place::default());
    let landlord = identity(COMPANY);
    let rent = company_rent(&country);
    country.play(Some(OrganizerChoice::EndRentStrike { landlord }));
    assert_eq!(country.rent.withheld, 12 * rent);
    country.play(None);
    assert_eq!(strike_end(&country), Some(OrganizerRentStrikeEnd::Ended));
    assert_eq!(country.rent.withheld, 0);
    assert_eq!(country.rent.released, 24 * rent);
    assert_eq!(country.rent.paid, 36 * rent + 20 * DOLLAR);
}
