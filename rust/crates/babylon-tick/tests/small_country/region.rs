//! A region abroad that leaves, through the real tick and the shipped rules (ADR392).
//!
//! The second place lies in India: its farm feeds the country's shop as well as its own. `labour-access.bsl`
//! decides when the region breaks away, and the period's own dispatch then sends nothing from it.

use crate::organizer_aid_fixture as fixture;
use crate::support::{self as country, Additions, Session, GRAMS, SCOPE};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_circuit_worlds::{Household, Kind, Place, Workplace};
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_material_circuit::AdjustmentReceipt;
use babylon_practice_contract::{
    OrganizerConfig, OrganizerHouseholdBinding, OrganizerTimeBindingMode,
};
use babylon_tick::labour_access;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const RULES: &str = include_str!("../../../../../content/scenarios/national/labour-access.bsl");
const STRUCTURE: &str =
    include_str!("../../../../../content/scenarios/national/structure-companies-class.bscn");
const REGION: ForeignCounterpart = ForeignCounterpart::India;
/// The classes' imperial rent, as their body holds it.
const RENT: u64 = 7_000_000;

/// The declarations of the shipped scenario that the regions need.
fn fields() -> String {
    STRUCTURE
        .lines()
        .filter(|line| {
            [
                "(defenum OrganizingAbroad",
                "(deffield region/",
                "(deffield country/",
                "(deffield class-body/imperial-rent ",
            ]
            .iter()
            .any(|start| line.trim_start().starts_with(start))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn local(key: StableElementKey) -> String {
    let StableElementKey::Node { local_name, .. } = key else {
        panic!("a node's key");
    };
    local_name
}

/// The region as a campaign opens it, with `opening` in place of the zeros.
fn elements(opening: &[(&str, u64)]) -> String {
    let mut region = format!(
        "(node {} NodeType/REGION",
        local(labour_access::region_key(SCOPE, REGION))
    );
    let fields = fields();
    let named = |prefix: &str| -> Vec<String> {
        fields
            .split_whitespace()
            .filter(|word| word.starts_with(prefix))
            .map(str::to_owned)
            .collect()
    };
    for field in named("region/") {
        let value = opening
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(0, |(_, value)| *value);
        write!(region, " ({field} {value})").expect("a string takes text");
    }
    region += ")\n";
    write!(
        region,
        "(node {} NodeType/COUNTRY",
        local(labour_access::country_key(SCOPE))
    )
    .expect("a string takes text");
    for field in named("country/") {
        write!(region, " ({field} 0)").expect("a string takes text");
    }
    region + &format!(")\n(node body NodeType/CLASS_BODY (class-body/imperial-rent {RENT}r))")
}

/// The organizer with the hours that the first place's utility workers have left.
fn organizer() -> OrganizerConfig {
    let mut config = country::organizer();
    let home = Household::Workers(Workplace::ALL[0]).principal().as_bytes();
    config.time_binding = OrganizerTimeBindingMode::Household {
        bindings: config
            .participants
            .iter()
            .map(|row| OrganizerHouseholdBinding {
                contributor_id: row.contributor_id,
                principal_id: home,
            })
            .collect(),
    };
    config
}

struct Country {
    live: Session,
    sink: CollectingSink,
    receipts: Option<MaterialTickReceipts>,
}

impl Country {
    fn open(opening: &[(&str, u64)], rules: &str) -> Self {
        let live = country::open(
            &Additions {
                node_types: "REGION COUNTRY CLASS_BODY",
                fields: &fields(),
                elements: &elements(opening),
                rules,
                abroad: Some(REGION),
                ..Additions::default()
            },
            organizer(),
        );
        Self {
            live,
            sink: CollectingSink::default(),
            receipts: None,
        }
    }

    fn play(&mut self) {
        let candidate = fixture::prepare(&self.live, None);
        self.receipts = Some(
            material_world::decode_material_receipts(candidate.material().receipt_bytes())
                .expect("the period's receipts decode"),
        );
        fixture::commit(&mut self.live, &mut self.sink, candidate);
    }

    fn receipts(&self) -> &MaterialTickReceipts {
        self.receipts.as_ref().expect("a period has been played")
    }

    /// The units that the country's shop asked of the region's farm this period, and those it was sold.
    fn ordered_abroad(&self) -> (u64, u64) {
        let at = |place, kind| Workplace { place, kind }.site_id();
        let rows = self.receipts().procurement.iter().filter(|row| {
            row.buyer_site_id == at(Place::A, Kind::Shop)
                && row.supplier_site_id == at(Place::B, Kind::Farm)
        });
        rows.fold((0, 0), |(asked, sold), row| {
            (asked + row.desired_quantity, sold + row.admitted_quantity)
        })
    }

    /// The country's measures are of its own 40 people and leave out those abroad. A person needs one unit of each
    /// good, so in each household as many went without as units of the scarcest one were missing.
    fn reads_home_as_its_receipts_have_it(&self) {
        let at_home = |id| {
            Household::from_principal(id).is_some_and(|household| household.place() == Place::A)
        };
        let receipts = self.receipts();
        let mut missing = BTreeMap::new();
        for row in &receipts.household_consumption {
            if at_home(row.principal_id) {
                let most: &mut u64 = missing.entry(row.principal_id).or_default();
                *most = (*most).max(row.unmet_quantity);
            }
        }
        assert_eq!(
            self.read(labour_access::WENT_WITHOUT),
            missing.values().sum::<u64>()
        );
        let paid: i128 = receipts
            .household_demand
            .iter()
            .filter(|row| at_home(row.principal_id))
            .map(|row| row.unit_price.micro_units() * i128::from(row.fulfilled_quantity))
            .sum();
        assert_eq!(i128::from(self.read(labour_access::NEEDS_PAID)), paid / 40);
        // A workplace's own receipt has the people it kept and called back; those it took on from another's list
        // stand in the moves (ADR494).
        let kept = receipts
            .staffing_members
            .iter()
            .filter(|row| at_home(row.member.household_id()))
            .map(|row| row.closing_employed);
        let moved = receipts.adjustments.iter().filter_map(|row| match row {
            AdjustmentReceipt::PlaceMove(row) if at_home(row.household_id) => Some(row.persons),
            _ => None,
        });
        let at_work: u64 = kept.chain(moved).sum();
        assert_eq!(self.read(labour_access::AT_WORK), at_work);
        assert_eq!(self.read(labour_access::PERSONS), 40);
    }

    fn read(&self, field: &str) -> u64 {
        let key = if field.starts_with("region/") {
            labour_access::region_key(SCOPE, REGION)
        } else {
            labour_access::country_key(SCOPE)
        };
        let graph = self.live.graph_session();
        let node = graph
            .stable_resolver()
            .node_handle_by_local_name(&local(key))
            .expect("the node is on the graph");
        let value = graph.graph().node_attribute(node, field).expect("a field");
        format!("{value:.0}").parse().expect("a whole number")
    }
}

/// India held by rulers on a cut, with the shipped prices of its politics.
fn india(members: u64) -> Vec<(&'static str, u64)> {
    vec![
        (labour_access::CODE, REGION as u64),
        (labour_access::HOLDER, 2),
        (labour_access::MEMBERS, members),
        (labour_access::MEMBER_HOURS, 2),
        (labour_access::RECRUIT_HOURS, 4),
        (labour_access::ARREST_HOURS, 8),
        (labour_access::POLICE_BPS, 200),
    ]
}

/// The measures of the country at home, by the field that keeps a region's last open period of each.
const HOME: [(&str, &str); 3] = [
    (labour_access::AT_WORK, labour_access::OPEN_AT_WORK),
    (labour_access::NEEDS_PAID, labour_access::OPEN_NEEDS_PAID),
    (
        labour_access::WENT_WITHOUT,
        labour_access::OPEN_WENT_WITHOUT,
    ),
];

/// A rule leaves the region a quarter of what it sent in the first period: 5 of 20 units. The next period's own
/// dispatch keeps to it, the engine writes down when the limit began and what the last open period was like, and
/// those figures stand still while the limit lasts.
#[test]
fn a_limited_region_sends_what_is_left_to_it_and_keeps_its_last_open_period() {
    let limit = format!(
        "{RULES}
(rule test/limit
  :role mechanic
  :evidence designed
  :material-basis \"A test: after the first period the region may send five units.\"
  :fuel 64
  (anchor :after metabolism)
  (bindings (binding period :tick) (binding code :field region/code))
  (when (= period 1))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set {}))))",
        5 * GRAMS
    );
    let mut open = Country::open(&india(0), RULES);
    let mut limited = Country::open(&india(0), &limit);
    open.play();
    limited.play();
    let sent = open.read(labour_access::SHIPPED_GRAMS);
    assert_eq!(sent, 20 * GRAMS);
    assert_eq!(limited.read(labour_access::SHIPPED_GRAMS), sent);
    assert_eq!(limited.read(labour_access::LIMITED_SINCE), 0);
    let before = HOME.map(|(now, _)| limited.read(now));

    open.play();
    limited.play();
    assert!(open.read(labour_access::SHIPPED_GRAMS) > 5 * GRAMS);
    assert_eq!(limited.read(labour_access::SHIPPED_GRAMS), 5 * GRAMS);
    for country in [&open, &limited] {
        country.reads_home_as_its_receipts_have_it();
    }
    assert_eq!(open.read(labour_access::OPEN_RENT), 0);
    for _ in 0..3 {
        assert_eq!(limited.read(labour_access::LIMITED_SINCE), 2);
        assert_eq!(limited.read(labour_access::OPEN_GRAMS), sent);
        assert_eq!(HOME.map(|(_, open)| limited.read(open)), before);
        assert_eq!(limited.read(labour_access::OPEN_RENT), RENT);
        limited.play();
        assert!(limited.read(labour_access::SHIPPED_GRAMS) <= 5 * GRAMS);
    }
    // While a region is open its last open period is the last one.
    open.play();
    assert_eq!(
        HOME.map(|(now, _)| open.read(now)),
        HOME.map(|(_, kept)| open.read(kept))
    );
    assert_eq!(
        open.read(labour_access::OPEN_GRAMS),
        open.read(labour_access::SHIPPED_GRAMS)
    );
}

/// The movement outweighs what the government can set against it, so its working people take the region. From that
/// period on nobody in the country can order from it, nothing comes, and people in the country go without.
#[test]
fn a_region_that_breaks_away_sends_nothing_and_the_country_goes_short() {
    let mut calm = Country::open(&india(0), RULES);
    let mut broken = Country::open(&india(20), RULES);
    let mut without = [0, 0];
    for period in 1..=6 {
        for (country, without) in [&mut calm, &mut broken].into_iter().zip(&mut without) {
            country.play();
            country.reads_home_as_its_receipts_have_it();
            *without += country.read(labour_access::WENT_WITHOUT);
        }
        // The region needs the transfer even though this world has no class ledger.
        // Before the break both countries account for the same paid work and work at home.
        if period == 1 {
            for field in [labour_access::HOURS_GIVEN, labour_access::HOURS_BACK] {
                assert!(calm.read(field) > 0, "{field} was not measured");
                assert_eq!(broken.read(field), calm.read(field));
            }
        }
        assert_eq!(calm.read(labour_access::HOLDER), 2);
        // The engine measures the region's hours in the first period, and the rule weighs them in the second.
        let left = period > 1;
        if left {
            assert_eq!(
                (
                    broken.read(labour_access::HOURS_BACK),
                    broken.read(labour_access::HOURS_BEYOND)
                ),
                (broken.read(labour_access::HOURS_GIVEN), 0),
                "its people get back what they give, and nobody there lives off anybody"
            );
        }
        assert_eq!(
            [
                labour_access::HOLDER,
                labour_access::CAUSE,
                labour_access::LIMITED,
                labour_access::LIMITED_SINCE,
            ]
            .map(|field| broken.read(field)),
            if left { [3, 1, 1, 2] } else { [2, 0, 0, 0] }
        );
        let (asked, came) = broken.ordered_abroad();
        if left {
            assert_eq!((asked, came), (0, 0), "period {period}");
            assert_eq!(broken.read(labour_access::SHIPPED_GRAMS), 0);
        } else {
            assert_eq!((asked, came), (20, 20));
        }
    }
    assert!(without[1] > without[0], "{without:?} went without");
}

/// A rule can open a region again: it sends what it is asked for, and its last open period moves on.
#[test]
fn a_region_that_opens_again_sends_again() {
    let shut_and_open = format!(
        "{RULES}
(rule test/shut-and-open
  :role mechanic
  :evidence designed
  :material-basis \"A test: the region is shut for the second period only.\"
  :fuel 64
  (anchor :after metabolism)
  (bindings (binding period :tick) (binding code :field region/code))
  (when #t)
  (effects (update-node self region/limited (set (if (= period 1) 1 0)))))"
    );
    let mut country = Country::open(&india(0), &shut_and_open);
    let mut sent = Vec::new();
    for since in [0, 2, 0] {
        country.play();
        assert_eq!(country.read(labour_access::LIMITED_SINCE), since);
        sent.push(country.read(labour_access::SHIPPED_GRAMS));
    }
    assert!(sent[0] > 0 && sent[1] == 0 && sent[2] > 0, "{sent:?}");
    assert_eq!(country.read(labour_access::OPEN_GRAMS), sent[2]);
}
