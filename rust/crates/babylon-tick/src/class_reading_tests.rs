//! The class reading on a small authored hypergraph: two workplaces, one company, three
//! households of one place, and the six class relations of that place. The second workplace
//! employs only home-a, and only where a test says so.
#![allow(
    clippy::float_cmp,
    reason = "these comparisons pin exact integer amounts carried in f64 slots"
)]

use super::{Cell, ClassReadingEffects, ClassReadingError, ClassReceipts, CLASS_READING_ID};
use crate::class_wage_hours::{HouseholdWageHours, HouseholdWindows, WageHours};
use crate::company_graph;
use crate::material_staffing::{
    HouseholdNodeBinding, StaffingComposition, StaffingEffectContext, StaffingMemberNodeBinding,
    StaffingNodeBinding,
};
use crate::material_world::WageSlice;
use babylon_bsl::scenario;
use babylon_bsl::typecheck::TypeEnv;
use babylon_bsl::types::EnumRegistry;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CompanyDistributionReceipt, CompanyId, FinalDemandPrincipalId,
    HouseholdLifecycleReceipt, LaborCompensation, MemberLaborUseReceipt, PlaceMoveReceipt,
    ProcessId, PublicAccountId, PublicBudgetReceipt, PublicTransferTreatment, ResidentAges,
    ShiftId, SiteId, StaffingMemberBinding, StaffingMemberId, StaffingMemberReceipt,
    StaffingPolicy, StaffingPoolBinding, StaffingPoolId, StaffingWorkSource, UnitId,
    WageAccrualReceipt,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const SCOPE: &str = "class/fixture";
const RELATIONS: [&str; 6] = [
    "PROLETARIAT",
    "LABOUR_ARISTOCRACY",
    "LABOUR_RESERVE",
    "LUMPEN",
    "OWNERSHIP",
    "PUBLIC_REVENUE",
];
const HOMES: [&str; 3] = ["home-a", "home-b", "home-c"];
/// The membership fields that carry money, each on the exact Currency lane.
const MONEY_FIELDS: [&str; 3] = ["workforce/wages", "owners/distributions", "class/income"];
/// A household abroad: in no place of the country, so in no class hyperedge.
const ABROAD: &str = "home-abroad";

fn company() -> CompanyId {
    CompanyId::from_bytes([7; 32])
}

fn company_name() -> String {
    let StableElementKey::Node { local_name, .. } = company_graph::company_key(SCOPE, company())
    else {
        unreachable!("a company key is a node key");
    };
    local_name
}

fn principal(home: &str) -> FinalDemandPrincipalId {
    if home == ABROAD {
        return FinalDemandPrincipalId::from_bytes([20; 32]);
    }
    let index = HOMES
        .iter()
        .position(|name| *name == home)
        .expect("the fixture names one of its homes");
    FinalDemandPrincipalId::from_bytes([u8::try_from(index).expect("three homes") + 10; 32])
}

fn site() -> SiteId {
    SiteId::from_bytes([1; 32])
}

/// The second workplace, where only home-a has a member.
fn second_site() -> SiteId {
    SiteId::from_bytes([2; 32])
}

/// home-a's member at the second workplace.
fn second_member_id() -> StaffingMemberId {
    StaffingMemberId::from_bytes([30; 32])
}

fn declarations() -> String {
    "(defvocabulary NodeType (BUSINESS HOUSEHOLD COMPANY SOCIAL_CLASS CLASS_BODY))
     (defvocabulary HyperedgeType (WORKFORCE OWNERS CLASS))
     (defenum ClassRelation (PROLETARIAT LABOUR_ARISTOCRACY LABOUR_RESERVE LUMPEN OWNERSHIP PUBLIC_REVENUE))
     (deffield workforce/employed int extensive :member NodeType/HOUSEHOLD)
     (deffield workforce/reserve int extensive :member NodeType/HOUSEHOLD)
     (deffield workforce/hours real extensive :member NodeType/HOUSEHOLD)
     (deffield workforce/wages currency extensive :member NodeType/HOUSEHOLD)
     (deffield owners/distributions currency extensive :member NodeType/HOUSEHOLD)
     (deffield class/relation enum ClassRelation)
     (deffield class/county-fips int extensive)
     (deffield class/persons int extensive :member NodeType/HOUSEHOLD)
     (deffield class/hours real extensive :member NodeType/HOUSEHOLD)
     (deffield class/income currency extensive :member NodeType/HOUSEHOLD)
     (deffield class/banded int extensive)
     (deffield class/hours-commanded real extensive :member NodeType/HOUSEHOLD)
     (deffield class/hours-unknown real extensive :member NodeType/HOUSEHOLD)
     (deffield class/units-unmeasured real extensive :member NodeType/HOUSEHOLD)
     (deffield class-body/relation enum ClassRelation)
     (deffield class-body/county-fips int extensive)
     (deffield class-body/persons int extensive)
     (deffield class-body/hours-given real extensive)
     (deffield class-body/hours-commanded real extensive)"
        .to_owned()
}

fn class_layer() -> String {
    let mut text = format!(
        "(hyperedge plant-workforce HyperedgeType/WORKFORCE (members plant
           (member NodeType/HOUSEHOLD home-a (workforce/employed 0) (workforce/reserve 0)
             (workforce/hours 0) (workforce/wages 0$))
           (member NodeType/HOUSEHOLD home-b (workforce/employed 0) (workforce/reserve 0)
             (workforce/hours 0) (workforce/wages 0$))))
         (hyperedge mill-workforce HyperedgeType/WORKFORCE (members mill
           (member NodeType/HOUSEHOLD home-a (workforce/employed 0) (workforce/reserve 0)
             (workforce/hours 0) (workforce/wages 0$))))
         (hyperedge firm-owners HyperedgeType/OWNERS (members {company}
           (member NodeType/HOUSEHOLD home-a (owners/distributions 0$))))",
        company = company_name()
    );
    for relation in RELATIONS {
        let tag = relation.to_lowercase().replace('_', "-");
        write!(
            text,
            "\n(hyperedge class-{tag} HyperedgeType/CLASS (members"
        )
        .expect("writing to a string cannot fail");
        // Every class membership is written whole: the wage-hours fields too, zero outside the
        // two wage-selling relations.
        let wage_hours =
            " (class/hours-commanded 0) (class/hours-unknown 0) (class/units-unmeasured 0)";
        for home in HOMES {
            write!(
                text,
                " (member NodeType/HOUSEHOLD {home} (class/persons 0) (class/hours 0) \
                 (class/income 0$){wage_hours})"
            )
            .expect("writing to a string cannot fail");
        }
        write!(
            text,
            "))\n(hyperedge-attr class-{tag} class/relation ClassRelation/{relation})\
             \n(hyperedge-attr class-{tag} class/county-fips 26163)"
        )
        .expect("writing to a string cannot fail");
        if relation == "LUMPEN" {
            text.push_str("\n(hyperedge-attr class-lumpen class/banded 0)");
        }
        // The class's own node, named by its place and relation, every amount zero at the opening.
        write!(
            text,
            "\n(node class-body-26163-{tag} NodeType/CLASS_BODY \
             (class-body/relation ClassRelation/{relation}) (class-body/county-fips 26163) \
             (class-body/persons 0) (class-body/hours-given 0) (class-body/hours-commanded 0))"
        )
        .expect("writing to a string cannot fail");
    }
    text
}

/// Whether the fixture graph carries the class hypergraph.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Class,
    Absent,
}

struct Fixture {
    graph: HypergraphStore,
    types: TypeEnv,
    enums: EnumRegistry,
    resolver: StableElementResolver,
}

impl Fixture {
    fn new(layer: Layer) -> Self {
        let source = format!(
            "(scenario {SCOPE} {declarations}
               (node plant NodeType/BUSINESS) (node mill NodeType/BUSINESS)
               (node {company} NodeType/COMPANY)
               (node home-a NodeType/HOUSEHOLD) (node home-b NodeType/HOUSEHOLD)
               (node home-c NodeType/HOUSEHOLD) (node {ABROAD} NodeType/HOUSEHOLD) {layer})",
            declarations = declarations(),
            company = company_name(),
            layer = if layer == Layer::Class {
                class_layer()
            } else {
                String::new()
            },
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

    fn context(&self) -> StaffingEffectContext<'_> {
        StaffingEffectContext {
            types: &self.types,
            enums: &self.enums,
            resolver: &self.resolver,
        }
    }

    fn read(&mut self, receipts: &Period) -> Result<ClassReadingEffects, ClassReadingError> {
        super::apply_class_reading(
            &mut self.graph,
            StaffingEffectContext {
                types: &self.types,
                enums: &self.enums,
                resolver: &self.resolver,
            },
            &composition(),
            receipts.view(),
        )
    }

    fn node(&self, name: &str) -> NodeId {
        self.resolver
            .node_handle_by_local_name(name)
            .expect("the fixture names its nodes")
    }

    fn hyperedge(&self, kind: &str, contains: NodeId) -> Vec<HyperedgeId> {
        self.graph
            .hyperedges_of(contains, kind)
            .expect("the fixture node exists")
    }

    /// One membership field. Money stands on the exact lane; the fixture's amounts are far
    /// below 2^53 micro-units, so each compares exactly as a binary64.
    fn membership(&self, hyperedge: HyperedgeId, home: &str, field: &str) -> f64 {
        if MONEY_FIELDS.contains(&field) {
            return exact(self.money(hyperedge, home, field));
        }
        self.graph
            .membership_attribute(hyperedge, self.node(home), field)
            .expect("the fixture membership carries the field")
    }

    /// One membership's money in micro-units, read from the exact lane.
    fn money(&self, hyperedge: HyperedgeId, home: &str, field: &str) -> i128 {
        self.graph
            .membership_attribute_currency(hyperedge, self.node(home), field)
            .expect("the fixture membership carries the amount")
            .micro_units()
    }

    fn workforce(&self, home: &str, field: &str) -> f64 {
        let plant = self.node("plant");
        let [edge] = self.hyperedge("WORKFORCE", plant)[..] else {
            panic!("the plant has one workforce");
        };
        self.membership(edge, home, field)
    }

    /// The three class amounts of one home in one relation.
    fn class(&self, relation: usize, home: &str) -> [f64; 3] {
        let edge = self.hyperedge("CLASS", self.node(home))[relation];
        ["class/persons", "class/hours", "class/income"]
            .map(|field| self.membership(edge, home, field))
    }

    /// One class body's three amounts: persons, hours given and hours back through wages.
    fn body(&self, relation: usize) -> [f64; 3] {
        let tag = RELATIONS[relation].to_lowercase().replace('_', "-");
        let node = self.node(&format!("class-body-26163-{tag}"));
        [
            "class-body/persons",
            "class-body/hours-given",
            "class-body/hours-commanded",
        ]
        .map(|field| {
            self.graph
                .node_attribute(node, field)
                .expect("a class body carries its amounts")
        })
    }

    /// Every class amount of every home, by relation and home.
    fn classes(&self) -> BTreeMap<(usize, &'static str), [f64; 3]> {
        let mut amounts = BTreeMap::new();
        for relation in 0..RELATIONS.len() {
            for home in HOMES {
                amounts.insert((relation, home), self.class(relation, home));
            }
        }
        amounts
    }
}

fn member_id(home: &str) -> StaffingMemberId {
    StaffingMemberId::from_bytes(principal(home).as_bytes())
}

fn member(home: &str, force: u64) -> StaffingMemberBinding {
    StaffingMemberBinding::try_new(
        member_id(home),
        principal(home),
        "county:26163"
            .parse::<EconomicLocation>()
            .expect("the fixture county parses"),
        force,
    )
    .expect("the fixture member is admitted")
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
        site(),
        UnitId::from_bytes([9; 32]),
        10,
        StaffingPolicy::one_period(160).expect("the fixture policy is admitted"),
        vec![StaffingWorkSource::Production(ProcessId::from_bytes(
            [2; 32],
        ))],
    )
    .expect("the fixture pool is admitted");
    let members = ["home-a", "home-b"]
        .into_iter()
        .zip([6, 4])
        .map(|(home, force)| {
            StaffingMemberNodeBinding::try_new(
                node_key(&format!("{home}-cell")),
                member(home, force),
            )
            .expect("the fixture cell is admitted")
        })
        .collect();
    let mill = StaffingPoolBinding::try_new(
        StaffingPoolId::from_bytes([2; 32]),
        second_site(),
        UnitId::from_bytes([9; 32]),
        4,
        StaffingPolicy::one_period(160).expect("the fixture policy is admitted"),
        vec![StaffingWorkSource::Production(ProcessId::from_bytes(
            [3; 32],
        ))],
    )
    .expect("the fixture pool is admitted");
    let mill_member = StaffingMemberNodeBinding::try_new(
        node_key("home-a-mill-cell"),
        StaffingMemberBinding::try_new(
            second_member_id(),
            principal("home-a"),
            "county:26163"
                .parse::<EconomicLocation>()
                .expect("the fixture county parses"),
            4,
        )
        .expect("the fixture member is admitted"),
    )
    .expect("the fixture cell is admitted");
    StaffingComposition::try_new(vec![
        StaffingNodeBinding::try_new(node_key("plant"), pool, members)
            .expect("the fixture workplace is admitted"),
        StaffingNodeBinding::try_new(node_key("mill"), mill, vec![mill_member])
            .expect("the fixture workplace is admitted"),
    ])
    .expect("the fixture composition is admitted")
    .with_households(
        HOMES
            .iter()
            .chain([&ABROAD])
            .map(|home| {
                HouseholdNodeBinding::try_new(principal(home), node_key(home))
                    .expect("the fixture household is admitted")
            })
            .collect(),
    )
    .expect("the fixture households are admitted")
}

fn money(micro_units: i128) -> Currency {
    Currency::from_micro_units(micro_units)
}

/// Each home's closing households, in fixture order with the home abroad last. home-a, the
/// owners, is the top tenth of the place's households.
const HOUSEHOLDS: [u64; 4] = [10, 6, 3, 2];

/// One home's closing population: `working_age` residents aged 18 to 64 beside two of each
/// other age band.
fn lifecycle(
    period: u64,
    home: &str,
    households: u64,
    working_age: u64,
) -> HouseholdLifecycleReceipt {
    let ages = ResidentAges {
        under_16: 2,
        age_16_17: 2,
        age_18_64: working_age,
        age_65_plus: 2,
    };
    HouseholdLifecycleReceipt {
        principal_id: principal(home),
        period,
        opening: ages,
        closing: ages,
        births: 0,
        deaths: ResidentAges::default(),
        reached_16: 0,
        reached_18: 0,
        reached_65: 0,
        opening_households: households,
        closing_households: households,
        from_jail: 0,
    }
}

/// One period's receipts: per home (employed, reserve, attended hours, wage micro-units),
/// home-a's distribution, home-c's public transfer and each home's working-age residents.
struct Period {
    staffing: Vec<StaffingMemberReceipt>,
    labor: Vec<MemberLaborUseReceipt>,
    wages: Vec<WageAccrualReceipt>,
    distributions: Vec<CompanyDistributionReceipt>,
    budgets: Vec<PublicBudgetReceipt>,
    adjustments: Vec<AdjustmentReceipt>,
    lifecycle: Vec<HouseholdLifecycleReceipt>,
    /// The hours each home's wages brought back; none unless a test sets them.
    wage_hours: HouseholdWageHours,
    /// Each home's window totals; none unless a test sets them.
    windows: HouseholdWindows,
}

impl Period {
    fn new(
        period: u64,
        cells: [(&'static str, u64, u64, u64, i128); 2],
        distribution: i128,
        transfer: i128,
        working_age: [u64; 4],
    ) -> Self {
        let mut result = Self {
            staffing: vec![],
            labor: vec![],
            wages: vec![],
            distributions: vec![],
            budgets: vec![],
            adjustments: vec![],
            lifecycle: HOMES
                .iter()
                .chain([&ABROAD])
                .zip(HOUSEHOLDS.into_iter().zip(working_age))
                .map(|(home, (households, adults))| lifecycle(period, home, households, adults))
                .collect(),
            wage_hours: HouseholdWageHours::new(),
            windows: HouseholdWindows::new(),
        };
        for (home, employed, reserve, hours, wages) in cells {
            result.staffing.push(StaffingMemberReceipt {
                period,
                pool_id: StaffingPoolId::from_bytes([1; 32]),
                site_id: site(),
                unit_id: UnitId::from_bytes([9; 32]),
                member: member(home, employed + reserve),
                hours_per_person: 160,
                opening_employed: employed,
                opening_reserve: reserve,
                hires: 0,
                separations: 0,
                closing_employed: employed,
                closing_reserve: reserve,
                next_opening_hours: employed * 160,
            });
            let rate = money(wages / i128::from(hours.max(1)));
            result.labor.push(MemberLaborUseReceipt {
                member_id: member_id(home),
                site_id: site(),
                unit_id: UnitId::from_bytes([9; 32]),
                payee: principal(home),
                compensation: LaborCompensation::Wage(rate),
                period,
                available_hours: hours + 5,
                planned_hours: hours + 5,
                unplanned_hours: 0,
                attended_hours: hours,
                // Unfunded planned hours were never on the clock, so the reading leaves them out.
                unattended_hours: 5,
                production_hours: 0,
                handling_hours: 0,
                maintenance_hours: 0,
                installation_hours: 0,
                idle_hours: hours,
                accrued_wages: money(wages),
                production_wages: money(0),
                handling_wages: money(0),
                maintenance_wages: money(0),
                installation_wages: money(0),
                idle_wages: money(wages),
            });
            result.wages.push(WageAccrualReceipt {
                shift: ShiftId::from_bytes(principal(home).as_bytes()),
                employer: AccountId::Site(site()),
                payee: AccountId::Household(principal(home)),
                period,
                obligated_hours: hours,
                amount: money(wages),
            });
        }
        result.distributions.push(CompanyDistributionReceipt {
            period,
            company: company(),
            beneficiary: AccountId::Household(principal("home-a")),
            weight: 1,
            total_weight: 2,
            eligible_earnings: money(distribution * 2),
            protected_contributions: money(0),
            declared: money(distribution),
            paid: money(distribution),
        });
        // A distribution to a company account is not a household's revenue.
        result.distributions.push(CompanyDistributionReceipt {
            period,
            company: company(),
            beneficiary: AccountId::Company(CompanyId::from_bytes([8; 32])),
            weight: 1,
            total_weight: 2,
            eligible_earnings: money(distribution * 2),
            protected_contributions: money(0),
            declared: money(distribution),
            paid: money(distribution),
        });
        result.budgets.push(PublicBudgetReceipt {
            period,
            public_account: PublicAccountId::from_bytes([3; 32]),
            recipient: AccountId::Household(principal("home-c")),
            treatment: PublicTransferTreatment::HouseholdIncomeSupport,
            priority: 1,
            requested: money(transfer),
            paid: money(transfer),
            unfunded: money(0),
        });
        result
    }

    fn first() -> Self {
        Self::new(
            1,
            [
                ("home-a", 5, 1, 800, 16_000_000_000),
                ("home-b", 2, 2, 320, 6_400_000_000),
            ],
            3_000_000_000,
            1_500_000_000,
            [20, 10, 5, 4],
        )
    }

    fn second() -> Self {
        Self::new(
            2,
            [
                ("home-a", 6, 0, 960, 19_200_000_000),
                ("home-b", 1, 3, 160, 3_200_000_000),
            ],
            0,
            2_500_000_000,
            [20, 10, 7, 4],
        )
    }

    fn view(&self) -> ClassReceipts<'_> {
        ClassReceipts {
            staffing_members: &self.staffing,
            member_labor_use: &self.labor,
            wage_accruals: &self.wages,
            company_distributions: &self.distributions,
            public_budgets: &self.budgets,
            adjustments: &self.adjustments,
            household_lifecycle: &self.lifecycle,
            wage_hours: &self.wage_hours,
            windows: &self.windows,
        }
    }

    /// The first period, with persons moved from home-b's people looking for work to work with home-a's
    /// member.
    fn with_a_move(persons: u64) -> Self {
        let mut period = Self::first();
        let pool = StaffingPoolId::from_bytes([1; 32]);
        period
            .adjustments
            .push(AdjustmentReceipt::PlaceMove(PlaceMoveReceipt {
                period: 1,
                host_pool: pool,
                host_member: member_id("home-a"),
                from_pool: pool,
                from_member: member_id("home-b"),
                household_id: principal("home-b"),
                persons,
                covered_age: None,
            }));
        period
    }

    /// The same period with each home's micro-hours back through wages beside its attended hours,
    /// as the first period of its window: the window holds these hours back and the period's wages.
    fn with_wage_hours(mut self, homes: &[(&str, u128)]) -> Self {
        for (home, commanded) in homes {
            self.wage_hours.insert(
                principal(home),
                WageHours {
                    commanded: *commanded,
                    unknown: 7,
                    unmeasured_units: 11,
                    visited: 0,
                },
            );
            let wages = self
                .wages
                .iter()
                .filter(|row| row.payee == AccountId::Household(principal(home)))
                .map(|row| u128::try_from(row.amount.micro_units()).expect("a wage"))
                .sum();
            self.with_window(home, *commanded, wages);
        }
        self
    }

    /// Set one home's window totals.
    fn with_window(&mut self, home: &str, back_work: u128, wages: u128) {
        self.windows
            .insert(principal(home), WageSlice { back_work, wages });
    }

    /// home-a's member also at the mill: `employed` at work for `hours` on the clock and `wages`.
    fn with_the_mill(mut self, employed: u64, hours: u64, wages: i128) -> Self {
        let period = self.staffing[0].period;
        let mut staffing = self.staffing[0].clone();
        staffing.pool_id = StaffingPoolId::from_bytes([2; 32]);
        staffing.site_id = second_site();
        staffing.member = StaffingMemberBinding::try_new(
            second_member_id(),
            principal("home-a"),
            "county:26163"
                .parse::<EconomicLocation>()
                .expect("the fixture county parses"),
            employed,
        )
        .expect("the fixture member is admitted");
        (staffing.opening_employed, staffing.closing_employed) = (employed, employed);
        (staffing.opening_reserve, staffing.closing_reserve) = (0, 0);
        self.staffing.push(staffing);
        let mut labor = self.labor[0].clone();
        labor.member_id = second_member_id();
        labor.site_id = second_site();
        (labor.attended_hours, labor.idle_hours) = (hours, hours);
        (labor.accrued_wages, labor.idle_wages) = (money(wages), money(wages));
        self.labor.push(labor);
        self.wages.push(WageAccrualReceipt {
            shift: ShiftId::from_bytes([31; 32]),
            employer: AccountId::Site(second_site()),
            payee: AccountId::Household(principal("home-a")),
            period,
            obligated_hours: hours,
            amount: money(wages),
        });
        self
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "the fixture's amounts are far below 2^53, so each is exact in f64"
)]
fn exact(value: i128) -> f64 {
    value as f64
}

#[test]
fn each_relation_reads_its_own_receipts_and_conserves_them() {
    let mut fixture = Fixture::new(Layer::Class);
    let period = Period::first();
    let effects = fixture.read(&period).expect("a well-formed period is read");
    assert_eq!(fixture.workforce("home-a", "workforce/employed"), 5.0);
    assert_eq!(fixture.workforce("home-a", "workforce/reserve"), 1.0);
    assert_eq!(
        fixture.workforce("home-a", "workforce/hours"),
        800.0,
        "hours on the clock are the attended hours, worked or idle"
    );
    assert_eq!(fixture.workforce("home-b", "workforce/reserve"), 2.0);

    let wage_total: i128 = period.wages.iter().map(|r| r.amount.micro_units()).sum();
    let read_wages: f64 = ["home-a", "home-b"]
        .iter()
        .map(|home| fixture.workforce(home, "workforce/wages"))
        .sum();
    assert_eq!(
        read_wages,
        exact(wage_total),
        "wages are conserved in micro-units"
    );

    let firm = fixture.node(&company_name());
    let [owners] = fixture.hyperedge("OWNERS", firm)[..] else {
        panic!("the firm has one owners hyperedge");
    };
    let household_distributions: i128 = period
        .distributions
        .iter()
        .filter(|r| matches!(r.beneficiary, AccountId::Household(_)))
        .map(|r| r.paid.micro_units())
        .sum();
    assert_eq!(
        fixture.membership(owners, "home-a", "owners/distributions"),
        exact(household_distributions)
    );

    let classes = fixture.classes();
    let total = |relation: usize, slot: usize| -> f64 {
        HOMES
            .iter()
            .map(|home| classes[&(relation, *home)][slot])
            .sum()
    };
    let reserve: u64 = period.staffing.iter().map(|r| r.closing_reserve).sum();
    assert_eq!(total(2, 0), exact(i128::from(reserve)), "reserve persons");
    assert_eq!(
        total(2, 1) + total(2, 2),
        0.0,
        "the reserve has no hours or income"
    );
    assert_eq!(
        total(4, 2),
        exact(household_distributions),
        "ownership income"
    );
    assert_eq!(
        total(4, 0),
        0.0,
        "ownership is a money relation with no persons"
    );
    let transfers: i128 = period.budgets.iter().map(|r| r.paid.micro_units()).sum();
    assert_eq!(total(5, 2), exact(transfers), "public revenue income");
    let employed: u64 = period.staffing.iter().map(|r| r.closing_employed).sum();
    assert_eq!(
        total(PROLETARIAT, 0) + total(ARISTOCRACY, 0),
        exact(i128::from(employed)),
        "every employed person stands in one wage-selling relation"
    );
    assert_eq!(
        total(PROLETARIAT, 2) + total(ARISTOCRACY, 2),
        exact(wage_total),
        "the wage-selling relations carry every wage"
    );
    assert_eq!(
        total(ARISTOCRACY, 0),
        0.0,
        "with no hours back through wages no one is bribed"
    );
    assert!(
        !effects.writes().is_empty()
            && effects
                .audit_receipts()
                .iter()
                .all(|receipt| receipt.rule_id == CLASS_READING_ID),
        "every amount is a recorded motion of the class reading"
    );
}

#[test]
fn a_move_between_places_changes_the_counts_of_both() {
    let mut plain = Fixture::new(Layer::Class);
    plain.read(&Period::first()).expect("the period is read");
    let mut moved = Fixture::new(Layer::Class);
    moved
        .read(&Period::with_a_move(2))
        .expect("the period with a move is read");
    // The member receipts close before the move: home-a 5 at work and 1 looking, home-b 2 and 2.
    assert_eq!(plain.workforce("home-a", "workforce/employed"), 5.0);
    assert_eq!(plain.workforce("home-b", "workforce/reserve"), 2.0);
    assert_eq!(moved.workforce("home-a", "workforce/employed"), 7.0);
    assert_eq!(moved.workforce("home-a", "workforce/reserve"), 1.0);
    assert_eq!(moved.workforce("home-b", "workforce/employed"), 2.0);
    assert_eq!(moved.workforce("home-b", "workforce/reserve"), 0.0);
    assert_ne!(
        plain.classes(),
        moved.classes(),
        "the class counts follow where people ended"
    );
}

#[test]
fn a_move_of_more_than_were_looking_refuses() {
    let mut fixture = Fixture::new(Layer::Class);
    assert!(matches!(
        fixture.read(&Period::with_a_move(3)),
        Err(ClassReadingError::Unplaced(_))
    ));
}

#[test]
fn a_period_reads_only_its_own_receipts() {
    let mut carried = Fixture::new(Layer::Class);
    carried
        .read(&Period::first())
        .expect("the first period is read");
    carried
        .read(&Period::second())
        .expect("the second period is read");
    let mut fresh = Fixture::new(Layer::Class);
    fresh
        .read(&Period::second())
        .expect("the second period alone is read");
    assert_eq!(
        carried.classes(),
        fresh.classes(),
        "no class amount carries over from the first period"
    );
    assert_eq!(
        carried.graph.state_hash().expect("hashes"),
        fresh.graph.state_hash().expect("hashes"),
        "the whole graph after period two depends only on period two"
    );
    assert_eq!(
        carried.class(4, "home-a"),
        [0.0, 0.0, 0.0],
        "a period without distributions leaves ownership outside"
    );
}

#[test]
fn a_graph_without_the_class_layer_is_untouched() {
    let mut fixture = Fixture::new(Layer::Absent);
    let before = fixture.graph.state_hash().expect("hashes");
    let effects = fixture
        .read(&Period::first())
        .expect("a graph without the class layer reads nothing");
    assert!(effects.writes().is_empty() && effects.audit_receipts().is_empty());
    assert_eq!(fixture.graph.state_hash().expect("hashes"), before);
}

#[test]
fn an_amount_with_no_membership_to_carry_it_refuses() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    // home-c has no membership in the plant's workforce.
    period.wages[0].payee = AccountId::Household(principal("home-c"));
    let before = fixture.graph.state_hash().expect("hashes");
    assert_eq!(
        fixture.read(&period).map(|_| ()),
        Err(ClassReadingError::Unplaced("WORKFORCE")),
        "a wage the hypergraph cannot carry would break conservation"
    );
    assert_eq!(
        fixture.graph.state_hash().expect("hashes"),
        before,
        "the refusal comes before the first write"
    );
}

#[test]
fn the_same_period_reads_to_the_same_graph() {
    let mut first = Fixture::new(Layer::Class);
    let mut second = Fixture::new(Layer::Class);
    first.read(&Period::first()).expect("read");
    second.read(&Period::first()).expect("read");
    assert_eq!(
        first.graph.state_hash().expect("hashes"),
        second.graph.state_hash().expect("hashes")
    );
}

#[test]
fn money_no_binary64_holds_is_carried_exactly() {
    // The pooled household of a counterpart abroad is paid $319.5 billion in one period by one
    // workplace. One micro-unit more than the measured amount is odd and over 2^53: its
    // binary64 would be 319,502,463,680,743,232.
    let large = 319_502_463_680_743_201_i128;
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    period.wages[0].amount = money(large);
    let before = fixture.workforce("home-a", "workforce/hours");
    let effects = fixture.read(&period).expect("money is carried exactly");
    let plant = fixture.node("plant");
    let [workforce] = fixture.hyperedge("WORKFORCE", plant)[..] else {
        panic!("the plant has one workforce");
    };
    assert_eq!(fixture.money(workforce, "home-a", "workforce/wages"), large);
    // The same wages are the income of the wage-selling relation the household reads.
    let home = fixture.node("home-a");
    let income: i128 = fixture
        .hyperedge("CLASS", home)
        .into_iter()
        .take(2)
        .map(|class| fixture.money(class, "home-a", "class/income"))
        .sum();
    assert_eq!(income, large);
    assert!(
        fixture
            .graph
            .membership_attribute(workforce, home, "workforce/wages")
            .is_err(),
        "no binary64 slot carries the wages"
    );
    assert!(effects.writes().iter().any(|record| matches!(
        &record.write,
        babylon_bsl::write_log::Write::MembershipCurrencyAttribute { field, value, .. }
            if field == "workforce/wages" && value.micro_units() == large
    )));
    assert!(before.abs() < f64::EPSILON);
}

#[test]
fn hours_no_binary64_holds_refuse() {
    // Hours stay in binary64 slots. An odd count of micro-hours over 2^53 has no exact slot.
    let mut fixture = Fixture::new(Layer::Class);
    let period = Period::first().with_wage_hours(&[("home-a", (1_u128 << 53) + 1)]);
    assert_eq!(
        fixture.read(&period).map(|_| ()),
        Err(ClassReadingError::Arithmetic),
        "an amount the slot cannot hold exactly refuses rather than rounds"
    );
}

#[test]
fn a_household_abroad_stands_in_no_place_class() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    period.budgets[0].recipient = AccountId::Household(principal(ABROAD));
    fixture
        .read(&period)
        .expect("a household outside every place is not a class member of any place");
    let public: f64 = HOMES.iter().map(|home| fixture.class(5, home)[2]).sum();
    assert_eq!(
        public, 0.0,
        "no place's public revenue carries a transfer paid abroad"
    );
}

const LUMPEN: usize = 3;

#[test]
fn the_lumpen_are_the_bottom_half_s_adults_outside_every_labour_relation() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    period.lifecycle[1] = lifecycle(1, "home-b", 6, 6_004);
    period.lifecycle[2] = lifecycle(1, "home-c", 3, 5_000);
    fixture.read(&period).expect("a well-formed period is read");
    // The place's 19 households: owners 10 (top 1% one, next 9% nine), the rest 9 (next 40% four,
    // bottom 50% five). home-b's four households in the labour force are the next 40%; its two
    // others and home-c's three are the bottom 50%.
    assert_eq!(
        super::place_bands(
            &fixture.graph,
            fixture.context(),
            &composition(),
            period.view()
        )
        .expect("the place obeys the rule of thirds"),
        vec![Some([1, 9, 4, 5])],
        "the band totals of the place are the rule of thirds"
    );
    // home-b: 6,004 working-age adults, 4 in the labour force. Of the 6,000 outside it 640 in 10,000
    // do no housework, study nothing, can work and have not retired: 384, over its households 2 in the
    // bottom 50% and 4 above, so 128 lumpen. home-c: 5,000 outside, 320 excluded, every household in the
    // bottom 50%. Every owner household of home-a is in the top tenth.
    assert_eq!(fixture.class(LUMPEN, "home-a"), [0.0, 0.0, 0.0]);
    assert_eq!(fixture.class(LUMPEN, "home-b"), [128.0, 0.0, 0.0]);
    assert_eq!(fixture.class(LUMPEN, "home-c"), [320.0, 0.0, 0.0]);
}

#[test]
fn the_lumpen_are_read_fresh_each_period() {
    let mut fixture = Fixture::new(Layer::Class);
    fixture
        .read(&Period::first())
        .expect("the first period is read");
    let mut second = Period::second();
    second.lifecycle[2] = lifecycle(2, "home-c", 3, 7_000);
    fixture.read(&second).expect("the second period is read");
    assert_eq!(
        fixture.class(LUMPEN, "home-c"),
        [448.0, 0.0, 0.0],
        "the second period's working-age adults, not the first's"
    );
}

#[test]
fn a_group_straddling_two_bands_is_apportioned_by_its_band_households() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    // home-b: 7,004 working-age adults, 7,000 of them outside the labour force and 448 excluded, over 2
    // bottom-50% and 4 next-40% households: 448 x 2 / 6 is 149 and a third, and the larger remainder takes
    // the leftover person upward.
    period.lifecycle[1] = lifecycle(1, "home-b", 6, 7_004);
    fixture.read(&period).expect("a well-formed period is read");
    assert_eq!(fixture.class(LUMPEN, "home-b"), [149.0, 0.0, 0.0]);
    // A labour force larger than the working-age adults leaves no one excluded.
    let mut fixture = Fixture::new(Layer::Class);
    period.lifecycle[1] = lifecycle(1, "home-b", 6, 3);
    fixture.read(&period).expect("a well-formed period is read");
    assert_eq!(fixture.class(LUMPEN, "home-b"), [0.0, 0.0, 0.0]);
}

#[test]
fn a_place_household_with_no_ages_refuses() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    period.lifecycle.remove(2);
    assert_eq!(
        fixture.read(&period).map(|_| ()),
        Err(ClassReadingError::Unaged(fixture.node("home-c"))),
        "without its working-age count a household's lumpen cannot be read"
    );
}

#[test]
fn a_place_that_cannot_obey_the_rule_of_thirds_has_no_lumpen() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    // home-a's six people in the labour force fill its six households, so no owner household is
    // outside it and the top 1% cannot be taken.
    period.lifecycle[0] = lifecycle(1, "home-a", 6, 20);
    assert_eq!(
        super::place_bands(
            &fixture.graph,
            fixture.context(),
            &composition(),
            period.view()
        ),
        Ok(vec![None]),
        "the place is not banded"
    );
    fixture
        .read(&period)
        .expect("the place's other relations are still read");
    for home in HOMES {
        assert_eq!(fixture.class(LUMPEN, home), [0.0, 0.0, 0.0]);
    }
}

const PROLETARIAT: usize = 0;
const ARISTOCRACY: usize = 1;
/// One hour in the ledger's micro-hours.
const HOUR: u128 = 1_000_000;

impl Fixture {
    /// One home's workforce field, zero for a home outside the plant's workforce.
    fn workforce_or_zero(&self, home: &str, field: &str) -> f64 {
        if home == "home-c" {
            0.0
        } else {
            self.workforce(home, field)
        }
    }

    /// The three wage-hours amounts of one home in one wage-selling relation.
    fn wage_hours(&self, relation: usize, home: &str) -> [f64; 3] {
        let edge = self.hyperedge("CLASS", self.node(home))[relation];
        [
            "class/hours-commanded",
            "class/hours-unknown",
            "class/units-unmeasured",
        ]
        .map(|field| self.membership(edge, home, field))
    }
}

#[test]
fn a_wage_seller_is_bribed_only_when_its_wages_bring_back_more_hours_than_it_gave() {
    // home-a attended 800 hours and home-b 320 in the first period.
    let mut fixture = Fixture::new(Layer::Class);
    let period =
        Period::first().with_wage_hours(&[("home-a", 800 * HOUR), ("home-b", 320 * HOUR + 1)]);
    fixture.read(&period).expect("a well-formed period is read");
    assert_eq!(
        fixture.class(PROLETARIAT, "home-a"),
        [5.0, 800.0, 16_000_000_000.0],
        "as many hours back as given is no bribe"
    );
    assert_eq!(fixture.class(ARISTOCRACY, "home-a"), [0.0, 0.0, 0.0]);
    assert_eq!(
        fixture.class(ARISTOCRACY, "home-b"),
        [2.0, 320.0, 6_400_000_000.0],
        "one micro-hour beyond the hours given is the bribe"
    );
    assert_eq!(fixture.class(PROLETARIAT, "home-b"), [0.0, 0.0, 0.0]);
    assert_eq!(
        fixture.wage_hours(PROLETARIAT, "home-a"),
        [exact(800_000_000), 7.0, 11.0],
        "the hours back through wages stand beside the hours given, with what is unknown"
    );
    assert_eq!(
        fixture.wage_hours(ARISTOCRACY, "home-b"),
        [exact(320_000_001), 7.0, 11.0]
    );
    assert_eq!(fixture.wage_hours(ARISTOCRACY, "home-a"), [0.0; 3]);
    assert_eq!(fixture.wage_hours(PROLETARIAT, "home-b"), [0.0; 3]);

    // The comparison flips when the hours move the other way.
    let period =
        Period::first().with_wage_hours(&[("home-a", 800 * HOUR + 1), ("home-b", 320 * HOUR)]);
    fixture.read(&period).expect("a well-formed period is read");
    assert_eq!(
        fixture.class(ARISTOCRACY, "home-a"),
        [5.0, 800.0, 16_000_000_000.0]
    );
    assert_eq!(fixture.class(PROLETARIAT, "home-a"), [0.0, 0.0, 0.0]);
    assert_eq!(
        fixture.class(PROLETARIAT, "home-b"),
        [2.0, 320.0, 6_400_000_000.0]
    );
    assert_eq!(fixture.class(ARISTOCRACY, "home-b"), [0.0, 0.0, 0.0]);
    for home in HOMES {
        assert_eq!(
            fixture.class(PROLETARIAT, home)[0] + fixture.class(ARISTOCRACY, home)[0],
            fixture.workforce_or_zero(home, "workforce/employed"),
            "{home}: its employed persons stand in exactly one wage-selling relation"
        );
    }
}

#[test]
fn the_reading_keeps_nothing_of_a_period_beyond_the_window_it_is_given() {
    let mut fixture = Fixture::new(Layer::Class);
    fixture
        .read(&Period::first().with_wage_hours(&[("home-a", 801 * HOUR)]))
        .expect("the first period is read");
    fixture
        .read(&Period::second())
        .expect("the second period is read");
    assert_eq!(
        fixture.class(ARISTOCRACY, "home-a"),
        [0.0, 0.0, 0.0],
        "without hours back or a window, the first period's bribe does not carry into the second"
    );
    assert_eq!(
        fixture.class(PROLETARIAT, "home-a"),
        [6.0, 960.0, 19_200_000_000.0]
    );
    assert_eq!(fixture.wage_hours(PROLETARIAT, "home-a"), [0.0; 3]);
}

#[test]
fn hours_back_through_wages_with_no_membership_to_carry_them_refuse() {
    let mut fixture = Fixture::new(Layer::Class);
    let mut period = Period::first();
    period.wage_hours.insert(
        FinalDemandPrincipalId::from_bytes([99; 32]),
        WageHours {
            commanded: HOUR,
            ..WageHours::default()
        },
    );
    assert!(
        matches!(
            fixture.read(&period),
            Err(ClassReadingError::UnknownHousehold(_))
        ),
        "hours back to a household no node binding owns refuse"
    );
}

impl Fixture {
    /// Whether the place's `LUMPEN` hyperedge reads its households banded by the rule of thirds.
    fn banded(&self) -> f64 {
        let edge = self.hyperedge("CLASS", self.node("home-a"))[LUMPEN];
        self.graph
            .hyperedge_attribute(edge, "class/banded")
            .expect("the lumpen hyperedge carries its banding")
    }
}

#[test]
fn a_place_says_whether_its_households_were_banded() {
    let mut fixture = Fixture::new(Layer::Class);
    fixture
        .read(&Period::first())
        .expect("a well-formed period is read");
    assert_eq!(
        fixture.banded(),
        1.0,
        "a place that obeys the rule of thirds is banded"
    );
    let mut period = Period::second();
    // As in the unbanded test: the owners' labour force fills all their households.
    period.lifecycle[0] = lifecycle(2, "home-a", 6, 20);
    fixture
        .read(&period)
        .expect("an unbanded place is still read");
    assert_eq!(
        fixture.banded(),
        0.0,
        "a place the rule of thirds cannot band says so, fresh each period"
    );
    for home in HOMES {
        assert_eq!(fixture.class(LUMPEN, home), [0.0, 0.0, 0.0]);
    }
}

#[test]
fn a_visits_hours_stand_on_no_clock_and_are_written_as_unknown_with_the_largest_cell() {
    // home-a attended 800 hours at its workplace; its wages brought back one micro-hour more.
    let bribed = Period::first().with_wage_hours(&[("home-a", 800 * HOUR + 1), ("home-b", 3)]);
    let mut visited = Period::first().with_wage_hours(&[("home-a", 800 * HOUR + 1), ("home-b", 3)]);
    visited
        .wage_hours
        .get_mut(&principal("home-a"))
        .expect("home-a has wage hours")
        .visited = 2 * HOUR;

    let mut fixture = Fixture::new(Layer::Class);
    fixture.read(&bribed).expect("the period is read");
    assert_eq!(
        fixture.wage_hours(ARISTOCRACY, "home-a"),
        [800_000_001.0, 7.0, 11.0]
    );
    let unvisited = fixture.wage_hours(PROLETARIAT, "home-b");
    let unvisited_class = fixture.class(PROLETARIAT, "home-b");

    let mut fixture = Fixture::new(Layer::Class);
    fixture.read(&visited).expect("the visited period is read");
    assert_eq!(
        fixture.class(ARISTOCRACY, "home-a"),
        [5.0, 800.0, 16_000_000_000.0],
        "the cell is classed by its own hours on the clock; the visit's wage is in the window"
    );
    assert_eq!(
        fixture.wage_hours(ARISTOCRACY, "home-a"),
        [800_000_001.0, 2_000_007.0, 11.0],
        "the unknown hours rise by exactly the visit's hours, on the relation of its cell"
    );
    assert_eq!(fixture.wage_hours(PROLETARIAT, "home-a"), [0.0; 3]);
    assert_eq!(fixture.wage_hours(PROLETARIAT, "home-b"), unvisited);
    assert_eq!(fixture.class(PROLETARIAT, "home-b"), unvisited_class);
    // The visit's hours are given where they are written: home-a's cell reads the labour
    // aristocracy by its window, so its 800 hours on the clock and 2 on the visit are that body's,
    // and the proletariat's are home-b's 320.
    assert_eq!(
        fixture.body(ARISTOCRACY)[1],
        exact(802_000_000),
        "the class body counts the visit's hours among the hours given"
    );
    assert_eq!(fixture.body(PROLETARIAT)[1], exact(320_000_000));

    visited
        .wage_hours
        .get_mut(&principal("home-a"))
        .expect("home-a has wage hours")
        .visited = u128::MAX;
    assert!(
        matches!(
            Fixture::new(Layer::Class).read(&visited),
            Err(ClassReadingError::Arithmetic)
        ),
        "visited hours that leave the exact range refuse"
    );
}

#[test]
fn each_class_body_carries_the_sums_of_its_class() {
    // home-a gave 800 hours and got as many back; home-b gave 320 and got one micro-hour more.
    let mut fixture = Fixture::new(Layer::Class);
    let period =
        Period::first().with_wage_hours(&[("home-a", 800 * HOUR), ("home-b", 320 * HOUR + 1)]);
    fixture.read(&period).expect("a well-formed period is read");
    assert_eq!(
        fixture.body(PROLETARIAT),
        [5.0, exact(800_000_000), exact(800_000_000)],
        "the proletariat's body sums its members' persons and hours, in micro-hours"
    );
    assert_eq!(
        fixture.body(ARISTOCRACY),
        [2.0, exact(320_000_000), exact(320_000_001)],
        "the labour aristocracy's body gets back more hours than it gave"
    );
    for (relation, name) in RELATIONS.iter().enumerate() {
        let persons: f64 = HOMES
            .iter()
            .map(|home| fixture.class(relation, home)[0])
            .sum();
        assert_eq!(
            fixture.body(relation)[0],
            persons,
            "{name}: the body's persons are its members' persons"
        );
    }
    for (relation, name) in RELATIONS.iter().enumerate().skip(2) {
        assert_eq!(
            fixture.body(relation)[1..],
            [0.0, 0.0],
            "{name}: only the wage-selling classes give and get hours through wages"
        );
    }
    // Read fresh: the next period's bodies carry only that period's sums.
    fixture
        .read(&Period::second())
        .expect("the second period is read");
    assert_eq!(fixture.body(ARISTOCRACY), [0.0, 0.0, 0.0]);
    assert_eq!(
        fixture.body(PROLETARIAT),
        [7.0, exact(1_120_000_000), 0.0],
        "both homes sell labour power for no hours back"
    );
}

impl Fixture {
    /// home-a's three class amounts and three wage-hours amounts in one wage-selling relation.
    fn home_a(&self, relation: usize) -> [f64; 6] {
        let [persons, hours, income] = self.class(relation, "home-a");
        let [commanded, unknown, unmeasured] = self.wage_hours(relation, "home-a");
        [persons, hours, income, commanded, unknown, unmeasured]
    }
}

/// The first period with home-a also at the mill, one person for 100 hours and $4,000, beside its
/// 800 hours and $16,000 at the plant; its window is this period's $20,000 and `back` micro-hours.
fn two_workplaces(back: u128) -> Period {
    let mut period = Period::first().with_the_mill(1, 100, 4_000_000_000);
    period.wage_hours.insert(
        principal("home-a"),
        WageHours {
            commanded: back,
            unknown: 7,
            unmeasured_units: 11,
            visited: 0,
        },
    );
    period.with_window("home-a", back, 20_000_000_000);
    period
}

#[test]
fn each_workplace_of_a_household_is_classed_on_its_own() {
    // At the window's 600 hours back for $20,000, the mill's $4,000 brings back 120 hours for its
    // 100 on the clock, and the plant's $16,000 brings back 480 for its 800.
    let mut fixture = Fixture::new(Layer::Class);
    fixture
        .read(&two_workplaces(600 * HOUR))
        .expect("the period is read");
    // The household's hours are shared by the cells' wages, four fifths and one fifth: of 7 unknown
    // micro-hours the plant's floor share is 5 and the mill, last, takes the 2 left; of 11, 8 and 3.
    assert_eq!(
        fixture.home_a(PROLETARIAT),
        [5.0, 800.0, 16_000_000_000.0, exact(480_000_000), 5.0, 8.0],
        "the plant's cell gives more hours than its wages bring back"
    );
    assert_eq!(
        fixture.home_a(ARISTOCRACY),
        [1.0, 100.0, 4_000_000_000.0, exact(120_000_000), 2.0, 3.0],
        "the mill's cell brings back more than it gives"
    );
    assert_eq!(
        fixture.body(ARISTOCRACY),
        [1.0, exact(100_000_000), exact(120_000_000)],
        "a class body sums only the cells that read its class"
    );
    let plant = fixture.node("plant");
    let [plant_workforce] = fixture.hyperedge("WORKFORCE", plant)[..] else {
        panic!("the plant has one workforce");
    };
    let mill = fixture.node("mill");
    let [mill_workforce] = fixture.hyperedge("WORKFORCE", mill)[..] else {
        panic!("the mill has one workforce");
    };
    for (field, slot) in [
        ("workforce/employed", 0),
        ("workforce/hours", 1),
        ("workforce/wages", 2),
    ] {
        assert_eq!(
            fixture.membership(plant_workforce, "home-a", field)
                + fixture.membership(mill_workforce, "home-a", field),
            fixture.home_a(PROLETARIAT)[slot] + fixture.home_a(ARISTOCRACY)[slot],
            "{field}: the two relations carry exactly the household's two cells"
        );
    }
    for (slot, total) in [(3, exact(600_000_000)), (4, 7.0), (5, 11.0)] {
        assert_eq!(
            fixture.home_a(PROLETARIAT)[slot] + fixture.home_a(ARISTOCRACY)[slot],
            total,
            "the shares of the household's own amounts conserve them"
        );
    }
}

#[test]
fn a_cell_whose_wages_bring_back_exactly_its_hours_is_not_bribed() {
    // At 500 hours back for $20,000 the mill's $4,000 brings back exactly its 100 hours.
    let mut fixture = Fixture::new(Layer::Class);
    fixture
        .read(&two_workplaces(500 * HOUR))
        .expect("the period is read");
    assert_eq!(fixture.home_a(ARISTOCRACY), [0.0; 6], "equal is not more");
    assert_eq!(
        fixture.home_a(PROLETARIAT),
        [6.0, 900.0, 20_000_000_000.0, exact(500_000_000), 7.0, 11.0]
    );
    let mut fixture = Fixture::new(Layer::Class);
    fixture
        .read(&two_workplaces(500 * HOUR + 1))
        .expect("the period is read");
    assert_eq!(
        fixture.class(ARISTOCRACY, "home-a"),
        [1.0, 100.0, 4_000_000_000.0],
        "one micro-hour more is the bribe"
    );
}

#[test]
fn a_class_without_its_body_refuses() {
    let mut fixture = Fixture::new(Layer::Class);
    let body = fixture.node("class-body-26163-lumpen");
    fixture
        .graph
        .remove_node(body)
        .expect("the fixture's body is removed");
    assert!(matches!(
        fixture.read(&Period::first()),
        Err(ClassReadingError::Body(_))
    ));
}

#[test]
fn a_cell_is_classed_by_its_window_not_by_its_period_alone() {
    // home-b's period brought back 330 hours for 320 on the clock; over its window its wages
    // brought back 2,000 hours for $64,000, so its $6,400 of the period stand for 200 hours.
    let mut period = Period::first().with_wage_hours(&[("home-b", 330 * HOUR)]);
    period.with_window("home-b", 2_000 * HOUR, 64_000_000_000);
    let mut fixture = Fixture::new(Layer::Class);
    fixture.read(&period).expect("the period is read");
    assert_eq!(fixture.class(ARISTOCRACY, "home-b"), [0.0; 3]);
    assert_eq!(
        fixture.class(PROLETARIAT, "home-b"),
        [2.0, 320.0, 6_400_000_000.0]
    );
    assert_eq!(
        fixture.wage_hours(PROLETARIAT, "home-b"),
        [exact(330_000_000), 7.0, 11.0],
        "the period's own hours back are what is written"
    );
}

#[test]
fn a_household_with_hours_back_and_no_workplace_carries_them_as_proletarian() {
    let mut period = Period::first();
    period.wage_hours.insert(
        principal("home-c"),
        WageHours {
            commanded: 9,
            unknown: 4,
            unmeasured_units: 2,
            visited: HOUR,
        },
    );
    period.with_window("home-c", 9, 0);
    let mut fixture = Fixture::new(Layer::Class);
    fixture.read(&period).expect("the period is read");
    assert_eq!(
        fixture.wage_hours(PROLETARIAT, "home-c"),
        [9.0, exact(1_000_004), 2.0]
    );
    assert_eq!(fixture.wage_hours(ARISTOCRACY, "home-c"), [0.0; 3]);
    assert_eq!(fixture.class(PROLETARIAT, "home-c"), [0.0; 3]);
}

#[test]
fn floor_shares_conserve_the_amount_and_give_the_rest_to_the_last() {
    assert_eq!(super::floor_shares(7, &[4, 1]), Ok(vec![5, 2]));
    assert_eq!(super::floor_shares(10, &[1, 1, 1]), Ok(vec![3, 3, 4]));
    assert_eq!(
        super::floor_shares(5, &[0, 0]),
        Ok(vec![0, 5]),
        "with no wages the last cell takes all"
    );
    assert_eq!(super::floor_shares(5, &[]), Ok(vec![]));
    assert_eq!(super::floor_shares(0, &[3, 9]), Ok(vec![0, 0]));
    let large = u128::MAX - 1;
    let shares = super::floor_shares(large, &[u128::from(u64::MAX), 1, u128::from(u64::MAX)])
        .expect("the ledger's form does not overflow");
    assert_eq!(shares.iter().sum::<u128>(), large);
}

#[test]
fn the_aristocracy_test_is_exact_at_its_boundary_and_refuses_overflow() {
    let cell = |hours, wages| Cell {
        hours,
        wages,
        ..Cell::default()
    };
    let window = |back_work, wages| WageSlice { back_work, wages };
    // $1 at one hour back a dollar for one hour on the clock: equal.
    assert_eq!(
        super::reads_aristocracy(cell(1, 1_000_000), window(HOUR, 1_000_000)),
        Ok(false)
    );
    assert_eq!(
        super::reads_aristocracy(cell(1, 1_000_000), window(HOUR + 1, 1_000_000)),
        Ok(true)
    );
    assert_eq!(
        super::reads_aristocracy(cell(0, 0), window(HOUR, 0)),
        Ok(false),
        "a cell with no wages is never bribed"
    );
    assert_eq!(
        super::reads_aristocracy(cell(1, u64::MAX), window(u128::MAX, 1)),
        Err(ClassReadingError::Arithmetic)
    );
}
