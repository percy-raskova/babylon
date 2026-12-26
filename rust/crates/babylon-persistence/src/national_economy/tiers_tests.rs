//! Tier pages on a small country: Wayne and Kent in Michigan, Cook in Illinois, DC with the
//! national fund, and one counterpart in Canada outside the tree.

use super::{
    EmployedLine, HouseholdLine, PayrollLine, TierAccount, TierError, TierForce, TierIndex,
    TierLedger, TierPage, TierSources,
};
use crate::economic_catalog::{
    CatalogAccounting, CatalogCapacity, CatalogLogistics, CatalogOpeningOrders, CatalogPolicies,
    EconomicOpening, EconomicSiteSeed, EconomicSiteSource, ResidentStaffingPoolSeed,
};
use crate::national_cohorts::CohortKey;
use crate::national_economy;
use crate::national_economy::laws::Jurisdiction;
use crate::national_economy::tiers;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    AccountId, CapacityReservations, CashAccount, CircuitAccounting, EmploymentTerms,
    EquipmentPosition, FinalDemandPrincipal, FinalDemandPrincipalId, FinancialInstitutions,
    HouseholdCohort, HouseholdKind, HouseholdTimeAccounting, InstitutionLocation,
    LaborCompensation, LogisticsNodeId, MaterialCircuitState, MemberLaborCapacityRow, MonetaryBook,
    ProcessId, PublicAccountId, RollingProcessSupply, SiteId, StaffingMemberId, StaffingPolicy,
    StaffingPoolBinding, StaffingPoolId, StaffingWorkSource, UnitId,
};

const PERIOD: u64 = 4;
const HOURS: u64 = 160;
const UNIT: UnitId = UnitId::from_bytes([0xee; 32]);

fn county(text: &str) -> CountyGeoid {
    CountyGeoid::try_from(text).expect("the fixture county is five digits")
}

fn domestic(text: &str) -> EconomicLocation {
    EconomicLocation::domestic_county(county(text)).expect("the fixture county is domestic")
}

fn canada() -> EconomicLocation {
    EconomicLocation::Foreign(ForeignCounterpart::Canada)
}

fn place(text: &str) -> Jurisdiction {
    Jurisdiction::Place(county(text))
}

const WAYNE: &str = "26163";
const KENT: &str = "26081";
const COOK: &str = "17031";
const DC: &str = "11001";
const MICHIGAN: Jurisdiction = Jurisdiction::State(*b"26");
const ILLINOIS: Jurisdiction = Jurisdiction::State(*b"17");
const DISTRICT: Jurisdiction = Jurisdiction::State(*b"11");

fn units(whole: i128) -> Currency {
    Currency::from_micro_units(whole * 1_000_000)
}

fn micros(amount: i128) -> Currency {
    Currency::from_micro_units(amount)
}

/// An opening that holds nothing: the fixture adds sites and staffing pools.
fn empty_opening() -> EconomicOpening {
    EconomicOpening {
        market_clearing: None,
        commodity_labels: vec![],
        commodities: vec![],
        recipes: vec![],
        household_templates: vec![],
        sites: vec![],
        households: vec![],
        staffing: vec![],
        employment: vec![],
        accounting: CatalogAccounting::Monetary,
        institutional_cash: vec![],
        institutions: FinancialInstitutions::empty(),
        equity: vec![],
        equipment: vec![],
        equipment_position: EquipmentPosition::default(),
        capacity: CatalogCapacity::Rolling(RollingProcessSupply::CapturedNameplate(vec![])),
        policies: CatalogPolicies {
            company_portfolios: None,
            company_payouts: vec![],
            storing_shares: vec![],
            aid_mandates: vec![],
            household_time: HouseholdTimeAccounting::NotModeled,
            household_time_policy: vec![],
            offers: vec![],
            replenishment: vec![],
            household_purchases: vec![],
            service_inputs: vec![],
            service_connections: vec![],
        },
        logistics: CatalogLogistics {
            supplier_routes: vec![],
            route_stages: vec![],
            memberships: vec![],
            shared_capacity: vec![],
        },
        orders: CatalogOpeningOrders {
            principals: vec![],
            goods: vec![],
            final_demand: vec![],
        },
        maintenance: None,
    }
}

/// A site whose source names an owner the way the national opening does: a QCEW cohort for a
/// private site, a Designed site with a retained owner for a public one, and a Designed site
/// without one for the unattributed.
fn site(tag: u8, location: EconomicLocation, owner: Option<QcewOwnership>) -> EconomicSiteSeed {
    let source = match (owner, location) {
        (Some(QcewOwnership::Private), EconomicLocation::County(county)) => {
            EconomicSiteSource::Qcew(CohortKey {
                county: county.geoid(),
                function: Some(EconomicFunction::HouseholdServices),
                ownership: QcewOwnership::Private,
            })
        }
        (source_ownership, _) => EconomicSiteSource::Designed {
            key: format!("site-{tag}"),
            source_ownership,
        },
    };
    EconomicSiteSeed {
        site_id: SiteId::from_bytes([tag; 32]),
        label: format!("site {tag}"),
        subject: StableElementKey::Node {
            scenario: "tier-pages-test".into(),
            local_name: format!("site-{tag}"),
        },
        location,
        logistics_node_id: LogisticsNodeId::from_bytes([tag; 32]),
        source,
        function: EconomicFunction::PublicProvisioning,
        processes: vec![],
        merchant: None,
        opening_stock: vec![],
        opening_cash: micros(0),
    }
}

fn pool(tag: u8, hours_per_person: u64) -> ResidentStaffingPoolSeed {
    ResidentStaffingPoolSeed {
        workplace: StableElementKey::Node {
            scenario: "tier-pages-test".into(),
            local_name: format!("pool-{tag}"),
        },
        pool: StaffingPoolBinding::try_new(
            StaffingPoolId::from_bytes([tag; 32]),
            SiteId::from_bytes([tag; 32]),
            UNIT,
            1_000,
            StaffingPolicy::one_period(hours_per_person).expect("a nonzero schedule"),
            vec![StaffingWorkSource::Production(ProcessId::from_bytes(
                [tag; 32],
            ))],
        )
        .expect("one work source"),
        previous_unretained_hours: 0,
        members: vec![],
    }
}

/// Nine sites, one pool each; Kent's unattributed site works 40 hours a person.
fn opening() -> EconomicOpening {
    let mut opening = empty_opening();
    let sites = [
        (1, domestic(WAYNE), Some(QcewOwnership::Private)),
        (2, domestic(WAYNE), Some(QcewOwnership::LocalGovernment)),
        (3, domestic(WAYNE), Some(QcewOwnership::StateGovernment)),
        (4, domestic(WAYNE), Some(QcewOwnership::FederalGovernment)),
        (5, domestic(KENT), Some(QcewOwnership::LocalGovernment)),
        (6, domestic(KENT), None),
        (7, domestic(COOK), Some(QcewOwnership::FederalGovernment)),
        (8, domestic(DC), Some(QcewOwnership::FederalGovernment)),
        (9, canada(), None),
    ];
    for (tag, location, owner) in sites {
        opening.sites.push(site(tag, location, owner));
        opening
            .staffing
            .push(pool(tag, if tag == 6 { 40 } else { HOURS }));
    }
    opening
}

/// The frame's rows, owned so a test can change one before it reads them.
struct Frame {
    principals: Vec<FinalDemandPrincipal>,
    households: Vec<HouseholdCohort>,
    employment: Vec<EmploymentTerms>,
    member_labor: Vec<MemberLaborCapacityRow>,
    locations: Vec<InstitutionLocation>,
    cash: Vec<CashAccount>,
}

fn principal(tag: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([tag; 32])
}

fn member(tag: u8) -> StaffingMemberId {
    StaffingMemberId::from_bytes([tag; 32])
}

fn public(tag: u8) -> PublicAccountId {
    PublicAccountId::from_bytes([tag; 32])
}

impl Frame {
    fn new() -> Self {
        let mut frame = Self {
            principals: vec![],
            households: vec![],
            employment: vec![],
            member_labor: vec![],
            locations: vec![],
            cash: vec![],
        };
        for (tag, location, kind, households, persons) in [
            (1, domestic(WAYNE), HouseholdKind::Ordinary, 100, 250),
            (
                2,
                domestic(WAYNE),
                HouseholdKind::CollectiveResidence,
                0,
                40,
            ),
            (3, domestic(KENT), HouseholdKind::Ordinary, 50, 120),
            (4, domestic(COOK), HouseholdKind::Ordinary, 70, 160),
            (5, domestic(DC), HouseholdKind::Ordinary, 20, 45),
            (6, canada(), HouseholdKind::Ordinary, 30, 90),
        ] {
            frame.principals.push(FinalDemandPrincipal {
                id: principal(tag),
                location,
            });
            frame.households.push(HouseholdCohort {
                kind,
                principal_id: principal(tag),
                households,
                persons,
            });
        }
        // (member, site, employed, wage in units); site 6 works 40 hours a person, unpaid.
        for (tag, site, employed, wage) in [
            (1, 1, 10, Some(20)),
            (2, 2, 3, Some(25)),
            (12, 2, 1, Some(30)),
            (3, 3, 2, Some(30)),
            (4, 4, 1, Some(40)),
            (5, 5, 4, Some(22)),
            (6, 6, 5, None),
            (7, 7, 6, Some(35)),
            (8, 8, 7, Some(50)),
            (9, 9, 8, Some(1)),
        ] {
            let per_person = if site == 6 { 40 } else { HOURS };
            frame.employment.push(EmploymentTerms {
                member_id: member(tag),
                site_id: SiteId::from_bytes([site; 32]),
                unit_id: UNIT,
                payee: principal(1),
                compensation: wage.map_or(LaborCompensation::WorkingOwner, |wage| {
                    LaborCompensation::Wage(units(wage))
                }),
            });
            frame.member_labor.push(MemberLaborCapacityRow {
                member_id: member(tag),
                period: PERIOD,
                available_hours: employed * per_person,
            });
        }
        // A row of the next period is not this period's schedule.
        frame.member_labor.push(MemberLaborCapacityRow {
            member_id: member(2),
            period: PERIOD + 1,
            available_hours: 999 * HOURS,
        });
        for (tag, location, cash) in [
            (21, domestic(WAYNE), 1_000),
            (22, domestic(WAYNE), 2_000),
            (23, domestic(KENT), 500),
            (24, domestic(COOK), 700),
            (25, domestic(DC), 300),
            (26, canada(), 400),
        ] {
            frame.locations.push(InstitutionLocation {
                account: AccountId::Public(public(tag)),
                location,
            });
            frame.cash.push(CashAccount {
                id: AccountId::Public(public(tag)),
                cash: units(cash),
            });
        }
        // The fund stands at 11001, as the national opening places it.
        frame.locations.push(InstitutionLocation {
            account: AccountId::Public(national_economy::fund_account()),
            location: domestic(DC),
        });
        frame.cash.push(CashAccount {
            id: AccountId::Public(national_economy::fund_account()),
            cash: units(9_000),
        });
        // A site's cash is no public cash.
        frame.cash.push(CashAccount {
            id: AccountId::Site(SiteId::from_bytes([2; 32])),
            cash: units(77),
        });
        frame
    }

    fn ledger(&self) -> Result<TierLedger, TierError> {
        let book = MonetaryBook::open(self.cash.clone()).expect("the fixture book opens");
        let index = TierIndex::from_opening(&opening()).expect("the fixture opening indexes");
        TierLedger::collect(
            &index,
            &TierSources {
                period: PERIOD,
                principals: &self.principals,
                households: &self.households,
                employment: &self.employment,
                member_labor: &self.member_labor,
                locations: &self.locations,
                book: &book,
            },
        )
    }

    fn page(&self, jurisdiction: Jurisdiction) -> Result<TierPage, TierError> {
        self.ledger()?.page(jurisdiction)
    }
}

fn page_of(jurisdiction: Jurisdiction) -> TierPage {
    Frame::new()
        .page(jurisdiction)
        .expect("the fixture places every row")
}

#[test]
fn a_place_page_sums_its_own_rows_exactly() {
    assert_eq!(
        page_of(place(WAYNE)),
        TierPage {
            jurisdiction: place(WAYNE),
            households: HouseholdLine {
                households: 100,
                persons: 290,
            },
            employed: EmployedLine {
                private: 10,
                local: 4,
                state: 2,
                federal: 1,
                unattributed: 0,
            },
            // 3 × 160 × 25 + 1 × 160 × 30; 2 × 160 × 30; 1 × 160 × 40. The private site's pay
            // is no public payroll, and the next period's row is not this period's.
            public_payroll: PayrollLine {
                local: units(16_800),
                state: units(9_600),
                federal: units(6_400),
            },
            public_cash: units(3_000),
            account: TierAccount::Place,
            force: TierForce::NotCarried,
        }
    );
    let kent = page_of(place(KENT));
    assert_eq!(
        kent.employed,
        EmployedLine {
            local: 4,
            unattributed: 5,
            ..EmployedLine::default()
        },
        "200 scheduled hours at 40 hours a person are 5 persons"
    );
    assert_eq!(kent.public_payroll.local, units(14_080));
}

#[test]
fn a_state_page_is_the_exact_sum_of_its_places() {
    let michigan = page_of(MICHIGAN);
    assert_eq!(
        michigan,
        TierPage {
            jurisdiction: MICHIGAN,
            households: HouseholdLine {
                households: 150,
                persons: 410,
            },
            employed: EmployedLine {
                private: 10,
                local: 8,
                state: 2,
                federal: 1,
                unattributed: 5,
            },
            public_payroll: PayrollLine {
                local: units(30_880),
                state: units(9_600),
                federal: units(6_400),
            },
            public_cash: units(3_500),
            account: TierAccount::NoStateAccount,
            force: TierForce::NotCarried,
        }
    );
    let (wayne, kent) = (page_of(place(WAYNE)), page_of(place(KENT)));
    assert_eq!(
        michigan.employed.total(),
        Ok(wayne.employed.total().expect("small") + kent.employed.total().expect("small")),
    );
    assert_eq!(
        michigan.public_cash,
        wayne
            .public_cash
            .checked_add(kent.public_cash)
            .expect("small")
    );
}

#[test]
fn the_nation_sums_its_states_and_shows_the_fund_on_its_own_line() {
    let frame = Frame::new();
    let ledger = frame.ledger().expect("the fixture places every row");
    let nation = ledger.page(Jurisdiction::Nation).expect("the nation");
    assert_eq!(
        nation,
        TierPage {
            jurisdiction: Jurisdiction::Nation,
            households: HouseholdLine {
                households: 240,
                persons: 615,
            },
            employed: EmployedLine {
                private: 10,
                local: 8,
                state: 2,
                federal: 14,
                unattributed: 5,
            },
            public_payroll: PayrollLine {
                local: units(30_880),
                state: units(9_600),
                federal: units(96_000),
            },
            public_cash: units(4_500),
            account: TierAccount::NationalFund(Some(units(9_000))),
            force: TierForce::NotCarried,
        },
        "Canada's households, members and account are outside the tree"
    );
    let states: Vec<_> = ledger
        .jurisdictions()
        .into_iter()
        .filter(|jurisdiction| matches!(jurisdiction, Jurisdiction::State(_)))
        .collect();
    assert_eq!(states, vec![DISTRICT, ILLINOIS, MICHIGAN]);
    let mut persons = 0;
    let mut employed = 0;
    let mut federal = micros(0);
    for state in states {
        let page = ledger.page(state).expect("a state with places");
        persons += page.households.persons;
        employed += page.employed.total().expect("small");
        federal = federal
            .checked_add(page.public_payroll.federal)
            .expect("small");
    }
    assert_eq!(
        (persons, employed, federal),
        (
            nation.households.persons,
            nation.employed.total().expect("small"),
            nation.public_payroll.federal
        ),
        "each nation line is the sum of its states"
    );
}

#[test]
fn the_fund_belongs_to_the_nation_not_to_the_district() {
    let dc = page_of(place(DC));
    assert_eq!(
        dc.public_cash,
        units(300),
        "only DC's own account, not the fund at 11001"
    );
    assert_eq!(dc.account, TierAccount::Place);
    let district = page_of(DISTRICT);
    assert_eq!(district.public_cash, units(300));
    assert_eq!(district.account, TierAccount::NoStateAccount);
    assert_eq!(
        district.employed.federal, 7,
        "DC's federal workers stay DC's"
    );
}

#[test]
fn the_tree_lists_the_nation_its_states_and_its_places() {
    let ledger = Frame::new().ledger().expect("the fixture places every row");
    assert_eq!(
        ledger.jurisdictions(),
        vec![
            Jurisdiction::Nation,
            DISTRICT,
            ILLINOIS,
            MICHIGAN,
            place(DC),
            place(COOK),
            place(KENT),
            place(WAYNE),
        ],
        "Canada has no page"
    );
}

#[test]
fn outside_and_empty_jurisdictions_have_no_page() {
    let ledger = Frame::new().ledger().expect("the fixture places every row");
    let abroad = Jurisdiction::Outside(canada());
    assert_eq!(ledger.page(abroad), Err(TierError::OutsideTree(abroad)));
    let ohio = Jurisdiction::State(*b"39");
    assert_eq!(ledger.page(ohio), Err(TierError::UnknownJurisdiction(ohio)));
    assert_eq!(
        ledger.page(place("26001")),
        Err(TierError::UnknownJurisdiction(place("26001")))
    );
}

#[test]
fn an_overflowing_count_or_amount_refuses_the_page() {
    let mut frame = Frame::new();
    frame.households[1].persons = u64::MAX;
    assert_eq!(
        frame.page(place(WAYNE)),
        Err(TierError::Overflow),
        "Wayne's persons pass u64"
    );

    let mut frame = Frame::new();
    frame.employment[1].compensation = LaborCompensation::Wage(micros(i128::MAX / 100));
    assert_eq!(
        frame.ledger(),
        Err(TierError::Overflow),
        "480 hours at that wage pass i128"
    );

    // Each place's cash fits; their sum at the state does not.
    let mut frame = Frame::new();
    frame.cash[0].cash = micros(i128::MAX / 2 + 1);
    frame.cash[2].cash = micros(i128::MAX / 2 + 1);
    frame.page(place(WAYNE)).expect("Wayne alone fits in i128");
    assert_eq!(frame.page(MICHIGAN), Err(TierError::Overflow));
    assert_eq!(frame.page(Jurisdiction::Nation), Err(TierError::Overflow));
}

#[test]
fn a_row_that_cannot_be_placed_refuses_the_page() {
    let mut frame = Frame::new();
    frame.principals.remove(0);
    assert_eq!(
        frame.ledger(),
        Err(TierError::UnlocatedHousehold(principal(1)))
    );

    let mut frame = Frame::new();
    frame.locations.remove(0);
    assert_eq!(
        frame.ledger(),
        Err(TierError::UnlocatedPublicAccount(public(21)))
    );

    let mut frame = Frame::new();
    frame.member_labor[0].available_hours = 10 * HOURS + 1;
    assert_eq!(frame.ledger(), Err(TierError::PartialPerson(member(1))));

    let mut frame = Frame::new();
    frame.member_labor.remove(0);
    assert_eq!(frame.ledger(), Err(TierError::UnscheduledMember(member(1))));

    let mut frame = Frame::new();
    frame.employment[0].site_id = SiteId::from_bytes([42; 32]);
    assert_eq!(
        frame.ledger(),
        Err(TierError::UnknownSite(SiteId::from_bytes([42; 32])))
    );

    let mut frame = Frame::new();
    frame.locations.push(InstitutionLocation {
        account: AccountId::Public(public(21)),
        location: domestic(KENT),
    });
    assert_eq!(
        frame.ledger(),
        Err(TierError::ConflictingPublicLocation(public(21)))
    );
}

#[test]
fn the_index_refuses_a_site_seeded_twice() {
    let mut opening = opening();
    opening.sites.push(site(3, domestic(KENT), None));
    assert_eq!(
        TierIndex::from_opening(&opening),
        Err(TierError::DuplicateSite(SiteId::from_bytes([3; 32])))
    );
}

#[test]
fn a_state_without_a_monetary_economy_has_no_page() {
    let index = TierIndex::from_opening(&opening()).expect("the fixture opening indexes");
    let state = MaterialCircuitState {
        period: PERIOD,
        accounting: CircuitAccounting::PhysicalControl,
        service_connections: vec![],
        service_orders: vec![],
        route_stage_capacities: vec![],
        inventory: vec![],
        orders: vec![],
        freight: vec![],
        corridor_capacities: vec![],
        capacities: vec![],
        labor: vec![],
        production_commitments: vec![],
        final_demand_principals: vec![],
        final_demand_orders: vec![],
        maintenance_service: None,
        capacity_reservations: CapacityReservations::default(),
    };
    assert_eq!(
        tiers::tier_page(&index, &state, Jurisdiction::Nation),
        Err(TierError::NoMonetaryEconomy)
    );
}

mod force_line {
    use super::super::{ThreatCount, TierForce, TierForceLine, TierForceSources};
    use crate::national_economy::laws::Jurisdiction;
    use crate::national_economy::tiers;
    use babylon_kernel::geography::CountyGeoid;
    use babylon_practice_contract::{
        ForceJurisdiction, ForceKind, ForcePayroll, PerceivedThreat, StateForces, StateTreeMemory,
        StateTreeRecord, TreeNodeId, DETAIN_KNOWN_ORGANIZERS, FUSION_CENTER, INFORMANT,
        OBSERVE_PUBLIC_ACTIVITY, WATCH_THE_WORKPLACE,
    };

    fn force(kind: ForceKind, jurisdiction: ForceJurisdiction, actor_id: u64) -> ForcePayroll {
        ForcePayroll {
            kind,
            actor_id,
            jurisdiction,
            positions: 10,
            hours_per_position: 160,
            hourly_wage_micros: 24_000_000,
            payroll_micros: 10 * 160 * 24_000_000,
            payroll_site_account_id: [actor_id.to_be_bytes()[7]; 32],
            detention: None,
        }
    }

    fn id(slug: &str) -> TreeNodeId {
        TreeNodeId::new(slug).expect("an authored slug")
    }

    fn place(county: &str) -> Jurisdiction {
        Jurisdiction::Place(CountyGeoid::try_from(county).expect("a county"))
    }

    fn threat(open_cases: u64, known_members: u64) -> PerceivedThreat {
        PerceivedThreat {
            open_cases,
            known_members,
            public_acts_last_13: 0,
        }
    }

    /// The State holding nodes 1 to 4, having adopted node 4 at a threat of 2 cases and 1 member.
    fn tree() -> StateTreeRecord {
        let catalog = babylon_practice_contract::state_tree_catalog();
        let mut holding = babylon_practice_contract::state_tree_opening_holding(&catalog);
        for slug in [DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE, INFORMANT] {
            holding = babylon_practice_contract::adopt(
                &catalog,
                &holding,
                &id(slug),
                babylon_practice_contract::EventCost {
                    hours: 1_000,
                    money_micros: 1_000_000_000_000,
                },
            )
            .expect("the line is open");
        }
        StateTreeRecord {
            holding,
            memory: StateTreeMemory::after_adoption(threat(2, 1), 6),
        }
    }

    fn line(page: TierForce) -> TierForceLine {
        match page {
            TierForce::Force(line) => *line,
            other => panic!("the tier has a force, got {other:?}"),
        }
    }

    #[test]
    fn each_tier_shows_its_own_force_and_the_states_next_step() {
        let city_pd = force(ForceKind::CityPd, ForceJurisdiction::Place(*b"26163"), 1);
        let forces = StateForces {
            state_police: Some(force(
                ForceKind::StatePolice,
                ForceJurisdiction::State(*b"26"),
                2,
            )),
            federal: Some(force(ForceKind::Federal, ForceJurisdiction::Nation, 3)),
        };
        let record = tree();
        let sources = TierForceSources {
            city_pd,
            forces: &forces,
            tree: Some(&record),
            threat_now: threat(2, 1),
        };
        let wayne = line(tiers::tier_force(place("26163"), &sources));
        assert_eq!(wayne.force, city_pd);
        assert_eq!(
            wayne.holds,
            [
                DETAIN_KNOWN_ORGANIZERS,
                INFORMANT,
                OBSERVE_PUBLIC_ACTIVITY,
                WATCH_THE_WORKPLACE
            ]
            .map(id)
            .to_vec(),
            "City PD pays for nodes 1 to 4, in id order"
        );
        assert_eq!(
            wayne.next,
            Some((id(FUSION_CENTER), ForceKind::StatePolice)),
            "the fusion center is next, and the state force would pay for it"
        );
        assert_eq!(
            wayne.must_grow,
            vec![
                ThreatCount::OpenCases,
                ThreatCount::KnownMembers,
                ThreatCount::PublicActsLast13
            ],
            "an unchanged threat needs any count to grow"
        );
        let michigan = line(tiers::tier_force(Jurisdiction::State(*b"26"), &sources));
        assert_eq!(michigan.force.kind, ForceKind::StatePolice);
        assert!(
            michigan.holds.is_empty(),
            "the state force holds nothing yet"
        );
        let nation = line(tiers::tier_force(Jurisdiction::Nation, &sources));
        assert_eq!(nation.force.kind, ForceKind::Federal);
        for other in [place("26081"), place("17031"), Jurisdiction::State(*b"17")] {
            assert_eq!(
                tiers::tier_force(other, &sources),
                TierForce::NoForce,
                "{other:?}"
            );
        }
        let grown = TierForceSources {
            threat_now: threat(3, 0),
            ..sources
        };
        assert_eq!(
            line(tiers::tier_force(Jurisdiction::Nation, &grown)).must_grow,
            vec![ThreatCount::KnownMembers, ThreatCount::PublicActsLast13],
            "a fallen count must recover, and one must rise"
        );
        let adopted = TierForceSources {
            threat_now: threat(3, 1),
            ..sources
        };
        assert_eq!(
            line(tiers::tier_force(Jurisdiction::Nation, &adopted)).must_grow,
            Vec::<ThreatCount>::new(),
            "nothing must grow once the threat is past the last adoption"
        );
        let without = StateForces::default();
        assert_eq!(
            tiers::tier_force(
                Jurisdiction::State(*b"26"),
                &TierForceSources {
                    forces: &without,
                    ..sources
                }
            ),
            TierForce::NoForce,
            "a campaign that authors no state force shows none"
        );
    }
}
