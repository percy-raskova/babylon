use crate::material_world;
use crate::material_world::monetary_receipt;
use crate::material_world::workforce_receipt;
use crate::material_world::MaterialReceiptFormat;
use crate::material_world::MaterialWorldError;
use crate::material_world::MAX_MATERIAL_TICK_RECEIPT_BYTES;
use crate::material_world::MAX_MATERIAL_WORLD_REGISTER_BYTES;
use crate::material_world::RECEIPT_DOMAIN;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::AboveRollsCause;
use babylon_material_circuit::CapacityReservations;
use babylon_material_circuit::CapacitySupply;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::FundPaymentReceipt;
use babylon_material_circuit::GoodId;
use babylon_material_circuit::HouseholdNeedBasis;
use babylon_material_circuit::LaborCompensation;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::MaterialCircuitTransition;
use babylon_material_circuit::MemberLaborUseReceipt;
use babylon_material_circuit::OrderReceipt;
use babylon_material_circuit::OrganizationPaymentReceipt;
use babylon_material_circuit::RateReceipt;
use babylon_material_circuit::SiteId;
use babylon_material_circuit::StaffingMemberId;
use babylon_material_circuit::UnitId;
use babylon_material_circuit::WageShareReceipt;
use babylon_material_circuit::WithheldReceipt;
use material_world::MaterialWorldRegister;

// A merchant's two physical handoffs share the same explicit handling account.
// These bytes exercise the committed receipt boundary independently of its encoder.
fn local_handoff_receipts() -> Vec<u8> {
    let mut bytes = b"babylon.material-tick-receipts.v20\0".to_vec();
    bytes.extend_from_slice(&20_u32.to_be_bytes());
    bytes.extend_from_slice(&1_u64.to_be_bytes());
    for tag in 1..=37_u8 {
        bytes.push(tag);
        bytes.extend_from_slice(&u64::from(matches!(tag, 7 | 8)).to_be_bytes());
        if tag == 7 {
            bytes.extend_from_slice(&[1; 32]); // retailer
            bytes.push(2); // local final demand, not a freight order
            bytes.extend_from_slice(&[2; 32]); // order
            for value in [10_u64, 2, 20, 4] {
                bytes.extend_from_slice(&value.to_be_bytes());
            }
        } else if tag == 8 {
            for key in [2, 1, 3, 4, 5] {
                bytes.extend_from_slice(&[key; 32]);
            }
            bytes.extend_from_slice(&2_u64.to_be_bytes());
        }
    }
    bytes
}

#[test]
fn committed_receipts_admit_explicit_merchant_handling_and_local_fulfillment() {
    use babylon_material_circuit::{OrderId, OutboundOrderId};
    let receipt = material_world::decode_material_receipts(&local_handoff_receipts())
        .expect("the canonical bytes decode into the declared type");
    assert_eq!(receipt.resolve_tick, 1);
    assert_eq!(receipt.dispatches.len(), 0);
    assert_eq!(receipt.arrivals.len(), 0);
    assert_eq!(receipt.handling.len(), 1);
    let work = &receipt.handling[0];
    assert_eq!(
        work.order,
        OutboundOrderId::LocalFinalDemand(OrderId::from_bytes([2; 32]))
    );
    assert_eq!((work.feasible_quantity, work.handled_quantity), (10, 2));
    assert_eq!((work.needed_hours, work.used_hours), (20, 4));
    assert_eq!(receipt.local_fulfillments.len(), 1);
    assert_eq!(receipt.local_fulfillments[0].quantity, 2);
    assert_eq!(receipt.local_fulfillments[0].retailer_site_id, work.site_id);
}

#[test]
fn handling_wire_refuses_unknown_kinds_overdraws_and_false_hours() {
    let canonical = local_handoff_receipts();
    let row = RECEIPT_DOMAIN.len() + 12 + 7 * 9;
    for (offset, replacement) in [
        (row + 32, vec![3]),
        (row + 65 + 8, 11_u64.to_be_bytes().to_vec()),
        (row + 65 + 24, 5_u64.to_be_bytes().to_vec()),
        (row + 65 + 16, 0_u64.to_be_bytes().to_vec()),
    ] {
        let mut changed = canonical.clone();
        changed[offset..offset + replacement.len()].copy_from_slice(&replacement);
        assert_eq!(
            material_world::decode_material_receipts(&changed),
            Err(MaterialWorldError::Wire)
        );
    }
}

#[test]
fn receipt_version_and_local_delivery_quantity_are_strict() {
    let canonical = local_handoff_receipts();
    let mut previous_version = canonical.clone();
    let version = RECEIPT_DOMAIN.len();
    previous_version[version..version + 4].copy_from_slice(&3_u32.to_be_bytes());
    assert_eq!(
        material_world::decode_material_receipts(&previous_version),
        Err(MaterialWorldError::Wire)
    );
    let mut zero_delivery = canonical;
    // Eight family headers, the preceding handling row, then five identities.
    let quantity = RECEIPT_DOMAIN.len() + 12 + 8 * 9 + 97 + 160;
    zero_delivery[quantity..quantity + 8].copy_from_slice(&0_u64.to_be_bytes());
    assert_eq!(
        material_world::decode_material_receipts(&zero_delivery),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn local_transfer_receipts_preserve_both_owners_without_freight() {
    use babylon_material_circuit::SiteId;
    let mut bytes = local_handoff_receipts();
    let tail = bytes.split_off(bytes.len() - (37 - 9) * 9);
    let count = bytes.len() - 8;
    bytes[count..].copy_from_slice(&1_u64.to_be_bytes());
    let row_start = bytes.len();
    for key in [6, 7, 1, 4, 5] {
        bytes.extend_from_slice(&[key; 32]);
    }
    bytes.extend_from_slice(&3_u64.to_be_bytes());
    bytes.extend_from_slice(&tail);
    let receipts = material_world::decode_material_receipts(&bytes)
        .expect("the canonical bytes decode into the declared type");
    assert_eq!(receipts.local_transfers.len(), 1);
    let transfer = &receipts.local_transfers[0];
    assert_eq!(transfer.supplier_site_id, SiteId::from_bytes([7; 32]));
    assert_eq!(transfer.buyer_site_id, SiteId::from_bytes([1; 32]));
    assert_eq!(transfer.quantity, 3);
    assert_eq!(receipts.dispatches.len(), 0);
    assert_eq!(receipts.arrivals.len(), 0);

    let mut self_transfer = bytes.clone();
    self_transfer[row_start + 64..row_start + 96].copy_from_slice(&[7; 32]);
    assert_eq!(
        material_world::decode_material_receipts(&self_transfer),
        Err(MaterialWorldError::Wire)
    );
    let end = bytes.len() - (37 - 9) * 9;
    bytes[end - 8..end].fill(0);
    assert_eq!(
        material_world::decode_material_receipts(&bytes),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn monetary_receipt_encoding_preserves_exact_cash_and_execution_order() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        AccountId, CashTransferPurpose, MoneyLocation, MoneyPosting, MoneyTransferPurpose,
        MoneyTransferReceipt, OrganizationAccountId, PublicAccountId,
    };
    let sender = AccountId::Organization(OrganizationAccountId::from_bytes([9; 32]));
    let recipient = AccountId::Public(PublicAccountId::from_bytes([1; 32]));
    let rows: Vec<_> = [i128::MAX, 1, (1_i128 << 100) + 3]
        .map(|amount| MoneyTransferReceipt {
            purpose: MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid),
            debit: MoneyPosting {
                location: MoneyLocation::Cash(sender),
                delta: Currency::from_micro_units(-amount),
            },
            credit: MoneyPosting {
                location: MoneyLocation::Cash(recipient),
                delta: Currency::from_micro_units(amount),
            },
        })
        .into();
    let mut bytes = RECEIPT_DOMAIN.to_vec();
    bytes.extend_from_slice(&20_u32.to_be_bytes());
    bytes.extend_from_slice(&7_u64.to_be_bytes());
    for tag in 1..=37 {
        bytes.push(tag);
        bytes.extend_from_slice(&if tag == 11 { 3_u64 } else { 0 }.to_be_bytes());
        if tag == 11 {
            for row in &rows {
                monetary_receipt::encode_transfer(row, &mut bytes)
                    .expect("the fixture value encodes to its canonical bytes");
            }
        }
    }
    let decoded = material_world::decode_material_receipts(&bytes)
        .expect("the canonical bytes decode into the declared type");
    assert_eq!(decoded.money_transfers, rows);
    let mut invalid = rows[0].clone();
    invalid.credit.delta = Currency::from_micro_units(1);
    let mut destination = vec![123];
    assert_eq!(
        monetary_receipt::encode_transfer(&invalid, &mut destination),
        Err(MaterialWorldError::Wire)
    );
    assert_eq!(destination, [123]);
}

fn member_attendance(member: u8, site: u8) -> babylon_material_circuit::MemberLaborUseReceipt {
    let money = babylon_kernel::currency::Currency::from_micro_units;
    MemberLaborUseReceipt {
        member_id: StaffingMemberId::from_bytes([member; 32]),
        site_id: SiteId::from_bytes([site; 32]),
        unit_id: UnitId::from_bytes([5; 32]),
        payee: FinalDemandPrincipalId::from_bytes([2; 32]),
        compensation: LaborCompensation::Wage(money(3)),
        period: 7,
        available_hours: 6,
        planned_hours: 6,
        unplanned_hours: 0,
        attended_hours: 4,
        unattended_hours: 2,
        production_hours: 1,
        handling_hours: 0,
        maintenance_hours: 0,
        installation_hours: 0,
        idle_hours: 3,
        accrued_wages: money(12),
        production_wages: money(3),
        handling_wages: money(0),
        maintenance_wages: money(0),
        installation_wages: babylon_kernel::currency::Currency::from_micro_units(0),
        idle_wages: money(9),
    }
}

#[test]
fn attendance_receipt_encoding_roundtrips_without_sorting_hashed_shift_ids() {
    use babylon_material_circuit::{
        AccountId, EmploymentTerms, LaborUseReceipt, WageAccrualReceipt,
    };
    let members = [member_attendance(4, 1), member_attendance(1, 2)];
    let wages: Vec<_> = members
        .iter()
        .map(|row| {
            let terms = EmploymentTerms {
                member_id: row.member_id,
                site_id: row.site_id,
                unit_id: row.unit_id,
                payee: row.payee,
                compensation: row.compensation,
            };
            WageAccrualReceipt {
                shift: babylon_material_circuit::member_shift_id(7, &terms),
                employer: AccountId::Site(row.site_id),
                payee: AccountId::Household(row.payee),
                period: 7,
                obligated_hours: 4,
                amount: row.accrued_wages,
            }
        })
        .collect();
    assert!(
        wages[0].shift > wages[1].shift,
        "chronological wages are deliberately not hash ordered"
    );
    let labor: Vec<_> = members
        .iter()
        .map(|row| LaborUseReceipt {
            site_id: row.site_id,
            unit_id: row.unit_id,
            period: 7,
            available_hours: 6,
            planned_hours: 6,
            unplanned_hours: 0,
            funded_hours: 4,
            unfunded_hours: 2,
            non_wage_hours: 0,
            used_hours: 1,
            paid_idle_hours: 3,
            unpaid_idle_hours: 0,
        })
        .collect();
    monetary_receipt::validate_order(&wages, &labor)
        .expect("the authored fixture satisfies the rule");
    let mut bytes = RECEIPT_DOMAIN.to_vec();
    bytes.extend_from_slice(&20_u32.to_be_bytes());
    bytes.extend_from_slice(&7_u64.to_be_bytes());
    for tag in 1..=37 {
        bytes.push(tag);
        bytes.extend_from_slice(
            &if matches!(tag, 12 | 13 | 29) {
                2_u64
            } else {
                0
            }
            .to_be_bytes(),
        );
        if tag == 12 {
            for row in &wages {
                monetary_receipt::encode_accrual(row, 7, &mut bytes)
                    .expect("the fixture value encodes to its canonical bytes");
            }
        } else if tag == 13 {
            for row in &labor {
                monetary_receipt::encode_labor(row, 7, &mut bytes)
                    .expect("the fixture value encodes to its canonical bytes");
            }
        } else if tag == 29 {
            for row in &members {
                workforce_receipt::encode_attendance(row, 7, &mut bytes)
                    .expect("the fixture value encodes to its canonical bytes");
            }
        }
    }
    let decoded = material_world::decode_material_receipts(&bytes)
        .expect("the canonical bytes decode into the declared type");
    assert_eq!(decoded.wage_accruals, wages);
    assert_eq!(decoded.labor_use, labor);
    assert_eq!(decoded.member_labor_use, members);
    let reversed = [labor[1].clone(), labor[0].clone()];
    assert_eq!(
        monetary_receipt::validate_order(&wages, &reversed),
        Err(MaterialWorldError::Wire)
    );
}

// Exercises the real pre-allocation ceiling, without pretending a byte-capacity
// reservation is a valid giant economic state. No bytes are initialized here.
#[test]
fn register_byte_budget_is_one_gb_and_receipts_keep_their_independent_cap() {
    const ONE_GB: usize = 1_000_000_000;
    let admitted = material_world::bounded_bytes(ONE_GB, MAX_MATERIAL_WORLD_REGISTER_BYTES)
        .expect("the fixture call `bounded_bytes` succeeds for the authored inputs");
    assert_eq!(admitted.len(), 0);
    assert!(admitted.capacity() >= ONE_GB);
    assert_eq!(
        material_world::bounded_bytes(ONE_GB + 1, MAX_MATERIAL_WORLD_REGISTER_BYTES),
        Err(MaterialWorldError::ByteLimit)
    );
    let site = MaterialReceiptFormat::Site;
    let company = MaterialReceiptFormat::Company;
    // A wear receipt for every cohort that ran, up to the period's wear bound: 524,288 - 65,536 = 458,752 more
    // rows of 176 bytes. The bound stays when the installed cohorts' is raised to 1,048,576: 524,288 more rows of
    // 176 bytes (92,274,688) would carry the stored package past PostgreSQL's `bytea` limit.
    assert_eq!(material_world::receipt_row_limit(30), 524_288);
    assert_eq!(
        material_world::receipt_row_limit(30),
        babylon_material_circuit::MAX_EQUIPMENT_WEAR_RECEIPTS_PER_PERIOD
    );
    assert_eq!(
        babylon_material_circuit::MAX_INSTALLED_EQUIPMENT_COHORTS,
        1_048_576
    );
    assert_eq!(material_world::RECEIPT_ROW_BYTES[30], 176);
    assert_eq!(458_752 * 176, 80_740_352);
    assert_eq!(site.maximum_bytes(), 925_434_745 + 80_740_352);
    assert_eq!(site.maximum_bytes(), 1_006_175_097);
    assert_eq!(company.maximum_bytes(), 947_585_922 + 80_740_352);
    assert_eq!(company.maximum_bytes(), 1_028_326_274);
    assert_eq!(company.maximum_bytes(), MAX_MATERIAL_TICK_RECEIPT_BYTES);
    // Format 23 leaves room for the longer stored headers of its five new families.
    assert_eq!(
        MaterialReceiptFormat::OpeningRecords.maximum_bytes(),
        MAX_MATERIAL_TICK_RECEIPT_BYTES - 250
    );
    assert_eq!(&company.widths()[site.widths().len()..], &[169, 308]);
    assert_eq!(material_world::receipt_row_limit(38), 1_769_472);
    assert_eq!(
        material_world::bounded_bytes(
            MAX_MATERIAL_TICK_RECEIPT_BYTES + 1,
            MAX_MATERIAL_TICK_RECEIPT_BYTES
        ),
        Err(MaterialWorldError::ByteLimit)
    );
}

#[test]
fn previous_receipt17_handling_semantics_are_not_admitted_as_current() {
    let mut previous = local_handoff_receipts();
    let domain = b"babylon.material-tick-receipts.v17\0";
    previous[..domain.len()].copy_from_slice(domain);
    previous[domain.len()..domain.len() + 4].copy_from_slice(&17_u32.to_be_bytes());
    assert_eq!(
        material_world::decode_material_receipts(&previous),
        Err(MaterialWorldError::Wire)
    );
}

// The admission contract compares the internal candidate path with the external
// wire path on one already-canonical engine state.
fn admission_control() -> (MaterialCatalog, MaterialCircuitState) {
    let catalog = MaterialCatalog::try_new(babylon_material_circuit::MaterialCatalogDefinition {
        market_clearing: None,
        capacity_policy: CapacitySupply::FiniteSchedule,
        site_logistics_nodes: vec![],
        process_outputs: vec![],
        input_coefficients: vec![],
        labor_coefficients: vec![],
        commodities: vec![],
        supplier_routes: vec![],
        route_stages: vec![],
        merchants: vec![],
        handling_coefficients: vec![],
        company_portfolios: None,
        company_payouts: vec![],
        maintenance_binding: None,
        aid_mandates: vec![],
        household_time_policy: vec![],
        service_inputs: vec![],
        household_needs: vec![],
    })
    .expect("the empty control catalog canonicalizes");
    let state = babylon_material_circuit::advance_material_circuit(
        &catalog,
        &MaterialCircuitState {
            period: 1,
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
        },
    )
    .expect("the empty control circuit closes one period")
    .state;
    (catalog, state)
}

#[test]
fn validated_candidate_admission_matches_external_decode_identity() {
    let (catalog, state) = admission_control();
    let candidate = MaterialWorldRegister::from_validated_candidate(&catalog, state.clone())
        .expect("the engine's canonical successor admits in one pass");
    assert_eq!(candidate.completed_tick(), 1);
    assert_eq!(candidate.state(), &state);
    assert_eq!(candidate.catalog_digest(), catalog.catalog_digest());
    let external =
        MaterialWorldRegister::decode_external(&catalog, candidate.canonical_bytes().to_vec())
            .expect("the admitted canonical bytes satisfy full wire validation");
    assert_eq!(external.digest(), candidate.digest());
    assert_eq!(external.canonical_bytes(), candidate.canonical_bytes());
    assert_eq!(external.state(), candidate.state());
    assert_eq!(
        material_world::nominal_material_world_hash([7; 32], &external),
        material_world::nominal_material_world_hash([7; 32], &candidate)
    );
}

#[test]
fn external_decode_refuses_a_catalog_that_did_not_admit_the_bytes() {
    let (catalog, state) = admission_control();
    let admitted = MaterialWorldRegister::from_validated_candidate(&catalog, state)
        .expect("the engine's canonical successor admits in one pass");
    let mut foreign = catalog.clone().into_definition();
    foreign
        .household_needs
        .push(babylon_material_circuit::HouseholdNeed {
            principal_id: FinalDemandPrincipalId::from_bytes([9; 32]),
            good_id: GoodId::from_bytes([9; 32]),
            unit_id: UnitId::from_bytes([9; 32]),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 1,
        });
    let foreign = MaterialCatalog::try_new(foreign).expect("the foreign catalog canonicalizes");
    assert_eq!(
        MaterialWorldRegister::decode_external(&foreign, admitted.canonical_bytes().to_vec()),
        Err(MaterialWorldError::Circuit(
            babylon_material_circuit::MaterialCircuitError::WireDomain
        ))
    );
}

#[test]
fn a_refused_successor_leaves_the_published_register_unchanged() {
    let (catalog, state) = admission_control();
    let published = MaterialWorldRegister::from_validated_candidate(&catalog, state)
        .expect("the engine's canonical successor admits in one pass");
    let before = published.canonical_bytes().to_vec();
    let digest = published.digest();
    let successor = babylon_material_circuit::advance_material_circuit(&catalog, published.state())
        .expect("the published period closes once")
        .state;
    let advanced = babylon_material_circuit::advance_material_circuit(&catalog, &successor)
        .expect("the successor period closes once");
    assert_eq!(
        published
            .prepare_transition(
                &catalog,
                advanced,
                None,
                &[],
                &babylon_practice_contract::StateForces::default(),
                None,
                None,
            )
            .err(),
        Some(MaterialWorldError::PeriodMismatch)
    );
    assert_eq!(published.canonical_bytes(), before.as_slice());
    assert_eq!(published.digest(), digest);
    assert_eq!(published.completed_tick(), 1);
}

#[allow(
    dead_code,
    reason = "the shared paper-control fixture also supports other material tests"
)]
#[path = "../../../babylon-material-circuit/tests/support/organizer_funding_control.rs"]
pub(crate) mod agency_control;

#[test]
fn actual_paid_agency_attendance_roundtrips_through_the_canonical_tick() {
    use babylon_material_circuit::AccountId;
    use babylon_material_circuit::AgencyAttendanceInput;
    use babylon_material_circuit::AgencyAttendanceOutcome;

    let (catalog, opening) = agency_control::opening_with_agency(500_000);
    let AccountId::Organization(agency) = agency_control::organization() else {
        unreachable!("the fixture agency is an organization")
    };
    let principal_id = agency_control::recipient();
    let residence = opening
        .final_demand_principals
        .iter()
        .find(|row| row.id == principal_id)
        .expect("the fixture contains the household")
        .location;
    let intent_id = [71; 32];
    let input = AgencyAttendanceInput {
        intent_id,
        shift_id: babylon_material_circuit::agency_shift_id(opening.period, intent_id),
        agency,
        principal_id,
        residence,
        labor_unit_id: agency_control::unit(90),
        due_period: opening.period,
        hours: 1,
        hourly_rate: agency_control::money(100_000),
    };
    let completed = babylon_material_circuit::close_material_period_with_support(
        &catalog,
        &opening,
        &[],
        &[],
        &[input],
    )
    .expect("the funded agency close starts")
    .finish_with_workforce(
        &catalog,
        agency_control::labor(2),
        agency_control::members(2),
    )
    .expect("the funded agency close finishes");
    assert_eq!(
        completed.agency_attendance[0].outcome,
        AgencyAttendanceOutcome::Paid
    );
    let bytes = material_world::encode_material_receipts(&catalog, 1, &completed)
        .expect("actual paid attendance must encode as canonical evidence");
    let decoded = material_world::decode_material_receipts(&bytes)
        .expect("actual paid attendance must decode from canonical evidence");
    assert_eq!(decoded.wage_accruals, completed.wage_accruals);
    assert_eq!(decoded.household_time, completed.household_time);
    assert_eq!(decoded.money_transfers, completed.money_transfers);
    assert_eq!(decoded.agency_paid.len(), 1);
    assert_eq!(decoded.agency_paid[0].wage, agency_control::money(100_000));
    let row = bytes.len() - 192;
    for offset in [0, 32, 64, 96, 128, 160, 168, 176] {
        let mut changed = bytes.clone();
        changed[row + offset + if offset >= 160 { 7 } else { 0 }] ^= 1;
        assert!(
            material_world::decode_material_receipts(&changed).is_err(),
            "tampered paid field {offset}"
        );
    }
    let mut missing = bytes.clone();
    missing.truncate(row);
    missing[row - 8..row].copy_from_slice(&0_u64.to_be_bytes());
    assert!(material_world::decode_material_receipts(&missing).is_err());
    let mut duplicate = bytes.clone();
    duplicate[row - 8..row].copy_from_slice(&2_u64.to_be_bytes());
    duplicate.extend_from_slice(&bytes[row..]);
    assert!(material_world::decode_material_receipts(&duplicate).is_err());
    let mut forged = completed.clone();
    forged.agency_attendance[0].input.agency =
        babylon_material_circuit::OrganizationAccountId::from_bytes([99; 32]);
    assert!(material_world::encode_material_receipts(&catalog, 1, &forged).is_err());
    let mut duplicated = completed.clone();
    duplicated
        .agency_attendance
        .push(duplicated.agency_attendance[0].clone());
    assert!(material_world::encode_material_receipts(&catalog, 1, &duplicated).is_err());
}

#[test]
fn unfunded_and_cancelled_agency_inputs_do_not_forge_paid_evidence() {
    use babylon_material_circuit::AccountId;
    use babylon_material_circuit::AgencyAttendanceInput;
    use babylon_material_circuit::AgencyAttendanceOutcome;
    for funded in [false, true] {
        let (catalog, opening) =
            agency_control::opening_with_agency(if funded { 500_000 } else { 0 });
        let mut definition = catalog.into_definition();
        if funded {
            let policy = definition
                .household_time_policy
                .iter_mut()
                .find(|p| p.principal_id == agency_control::recipient())
                .expect("recipient policy");
            policy.hours_per_eligible_person = 1;
        }
        let catalog = MaterialCatalog::try_new(definition).expect("catalog is valid");
        let AccountId::Organization(agency) = agency_control::organization() else {
            unreachable!()
        };
        let principal_id = agency_control::recipient();
        let residence = opening
            .final_demand_principals
            .iter()
            .find(|p| p.id == principal_id)
            .expect("recipient exists")
            .location;
        let intent_id = [75; 32];
        let input = AgencyAttendanceInput {
            intent_id,
            shift_id: babylon_material_circuit::agency_shift_id(1, intent_id),
            agency,
            principal_id,
            residence,
            labor_unit_id: agency_control::unit(90),
            due_period: 1,
            hours: 1,
            hourly_rate: agency_control::money(100_000),
        };
        let result = babylon_material_circuit::close_material_period_with_support(
            &catalog,
            &opening,
            &[],
            &[],
            &[input],
        )
        .expect("close begins")
        .finish_with_workforce(
            &catalog,
            agency_control::labor(2),
            agency_control::members(2),
        )
        .expect("close finishes");
        assert_eq!(
            result.agency_attendance[0].outcome,
            if funded {
                AgencyAttendanceOutcome::InsufficientTime
            } else {
                AgencyAttendanceOutcome::NoFunds
            }
        );
        let canonical = material_world::encode_material_receipts(&catalog, 1, &result)
            .expect("nonpaid close encodes");
        assert_eq!(
            material_world::decode_material_receipts(&canonical)
                .expect("nonpaid close decodes")
                .agency_paid
                .len(),
            0
        );
        material_world::validate_committed_nonpaid(&result.agency_attendance[0], &canonical)
            .expect("the original nonpaid result joins its committed material receipts");
        let mut forged = result.agency_attendance[0].clone();
        forged.input.shift_id = babylon_material_circuit::agency_shift_id(1, [76; 32]);
        assert!(material_world::validate_committed_nonpaid(&forged, &canonical).is_err());
    }
}

fn round2_agency_transition(
    funded: bool,
    short_time: bool,
) -> (MaterialCatalog, MaterialCircuitTransition) {
    use babylon_material_circuit::AccountId;
    use babylon_material_circuit::AgencyAttendanceInput;
    let (catalog, opening) = agency_control::opening_with_agency(if funded { 500_000 } else { 0 });
    let mut definition = catalog.into_definition();
    if short_time {
        definition
            .household_time_policy
            .iter_mut()
            .find(|row| row.principal_id == agency_control::recipient())
            .expect("recipient policy")
            .hours_per_eligible_person = 1;
    }
    let catalog = MaterialCatalog::try_new(definition).expect("catalog valid");
    let AccountId::Organization(agency) = agency_control::organization() else {
        unreachable!()
    };
    let principal_id = agency_control::recipient();
    let residence = opening
        .final_demand_principals
        .iter()
        .find(|row| row.id == principal_id)
        .expect("recipient exists")
        .location;
    let intent_id = [71; 32];
    let input = AgencyAttendanceInput {
        intent_id,
        shift_id: babylon_material_circuit::agency_shift_id(1, intent_id),
        agency,
        principal_id,
        residence,
        labor_unit_id: agency_control::unit(90),
        due_period: 1,
        hours: 1,
        hourly_rate: agency_control::money(100_000),
    };
    let result = babylon_material_circuit::close_material_period_with_support(
        &catalog,
        &opening,
        &[],
        &[],
        &[input],
    )
    .expect("close begins")
    .finish_with_workforce(
        &catalog,
        agency_control::labor(2),
        agency_control::members(2),
    )
    .expect("close finishes");
    (catalog, result)
}

fn round2_family(bytes: &[u8], target: usize) -> (usize, usize, usize) {
    let mut cursor = RECEIPT_DOMAIN.len() + 12;
    for (index, width) in material_world::RECEIPT_ROW_BYTES.iter().enumerate() {
        assert_eq!(usize::from(bytes[cursor]), index + 1);
        let count = u64::from_be_bytes(
            bytes[cursor + 1..cursor + 9]
                .try_into()
                .expect("family count"),
        );
        cursor += 9;
        if index + 1 == target {
            return (cursor, usize::try_from(count).expect("count fits"), *width);
        }
        cursor += usize::try_from(count).expect("count fits") * width;
    }
    unreachable!("expected receipt family")
}

#[test]
fn round2_paid_priority_refuses_coherent_protected_and_unpaid_shortfalls() {
    use babylon_material_circuit::CircuitAccounting;
    use babylon_material_circuit::HouseholdTimeAccounting;
    let (catalog, result) = round2_agency_transition(true, false);
    let canonical =
        material_world::encode_material_receipts(&catalog, 1, &result).expect("paid close encodes");
    let (start, count, width) = round2_family(&canonical, 34);
    let row = (0..count)
        .map(|i| start + i * width)
        .find(|&i| canonical[i..i + 32] == agency_control::recipient().as_bytes())
        .expect("paid household time row");
    for unpaid in [false, true] {
        let mut changed = canonical.clone();
        let attended = u64::from_be_bytes(
            changed[row + 80..row + 88]
                .try_into()
                .expect("attended hours"),
        );
        for (offset, value) in [
            (72, attended),
            (88, 0),
            (96, u64::from(!unpaid)),
            (104, u64::from(unpaid)),
            (112, 0),
            (120, u64::from(unpaid)),
            (128, 0),
        ] {
            changed[row + offset..row + offset + 8].copy_from_slice(&value.to_be_bytes());
        }
        assert!(
            material_world::decode_material_receipts(&changed).is_err(),
            "priority shortfall must refuse"
        );
        let mut forged = result.clone();
        let item = forged
            .household_time
            .iter_mut()
            .find(|r| r.principal_id == agency_control::recipient())
            .expect("household row");
        item.endowment_hours = item.attended_hours;
        item.protected_hours = 0;
        item.protected_unresolved_hours = u64::from(!unpaid);
        item.unpaid_requested_hours = u64::from(unpaid);
        item.unpaid_allocated_hours = 0;
        item.unpaid_unresolved_hours = u64::from(unpaid);
        item.contribution_available_hours = 0;
        item.validate()
            .expect("the forged time partition is individually coherent");
        let CircuitAccounting::Monetary(economy) = &mut forged.state.accounting else {
            unreachable!()
        };
        let HouseholdTimeAccounting::Modeled(book) = &mut economy.household_time else {
            unreachable!()
        };
        *book
            .receipts
            .iter_mut()
            .find(|r| r.principal_id == item.principal_id)
            .expect("state time row") = item.clone();
        assert!(
            material_world::encode_material_receipts(&catalog, 1, &forged).is_err(),
            "priority shortfall must refuse on encode"
        );
    }
}

#[test]
fn round2_paid_reservation_must_precede_payment_on_encode_and_decode() {
    use babylon_material_circuit::MoneyTransferPurpose;
    let (catalog, result) = round2_agency_transition(true, false);
    let shift = result.agency_attendance[0].input.shift_id;
    let reservation = result
        .money_transfers
        .iter()
        .position(|t| t.purpose == MoneyTransferPurpose::ShiftReservation(shift))
        .expect("reservation");
    let payment = result
        .money_transfers
        .iter()
        .position(|t| t.purpose == MoneyTransferPurpose::WagePayment(shift))
        .expect("payment");
    assert!(reservation < payment);
    let canonical =
        material_world::encode_material_receipts(&catalog, 1, &result).expect("paid close encodes");
    let (start, _, width) = round2_family(&canonical, 11);
    let mut changed = canonical.clone();
    let first = canonical[start + reservation * width..start + (reservation + 1) * width].to_vec();
    let second = canonical[start + payment * width..start + (payment + 1) * width].to_vec();
    changed[start + reservation * width..start + (reservation + 1) * width]
        .copy_from_slice(&second);
    changed[start + payment * width..start + (payment + 1) * width].copy_from_slice(&first);
    assert!(
        material_world::decode_material_receipts(&changed).is_err(),
        "payment before reserve must refuse"
    );
    let mut forged = result;
    forged.money_transfers.swap(reservation, payment);
    assert!(
        material_world::encode_material_receipts(&catalog, 1, &forged).is_err(),
        "payment before reserve must refuse on encode"
    );
}

#[test]
fn round2_cancelled_reservation_must_precede_cancellation() {
    use babylon_material_circuit::MoneyTransferPurpose;
    let (catalog, mut result) = round2_agency_transition(true, true);
    let shift = result.agency_attendance[0].input.shift_id;
    let reservation = result
        .money_transfers
        .iter()
        .position(|t| t.purpose == MoneyTransferPurpose::ShiftReservation(shift))
        .expect("reservation");
    let cancellation = result
        .money_transfers
        .iter()
        .position(|t| t.purpose == MoneyTransferPurpose::ShiftCancellation(shift))
        .expect("cancellation");
    assert!(reservation < cancellation);
    let canonical = material_world::encode_material_receipts(&catalog, 1, &result)
        .expect("cancelled close encodes");
    let (start, _, width) = round2_family(&canonical, 11);
    let mut changed = canonical.clone();
    let first = canonical[start + reservation * width..start + (reservation + 1) * width].to_vec();
    let second =
        canonical[start + cancellation * width..start + (cancellation + 1) * width].to_vec();
    changed[start + reservation * width..start + (reservation + 1) * width]
        .copy_from_slice(&second);
    changed[start + cancellation * width..start + (cancellation + 1) * width]
        .copy_from_slice(&first);
    assert!(
        material_world::decode_material_receipts(&changed).is_err(),
        "cancellation before reserve must refuse on decode"
    );
    result.money_transfers.swap(reservation, cancellation);
    assert!(
        material_world::encode_material_receipts(&catalog, 1, &result).is_err(),
        "cancellation before reserve must refuse"
    );
}

fn closed_admission_period() -> (MaterialCatalog, MaterialCircuitTransition) {
    let (catalog, state) = admission_control();
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the control circuit closes one period");
    (catalog, transition)
}

#[test]
fn a_transition_with_household_wants_is_refused() {
    use babylon_material_circuit::{HouseholdWantReceipt, OrderId, WantTier};
    let (catalog, mut transition) = closed_admission_period();
    assert!(material_world::encode_material_receipts(&catalog, 2, &transition).is_ok());
    let price = babylon_kernel::currency::Currency::from_micro_units(4_000_000);
    transition.household_wants.push(HouseholdWantReceipt {
        period: 2,
        principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
        tier: WantTier::Comfort,
        seller_site_id: SiteId::from_bytes([2; 32]),
        good_id: GoodId::from_bytes([3; 32]),
        unit_id: UnitId::from_bytes([4; 32]),
        order_id: OrderId::from_bytes([5; 32]),
        wanted_quantity: 1,
        bought_quantity: 0,
        posted_price: price,
        unit_price: price,
    });
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 2, &transition),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn a_transition_with_tier_rows_is_refused() {
    use babylon_material_circuit::{HouseholdTierReceipt, WantTier};
    let (catalog, mut transition) = closed_admission_period();
    assert!(material_world::encode_material_receipts(&catalog, 2, &transition).is_ok());
    let zero = babylon_kernel::currency::Currency::from_micro_units(0);
    transition.household_tiers.push(HouseholdTierReceipt {
        period: 2,
        principal_id: FinalDemandPrincipalId::from_bytes([1; 32]),
        tier: WantTier::Luxury,
        wanted_value: zero,
        bought_value: zero,
    });
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 2, &transition),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn a_state_with_the_extension_writes_format_23_and_one_without_keeps_its_bytes() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{PublicAccountId, PublicBudget, PublicSpendingRule};
    let (catalog, mut transition) = round2_agency_transition(true, false);
    let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
        panic!("the agency circuit is monetary");
    };
    economy.financial.public_budgets.push(PublicBudget {
        public_account: PublicAccountId::from_bytes([240; 32]),
        period_cap: Currency::from_micro_units(0),
        cash_floor: Currency::from_micro_units(0),
        rule: PublicSpendingRule::CappedInOrder,
    });
    assert!(!transition.state.has_public_program_extension());
    let before = material_world::encode_material_receipts(&catalog, 1, &transition)
        .expect("a state without the extension encodes");
    let earlier =
        material_world::MaterialReceiptFormat::identify(&before).expect("a format of the register");
    assert!(!earlier.carries_opening_records());
    let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
        panic!("the agency circuit is monetary");
    };
    economy.financial.public_budgets[0].rule = PublicSpendingRule::CashInProportion;
    assert!(transition.state.has_public_program_extension());
    let bytes = material_world::encode_material_receipts(&catalog, 1, &transition)
        .expect("a state with the extension encodes in format 23");
    assert_eq!(
        material_world::MaterialReceiptFormat::identify(&bytes),
        Some(material_world::MaterialReceiptFormat::OpeningRecords)
    );
    // The same rows under another frame: five empty families more, each a tag and a count.
    let frame = |format: material_world::MaterialReceiptFormat| {
        format.domain().len() + 12 + format.widths().len() * 9
    };
    assert_eq!(
        bytes.len() - frame(material_world::MaterialReceiptFormat::OpeningRecords),
        before.len() - frame(earlier)
    );
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 23 decodes");
    assert_eq!(decoded.market_clearings.len(), 0);
    assert_eq!(decoded.household_wants.len(), 0);
    assert_eq!(decoded.household_tiers.len(), 0);
    assert_eq!(decoded.public_programs.len(), 0);
    assert_eq!(decoded.adjustments.len(), 0);
    let earlier_rows = material_world::decode_material_receipts(&before).expect("it decodes");
    assert_eq!(decoded, earlier_rows);
}

/// A format 23 world (the public-program extension on) for the tests of format 24.
fn opening_records_world() -> (MaterialCatalog, MaterialCircuitTransition) {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{PublicAccountId, PublicBudget, PublicSpendingRule};
    let (catalog, mut transition) = round2_agency_transition(true, false);
    let CircuitAccounting::Monetary(economy) = &mut transition.state.accounting else {
        panic!("the agency circuit is monetary");
    };
    economy.financial.public_budgets.push(PublicBudget {
        public_account: PublicAccountId::from_bytes([240; 32]),
        period_cap: Currency::from_micro_units(0),
        cash_floor: Currency::from_micro_units(0),
        rule: PublicSpendingRule::CashInProportion,
    });
    (catalog, transition)
}

/// A withheld receipt of the first member that uses labor, withholding `hours` of what its use offered.
fn withheld_row(transition: &MaterialCircuitTransition, hours: u64) -> WithheldReceipt {
    let used = transition
        .member_labor_use
        .first()
        .expect("the world has a member that uses labor");
    WithheldReceipt {
        period: used.period,
        member_id: used.member_id,
        site_id: used.site_id,
        payee: used.payee,
        rolls_hours: used.available_hours + hours,
        withheld_hours: hours,
    }
}

#[test]
fn format_24_carries_hours_withheld_after_the_families_of_format_23() {
    let format = MaterialReceiptFormat::Orders;
    assert_eq!(format.version(), 24);
    assert_eq!(
        format.maximum_bytes(),
        MAX_MATERIAL_TICK_RECEIPT_BYTES - 500
    );
    let opening = MaterialReceiptFormat::OpeningRecords.widths();
    assert_eq!(&format.widths()[..opening.len()], opening);
    assert_eq!(&format.widths()[opening.len()..], &[112, 100, 84, 102, 85]);
    assert!(format.carries_opening_records() && format.carries_lifecycle());
    assert!(format.carries_orders());
    assert!(!MaterialReceiptFormat::OpeningRecords.carries_orders());

    let (catalog, mut transition) = opening_records_world();
    let before = material_world::encode_material_receipts(&catalog, 1, &transition)
        .expect("the world encodes without orders");
    assert_eq!(
        MaterialReceiptFormat::identify(&before),
        Some(MaterialReceiptFormat::OpeningRecords)
    );
    // A member whose use offered all of its rolls withheld nothing: the join holds, and the row is kept.
    let row = withheld_row(&transition, 0);
    transition.orders.push(OrderReceipt::Withheld(row));
    let bytes = material_world::encode_material_receipts(&catalog, 1, &transition)
        .expect("a close with hours withheld encodes in format 24");
    assert_eq!(
        MaterialReceiptFormat::identify(&bytes),
        Some(MaterialReceiptFormat::Orders)
    );
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 24 decodes");
    assert_eq!(decoded.withheld, vec![row]);
    let earlier = material_world::decode_material_receipts(&before).expect("format 23 decodes");
    assert_eq!(
        material_world::MaterialTickReceipts {
            withheld: Vec::new(),
            ..decoded
        },
        earlier
    );
}

/// A rate receipt of the workplace and unit of the first member that uses labor (PF1).
fn rate_row(transition: &MaterialCircuitTransition) -> RateReceipt {
    let used = transition
        .member_labor_use
        .first()
        .expect("the world has a member that uses labor");
    RateReceipt {
        period: used.period,
        site_id: used.site_id,
        unit_id: used.unit_id,
        old_rate: Currency::from_micro_units(10_000_000),
        new_rate: Currency::from_micro_units(12_000_000),
        rows: 1,
    }
}

#[test]
fn format_24_carries_a_rate_set_by_order() {
    let (catalog, mut transition) = opening_records_world();
    let before = material_world::encode_material_receipts(&catalog, 1, &transition)
        .expect("the world encodes without orders");
    let row = rate_row(&transition);
    transition.orders.push(OrderReceipt::Rate(row));
    let bytes = material_world::encode_material_receipts(&catalog, 1, &transition)
        .expect("a close with a rate set by order encodes in format 24");
    assert_eq!(
        MaterialReceiptFormat::identify(&bytes),
        Some(MaterialReceiptFormat::Orders)
    );
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 24 decodes");
    assert_eq!(decoded.rates, vec![row]);
    assert_eq!(
        decoded.withheld,
        Vec::new(),
        "a rate alone withholds no hours"
    );
    let earlier = material_world::decode_material_receipts(&before).expect("format 23 decodes");
    assert_eq!(
        material_world::MaterialTickReceipts {
            rates: Vec::new(),
            ..decoded
        },
        earlier
    );
}

#[test]
fn format_24_refuses_a_rate_row_that_breaks_its_own_rule() {
    let (catalog, transition) = opening_records_world();
    let refused = |row: RateReceipt| {
        let mut with = transition.clone();
        with.orders.push(OrderReceipt::Rate(row));
        material_world::encode_material_receipts(&catalog, 1, &with)
    };
    let row = rate_row(&transition);
    let other_period = RateReceipt {
        period: row.period + 1,
        ..row
    };
    let no_rows = RateReceipt { rows: 0, ..row };
    let nothing = RateReceipt {
        new_rate: Currency::from_micro_units(0),
        ..row
    };
    for broken in [other_period, no_rows, nothing] {
        assert_eq!(
            refused(broken),
            Err(MaterialWorldError::Wire),
            "{broken:?} is refused"
        );
    }
}

#[test]
fn format_24_refuses_withheld_hours_the_member_still_offered_and_other_orders() {
    let (catalog, transition) = opening_records_world();
    // Withheld hours that the member's use still offered: the rolls less the hours withheld are more than it offered.
    let mut more = transition.clone();
    let mut row = withheld_row(&more, 5);
    row.withheld_hours = 3;
    more.orders.push(OrderReceipt::Withheld(row));
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &more),
        Err(MaterialWorldError::Wire)
    );
    // A row of another period.
    let mut other = transition.clone();
    let mut row = withheld_row(&other, 0);
    row.period += 1;
    other.orders.push(OrderReceipt::Withheld(row));
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &other),
        Err(MaterialWorldError::Wire)
    );
    // Hours above the rolls have no family.
    let mut above = transition;
    above.orders.push(OrderReceipt::AboveRolls(
        babylon_material_circuit::AboveRollsReceipt {
            period: 1,
            member_id: babylon_material_circuit::StaffingMemberId::from_bytes([9; 32]),
            site_id: babylon_material_circuit::SiteId::from_bytes([6; 32]),
            payee: FinalDemandPrincipalId::from_bytes([8; 32]),
            hours: 1,
            attended_hours: 0,
            cause: AboveRollsCause::StruckWork,
        },
    ));
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &above),
        Err(MaterialWorldError::Wire)
    );
}

/// The world with one more transfer, dues of `amount` from the payee of the first member that uses labor to an
/// organization, and the share's receipt naming it (PF3).
fn with_wage_share(
    transition: &MaterialCircuitTransition,
    amount: i128,
) -> (MaterialCircuitTransition, WageShareReceipt) {
    use babylon_material_circuit::{
        AccountId, CashTransferPurpose, MoneyLocation, MoneyPosting, MoneyTransferPurpose,
        MoneyTransferReceipt, OrganizationAccountId, WageShareOrder,
    };
    let mut paid = transition.clone();
    let organization = OrganizationAccountId::from_bytes([7; 32]);
    let payer = paid
        .member_labor_use
        .first()
        .expect("the world has a member that uses labor")
        .payee;
    let transfer_ordinal = u32::try_from(paid.money_transfers.len()).expect("few transfers");
    paid.money_transfers.push(MoneyTransferReceipt {
        purpose: MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid),
        debit: MoneyPosting {
            location: MoneyLocation::Cash(AccountId::Household(payer)),
            delta: Currency::from_micro_units(-amount),
        },
        credit: MoneyPosting {
            location: MoneyLocation::Cash(AccountId::Organization(organization)),
            delta: Currency::from_micro_units(amount),
        },
    });
    let row = WageShareReceipt {
        period: 1,
        order: WageShareOrder {
            payer,
            organization,
            share_bps: 200,
        },
        net_wages: Currency::from_micro_units(amount * 50),
        amount: Currency::from_micro_units(amount),
        transfer_ordinal: Some(transfer_ordinal),
    };
    paid.orders.push(OrderReceipt::WageShare(row));
    (paid, row)
}

#[test]
fn format_24_carries_a_share_of_wages_and_one_that_took_nothing() {
    let (catalog, transition) = opening_records_world();
    let (paid, row) = with_wage_share(&transition, 8_000_000);
    let bytes = material_world::encode_material_receipts(&catalog, 1, &paid)
        .expect("a close with dues encodes in format 24");
    assert_eq!(
        MaterialReceiptFormat::identify(&bytes),
        Some(MaterialReceiptFormat::Orders)
    );
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 24 decodes");
    assert_eq!(decoded.wage_shares, vec![row]);
    assert_eq!(decoded.money_transfers, paid.money_transfers);
    assert!(decoded.withheld.is_empty() && decoded.fund_payments.is_empty());
    // A household with no pay owes nothing: its row has no transfer.
    let mut unpaid = transition;
    let nothing = WageShareReceipt {
        net_wages: Currency::from_micro_units(0),
        amount: Currency::from_micro_units(0),
        transfer_ordinal: None,
        ..row
    };
    unpaid.orders.push(OrderReceipt::WageShare(nothing));
    let bytes = material_world::encode_material_receipts(&catalog, 1, &unpaid)
        .expect("dues that took nothing encode");
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 24 decodes");
    assert_eq!(decoded.wage_shares, vec![nothing]);
}

#[test]
fn format_24_refuses_a_share_of_wages_that_its_transfer_does_not_show() {
    let (catalog, transition) = opening_records_world();
    let (paid, row) = with_wage_share(&transition, 8_000_000);
    let changed = |change: fn(&mut WageShareReceipt)| {
        let mut with = paid.clone();
        let Some(OrderReceipt::WageShare(last)) = with.orders.last_mut() else {
            panic!("the share is the last order");
        };
        change(last);
        material_world::encode_material_receipts(&catalog, 1, &with)
    };
    assert!(changed(|_| {}).is_ok());
    assert_eq!(
        changed(|row| row.period += 1),
        Err(MaterialWorldError::Wire),
        "another period"
    );
    assert_eq!(
        changed(|row| row.amount = Currency::from_micro_units(1)),
        Err(MaterialWorldError::Wire),
        "an amount its transfer did not move"
    );
    assert_eq!(
        changed(|row| row.amount = Currency::from_micro_units(0)),
        Err(MaterialWorldError::Wire),
        "a transfer with nothing taken"
    );
    assert_eq!(
        changed(|row| row.transfer_ordinal = None),
        Err(MaterialWorldError::Wire),
        "something taken with no transfer"
    );
    assert_eq!(
        changed(|row| row.transfer_ordinal = Some(0)),
        Err(MaterialWorldError::Wire),
        "a transfer that is not the household's dues"
    );
    assert_eq!(
        changed(|row| row.net_wages = Currency::from_micro_units(1)),
        Err(MaterialWorldError::Wire),
        "more taken than the pay"
    );
    assert_eq!(
        changed(|row| row.order.share_bps = 0),
        Err(MaterialWorldError::Wire),
        "no share"
    );
    assert_eq!(
        changed(|row| row.order.payer = FinalDemandPrincipalId::from_bytes([8; 32])),
        Err(MaterialWorldError::Wire),
        "another household"
    );
    let mut twice = paid.clone();
    twice.orders.push(OrderReceipt::WageShare(row));
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &twice),
        Err(MaterialWorldError::Wire),
        "a transfer is one share's"
    );
    // A group with a share at a second workplace has a row of its own there (ADR360 R5): here one that took
    // nothing, beside the share that paid.
    let mut beside = paid.clone();
    beside
        .orders
        .push(OrderReceipt::WageShare(WageShareReceipt {
            net_wages: Currency::from_micro_units(0),
            amount: Currency::from_micro_units(0),
            transfer_ordinal: None,
            ..row
        }));
    assert!(
        material_world::encode_material_receipts(&catalog, 1, &beside).is_ok(),
        "a group pays once for each of its shares"
    );
}

/// The world with one more transfer, strike pay of `amount` from a fund to the payee of the first member that
/// uses labor, and the payment's receipt naming it (PF3).
fn with_fund_payment(
    transition: &MaterialCircuitTransition,
    amount: i128,
) -> (MaterialCircuitTransition, FundPaymentReceipt) {
    use babylon_material_circuit::{
        AccountId, CashTransferPurpose, FundPaymentOrder, MoneyLocation, MoneyPosting,
        MoneyTransferPurpose, MoneyTransferReceipt, OrganizationAccountId,
    };
    let mut paid = transition.clone();
    let organization = OrganizationAccountId::from_bytes([7; 32]);
    let household = paid
        .member_labor_use
        .first()
        .expect("the world has a member that uses labor")
        .payee;
    let transfer_ordinal = u32::try_from(paid.money_transfers.len()).expect("few transfers");
    paid.money_transfers.push(MoneyTransferReceipt {
        purpose: MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid),
        debit: MoneyPosting {
            location: MoneyLocation::Cash(AccountId::Organization(organization)),
            delta: Currency::from_micro_units(-amount),
        },
        credit: MoneyPosting {
            location: MoneyLocation::Cash(AccountId::Household(household)),
            delta: Currency::from_micro_units(amount),
        },
    });
    let row = FundPaymentReceipt {
        period: 1,
        order: FundPaymentOrder {
            organization,
            household,
            amount: Currency::from_micro_units(amount),
        },
        transfer_ordinal,
    };
    paid.orders.push(OrderReceipt::FundPayment(row));
    (paid, row)
}

#[test]
fn format_24_carries_a_payment_from_a_fund() {
    let (catalog, transition) = opening_records_world();
    let (paid, row) = with_fund_payment(&transition, 400_000_000);
    let bytes = material_world::encode_material_receipts(&catalog, 1, &paid)
        .expect("a close with strike pay encodes in format 24");
    assert_eq!(
        MaterialReceiptFormat::identify(&bytes),
        Some(MaterialReceiptFormat::Orders)
    );
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 24 decodes");
    assert_eq!(decoded.fund_payments, vec![row]);
    assert_eq!(decoded.money_transfers, paid.money_transfers);
    assert!(decoded.withheld.is_empty() && decoded.rates.is_empty());
}

#[test]
fn format_24_refuses_a_payment_from_a_fund_that_its_transfer_does_not_show() {
    let (catalog, transition) = opening_records_world();
    let (paid, row) = with_fund_payment(&transition, 400_000_000);
    let changed = |change: fn(&mut FundPaymentReceipt)| {
        let mut with = paid.clone();
        let Some(OrderReceipt::FundPayment(last)) = with.orders.last_mut() else {
            panic!("the payment is the last order");
        };
        change(last);
        material_world::encode_material_receipts(&catalog, 1, &with)
    };
    assert!(changed(|_| {}).is_ok());
    assert_eq!(
        changed(|row| row.period += 1),
        Err(MaterialWorldError::Wire),
        "another period"
    );
    assert_eq!(
        changed(|row| row.order.amount = Currency::from_micro_units(1)),
        Err(MaterialWorldError::Wire),
        "an amount its transfer did not move"
    );
    assert_eq!(
        changed(|row| row.order.amount = Currency::from_micro_units(0)),
        Err(MaterialWorldError::Wire),
        "nothing paid"
    );
    assert_eq!(
        changed(|row| row.transfer_ordinal = 0),
        Err(MaterialWorldError::Wire),
        "a transfer that is not the fund's"
    );
    assert_eq!(
        changed(|row| row.order.household = FinalDemandPrincipalId::from_bytes([8; 32])),
        Err(MaterialWorldError::Wire),
        "another household"
    );
    let mut twice = paid.clone();
    twice.orders.push(OrderReceipt::FundPayment(row));
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &twice),
        Err(MaterialWorldError::Wire),
        "an organization pays a household once a period"
    );
}

/// The world with one more transfer, bail of `amount` from an organization to a public account, and the payment's
/// receipt naming it (PER-385).
fn with_organization_payment(
    transition: &MaterialCircuitTransition,
    amount: i128,
) -> (MaterialCircuitTransition, OrganizationPaymentReceipt) {
    use babylon_material_circuit::{
        AccountId, CashTransferPurpose, MoneyLocation, MoneyPosting, MoneyTransferPurpose,
        MoneyTransferReceipt, OrganizationAccountId, OrganizationPaymentOrder, PublicAccountId,
    };
    let mut paid = transition.clone();
    let organization = OrganizationAccountId::from_bytes([7; 32]);
    let county = AccountId::Public(PublicAccountId::from_bytes([9; 32]));
    let transfer_ordinal = u32::try_from(paid.money_transfers.len()).expect("few transfers");
    paid.money_transfers.push(MoneyTransferReceipt {
        purpose: MoneyTransferPurpose::Cash(CashTransferPurpose::OrganizationPayment),
        debit: MoneyPosting {
            location: MoneyLocation::Cash(AccountId::Organization(organization)),
            delta: Currency::from_micro_units(-amount),
        },
        credit: MoneyPosting {
            location: MoneyLocation::Cash(county),
            delta: Currency::from_micro_units(amount),
        },
    });
    let row = OrganizationPaymentReceipt {
        period: 1,
        order: OrganizationPaymentOrder {
            organization,
            payee: county,
            amount: Currency::from_micro_units(amount),
        },
        transfer_ordinal,
    };
    paid.orders.push(OrderReceipt::OrganizationPayment(row));
    (paid, row)
}

#[test]
fn format_24_carries_an_organization_payment_and_refuses_one_its_transfer_does_not_show() {
    use babylon_material_circuit::AccountId;
    let (catalog, transition) = opening_records_world();
    let (paid, row) = with_organization_payment(&transition, 192_000_000);
    let bytes = material_world::encode_material_receipts(&catalog, 1, &paid)
        .expect("a close with bail encodes in format 24");
    assert_eq!(
        MaterialReceiptFormat::identify(&bytes),
        Some(MaterialReceiptFormat::Orders)
    );
    let decoded = material_world::decode_material_receipts(&bytes).expect("format 24 decodes");
    assert_eq!(decoded.organization_payments, vec![row]);
    assert_eq!(decoded.money_transfers, paid.money_transfers);
    assert!(decoded.fund_payments.is_empty() && decoded.withheld.is_empty());
    let changed = |change: fn(&mut OrganizationPaymentReceipt)| {
        let mut with = paid.clone();
        let Some(OrderReceipt::OrganizationPayment(last)) = with.orders.last_mut() else {
            panic!("the payment is the last order");
        };
        change(last);
        material_world::encode_material_receipts(&catalog, 1, &with)
    };
    assert!(changed(|_| {}).is_ok());
    assert_eq!(
        changed(|row| row.order.amount = Currency::from_micro_units(1)),
        Err(MaterialWorldError::Wire),
        "an amount its transfer did not move"
    );
    assert_eq!(
        changed(|row| row.transfer_ordinal = 0),
        Err(MaterialWorldError::Wire),
        "a transfer that is not the payment's"
    );
    assert_eq!(
        changed(|row| row.order.payee =
            AccountId::Household(FinalDemandPrincipalId::from_bytes([9; 32]))),
        Err(MaterialWorldError::Wire),
        "a household is paid by a payment from a fund, not by an organization payment"
    );
}

#[test]
fn a_world_without_opening_records_refuses_orders() {
    let (catalog, mut transition) = round2_agency_transition(true, false);
    assert!(!transition.state.has_public_program_extension());
    let row = withheld_row(&transition, 0);
    transition.orders.push(OrderReceipt::Withheld(row));
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &transition),
        Err(MaterialWorldError::Wire)
    );
}

#[test]
fn the_register_refuses_program_receipts() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        FinalDemandPrincipalId, PublicAccountId, PublicProgramKey, PublicProgramReceipt,
    };
    let (catalog, mut transition) = round2_agency_transition(true, false);
    assert!(!transition.state.has_public_program_extension());
    assert!(material_world::encode_material_receipts(&catalog, 1, &transition).is_ok());
    let zero = Currency::from_micro_units(0);
    transition.public_programs.push(PublicProgramReceipt {
        period: 1,
        public_account: PublicAccountId::from_bytes([240; 32]),
        program: PublicProgramKey::new("benefit").expect("a well-formed key"),
        recipient: FinalDemandPrincipalId::from_bytes([241; 32]),
        rank: 0,
        covered_persons: 0,
        due: zero,
        paid: zero,
        unfunded: zero,
    });
    assert_eq!(
        material_world::encode_material_receipts(&catalog, 1, &transition),
        Err(MaterialWorldError::Wire)
    );
}
