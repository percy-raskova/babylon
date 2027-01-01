//! What a won strike's raise does to the orientation (the Director's ruling of 2026-12-17 on
//! trade-union strikes): a trade-union win raises the winners' survival odds of going along, so
//! it counts on the side of the order, at every workplace it covers, member or not (PF11).

use super::{
    ClassOrientationEffects, Concession, Credit, HomeStanding, Movement, OrientationReceipts,
};
use crate::class_orientation;
use crate::class_reading::{Crew, HouseholdStake};
use crate::leaning::GroupLeaning;
use crate::material_staffing::{
    HouseholdNodeBinding, StaffingComposition, StaffingEffectContext, StaffingMemberNodeBinding,
    StaffingNodeBinding,
};
use crate::material_world::{ClassHoursRegister, GroupMemory, WorkplaceMemory};
use crate::members_gave::MembersGave;
use babylon_bsl::scenario;
use babylon_bsl::typecheck::TypeEnv;
use babylon_bsl::types::EnumRegistry;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, HouseholdTierReceipt, LaborCompensation, MemberLaborUseReceipt,
    ProcessId, SiteId, StaffingMemberBinding, StaffingMemberId, StaffingPolicy,
    StaffingPoolBinding, StaffingPoolId, StaffingWorkSource, UnitId, WantTier,
};
use babylon_practice_contract::{
    MemberRole, OrganizationBook, OrganizationContract, OrganizationMember, OrganizationRoster,
    SlideRecord, StrikeLine,
};
use std::collections::{BTreeMap, BTreeSet};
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

/// A proven movement with one household of each home on its roster, no repression, paying `provision` to each.
fn movement(provision: u128, concessions: Vec<Concession>) -> Movement {
    Movement {
        at_home: BTreeMap::new(),
        members: HOMES.iter().map(|home| (principal(home), 1)).collect(),
        came_through: true,
        talked_with: BTreeMap::new(),
        organization_hours: 0,
        gave: MembersGave::default(),
        repression_hours: 0,
        workplaces: BTreeMap::new(),
        provision: HOMES
            .iter()
            .map(|home| (principal(home), provision))
            .collect(),
        concessions,
        turned_back: None,
    }
}

/// A world whose State has no offices.
static NO_OFFICES: BTreeSet<(GoodId, UnitId)> = BTreeSet::new();

/// A world whose graph holds no homes.
static NO_HOMES: BTreeMap<FinalDemandPrincipalId, HomeStanding> = BTreeMap::new();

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
        markets: &[],
        tiers,
        programs: &[],
        harvests: &[],
        public_offices: &NO_OFFICES,
        labor_use: labor,
        movement,
        residents: &[],
        homes: &NO_HOMES,
        offer: None,
    }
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
    // A quarter of its hours are worked by people who live off the transfer: their raise is rent already.
    let stake = HouseholdStake {
        clock: 40,
        clock_over: 10,
        ..HouseholdStake::default()
    };
    assert_eq!(class_orientation::won_beyond_rent(80, &stake), Ok(60));
    let nobody = HouseholdStake {
        clock_over: 0,
        ..stake.clone()
    };
    assert_eq!(class_orientation::won_beyond_rent(80, &nobody), Ok(80));
    let no_work = HouseholdStake::default();
    assert_eq!(class_orientation::won_beyond_rent(80, &no_work), Ok(80));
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
    "(defvocabulary NodeType (BUSINESS HOUSEHOLD CLASS_BODY))
     (defvocabulary HyperedgeType (CLASS))
     (defenum ClassRelation (PROLETARIAT LABOUR_ARISTOCRACY LABOUR_RESERVE LUMPEN OWNERSHIP PUBLIC_REVENUE))
     (deffield class/relation enum ClassRelation)
     (deffield class/county-fips int extensive)
     (deffield class/persons int extensive :member NodeType/HOUSEHOLD)
     (deffield class/liberal int extensive :member NodeType/HOUSEHOLD)
     (deffield class/revolutionary int extensive :member NodeType/HOUSEHOLD)
     (deffield class/fascist int extensive :member NodeType/HOUSEHOLD)
     (deffield class/stranded int extensive :member NodeType/HOUSEHOLD)
     (deffield class/without int extensive :member NodeType/HOUSEHOLD)
     (deffield class/rent-share currency extensive :member NodeType/HOUSEHOLD)
     (deffield class-body/relation enum ClassRelation)
     (deffield class-body/county-fips int extensive)
     (deffield class-body/rent-share currency extensive)
     (deffield class-body/social-wage currency extensive)
     (deffield class-body/won-raise currency extensive)
     (deffield class-body/won-raise-in-rent currency extensive)
     (deffield class-body/comforts currency extensive)
     (deffield class-body/strike-pay currency extensive)
     (deffield class-body/home-share currency extensive)
     (deffield class-body/movement int intensive)
     (deffield class-body/movement-hours real extensive)
     (deffield class-body/repression-hours real extensive)
     (deffield class-body/rent-share-before currency extensive)
     (deffield class-body/social-wage-before currency extensive)
     (deffield class-body/won-raise-before currency extensive)
     (deffield class-body/comforts-before currency extensive)
     (deffield class-body/strike-pay-before currency extensive)
     (deffield class-body/home-share-before currency extensive)
     (deffield class-body/movement-hours-before real extensive)
     (deffield class-body/repression-hours-before real extensive)"
}

struct Fixture {
    graph: HypergraphStore,
    types: TypeEnv,
    enums: EnumRegistry,
    resolver: StableElementResolver,
}

impl Fixture {
    /// Both homes stand in the proletariat with ten persons each; in the labour aristocracy only
    /// the home elsewhere stands, with five, and the home at the won workplace with none. Each
    /// class has its body, which the opening seeds with its place and relation alone.
    fn new() -> Self {
        let mut classes = String::new();
        for (relation, tag, persons) in [
            ("PROLETARIAT", "proletariat", [10, 10]),
            ("LABOUR_ARISTOCRACY", "labour-aristocracy", [0, 5]),
        ] {
            let mut members = String::new();
            for (home, persons) in HOMES.iter().zip(persons) {
                write!(
                    members,
                    " (member NodeType/HOUSEHOLD {home} (class/persons {persons}) (class/liberal 0) \
                     (class/revolutionary 0) (class/fascist 0) (class/stranded 0) (class/without 0) (class/rent-share 0$))"
                )
                .expect("writing to a string cannot fail");
            }
            write!(
                classes,
                "\n(hyperedge class-{tag} HyperedgeType/CLASS (members{members}))\
                 \n(hyperedge-attr class-{tag} class/relation ClassRelation/{relation})\
                 \n(hyperedge-attr class-{tag} class/county-fips 26163)\
                 \n(node class-body-26163-{tag} NodeType/CLASS_BODY \
                 (class-body/relation ClassRelation/{relation}) (class-body/county-fips 26163))"
            )
            .expect("writing to a string cannot fail");
        }
        let source = format!(
            "(scenario {SCOPE} {declarations}
               (node plant NodeType/BUSINESS)
               (node home-won NodeType/HOUSEHOLD) (node home-elsewhere NodeType/HOUSEHOLD)
               {classes})",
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
        self.orient_with(receipts, &mut ClassHoursRegister::default())
    }

    fn orient_with(
        &mut self,
        receipts: OrientationReceipts<'_>,
        memory: &mut ClassHoursRegister,
    ) -> ClassOrientationEffects {
        class_orientation::apply_class_orientation(
            &mut self.graph,
            StaffingEffectContext {
                types: &self.types,
                enums: &self.enums,
                resolver: &self.resolver,
            },
            &composition(),
            receipts,
            memory,
        )
        .expect("the orientation applies")
    }

    fn node(&self, name: &str) -> NodeId {
        self.resolver
            .node_handle_by_local_name(name)
            .expect("the fixture names its nodes")
    }

    /// A money amount on a class body, in micro-units; `None` where it was never written.
    fn body_money(&self, tag: &str, field: &str) -> Option<i128> {
        self.graph
            .node_attribute_currency(self.node(&format!("class-body-26163-{tag}")), field)
            .ok()
            .map(Currency::micro_units)
    }

    /// A count on a class body; `None` where it was never written.
    fn body_count(&self, tag: &str, field: &str) -> Option<f64> {
        self.graph
            .node_attribute(self.node(&format!("class-body-26163-{tag}")), field)
            .ok()
    }

    /// A home's people in a class by how they lean, as its membership carries them.
    fn written(&self, tag: &str, home: &str) -> [f64; 4] {
        let class = self
            .resolver
            .hyperedge_handle_by_local_name(&format!("class-{tag}"))
            .expect("the fixture names its classes");
        class_orientation::LEANINGS.map(|field| {
            self.graph
                .membership_attribute(class, self.node(home), field)
                .expect("the membership carries its leanings")
        })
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

/// The stakes of the two homes: at the won workplace all ten are left out; elsewhere ten are, and five live off the
/// transfer, which paid them 100 beyond their own hours.
fn stakes(fixture: &Fixture) -> BTreeMap<NodeId, HouseholdStake> {
    let stake = |site, people, over, gain| HouseholdStake {
        clock: 40,
        clock_over: 40 * over / people,
        gain,
        at_work: BTreeMap::from([(
            site,
            Crew {
                people,
                over,
                own: 0,
            },
        )]),
        ..HouseholdStake::default()
    };
    BTreeMap::from([
        (fixture.node("home-won"), stake(won_site(), 10, 0, 0)),
        (
            fixture.node("home-elsewhere"),
            stake(other_site(), 15, 5, 100),
        ),
    ])
}

/// How the two homes lean under `movement`, with what the class layer `memory` holds.
fn led(movement: &Movement, memory: &mut ClassHoursRegister) -> [GroupLeaning; 2] {
    let mut fixture = Fixture::new();
    let stakes = stakes(&fixture);
    let labor = [
        paid_at("home-won", won_site(), 6, 40),
        paid_at("home-elsewhere", other_site(), 6, 45),
    ];
    let effects = fixture.orient_with(receipts(&stakes, &labor, &[], Some(movement)), memory);
    HOMES.map(|home| effects.leanings()[&fixture.node(home)])
}

#[test]
fn a_proven_movement_wins_those_it_meets_whom_the_transfer_misses() {
    let mut movement = movement(0, vec![]);
    movement.talked_with = BTreeMap::from([(won_site(), 4), (other_site(), 6)]);
    let mut memory = ClassHoursRegister::default();
    let [won, elsewhere] = led(&movement, &mut memory);
    assert_eq!(won.nothing_to_lose.revolutionary, 4, "it met four of ten");
    assert_eq!(
        elsewhere.nothing_to_lose.revolutionary, 4,
        "it met six of fifteen, and ten of the fifteen are left out"
    );
    assert_eq!(elsewhere.holding.revolutionary, 0, "the rest gain");
    assert_eq!(memory.workplaces[&other_site()].met, vec![6]);
    movement.came_through = false;
    let [won, _] = led(&movement, &mut ClassHoursRegister::default());
    assert_eq!(won.nothing_to_lose.revolutionary, 0);
}

/// A quarter of a group's homes joined where they live: a quarter of its people came over, once the movement has proven
/// itself, and they are counted where no member met anybody at work (ADR190).
#[test]
fn a_proven_movement_wins_the_people_of_the_homes_that_joined_where_they_live() {
    let homes = BTreeMap::from([(
        principal("home-won"),
        HomeStanding {
            households: 8,
            ..HomeStanding::default()
        },
    )]);
    let over = |came_through| {
        let mut movement = movement(0, vec![]);
        movement.came_through = came_through;
        movement.at_home = BTreeMap::from([(principal("home-won"), 2)]);
        let mut fixture = Fixture::new();
        let stakes = stakes(&fixture);
        let labor = [paid_at("home-won", won_site(), 6, 40)];
        let effects = fixture.orient(OrientationReceipts {
            homes: &homes,
            ..receipts(&stakes, &labor, &[], Some(&movement))
        });
        effects.leanings()[&fixture.node("home-won")]
            .nothing_to_lose
            .revolutionary
    };
    // Two and a half of its ten people, to the nearest one.
    assert_eq!((over(true), over(false)), (3, 0));
}

#[test]
fn those_who_lost_ground_split_by_who_met_them_at_work() {
    // Twenty-five periods remembered: thirteen at a paid 100 a person, then nothing but the 6 of this period.
    let mut paid = vec![100; 13];
    paid.extend([6; 12]);
    let mut memory = ClassHoursRegister {
        groups: BTreeMap::from([(
            principal("home-elsewhere"),
            GroupMemory {
                paid,
                ..GroupMemory::default()
            },
        )]),
        workplaces: BTreeMap::from([(
            other_site(),
            WorkplaceMemory {
                met: vec![6],
                won: BTreeMap::new(),
            },
        )]),
        ..ClassHoursRegister::default()
    };
    let [_, elsewhere] = led(&movement(0, vec![]), &mut memory);
    // 94 parts in 100 are gone, so four of the five it still pays are threatened; it had met two fifths of the place.
    assert_eq!(elsewhere.holding.revolutionary, 2);
    assert_eq!(elsewhere.holding.fascist, 2);
    assert_eq!(elsewhere.holding.liberal, 1);
}

/// End to end from the organization's book: the same world with and without a trade-union win at a member's workplace.
/// The raise makes going along pay more, so the movement keeps fewer of its members on the same fund.
#[test]
fn a_trade_union_win_makes_a_member_cost_the_movement_more() {
    let kept = |book: &OrganizationBook| {
        let mut movement = movement(70, Concession::of_book(book));
        movement.members.insert(principal("home-elsewhere"), 5);
        let mut fixture = Fixture::new();
        let stakes = stakes(&fixture);
        let labor = [paid_at("home-elsewhere", won_site(), 6, 40)];
        let effects = fixture.orient(receipts(&stakes, &labor, &[], Some(&movement)));
        effects.leanings()[&fixture.node("home-elsewhere")]
            .holding
            .revolutionary
    };
    // Going along pays each of the five 20, and the fund paid 70.
    assert_eq!(kept(&book(vec![])), 3);
    // 2 more an hour on 40 hours, of which a third is in the 100 already.
    assert_eq!(kept(&book(vec![contract(Some(StrikeLine::TradeUnion))])), 2);
    // The same raise won under no line is no credit either way.
    assert_eq!(kept(&book(vec![contract(None)])), 3);
}

#[test]
fn a_fund_that_could_keep_all_five_reaches_only_members() {
    // Each of the five stands to lose 20. Only the roster changes between the two runs.
    for members in [2, 5] {
        let mut movement = movement(100, vec![]);
        movement
            .members
            .insert(principal("home-elsewhere"), members);
        let [_, elsewhere] = led(&movement, &mut ClassHoursRegister::default());
        assert_eq!(elsewhere.holding.revolutionary, members);
    }
}

#[test]
fn every_membership_carries_its_own_people_by_how_they_lean() {
    let mut movement = movement(70, vec![]);
    movement.members.insert(principal("home-elsewhere"), 5);
    movement.talked_with = BTreeMap::from([(other_site(), 6)]);
    let mut fixture = Fixture::new();
    let stakes = stakes(&fixture);
    let labor = [paid_at("home-elsewhere", other_site(), 6, 45)];
    fixture.orient(receipts(&stakes, &labor, &[], Some(&movement)));
    assert_eq!(
        fixture.written("proletariat", "home-elsewhere"),
        [6.0, 4.0, 0.0, 0.0]
    );
    assert_eq!(
        fixture.written("labour-aristocracy", "home-elsewhere"),
        [2.0, 3.0, 0.0, 0.0]
    );
    assert_eq!(
        fixture.written("proletariat", "home-won"),
        [10.0, 0.0, 0.0, 0.0]
    );
}

/// The class body carries what the households whose persons stand in the class weigh, summed, so
/// the class screen can show the two sides each household compares: what going along keeps (its
/// rent share, its social wage and the won raise beyond it) and what the movement offers (its
/// comforts and its strike pay, after repression). The second period also carries the first's.
/// Asserts each money field of the body of `class`.
fn expect_money(fixture: &Fixture, class: &str, fields: &[(&str, i128)]) {
    for (field, amount) in fields {
        assert_eq!(fixture.body_money(class, field), Some(*amount), "{field}");
    }
}

/// Asserts each count field of the body of `class`.
fn expect_counts(fixture: &Fixture, class: &str, fields: &[(&str, f64)]) {
    for (field, value) in fields {
        assert_eq!(fixture.body_count(class, field), Some(*value), "{field}");
    }
}

#[test]
fn a_class_body_carries_what_its_households_weigh_and_what_they_weighed_the_period_before() {
    let mut fixture = Fixture::new();
    // The home at the won workplace: a quarter of its hours are worked by people who live off the transfer, which paid
    // them 100 beyond their own hours, and the State sent it 5.
    let stakes = BTreeMap::from([(
        fixture.node("home-won"),
        HouseholdStake {
            clock: 40,
            clock_over: 10,
            gain: 100,
            transfers: 5,
            ..HouseholdStake::default()
        },
    )]);
    let labor = [
        paid_at("home-won", won_site(), 6, 40),
        paid_at("home-elsewhere", other_site(), 6, 40),
    ];
    let tiers = [
        comforts("home-won", 6, 100),
        comforts("home-elsewhere", 6, 100),
    ];
    let first = Movement {
        organization_hours: 3,
        repression_hours: 4,
        ..movement(70, vec![concession(2, Credit::Order)])
    };
    fixture.orient(receipts(&stakes, &labor, &tiers, Some(&first)));
    // The proletariat holds both homes. The raise is 2 an hour on 40 hours, 80, of which a quarter
    // (20) is already in the rent share; it came out of the home's comforts (100 - 80 = 20).
    expect_money(
        &fixture,
        "proletariat",
        &[
            ("class-body/rent-share", 100),
            ("class-body/social-wage", 5),
            ("class-body/won-raise", 80),
            ("class-body/won-raise-in-rent", 20),
            ("class-body/comforts", 120),
            ("class-body/strike-pay", 140),
        ],
    );
    // The labour aristocracy holds the home elsewhere alone: the home at the won workplace has no
    // person in it.
    expect_money(
        &fixture,
        "labour-aristocracy",
        &[
            ("class-body/rent-share", 0),
            ("class-body/won-raise", 0),
            ("class-body/comforts", 100),
            ("class-body/strike-pay", 70),
        ],
    );
    // The movement as the period opened, the same on every body: proven, O and R in hours.
    expect_counts(
        &fixture,
        "proletariat",
        &[
            ("class-body/movement", 2.0),
            ("class-body/movement-hours", 3.0),
            ("class-body/repression-hours", 4.0),
        ],
    );
    // No period was read before this one, so nothing stands before it.
    assert_eq!(
        fixture.body_money("proletariat", "class-body/rent-share-before"),
        None
    );
    assert_eq!(
        fixture.body_count("proletariat", "class-body/movement-hours-before"),
        None
    );

    // The next period: no raise, less strike pay and more repression.
    let second = Movement {
        organization_hours: 3,
        repression_hours: 6,
        ..movement(50, vec![])
    };
    fixture.orient(receipts(&stakes, &labor, &tiers, Some(&second)));
    expect_money(
        &fixture,
        "proletariat",
        &[
            ("class-body/won-raise", 0),
            ("class-body/strike-pay", 100),
            ("class-body/comforts", 200),
            ("class-body/won-raise-before", 80),
            ("class-body/strike-pay-before", 140),
            ("class-body/comforts-before", 120),
            ("class-body/rent-share-before", 100),
            ("class-body/social-wage-before", 5),
        ],
    );
    expect_counts(
        &fixture,
        "proletariat",
        &[
            ("class-body/repression-hours", 6.0),
            ("class-body/repression-hours-before", 4.0),
            ("class-body/movement-hours-before", 3.0),
        ],
    );
}

#[test]
fn a_campaign_with_no_organization_weighs_no_movement_and_no_strike_pay() {
    let mut fixture = Fixture::new();
    let stakes = BTreeMap::new();
    let labor = [paid_at("home-won", won_site(), 6, 40)];
    let tiers = [comforts("home-won", 6, 100)];
    // A period with a movement first (70 to each of the two homes), so the period without one
    // must clear what it wrote.
    fixture.orient(receipts(
        &stakes,
        &labor,
        &tiers,
        Some(&movement(70, vec![])),
    ));
    expect_money(&fixture, "proletariat", &[("class-body/strike-pay", 140)]);
    fixture.orient(receipts(&stakes, &labor, &tiers, None));
    expect_counts(&fixture, "proletariat", &[("class-body/movement", 0.0)]);
    expect_money(&fixture, "proletariat", &[("class-body/strike-pay", 0)]);
}
