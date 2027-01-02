//! Law rows (ADR364 R9, R10): status and preemption, the Michigan minimum wage schedule, floors
//! that compose, canonical bytes, and the closed list of levers.
//!
//! Every rate below that is not read from a Michigan row is a fixture of these tests. It is the
//! figure of no law.
use babylon_kernel::content_digest;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CountyDebtOrder, EnactingAct, EventId, FloorInForce, FloorStep, GovernmentError, LawEffective,
    LawJurisdiction, LawRegister, LawRow, LawRowId, LawScope, LawStatus, LawValue, Lever, RateBand,
    ReliefStep, StreetPolicing, MICHIGAN, WAYNE_COUNTY,
};

const ROW_DOMAIN: &[u8] = b"babylon.government-law-row.v1\0";
const REGISTER_DOMAIN: &[u8] = b"babylon.government-law-register.v1\0";
const WAYNE: LawJurisdiction = LawJurisdiction::Place(WAYNE_COUNTY);
const OHIO: LawJurisdiction = LawJurisdiction::State(*b"39");

/// A floor of one step, enacted by the event `seed` names.
fn floor_row(
    jurisdiction: LawJurisdiction,
    lever: Lever,
    scope: LawScope,
    from: u64,
    hourly_micros: i128,
    seed: u8,
) -> LawRow {
    LawRow {
        jurisdiction,
        lever,
        scope,
        value: LawValue::Floor(vec![FloorStep {
            from_period: from,
            hourly_micros,
        }]),
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Event(EventId([seed; 32])),
    }
}

/// A county ordinance for private employers, in force from `from` if nothing forbids it.
fn private_floor(from: u64, hourly_micros: i128) -> LawRow {
    floor_row(
        WAYNE,
        Lever::PrivatePayFloor,
        LawScope::Employers,
        from,
        hourly_micros,
        7,
    )
}

/// The county's floor for its own workers.
fn county_floor(from: u64, hourly_micros: i128) -> LawRow {
    floor_row(
        WAYNE,
        Lever::CountyPayFloor,
        LawScope::CountyFundedWorkplaces,
        from,
        hourly_micros,
        8,
    )
}

fn minimum_wage(jurisdiction: LawJurisdiction, from: u64, hourly_micros: i128, seed: u8) -> LawRow {
    floor_row(
        jurisdiction,
        Lever::MinimumWage,
        LawScope::Employers,
        from,
        hourly_micros,
        seed,
    )
}

fn register(rows: Vec<LawRow>) -> LawRegister {
    LawRegister::new(rows).expect("the rows form a register")
}

fn id(row: &LawRow) -> LawRowId {
    row.id().expect("the row has an identity")
}

fn michigan_rows() -> Vec<LawRow> {
    vec![
        practice_contract::michigan_minimum_wage_row(),
        practice_contract::michigan_local_labour_preemption_row(),
        practice_contract::michigan_public_strike_ban_row(),
    ]
}

#[test]
fn a_county_private_pay_floor_is_preempted_by_the_michigan_row_and_names_it() {
    let michigan = practice_contract::michigan_local_labour_preemption_row();
    let laws = register(michigan_rows());
    let ordinance = private_floor(55, 20_000_000);
    for period in [54, 55, 56, 260] {
        assert_eq!(
            laws.status_at(&ordinance, period),
            Ok(Some(LawStatus::Preempted { by: id(&michigan) })),
            "period {period}: the ordinance is void from the day it passes, and the row shown is Michigan's"
        );
    }
    let own = county_floor(55, 20_000_000);
    assert_eq!(
        laws.status_at(&own, 54),
        Ok(Some(LawStatus::Pending)),
        "the county's floor for its own workers is outside the act and waits for its period"
    );
    assert_eq!(laws.status_at(&own, 55), Ok(Some(LawStatus::InForce)));
    let none = register(Vec::new());
    assert_eq!(
        none.status_at(&ordinance, 54),
        Ok(Some(LawStatus::Pending)),
        "with no row above it the same ordinance is ordinary law"
    );
    assert_eq!(none.status_at(&ordinance, 55), Ok(Some(LawStatus::InForce)));
}

#[test]
fn only_a_row_in_force_in_a_jurisdiction_above_preempts() {
    let ordinance = private_floor(3, 20_000_000);
    let mut later = practice_contract::michigan_local_labour_preemption_row();
    later.effective.from = 10;
    let laws = register(vec![later.clone()]);
    assert_eq!(
        laws.status_at(&ordinance, 9),
        Ok(Some(LawStatus::InForce)),
        "a preemption that is still pending forbids nothing"
    );
    assert_eq!(
        laws.status_at(&ordinance, 10),
        Ok(Some(LawStatus::Preempted { by: id(&later) }))
    );
    let mut ended = practice_contract::michigan_local_labour_preemption_row();
    ended.effective.until = Some(4);
    let laws = register(vec![ended.clone()]);
    assert_eq!(
        laws.status_at(&ordinance, 4),
        Ok(Some(LawStatus::Preempted { by: id(&ended) }))
    );
    assert_eq!(
        laws.status_at(&ordinance, 5),
        Ok(Some(LawStatus::InForce)),
        "a preemption whose term has ended forbids nothing"
    );
    assert_eq!(
        laws.status_at(&ended, 5),
        Ok(None),
        "a row whose term has ended is no longer law and has no status"
    );
    let mut elsewhere = practice_contract::michigan_local_labour_preemption_row();
    elsewhere.jurisdiction = OHIO;
    let laws = register(vec![elsewhere]);
    assert_eq!(
        laws.status_at(&ordinance, 3),
        Ok(Some(LawStatus::InForce)),
        "another state's row is not above Wayne"
    );
}

#[test]
fn the_michigan_minimum_wage_row_holds_its_schedule() {
    let row = practice_contract::michigan_minimum_wage_row();
    assert_eq!(row.validate(), Ok(()));
    assert_eq!(row.jurisdiction, LawJurisdiction::State(MICHIGAN));
    assert_eq!(
        row.floor_at(1),
        None,
        "the schedule opens on 21 February 2025, in period 2; the design gives no earlier figure"
    );
    for (period, hourly_micros) in [
        (2, 12_480_000),
        (13, 12_480_000),
        (14, 13_730_000),
        (26, 13_730_000),
        (27, 15_000_000),
    ] {
        assert_eq!(row.floor_at(period), Some(hourly_micros), "period {period}");
    }
    let laws = register(michigan_rows());
    assert_eq!(laws.status_at(&row, 1), Ok(Some(LawStatus::Pending)));
    assert_eq!(laws.status_at(&row, 2), Ok(Some(LawStatus::InForce)));
    assert_eq!(
        row.enacting_act,
        EnactingAct::Observed("2025 PA 1 (Senate Bill 8)".to_owned()),
        "an Observed row names its source"
    );
}

/// 29 U.S.C. 206(a)(1)(C): $7.25 an hour since 24 July 2009, before the game opens, so the row
/// is law from period 1. Michigan's floor is higher from period 2 and is the one in force there.
#[test]
fn the_federal_minimum_wage_row_is_the_floor_until_michigan_s_opens() {
    let federal = practice_contract::federal_minimum_wage_row();
    assert_eq!(federal.validate(), Ok(()));
    assert_eq!(federal.jurisdiction, LawJurisdiction::Nation);
    assert_eq!(federal.lever, Lever::MinimumWage);
    assert_eq!(federal.scope, LawScope::Employers);
    assert_eq!(
        federal.enacting_act,
        EnactingAct::Observed("29 U.S.C. 206(a)(1)(C)".to_owned())
    );
    for period in [1, 2, 260] {
        assert_eq!(federal.floor_at(period), Some(7_250_000), "period {period}");
    }
    let michigan = practice_contract::michigan_minimum_wage_row();
    let laws = register(vec![federal.clone(), michigan.clone()]);
    assert_eq!(laws.status_at(&federal, 1), Ok(Some(LawStatus::InForce)));
    let floor = |period: u64| {
        laws.floor_at(LawScope::Employers, WAYNE, period)
            .expect("the floors compose")
    };
    assert_eq!(
        floor(1),
        Some(FloorInForce {
            hourly_micros: 7_250_000,
            row: id(&federal)
        }),
        "the federal row alone in period 1"
    );
    assert_eq!(
        floor(2),
        Some(FloorInForce {
            hourly_micros: 12_480_000,
            row: id(&michigan)
        }),
        "Michigan's higher floor from period 2"
    );
}

#[test]
fn two_floors_on_one_scope_compose_by_the_higher() {
    let michigan = practice_contract::michigan_minimum_wage_row();
    let below = minimum_wage(LawJurisdiction::Nation, 1, 5_000_000, 1);
    let laws = register(vec![michigan.clone(), below.clone()]);
    let floor = |laws: &LawRegister, period: u64| {
        laws.floor_at(LawScope::Employers, WAYNE, period)
            .expect("the floors compose")
    };
    assert_eq!(
        floor(&laws, 1),
        Some(FloorInForce {
            hourly_micros: 5_000_000,
            row: id(&below)
        }),
        "Michigan's row is pending in period 1, so the national floor stands alone"
    );
    assert_eq!(
        floor(&laws, 2),
        Some(FloorInForce {
            hourly_micros: 12_480_000,
            row: id(&michigan)
        })
    );
    let above = minimum_wage(LawJurisdiction::Nation, 1, 14_000_000, 2);
    let laws = register(vec![above.clone(), michigan.clone()]);
    for (period, hourly_micros, row) in [
        (2, 14_000_000, &above),
        (14, 14_000_000, &above),
        (27, 15_000_000, &michigan),
    ] {
        assert_eq!(
            floor(&laws, period),
            Some(FloorInForce {
                hourly_micros,
                row: id(row)
            }),
            "period {period}: the higher of the two floors"
        );
    }
    assert_eq!(
        laws.floor_at(LawScope::Employers, OHIO, 27),
        Ok(Some(FloorInForce {
            hourly_micros: 14_000_000,
            row: id(&above)
        })),
        "Michigan's floor does not reach another state"
    );
}

#[test]
fn a_floor_that_is_not_in_force_or_covers_another_scope_does_not_compose() {
    let michigan = practice_contract::michigan_minimum_wage_row();
    let ordinance = private_floor(30, 30_000_000);
    let own = county_floor(30, 25_000_000);
    let mut rows = michigan_rows();
    rows.push(ordinance);
    rows.push(own.clone());
    let laws = register(rows);
    assert_eq!(
        laws.floor_at(LawScope::Employers, WAYNE, 30),
        Ok(Some(FloorInForce {
            hourly_micros: 15_000_000,
            row: id(&michigan)
        })),
        "the preempted ordinance lifts nobody"
    );
    assert_eq!(
        laws.floor_at(LawScope::CountyFundedWorkplaces, WAYNE, 29),
        Ok(None),
        "the county's floor is pending"
    );
    assert_eq!(
        laws.floor_at(LawScope::CountyFundedWorkplaces, WAYNE, 30),
        Ok(Some(FloorInForce {
            hourly_micros: 25_000_000,
            row: id(&own)
        }))
    );
    assert_eq!(
        laws.floor_at(LawScope::PublicEmployees, WAYNE, 30),
        Ok(None)
    );
    let unforbidden = private_floor(30, 30_000_000);
    let laws = register(vec![michigan, unforbidden.clone()]);
    assert_eq!(
        laws.floor_at(LawScope::Employers, WAYNE, 30),
        Ok(Some(FloorInForce {
            hourly_micros: 30_000_000,
            row: id(&unforbidden)
        })),
        "with no preemption above it the same ordinance is the higher floor in Wayne"
    );
    assert_eq!(
        laws.floor_at(LawScope::Employers, LawJurisdiction::State(MICHIGAN), 30),
        Ok(Some(FloorInForce {
            hourly_micros: 15_000_000,
            row: id(&practice_contract::michigan_minimum_wage_row())
        })),
        "and it does not reach the rest of Michigan"
    );
}

#[test]
fn canonical_bytes_are_stable() {
    let row = practice_contract::michigan_minimum_wage_row();
    let bytes = practice_contract::encode_law_row(&row).expect("the row encodes");
    let mut expected = ROW_DOMAIN.to_vec();
    expected.extend_from_slice(
        concat!(
            r#"{"jurisdiction":{"state":[50,54]},"lever":"minimum_wage","scope":"employers","#,
            r#""value":{"floor":[{"from_period":2,"hourly_micros":"12480000"},"#,
            r#"{"from_period":14,"hourly_micros":"13730000"},"#,
            r#"{"from_period":27,"hourly_micros":"15000000"}]},"band":null,"#,
            r#""effective":{"from":2,"until":null},"#,
            r#""enacting_act":{"observed":"2025 PA 1 (Senate Bill 8)"}}"#
        )
        .as_bytes(),
    );
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        String::from_utf8_lossy(&expected),
        "the row's one spelling: its domain, a zero byte and JSON with money as a decimal string"
    );
    assert_eq!(practice_contract::encode_law_row(&row), Ok(bytes.clone()));
    assert_eq!(practice_contract::decode_law_row(&bytes), Ok(row.clone()));
    assert_eq!(
        row.id(),
        Ok(LawRowId(content_digest::sha256_of(&bytes))),
        "a row is named by the digest of its bytes"
    );
    let mut spaced = ROW_DOMAIN.to_vec();
    spaced.push(b' ');
    spaced.extend_from_slice(&bytes[ROW_DOMAIN.len()..]);
    assert_eq!(
        practice_contract::decode_law_row(&spaced),
        Err(GovernmentError::NonCanonical)
    );
    assert_eq!(
        practice_contract::decode_law_register(&bytes),
        Err(GovernmentError::Codec),
        "a row's bytes are not a register's"
    );
}

#[test]
fn every_kind_of_row_survives_encode_and_decode() {
    let mut banded = county_floor(55, 20_000_000);
    banded.band = Some(RateBand {
        lowest_micros: 15_000_000,
        highest_micros: 25_000_000,
    });
    banded.effective.until = Some(104);
    let order = LawRow {
        jurisdiction: WAYNE,
        lever: Lever::OrderWhenShort,
        scope: LawScope::CountyDebtBook,
        value: LawValue::DebtOrder(CountyDebtOrder::Force),
        band: None,
        effective: LawEffective {
            from: 55,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([9; 32])),
    };
    let mut rows = michigan_rows();
    rows.extend([banded, order, private_floor(55, 20_000_000)]);
    for row in &rows {
        let bytes = practice_contract::encode_law_row(row).expect("the row encodes");
        assert!(bytes.starts_with(ROW_DOMAIN));
        assert_eq!(practice_contract::decode_law_row(&bytes), Ok(row.clone()));
    }
    let mut ids: Vec<LawRowId> = rows.iter().map(id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), rows.len(), "different rows have different names");
}

#[test]
fn a_register_has_one_order_and_one_spelling() {
    let rows = {
        let mut rows = michigan_rows();
        rows.push(private_floor(55, 20_000_000));
        rows.push(county_floor(55, 20_000_000));
        rows
    };
    let forward = register(rows.clone());
    let backward = register(rows.iter().rev().cloned().collect());
    assert_eq!(
        forward, backward,
        "the order rows arrive in leaves no trace"
    );
    let bytes = practice_contract::encode_law_register(&forward).expect("the register encodes");
    assert!(bytes.starts_with(REGISTER_DOMAIN));
    assert_eq!(
        practice_contract::encode_law_register(&backward),
        Ok(bytes.clone())
    );
    assert_eq!(
        practice_contract::decode_law_register(&bytes),
        Ok(forward.clone())
    );
    let levels: Vec<LawJurisdiction> = forward.rows.iter().map(|row| row.jurisdiction).collect();
    assert_eq!(
        levels,
        [
            LawJurisdiction::State(MICHIGAN),
            LawJurisdiction::State(MICHIGAN),
            LawJurisdiction::State(MICHIGAN),
            WAYNE,
            WAYNE
        ],
        "rows stand by jurisdiction from the nation down"
    );
    let mut twice = rows.clone();
    twice.push(private_floor(55, 20_000_000));
    assert_eq!(
        LawRegister::new(twice),
        Err(GovernmentError::RegisterNotCanonical),
        "one row cannot stand twice"
    );
    let mut unsorted = forward.clone();
    unsorted.rows.reverse();
    assert_eq!(
        practice_contract::encode_law_register(&unsorted),
        Err(GovernmentError::RegisterNotCanonical)
    );
    let mut unsupported = forward;
    unsupported.schema_version += 1;
    assert_eq!(
        practice_contract::encode_law_register(&unsupported),
        Err(GovernmentError::UnsupportedSchema)
    );
}

#[test]
fn a_lever_off_the_list_is_refused() {
    assert_eq!(
        "private_hours_rule".parse::<Lever>(),
        Err(GovernmentError::LeverNotListed),
        "hours and scheduling are no lever of the list, so no such row can be written"
    );
    for lever in Lever::ALL {
        assert_eq!(lever.slug().parse::<Lever>(), Ok(lever));
    }
    let ordinance = private_floor(55, 20_000_000);
    let bytes = practice_contract::encode_law_row(&ordinance).expect("the row encodes");
    let text = String::from_utf8(bytes).expect("the bytes are text");
    assert!(text.contains(r#""lever":"private_pay_floor""#));
    let off_list = text.replace("private_pay_floor", "private_hours_rule");
    assert_eq!(
        practice_contract::decode_law_row(off_list.as_bytes()),
        Err(GovernmentError::Codec),
        "bytes that name a lever off the list are no row"
    );
    let preemption = practice_contract::michigan_local_labour_preemption_row();
    let bytes = practice_contract::encode_law_row(&preemption).expect("the row encodes");
    let text = String::from_utf8(bytes).expect("the bytes are text");
    assert!(text.contains(r#""value":{"preempts":["private_pay_floor"]}"#));
    let off_list = text.replace("private_pay_floor", "private_hours_rule");
    assert_eq!(
        practice_contract::decode_law_row(off_list.as_bytes()),
        Err(GovernmentError::Codec),
        "a preemption cannot name a lever off the list either"
    );
}

#[test]
fn a_lever_is_written_only_at_its_own_level_with_its_own_scope_and_value() {
    let county_wage = minimum_wage(WAYNE, 55, 20_000_000, 3);
    assert_eq!(
        county_wage.validate(),
        Err(GovernmentError::LeverOutsideJurisdiction),
        "a county has no minimum wage lever"
    );
    let state_ordinance = floor_row(
        LawJurisdiction::State(MICHIGAN),
        Lever::PrivatePayFloor,
        LawScope::Employers,
        55,
        20_000_000,
        3,
    );
    assert_eq!(
        state_ordinance.validate(),
        Err(GovernmentError::LeverOutsideJurisdiction)
    );
    let mut wrong_scope = private_floor(55, 20_000_000);
    wrong_scope.scope = LawScope::PublicEmployees;
    assert_eq!(
        wrong_scope.validate(),
        Err(GovernmentError::ScopeNotOfLever)
    );
    let mut wrong_value = private_floor(55, 20_000_000);
    wrong_value.value = LawValue::DebtOrder(CountyDebtOrder::Creditors);
    assert_eq!(
        wrong_value.validate(),
        Err(GovernmentError::ValueNotOfLever)
    );
    assert_eq!(
        practice_contract::encode_law_row(&wrong_value),
        Err(GovernmentError::ValueNotOfLever),
        "a row that is refused has no bytes"
    );
    assert_eq!(
        register(Vec::new()).status_at(&wrong_value, 55),
        Err(GovernmentError::ValueNotOfLever),
        "and no status"
    );
    let mut nowhere = private_floor(55, 20_000_000);
    nowhere.jurisdiction = LawJurisdiction::Place(*b"2616x");
    assert_eq!(
        nowhere.validate(),
        Err(GovernmentError::InvalidJurisdiction)
    );
}

#[test]
fn a_malformed_row_is_refused() {
    let good = county_floor(55, 20_000_000);
    assert_eq!(good.validate(), Ok(()));
    let mut backwards = good.clone();
    backwards.effective.until = Some(54);
    assert_eq!(backwards.validate(), Err(GovernmentError::InvalidEffective));
    let mut free = good.clone();
    free.value = LawValue::Floor(vec![FloorStep {
        from_period: 55,
        hourly_micros: 0,
    }]);
    assert_eq!(free.validate(), Err(GovernmentError::InvalidRate));
    let mut empty = good.clone();
    empty.value = LawValue::Floor(Vec::new());
    assert_eq!(empty.validate(), Err(GovernmentError::FloorNotCanonical));
    let mut late = good.clone();
    late.value = LawValue::Floor(vec![FloorStep {
        from_period: 56,
        hourly_micros: 20_000_000,
    }]);
    assert_eq!(
        late.validate(),
        Err(GovernmentError::FloorNotCanonical),
        "a floor has a rate from its first period"
    );
    let mut unsorted = practice_contract::michigan_minimum_wage_row();
    if let LawValue::Floor(steps) = &mut unsorted.value {
        steps.swap(1, 2);
    }
    assert_eq!(unsorted.validate(), Err(GovernmentError::FloorNotCanonical));
    let mut outside = good.clone();
    outside.band = Some(RateBand {
        lowest_micros: 21_000_000,
        highest_micros: 25_000_000,
    });
    assert_eq!(outside.validate(), Err(GovernmentError::RateOutsideBand));
    let mut inverted = good.clone();
    inverted.band = Some(RateBand {
        lowest_micros: 25_000_000,
        highest_micros: 15_000_000,
    });
    assert_eq!(inverted.validate(), Err(GovernmentError::InvalidBand));
    let mut banded_ban = practice_contract::michigan_public_strike_ban_row();
    banded_ban.band = Some(RateBand {
        lowest_micros: 1,
        highest_micros: 2,
    });
    assert_eq!(banded_ban.validate(), Err(GovernmentError::InvalidBand));
    let mut unsourced = practice_contract::michigan_public_strike_ban_row();
    unsourced.enacting_act = EnactingAct::Observed(String::new());
    assert_eq!(unsourced.validate(), Err(GovernmentError::InvalidSource));
    let mut repeated = practice_contract::michigan_local_labour_preemption_row();
    repeated.value = LawValue::Preempts(vec![Lever::PrivatePayFloor, Lever::PrivatePayFloor]);
    assert_eq!(
        repeated.validate(),
        Err(GovernmentError::PreemptionNotCanonical)
    );
    let mut nothing = practice_contract::michigan_local_labour_preemption_row();
    nothing.value = LawValue::Preempts(Vec::new());
    assert_eq!(
        nothing.validate(),
        Err(GovernmentError::PreemptionNotCanonical)
    );
}

#[test]
fn the_michigan_rows_are_observed_and_stand_above_wayne() {
    for row in michigan_rows() {
        assert_eq!(row.validate(), Ok(()));
        assert_eq!(row.jurisdiction, LawJurisdiction::State(MICHIGAN));
        assert!(
            matches!(row.enacting_act, EnactingAct::Observed(_)),
            "a Michigan row is read from its act, not enacted in play"
        );
        assert!(row.jurisdiction.is_above(WAYNE));
    }
    assert_eq!(WAYNE.parent(), Some(LawJurisdiction::State(MICHIGAN)));
    assert_eq!(
        LawJurisdiction::State(MICHIGAN).parent(),
        Some(LawJurisdiction::Nation)
    );
    assert_eq!(LawJurisdiction::Nation.parent(), None);
    assert!(LawJurisdiction::Nation.is_above(WAYNE));
    assert!(!WAYNE.is_above(WAYNE));
    assert!(!OHIO.is_above(WAYNE));
    let ban = practice_contract::michigan_public_strike_ban_row();
    assert_eq!(ban.value, LawValue::Prohibition);
    assert_eq!(ban.scope, LawScope::PublicEmployees);
    assert_eq!(
        register(michigan_rows()).status_at(&ban, 1),
        Ok(Some(LawStatus::InForce)),
        "the ban and the preemption are law when the game opens"
    );
}

/// County relief of one step: what one unit of relief pays a period from `from`, enacted by the
/// event `seed` names.
fn relief_row(jurisdiction: LawJurisdiction, from: u64, unit_micros: i128, seed: u8) -> LawRow {
    LawRow {
        jurisdiction,
        lever: Lever::CountyRelief,
        scope: LawScope::ReliefRoll,
        value: LawValue::ReliefUnit(vec![ReliefStep {
            from_period: from,
            unit_micros,
        }]),
        band: None,
        effective: LawEffective { from, until: None },
        enacting_act: EnactingAct::Event(EventId([seed; 32])),
    }
}

/// The Director's ruling of 19 December 2026 ("Yes, winnable"): county relief is a lever of the
/// county's own account. Only a place writes it, on its relief roll, with a price for a unit; no
/// row of Michigan forbids it; and two rows of it compose by the higher.
#[test]
fn county_relief_is_the_countys_own_lever_and_composes_by_the_higher() {
    let relief = relief_row(WAYNE, 55, 400_000_000, 7);
    relief.validate().expect("a county writes its own relief");
    assert_eq!(Lever::CountyRelief.slug(), "county_relief");
    assert_eq!("county_relief".parse::<Lever>(), Ok(Lever::CountyRelief));
    assert!(!Lever::CountyRelief.pays_ownership_income());
    assert_eq!(
        relief_row(LawJurisdiction::State(MICHIGAN), 55, 400_000_000, 7).validate(),
        Err(GovernmentError::LeverOutsideJurisdiction),
        "a state does not pay the county's relief"
    );
    let mut wrong_value = relief.clone();
    wrong_value.value = LawValue::Floor(vec![FloorStep {
        from_period: 55,
        hourly_micros: 400_000_000,
    }]);
    assert_eq!(
        wrong_value.validate(),
        Err(GovernmentError::ValueNotOfLever)
    );
    let mut wrong_scope = relief.clone();
    wrong_scope.scope = LawScope::CountyFundedWorkplaces;
    assert_eq!(
        wrong_scope.validate(),
        Err(GovernmentError::ScopeNotOfLever)
    );
    assert_eq!(
        relief_row(WAYNE, 55, 0, 7).validate(),
        Err(GovernmentError::InvalidRate),
        "relief pays something for a unit"
    );
    assert_eq!(relief.relief_unit_at(54), None, "not yet");
    assert_eq!(relief.relief_unit_at(55), Some(400_000_000));
    assert_eq!(relief.floor_at(55), None, "relief is no pay floor");

    let mut rows = michigan_rows();
    rows.push(relief.clone());
    rows.push(relief_row(WAYNE, 60, 450_000_000, 9));
    let under = register(rows);
    assert_eq!(
        under.status_at(&relief, 55),
        Ok(Some(LawStatus::InForce)),
        "Michigan's preemption names no relief"
    );
    assert_eq!(under.relief_unit_at(WAYNE, 54), Ok(None));
    assert_eq!(under.relief_unit_at(WAYNE, 55), Ok(Some(400_000_000)));
    assert_eq!(
        under.relief_unit_at(WAYNE, 60),
        Ok(Some(450_000_000)),
        "two rows compose by the higher"
    );
    assert_eq!(
        under.relief_unit_at(LawJurisdiction::Place(*b"26125"), 60),
        Ok(None),
        "Wayne's relief is no other county's"
    );
    let bytes = practice_contract::encode_law_row(&relief).expect("the row encodes");
    let text = String::from_utf8(bytes.clone()).expect("the bytes are text");
    assert!(text.contains(
        r#""lever":"county_relief","scope":"relief_roll","value":{"relief_unit":[{"from_period":55,"unit_micros":"400000000"}]}"#
    ));
    assert_eq!(practice_contract::decode_law_row(&bytes), Ok(relief));
}

/// How the police go after the street (ADR492) is a county's own lever, of its police, and takes no other's value.
#[test]
fn a_county_says_how_its_police_go_after_the_street() {
    let mut row = relief_row(WAYNE, 55, 400_000_000, 7);
    row.lever = Lever::StreetPolicing;
    row.scope = LawScope::PlacePolice;
    assert_eq!(row.validate(), Err(GovernmentError::ValueNotOfLever));
    row.value = LawValue::Policing(StreetPolicing::ReportedThefts);
    row.validate().expect("a county writes its own policy");
    assert_eq!(
        "street_policing".parse::<Lever>(),
        Ok(Lever::StreetPolicing)
    );
    row.jurisdiction = LawJurisdiction::State(MICHIGAN);
    assert_eq!(
        row.validate(),
        Err(GovernmentError::LeverOutsideJurisdiction),
        "a state does not run the county's police"
    );
}
