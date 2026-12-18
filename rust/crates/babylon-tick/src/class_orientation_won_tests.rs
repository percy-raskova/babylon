//! What a won strike's raise does to the orientation (the Director's ruling of 2026-12-17 on
//! trade-union strikes): a trade-union win raises the winners' survival odds of going along, so
//! it counts on the side of the order, at every workplace it covers, member or not (PF11).

use super::{
    ClassOrientationEffects, Concession, Corner, Credit, Movement, OrientationReceipts, Standing,
};
use crate::class_orientation;
use crate::class_reading::HouseholdStake;
use crate::material_staffing::{
    HouseholdNodeBinding, StaffingComposition, StaffingEffectContext, StaffingMemberNodeBinding,
    StaffingNodeBinding,
};
use babylon_bsl::scenario;
use babylon_bsl::typecheck::TypeEnv;
use babylon_bsl::types::EnumRegistry;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::NodeId;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    FinalDemandPrincipalId, HouseholdTierReceipt, LaborCompensation, MemberLaborUseReceipt,
    ProcessId, SiteId, StaffingMemberBinding, StaffingMemberId, StaffingPolicy,
    StaffingPoolBinding, StaffingPoolId, StaffingWorkSource, UnitId, WantTier,
};
use babylon_practice_contract::{
    MemberRole, OrganizationBook, OrganizationContract, OrganizationMember, OrganizationRoster,
    SlideRecord, StrikeLine,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const SCOPE: &str = "orientation/fixture";
/// The home at the won workplace, and the home at another.
const HOMES: [&str; 2] = ["home-won", "home-elsewhere"];

fn principal(home: &str) -> FinalDemandPrincipalId {
    let index = HOMES
        .iter()
        .position(|name| *name == home)
        .expect("the fixture names one of its homes");
    FinalDemandPrincipalId::from_bytes([u8::try_from(index).expect("two homes") + 30; 32])
}

fn won_site() -> SiteId {
    SiteId::from_bytes([1; 32])
}

fn other_site() -> SiteId {
    SiteId::from_bytes([2; 32])
}

fn unit() -> UnitId {
    UnitId::from_bytes([9; 32])
}

/// A raise of `rise` an hour won at the won workplace, holding from period 5 to period 10.
fn concession(rise: u128, credit: Credit) -> Concession {
    Concession {
        site_id: won_site(),
        unit_id: unit(),
        from_period: 5,
        last_period: 10,
        rise_micros_per_hour: rise,
        credit,
    }
}

/// One household's waged hours at a workplace in a period, at a rate of 10 an hour.
fn paid_at(home: &str, site: SiteId, period: u64, attended: u64) -> MemberLaborUseReceipt {
    let wages = Currency::from_micro_units(i128::from(attended) * 10);
    MemberLaborUseReceipt {
        member_id: StaffingMemberId::from_bytes(principal(home).as_bytes()),
        site_id: site,
        unit_id: unit(),
        payee: principal(home),
        compensation: LaborCompensation::Wage(Currency::from_micro_units(10)),
        period,
        available_hours: attended,
        planned_hours: attended,
        unplanned_hours: 0,
        attended_hours: attended,
        unattended_hours: 0,
        production_hours: attended,
        handling_hours: 0,
        maintenance_hours: 0,
        installation_hours: 0,
        idle_hours: 0,
        accrued_wages: wages,
        production_wages: wages,
        handling_wages: Currency::from_micro_units(0),
        maintenance_wages: Currency::from_micro_units(0),
        installation_wages: Currency::from_micro_units(0),
        idle_wages: Currency::from_micro_units(0),
    }
}

/// What a home bought beyond its needs in a period.
fn comforts(home: &str, period: u64, bought: i128) -> HouseholdTierReceipt {
    HouseholdTierReceipt {
        period,
        principal_id: principal(home),
        tier: WantTier::Comfort,
        wanted_value: Currency::from_micro_units(bought),
        bought_value: Currency::from_micro_units(bought),
    }
}

/// A proven movement with both homes on its roster, no repression, paying `provision` to each.
fn movement(provision: u128, concessions: Vec<Concession>) -> Movement {
    Movement {
        members: HOMES.iter().map(|home| principal(home)).collect(),
        proven: true,
        organization_hours: 0,
        repression_hours: 0,
        provision: HOMES
            .iter()
            .map(|home| (principal(home), provision))
            .collect(),
        concessions,
    }
}

fn receipts<'a>(
    stakes: &'a BTreeMap<NodeId, HouseholdStake>,
    labor: &'a [MemberLaborUseReceipt],
    tiers: &'a [HouseholdTierReceipt],
    movement: Option<&'a Movement>,
) -> OrientationReceipts<'a> {
    OrientationReceipts {
        stakes,
        consumption: &[],
        services: &[],
        demand: &[],
        tiers,
        programs: &[],
        labor_use: labor,
        movement,
    }
}

#[test]
fn a_raise_counted_with_the_order_tilts_a_household_away_from_the_movement() {
    // It bought 100 of comforts with the raise already taken out, and the movement offers 120.
    let without_raise = Standing {
        clears: true,
        shortfall: Some(0),
        ..Standing::default()
    };
    let movement = movement(120, vec![]);
    let at = |standing: &Standing| {
        class_orientation::orient(
            standing,
            principal("home-won"),
            Some(&movement),
            Corner::Unread,
            0,
        )
        .expect("the arithmetic stays in range")
    };
    assert_eq!(at(&without_raise), Corner::Revolutionary);
    let with_order = Standing {
        won_order: 150,
        ..without_raise
    };
    assert_eq!(
        at(&with_order),
        Corner::Liberal,
        "a raise of 150 the order pays outweighs a provision of 120"
    );
    let with_movement = Standing {
        won_movement: 150,
        ..without_raise
    };
    assert_eq!(
        at(&with_movement),
        Corner::Revolutionary,
        "a raise counted with the movement adds to what it offers"
    );
}

#[test]
fn a_won_raise_is_the_rise_on_every_hour_paid_at_the_workplace_while_it_is_covered() {
    let movement = movement(0, vec![concession(2, Credit::Order)]);
    let stakes = BTreeMap::new();
    let labor = [
        paid_at("home-won", won_site(), 6, 40),
        paid_at("home-elsewhere", other_site(), 6, 40),
    ];
    let tiers = [
        comforts("home-won", 6, 100),
        comforts("home-elsewhere", 6, 100),
    ];
    let standings =
        class_orientation::standings(&receipts(&stakes, &labor, &tiers, Some(&movement)))
            .expect("the arithmetic stays in range");
    let won = standings[&principal("home-won")];
    assert_eq!(
        (won.won_order, won.won_movement, won.margin),
        (80, 0, 20),
        "two an hour on forty hours, taken out of what it bought beyond its needs"
    );
    let elsewhere = standings[&principal("home-elsewhere")];
    assert_eq!((elsewhere.won_order, elsewhere.margin), (0, 100));

    // Before the contract's first period and after its last, the raise is not counted.
    for period in [4, 11] {
        let labor = [paid_at("home-won", won_site(), period, 40)];
        let tiers = [comforts("home-won", period, 100)];
        let standings =
            class_orientation::standings(&receipts(&stakes, &labor, &tiers, Some(&movement)))
                .expect("the arithmetic stays in range");
        assert_eq!(
            standings[&principal("home-won")].won_order,
            0,
            "period {period}"
        );
    }

    // A raise larger than what it bought leaves it no margin, not a negative one.
    let tiers = [comforts("home-won", 6, 30)];
    let labor = [paid_at("home-won", won_site(), 6, 40)];
    let standings =
        class_orientation::standings(&receipts(&stakes, &labor, &tiers, Some(&movement)))
            .expect("the arithmetic stays in range");
    assert_eq!(standings[&principal("home-won")].margin, 0);

    // A raise counted with the movement is taken out of the margin too, and not counted twice.
    let movement = Movement {
        concessions: vec![concession(2, Credit::Movement)],
        ..movement
    };
    let tiers = [comforts("home-won", 6, 100)];
    let standings =
        class_orientation::standings(&receipts(&stakes, &labor, &tiers, Some(&movement)))
            .expect("the arithmetic stays in range");
    let won = standings[&principal("home-won")];
    assert_eq!((won.won_order, won.won_movement, won.margin), (0, 80, 20));
}

#[test]
fn the_part_of_a_raise_already_in_the_rent_share_is_not_counted_twice() {
    // A household whose wages bring back four hours for every three it gives: a quarter of its
    // wages, the raise among them, is already rent.
    let stake = HouseholdStake {
        wages: 400,
        commanded: 4_000,
        given: 3_000,
        distributions: 0,
        transfers: 0,
    };
    assert_eq!(
        class_orientation::won_beyond_rent(80, &stake).expect("the arithmetic stays in range"),
        60
    );
    let exploited = HouseholdStake {
        commanded: 3_000,
        given: 4_000,
        ..stake
    };
    assert_eq!(
        class_orientation::won_beyond_rent(80, &exploited).expect("the arithmetic stays in range"),
        80
    );
}

fn book(contracts: Vec<OrganizationContract>) -> OrganizationBook {
    let organizer = OrganizationMember::new(1, [9; 32], 0, MemberRole::Organizer, 4);
    OrganizationBook {
        roster: OrganizationRoster::new(1, 8, [(organizer.id, organizer)].into_iter().collect())
            .expect("the organizer's roster"),
        slide_record: SlideRecord::new(),
        agenda: vec![],
        pending_invitations: vec![],
        detentions: vec![],
        cold: vec![],
        brought: vec![],
        contracts,
        whole_member_workplaces: vec![],
        investigated_workplaces: vec![],
        organizing_demands: vec![],
    }
}

fn contract(line: Option<StrikeLine>) -> OrganizationContract {
    OrganizationContract::won(won_site().as_bytes(), unit().as_bytes(), 5, 2)
        .expect("a term")
        .with_line(line)
}

#[test]
fn a_contract_won_on_a_line_is_a_concession_and_one_won_on_none_is_not() {
    let concessions = Concession::of_book(&book(vec![contract(Some(StrikeLine::TradeUnion))]));
    assert_eq!(
        concessions,
        vec![Concession {
            site_id: won_site(),
            unit_id: unit(),
            from_period: 5,
            last_period: 62,
            rise_micros_per_hour: 2,
            credit: Credit::Order,
        }]
    );
    assert_eq!(
        Concession::of_book(&book(vec![contract(Some(StrikeLine::AntiImperialist))]))[0].credit,
        class_orientation::credit_of(StrikeLine::AntiImperialist).expect("a credit")
    );
    assert_eq!(
        Concession::of_book(&book(vec![contract(None)])),
        vec![],
        "a strike with no line gets no credit either way"
    );
    // A renewed contract counts for its new term.
    let renewed = contract(Some(StrikeLine::TradeUnion))
        .renewed()
        .expect("a term more");
    assert!(Concession::of_book(&book(vec![renewed]))[0].covers(62 + 58));
}

#[test]
fn the_anti_imperialist_raise_awaits_the_directors_q6_and_counts_with_the_order_meanwhile() {
    assert_eq!(
        class_orientation::credit_of(StrikeLine::TradeUnion),
        Some(Credit::Order)
    );
    assert_eq!(
        class_orientation::credit_of(StrikeLine::AntiImperialist),
        Some(Credit::Order)
    );
}

// --- The orientation on a small class hypergraph -------------------------------------------------

fn declarations() -> &'static str {
    "(defvocabulary NodeType (BUSINESS HOUSEHOLD))
     (defvocabulary HyperedgeType (CLASS))
     (deffield class/persons int extensive :member NodeType/HOUSEHOLD)
     (deffield class/corner int intensive :member NodeType/HOUSEHOLD)
     (deffield class/corner-without int intensive :member NodeType/HOUSEHOLD)
     (deffield class/without int extensive :member NodeType/HOUSEHOLD)
     (deffield class/rent-share currency extensive :member NodeType/HOUSEHOLD)"
}

struct Fixture {
    graph: HypergraphStore,
    types: TypeEnv,
    enums: EnumRegistry,
    resolver: StableElementResolver,
}

impl Fixture {
    fn new() -> Self {
        let mut members = String::new();
        for home in HOMES {
            write!(
                members,
                " (member NodeType/HOUSEHOLD {home} (class/persons 10) (class/corner 0) \
                 (class/corner-without 0) (class/without 0) (class/rent-share 0$))"
            )
            .expect("writing to a string cannot fail");
        }
        let source = format!(
            "(scenario {SCOPE} {declarations}
               (node plant NodeType/BUSINESS)
               (node home-won NodeType/HOUSEHOLD) (node home-elsewhere NodeType/HOUSEHOLD)
               (hyperedge class-proletariat HyperedgeType/CLASS (members{members})))",
            declarations = declarations(),
        );
        let mut graph = HypergraphStore::new();
        let loaded =
            scenario::load_scenario(&source, &mut graph).expect("the authored scenario compiles");
        let resolver = StableElementResolver::seal(
            &graph,
            &loaded.id,
            &loaded.node_content_ids,
            &loaded.hyperedge_content_ids,
        )
        .expect("the fixture seals");
        Self {
            graph,
            types: TypeEnv {
                membership_fields: loaded.membership_fields,
                fields: loaded.fields,
                exemptions: &[],
            },
            enums: loaded.enums,
            resolver,
        }
    }

    fn orient(&mut self, receipts: OrientationReceipts<'_>) -> ClassOrientationEffects {
        class_orientation::apply_class_orientation(
            &mut self.graph,
            StaffingEffectContext {
                types: &self.types,
                enums: &self.enums,
                resolver: &self.resolver,
            },
            &composition(),
            receipts,
        )
        .expect("the orientation applies")
    }

    fn corner(&self, effects: &ClassOrientationEffects, home: &str) -> Corner {
        let node = self
            .resolver
            .node_handle_by_local_name(home)
            .expect("the fixture names its homes");
        effects.corners()[&node].0
    }
}

fn node_key(name: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: SCOPE.to_owned(),
        local_name: name.to_owned(),
    }
}

fn composition() -> StaffingComposition {
    let pool = StaffingPoolBinding::try_new(
        StaffingPoolId::from_bytes([1; 32]),
        won_site(),
        unit(),
        10,
        StaffingPolicy::one_period(160).expect("the fixture policy is admitted"),
        vec![StaffingWorkSource::Production(ProcessId::from_bytes(
            [2; 32],
        ))],
    )
    .expect("the fixture pool is admitted");
    let member = StaffingMemberBinding::try_new(
        StaffingMemberId::from_bytes(principal("home-won").as_bytes()),
        principal("home-won"),
        "county:26163"
            .parse::<EconomicLocation>()
            .expect("the fixture county parses"),
        10,
    )
    .expect("the fixture member is admitted");
    StaffingComposition::try_new(vec![StaffingNodeBinding::try_new(
        node_key("plant"),
        pool,
        vec![
            StaffingMemberNodeBinding::try_new(node_key("home-won-cell"), member)
                .expect("the fixture cell is admitted"),
        ],
    )
    .expect("the fixture workplace is admitted")])
    .expect("the fixture composition is admitted")
    .with_households(
        HOMES
            .iter()
            .map(|home| {
                HouseholdNodeBinding::try_new(principal(home), node_key(home))
                    .expect("the fixture household is admitted")
            })
            .collect(),
    )
    .expect("the fixture households are admitted")
}

/// End to end from the organization's book: the same world with and without a trade-union win at
/// the won workplace. The win's raise is paid on every hour there, so the home there goes along
/// with the order instead of the movement, and the home elsewhere does not move.
#[test]
fn a_trade_union_win_moves_its_workplaces_households_toward_going_along() {
    let stakes = BTreeMap::new();
    // Period 6: each home works 40 hours and bought 100 of comforts with what it was paid, the won
    // raise among it at the won workplace; the movement offers each 70.
    let labor = [
        paid_at("home-won", won_site(), 6, 40),
        paid_at("home-elsewhere", other_site(), 6, 40),
    ];
    let tiers = [
        comforts("home-won", 6, 100),
        comforts("home-elsewhere", 6, 100),
    ];
    let corners = |book: &OrganizationBook| {
        let movement = movement(70, Concession::of_book(book));
        let mut fixture = Fixture::new();
        let effects = fixture.orient(receipts(&stakes, &labor, &tiers, Some(&movement)));
        (
            fixture.corner(&effects, "home-won"),
            fixture.corner(&effects, "home-elsewhere"),
        )
    };
    // Without the win both homes clear and the movement offers more than the order pays them.
    assert_eq!(
        corners(&book(vec![])),
        (Corner::Revolutionary, Corner::Revolutionary)
    );
    // A raise of 2 an hour won on the trade-union line: 80 the order pays the home there, taken
    // out of what it bought, outweighs the 70 the movement offers.
    assert_eq!(
        corners(&book(vec![contract(Some(StrikeLine::TradeUnion))])),
        (Corner::Liberal, Corner::Revolutionary)
    );
    // The same raise won under no line is no credit either way.
    assert_eq!(
        corners(&book(vec![contract(None)])),
        (Corner::Revolutionary, Corner::Revolutionary)
    );
}
