//! Distinguish reserve custody from actual payer/recipient settlement.
use super::payments;
use super::principals::{Parties, Principals};
use super::EconomicFlowError;
use crate::test_support;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdvanceReturnReceipt, CashAccount, CashTransferPurpose,
    DeliveryPaymentReceipt, FinalDemandPrincipalId, GoodId, HouseholdWantReceipt, MonetaryBook,
    MoneyLocation, MoneyPosting, MoneyTransferPurpose, MoneyTransferReceipt, OrderId,
    OutboundOrderId, PurchaseEscrow, ServicePerformanceReceipt, ShiftId, SiteId, UnitId,
    WageAccrualReceipt, WantTier,
};

fn money(n: i128) -> Currency {
    Currency::from_micro_units(n)
}

fn posting(
    purpose: MoneyTransferPurpose,
    debit: MoneyLocation,
    credit: MoneyLocation,
    n: i128,
) -> MoneyTransferReceipt {
    MoneyTransferReceipt {
        purpose,
        debit: MoneyPosting {
            location: debit,
            delta: money(-n),
        },
        credit: MoneyPosting {
            location: credit,
            delta: money(n),
        },
    }
}

#[test]
fn reserve_legs_preserve_buyer_without_counting_the_sale_twice() {
    let buyer = AccountId::Household(FinalDemandPrincipalId::from_bytes([9; 32]));
    let seller = AccountId::Site(SiteId::from_bytes([9; 32]));
    let original = OrderId::from_bytes([1; 32]);
    for order in [
        OutboundOrderId::Delivery(original),
        OutboundOrderId::LocalFinalDemand(original),
        OutboundOrderId::Service(original),
    ] {
        let mut owners = Principals::default();
        owners.purchases.insert(
            order,
            Parties {
                payer: buyer,
                recipient: seller,
                price: money(5),
            },
        );
        let reserve = MoneyLocation::PurchaseReserve(order);
        let cash = MoneyLocation::Cash;
        assert_eq!(
            payments::parties(
                &posting(
                    MoneyTransferPurpose::PurchaseReservation(order),
                    cash(buyer),
                    reserve,
                    50
                ),
                &owners
            ),
            Ok(None)
        );
        assert_eq!(
            payments::parties(
                &posting(
                    MoneyTransferPurpose::DeliverySettlement(order),
                    reserve,
                    cash(seller),
                    45
                ),
                &owners
            ),
            Ok(Some((buyer, seller)))
        );
        assert_eq!(
            payments::parties(
                &posting(
                    MoneyTransferPurpose::PurchaseRefund(order),
                    reserve,
                    cash(buyer),
                    5
                ),
                &owners
            ),
            Ok(None)
        );
        assert_eq!(
            payments::parties(
                &posting(
                    MoneyTransferPurpose::DeliverySettlement(order),
                    reserve,
                    cash(buyer),
                    45
                ),
                &owners
            ),
            Err(EconomicFlowError::InvalidPosting)
        );
        assert_eq!(
            payments::parties(
                &posting(
                    MoneyTransferPurpose::DeliverySettlement(order),
                    reserve,
                    cash(seller),
                    4
                ),
                &owners
            ),
            Err(EconomicFlowError::InvalidPosting)
        );
    }
}

#[test]
fn retired_service_and_payroll_resolve_without_an_opening_or_closing_reserve() {
    let household = AccountId::Household(FinalDemandPrincipalId::from_bytes([2; 32]));
    let site = SiteId::from_bytes([3; 32]);
    let employer = AccountId::Site(site);
    let id = OrderId::from_bytes([4; 32]);
    let order = OutboundOrderId::Service(id);
    let shift = ShiftId::from_bytes([4; 32]);
    let mut receipts = test_support::material_receipts(1);
    receipts
        .service_performance
        .push(ServicePerformanceReceipt {
            period: 1,
            order_id: id,
            provider_site_id: site,
            buyer: household,
            good_id: GoodId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([1; 32]),
            requested_quantity: 3,
            admitted_quantity: 2,
            performed_quantity: 1,
            used_quantity: 1,
            unused_quantity: 0,
            expired_quantity: 1,
            unit_price: money(7),
        });
    receipts.wage_accruals.push(WageAccrualReceipt {
        shift,
        employer,
        payee: household,
        period: 1,
        obligated_hours: 2,
        amount: money(20),
    });
    let cash = MoneyLocation::Cash;
    let service = posting(
        MoneyTransferPurpose::DeliverySettlement(order),
        MoneyLocation::PurchaseReserve(order),
        cash(employer),
        7,
    );
    let wage = posting(
        MoneyTransferPurpose::WagePayment(shift),
        MoneyLocation::PayrollReserve(shift),
        cash(household),
        20,
    );
    receipts.money_transfers = vec![service.clone(), wage.clone()];
    let book = MonetaryBook::open(
        [household, employer]
            .map(|id| CashAccount {
                id,
                cash: money(100),
            })
            .to_vec(),
    )
    .expect("disjoint funded principals");
    let owners =
        Principals::for_period(&book, &book, &receipts, []).expect("recognized retired principals");
    assert_eq!(
        payments::parties(&service, &owners),
        Ok(Some((household, employer)))
    );
    assert_eq!(
        payments::parties(&wage, &owners),
        Ok(Some((employer, household)))
    );
    let mut missing = receipts.clone();
    missing.wage_accruals.clear();
    let owners = Principals::for_period(&book, &book, &missing, []).expect("no payroll evidence");
    assert_eq!(
        payments::parties(&wage, &owners),
        Err(EconomicFlowError::UnknownShiftPrincipal)
    );
    missing.service_performance.clear();
    let owners = Principals::for_period(&book, &book, &missing, []).expect("no principal evidence");
    assert_eq!(
        payments::parties(&service, &owners),
        Err(EconomicFlowError::UnknownOrderPrincipal)
    );
    let direct = posting(
        MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid),
        cash(household),
        cash(employer),
        3,
    );
    assert_eq!(
        payments::parties(&direct, &owners),
        Ok(Some((household, employer)))
    );
}

#[test]
fn cancelled_agency_shift_returns_only_its_organizations_reserve() {
    use babylon_material_circuit::{
        AgencyAttendanceInput, AgencyAttendanceOutcome, AgencyObservationFundingReceipt,
        OrganizationAccountId,
    };
    let organization = OrganizationAccountId::from_bytes([1; 32]);
    let household = FinalDemandPrincipalId::from_bytes([2; 32]);
    let shift = babylon_material_circuit::agency_shift_id(1, [3; 32]);
    let mut funding = AgencyObservationFundingReceipt {
        input: AgencyAttendanceInput {
            intent_id: [3; 32],
            shift_id: shift,
            agency: organization,
            principal_id: household,
            residence: "county:26163".parse().expect("Wayne county"),
            labor_unit_id: UnitId::from_bytes([4; 32]),
            due_period: 1,
            hours: 2,
            hourly_rate: money(10),
        },
        outcome: AgencyAttendanceOutcome::InsufficientTime,
        requested: money(20),
        reserved: money(20),
        paid: money(0),
        cancelled: money(20),
        shortfall: money(0),
        attended_hours: 0,
        shortfall_hours: 2,
        attendance: None,
    };
    let organization = AccountId::Organization(organization);
    let household = AccountId::Household(household);
    let cash = MoneyLocation::Cash;
    let reserve = MoneyLocation::PayrollReserve(shift);
    let mut receipts = test_support::material_receipts(1);
    let reservation = posting(
        MoneyTransferPurpose::ShiftReservation(shift),
        cash(organization),
        reserve,
        20,
    );
    let cancellation = posting(
        MoneyTransferPurpose::ShiftCancellation(shift),
        reserve,
        cash(organization),
        20,
    );
    receipts.money_transfers = vec![reservation.clone(), cancellation.clone()];
    let book = MonetaryBook::open(
        [organization, household]
            .map(|id| CashAccount {
                id,
                cash: money(20),
            })
            .to_vec(),
    )
    .expect("two funded cash accounts");
    let owners =
        Principals::for_period(&book, &book, &receipts, [&funding]).expect("agency funding");
    assert_eq!(payments::parties(&reservation, &owners), Ok(None));
    assert_eq!(payments::parties(&cancellation, &owners), Ok(None));
    let wrong = posting(
        MoneyTransferPurpose::ShiftCancellation(shift),
        reserve,
        cash(household),
        20,
    );
    assert_eq!(
        payments::parties(&wrong, &owners),
        Err(EconomicFlowError::InvalidPosting)
    );
    funding.input.due_period = 2;
    let owners = Principals::for_period(&book, &book, &receipts, [&funding])
        .expect("unrelated retained attempt");
    assert_eq!(
        payments::parties(&reservation, &owners),
        Err(EconomicFlowError::UnknownShiftPrincipal)
    );
}

#[test]
fn representative_payee_uses_its_live_hub_and_keeps_the_catchment_separate() {
    use super::accounts;
    use crate::economic_catalog::{self, CapturedEconomicCatalog, EconomicSourceView};
    use babylon_kernel::economic_location::EconomicLocation;
    use std::collections::BTreeMap;

    let catalog =
        CapturedEconomicCatalog::capture(economic_catalog::national_catalog_input(), None)
            .expect("pinned national source capture");
    let view = catalog.view();
    let EconomicSourceView::National { counties, .. } = view.sources else {
        panic!("national sources")
    };
    let witness = catalog
        .national_generation()
        .expect("captured grain membership");
    let sites: BTreeMap<_, _> = view.opening.sites.iter().map(|s| (s.site_id, s)).collect();
    let (site, hub) = witness
        .source_incidence
        .iter()
        .find_map(|row| {
            let site = sites.get(&row.destination_site)?;
            let EconomicLocation::County(hub) = site.location else {
                return None;
            };
            (hub.geoid() != row.source_county).then_some((site, hub))
        })
        .expect("representative site includes a source county outside its operating hub");
    let foreign = view
        .opening
        .sites
        .iter()
        .find(|s| matches!(s.location, EconomicLocation::Foreign(_)))
        .expect("foreign site");
    let book = MonetaryBook::open(
        [site.site_id, foreign.site_id]
            .map(|s| CashAccount {
                id: AccountId::Site(s),
                cash: money(0),
            })
            .to_vec(),
    )
    .expect("two captured sites");
    let rows = accounts::project(&catalog, &book, None).expect("authenticated geography");
    let domestic = rows
        .iter()
        .find(|row| row.account == AccountId::Site(site.site_id).into())
        .expect("domestic site");
    assert_eq!(
        domestic.location.as_deref(),
        Some(site.location.to_string().as_str())
    );
    assert_eq!(
        domestic.industry.as_deref(),
        Some(site.function.source_key())
    );
    assert!(domestic
        .catchment
        .as_deref()
        .is_some_and(|value| value.starts_with("catchment:")));
    let expected = counties
        .county(hub.geoid())
        .expect("operating county")
        .internal_point();
    let point = domestic
        .county_internal_point
        .as_ref()
        .expect("TIGER internal point");
    assert_eq!(point.latitude, expected.latitude());
    assert_eq!(point.longitude, expected.longitude());
    let exterior = rows
        .iter()
        .find(|row| row.account == AccountId::Site(foreign.site_id).into())
        .expect("foreign account");
    assert_eq!(
        exterior.location.as_deref(),
        Some(foreign.location.to_string().as_str())
    );
    assert_eq!(exterior.county_internal_point, None);
    assert_eq!(exterior.catchment, None);
}

/// The advance on an equipment order (PER-379) is a principal of its own in the book, so its payment is read
/// as the buyer's to the maker. The principal through which a maker pays an advance back stands in no book:
/// its receipt names the maker and the buyer, and a return without its receipt is refused, not misread.
#[test]
fn an_equipment_advance_resolves_and_its_return_needs_its_receipt() {
    let buyer = AccountId::Site(SiteId::from_bytes([5; 32]));
    let maker = AccountId::Site(SiteId::from_bytes([6; 32]));
    let order = OrderId::from_bytes([7; 32]);
    let record =
        OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_order_id(order));
    let opening = MonetaryBook::open(
        [buyer, maker]
            .map(|id| CashAccount {
                id,
                cash: money(100),
            })
            .to_vec(),
    )
    .expect("two cash accounts");
    let mut closing = opening.clone();
    let reserved = closing
        .reserve_purchase(
            PurchaseEscrow::new(record, buyer, maker, 2, money(10)).expect("the record"),
        )
        .expect("the advance is reserved");
    let paid = closing
        .settle_purchase(record, 2)
        .expect("the advance is paid")
        .transfer;
    let mut receipts = test_support::material_receipts(1);
    receipts.money_transfers = vec![reserved.clone(), paid.clone()];
    let owners = Principals::for_period(&opening, &closing, &receipts, [])
        .expect("the record is a principal of the closing book");
    assert_eq!(payments::parties(&reserved, &owners), Ok(None));
    assert_eq!(payments::parties(&paid, &owners), Ok(Some((buyer, maker))));
    let back = OutboundOrderId::Delivery(
        babylon_material_circuit::equipment_advance_return_order_id(order, 2),
    );
    let returned = posting(
        MoneyTransferPurpose::DeliverySettlement(back),
        MoneyLocation::PurchaseReserve(back),
        MoneyLocation::Cash(buyer),
        20,
    );
    assert_eq!(
        payments::parties(&returned, &owners),
        Err(EconomicFlowError::UnknownOrderPrincipal)
    );
    let (SiteOf(buyer_site), SiteOf(maker_site)) = (SiteOf::of(buyer), SiteOf::of(maker));
    receipts.adjustments = vec![AdjustmentReceipt::AdvanceReturn(AdvanceReturnReceipt {
        period: 2,
        order_id: order,
        maker_site_id: maker_site,
        buyer_site_id: buyer_site,
        units: 2,
        advance_per_unit: money(10),
    })];
    let owners = Principals::for_period(&opening, &closing, &receipts, [])
        .expect("the return's receipt names its parties");
    assert_eq!(
        payments::parties(&returned, &owners),
        Ok(Some((maker, buyer)))
    );
    let reserved = posting(
        MoneyTransferPurpose::PurchaseReservation(back),
        MoneyLocation::Cash(maker),
        MoneyLocation::PurchaseReserve(back),
        20,
    );
    assert_eq!(payments::parties(&reserved, &owners), Ok(None));
}

/// The site of a site's account.
struct SiteOf(SiteId);

impl SiteOf {
    fn of(account: AccountId) -> Self {
        match account {
            AccountId::Site(site) => Self(site),
            other => panic!("{other:?} is not a site"),
        }
    }
}

/// Equipment paid at delivery, funded and paid within one close: the order's principal stands in neither
/// book, so without the receipt of its funding the payment is refused, and with it the buyer pays the maker.
#[test]
fn equipment_funded_and_paid_in_one_close_is_named_by_its_receipt() {
    let buyer = AccountId::Site(SiteId::from_bytes([5; 32]));
    let maker = AccountId::Site(SiteId::from_bytes([6; 32]));
    let order = OrderId::from_bytes([7; 32]);
    let key = OutboundOrderId::Delivery(order);
    let book = MonetaryBook::open(
        [buyer, maker]
            .map(|id| CashAccount {
                id,
                cash: money(100),
            })
            .to_vec(),
    )
    .expect("two cash accounts");
    let reserved = posting(
        MoneyTransferPurpose::PurchaseReservation(key),
        MoneyLocation::Cash(buyer),
        MoneyLocation::PurchaseReserve(key),
        27,
    );
    let refunded = posting(
        MoneyTransferPurpose::PurchaseRefund(key),
        MoneyLocation::PurchaseReserve(key),
        MoneyLocation::Cash(buyer),
        9,
    );
    let paid = posting(
        MoneyTransferPurpose::DeliverySettlement(key),
        MoneyLocation::PurchaseReserve(key),
        MoneyLocation::Cash(maker),
        18,
    );
    let mut receipts = test_support::material_receipts(2);
    receipts.money_transfers = vec![reserved.clone(), refunded.clone(), paid.clone()];
    let without = Principals::for_period(&book, &book, &receipts, []).expect("no principal");
    assert_eq!(
        payments::parties(&paid, &without),
        Err(EconomicFlowError::UnknownOrderPrincipal)
    );
    let (SiteOf(buyer_site), SiteOf(maker_site)) = (SiteOf::of(buyer), SiteOf::of(maker));
    receipts.adjustments = vec![AdjustmentReceipt::DeliveryPayment(DeliveryPaymentReceipt {
        period: 2,
        order_id: order,
        maker_site_id: maker_site,
        buyer_site_id: buyer_site,
        funded_units: 3,
        sent_units: 2,
        unit_price: money(9),
        advance_per_unit: money(1),
    })];
    let owners =
        Principals::for_period(&book, &book, &receipts, []).expect("the funding's parties");
    assert_eq!(payments::parties(&reserved, &owners), Ok(None));
    assert_eq!(payments::parties(&refunded, &owners), Ok(None));
    assert_eq!(payments::parties(&paid, &owners), Ok(Some((buyer, maker))));
    // Money that is not whole units at the receipt's price is not the order's.
    let odd = posting(
        MoneyTransferPurpose::DeliverySettlement(key),
        MoneyLocation::PurchaseReserve(key),
        MoneyLocation::Cash(maker),
        17,
    );
    assert_eq!(
        payments::parties(&odd, &owners),
        Err(EconomicFlowError::InvalidPosting)
    );
}

/// A want of goods is bought under its own order, with no demand row: the want row gives the purchase its
/// household and seller. A want of a service is bound by its performance row alone.
#[test]
fn a_want_s_purchase_is_the_household_s_from_the_seller() {
    let household = FinalDemandPrincipalId::from_bytes([3; 32]);
    let seller = SiteId::from_bytes([4; 32]);
    let order = OrderId::from_bytes([8; 32]);
    let key = OutboundOrderId::LocalFinalDemand(order);
    let (buyer, shop) = (AccountId::Household(household), AccountId::Site(seller));
    let book = MonetaryBook::open(
        [buyer, shop]
            .map(|id| CashAccount {
                id,
                cash: money(100),
            })
            .to_vec(),
    )
    .expect("two cash accounts");
    let reserved = posting(
        MoneyTransferPurpose::PurchaseReservation(key),
        MoneyLocation::Cash(buyer),
        MoneyLocation::PurchaseReserve(key),
        21,
    );
    let paid = posting(
        MoneyTransferPurpose::DeliverySettlement(key),
        MoneyLocation::PurchaseReserve(key),
        MoneyLocation::Cash(shop),
        21,
    );
    let mut receipts = test_support::material_receipts(1);
    receipts.money_transfers = vec![reserved.clone(), paid.clone()];
    let without = Principals::for_period(&book, &book, &receipts, []).expect("no principal");
    assert_eq!(
        payments::parties(&paid, &without),
        Err(EconomicFlowError::UnknownOrderPrincipal)
    );
    let want = HouseholdWantReceipt {
        period: 1,
        principal_id: household,
        tier: WantTier::Comfort,
        seller_site_id: seller,
        good_id: GoodId::from_bytes([1; 32]),
        unit_id: UnitId::from_bytes([2; 32]),
        order_id: order,
        wanted_quantity: 4,
        bought_quantity: 3,
        posted_price: money(5),
        unit_price: money(7),
    };
    receipts.household_wants = vec![want];
    let owners = Principals::for_period(&book, &book, &receipts, []).expect("the want's parties");
    assert_eq!(payments::parties(&reserved, &owners), Ok(None));
    assert_eq!(payments::parties(&paid, &owners), Ok(Some((buyer, shop))));
    assert!(!owners
        .purchases
        .contains_key(&OutboundOrderId::Service(order)));
}

mod adjusted_country {
    use super::{payments, Principals};
    use crate::economic_catalog::{self, CapturedEconomicCatalog};
    use crate::identity::CampaignId;
    use babylon_bsl::structural_verbs::CollectingSink;
    use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
    use babylon_material_circuit::{
        AdjustmentReceipt, CircuitAccounting, MoneyTransferPurpose, MoneyTransferReceipt,
        OutboundOrderId,
    };
    use babylon_tick::material_world::{self, MaterialTickReceipts};
    use babylon_tick::replay_session::ReplayCommitDisposition;
    use std::collections::BTreeMap;
    use uuid::Uuid;

    const DEFINES: &[u8] =
        include_bytes!("../../../../../content/scenarios/national-rebuilt/defines.toml");
    const OPENING_CUSTOM: &[u8] =
        include_bytes!("../../../../../content/scenarios/national-rebuilt/opening-custom.toml");

    /// By the third close the country has bought wants and a maker has returned an advance.
    const PERIODS: u64 = 3;

    /// Every payment of the adjusted country's first periods has its two parties: a want by its want row,
    /// a returned advance by its receipt, and equipment funded and paid within one close by the receipt of
    /// its funding.
    #[test]
    #[ignore = "PER-371 step 9: three periods of the adjusted country, about four minutes"]
    fn every_payment_of_the_adjusted_country_has_its_parties() {
        let mut text = DEFINES.to_vec();
        text.push(b'\n');
        text.extend_from_slice(OPENING_CUSTOM);
        text.extend_from_slice(b"\n[economy_adjustment]\nenabled = true\n");
        let input = economic_catalog::national_catalog_input_for(&text)
            .expect("the defines, the side file and the setting parse");
        let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
        let mut live = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
            .expect("the national campaign")
            .create_foundation(
                ReplaySessionId::try_from("adjusted/national-flows").expect("session identity"),
                ReplaySeed::new(319),
            )
            .expect("the adjusted country builds the foundation")
            .into_session()
            .expect("a typed replay session");
        let mut refused = BTreeMap::<String, u64>::new();
        let (mut returned, mut funded) = (0_usize, 0_usize);
        for period in 1..=PERIODS {
            let identity = live.graph_session().session_identity().clone();
            let actions = babylon_practice_contract::organizer_action_batch(
                live.material().organizer_config().expect("the organizer"),
                live.material()
                    .organizer_state()
                    .expect("current organizer"),
                None,
                identity,
            )
            .expect("an ordinary organizer period");
            let tick = live
                .prepare_advance(&actions)
                .expect("the period is prepared");
            let receipts =
                material_world::decode_material_receipts(tick.material().receipt_bytes())
                    .expect("the period's receipts decode");
            let (CircuitAccounting::Monetary(before), CircuitAccounting::Monetary(after)) = (
                &live.material().state().accounting,
                &tick.material().register().state().accounting,
            ) else {
                panic!("the country is monetary");
            };
            let (returns, fundings) = returns_and_fundings(&receipts);
            returned += returns;
            funded += fundings;
            match Principals::for_period(&before.book, &after.book, &receipts, []) {
                Ok(owners) => {
                    let mut settled = 0_u64;
                    for transfer in &receipts.money_transfers {
                        match payments::parties(transfer, &owners) {
                            Ok(Some(_)) => settled += 1,
                            Ok(None) => {}
                            Err(error) => {
                                assert!(
                                    !is_a_return(&receipts, transfer),
                                    "a returned advance has its receipt"
                                );
                                let purpose = format!("{:?}", transfer.purpose);
                                let kind = purpose.split('(').take(2).collect::<Vec<_>>().join("(");
                                *refused
                                    .entry(format!("period {period}: {error:?} for {kind}"))
                                    .or_default() += 1;
                            }
                        }
                    }
                    println!(
                        "FLOWS {period}: {} transfers, {settled} settlements; rows: {} markets, {} wants, {} tiers, {} programs, {} adjustments",
                        receipts.money_transfers.len(),
                        receipts.market_clearings.len(),
                        receipts.household_wants.len(),
                        receipts.household_tiers.len(),
                        receipts.public_programs.len(),
                        receipts.adjustments.len(),
                    );
                }
                Err(error) => {
                    *refused
                        .entry(format!("period {period}: principals {error:?}"))
                        .or_default() += 1;
                }
            }
            live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
                Ok::<_, &str>(ReplayCommitDisposition::Committed)
            })
            .expect("the period publishes");
        }
        for (what, count) in &refused {
            println!("FLOWS REFUSED {what}: {count}");
        }
        assert!(returned > 0, "a maker returned an advance in these periods");
        assert!(
            funded > 0,
            "buyers funded equipment at delivery in these periods"
        );
        assert!(refused.is_empty(), "every payment has its parties");
    }

    /// How many advances the period's makers returned and how many deliveries its buyers funded.
    fn returns_and_fundings(receipts: &MaterialTickReceipts) -> (usize, usize) {
        let count = |wanted: fn(&AdjustmentReceipt) -> bool| {
            receipts
                .adjustments
                .iter()
                .filter(|row| wanted(row))
                .count()
        };
        (
            count(|row| matches!(row, AdjustmentReceipt::AdvanceReturn(_))),
            count(|row| matches!(row, AdjustmentReceipt::DeliveryPayment(_))),
        )
    }

    /// Whether a transfer goes through the principal of one of the period's returned advances.
    fn is_a_return(receipts: &MaterialTickReceipts, transfer: &MoneyTransferReceipt) -> bool {
        let (MoneyTransferPurpose::PurchaseReservation(id)
        | MoneyTransferPurpose::DeliverySettlement(id)
        | MoneyTransferPurpose::PurchaseRefund(id)) = transfer.purpose
        else {
            return false;
        };
        receipts.adjustments.iter().any(|row| {
            matches!(row, AdjustmentReceipt::AdvanceReturn(back)
                if OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_return_order_id(back.order_id, back.period)) == id)
        })
    }
}
