//! Short grant campaigns and an independent, opt-in 85-period budget experiment.
#[path = "city_85.rs"]
mod city;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::content_digest;
use babylon_kernel::economic_identity::QcewOwnership;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, GrantOpening, MonetaryCircuit,
    MoneyLocation, MoneyTransferPurpose, PublicAccountId, PublicTransferTreatment,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;
type Cash = BTreeMap<PublicAccountId, i128>;
type Pairs = BTreeMap<(PublicAccountId, PublicAccountId), i128>;

#[derive(Debug, Default)]
struct Report {
    federal: i128,
    state: i128,
    support: i128,
    provider: i128,
    fund_paid: i128,
    fund_cash: i128,
    wayne_cash: i128,
    public_cash: i128,
    cash_and_reserves: i128,
    debt: i128,
    wayne_debt: i128,
    sold: i128,
    paid_interest: i128,
    repaid: i128,
    police_grant: (i128, i128),
    office_hours: (u64, u64),
    paid_share: (i128, i128),
}

fn money(frame: &MaterialWorldRegister) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &frame.state().accounting else {
        panic!("the national game has a monetary economy")
    };
    e
}

fn public_cash(e: &MonetaryCircuit) -> Cash {
    e.book
        .cash_accounts()
        .filter_map(|(id, amount)| match id {
            AccountId::Public(account) => Some((*account, amount.micro_units())),
            _ => None,
        })
        .collect()
}

/// State totals are the transfers between different accounts. A place's own
/// share kept at home has no posting. Both ends must belong to the same state.
fn budget_rows(
    opening: &MonetaryCircuit,
    roster: &GrantOpening,
    receipts: &MaterialTickReceipts,
    report: &mut Report,
) -> Pairs {
    let cohorts = &opening.recurring.as_ref().expect("people").households;
    let parts: BTreeMap<_, _> = roster
        .populations(cohorts)
        .expect("people placed once")
        .into_iter()
        .map(|p| (p.account, p))
        .collect();
    let eligible: BTreeSet<_> = opening
        .financial
        .public_allocations
        .iter()
        .filter_map(|line| roster.origin(line.public_account, line.recipient, line.treatment))
        .map(|source| (source.payer, source.owner))
        .collect();
    let mut transfers = Pairs::new();
    let mut states = BTreeMap::new();
    for row in &receipts.public_budgets {
        assert_eq!(row.period, receipts.resolve_tick);
        row.validate().expect("individually valid public receipt");
        let paid = row.paid.micro_units();
        let payer = row.public_account;
        if payer == roster.fund {
            report.fund_paid += paid;
        }
        let owner = match row.treatment {
            PublicTransferTreatment::FederalGrantReturn => QcewOwnership::FederalGovernment,
            PublicTransferTreatment::StateGrantReturn => QcewOwnership::StateGovernment,
            other => {
                match other {
                    PublicTransferTreatment::ProviderOperatingGrant => report.provider += paid,
                    PublicTransferTreatment::HouseholdIncomeSupport => report.support += paid,
                    _ => {}
                }
                continue;
            }
        };
        let AccountId::Public(to) = row.recipient else {
            panic!("return has public recipient")
        };
        assert!(paid > 0 && payer != to && eligible.contains(&(payer, owner)));
        assert!(transfers.insert((payer, to), paid).is_none());
        if owner == QcewOwnership::FederalGovernment {
            assert_eq!(to, roster.fund);
            report.federal += paid;
        } else {
            let state = parts[&payer].place.state_fips();
            assert_eq!(parts[&to].place.state_fips(), state);
            assert!(parts[&to].persons > 0);
            report.state += paid;
            *states.entry(state).or_insert(0_i128) += paid;
        }
    }
    for row in &receipts.public_programs {
        assert_eq!(row.period, receipts.resolve_tick);
        row.validate().expect("valid public program receipt");
        if row.public_account == roster.fund {
            report.fund_paid += row.paid.micro_units();
        }
    }
    if std::env::var_os("BABYLON_CITY85").is_none() {
        for (state, amount) in states {
            eprintln!(
                "grant state {} paid={amount}",
                std::str::from_utf8(&state).expect("FIPS")
            );
        }
    }
    transfers
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Service {
    sold: i128,
    interest: i128,
    repaid: i128,
}

/// Rebuild every public balance independently from the signed cash postings.
/// The book total also includes unpaid shifts and open purchases.
fn match_cash(
    opening: &MonetaryCircuit,
    closing: &MonetaryCircuit,
    receipts: &MaterialTickReceipts,
    returns: &Pairs,
    report: &mut Report,
) -> BTreeMap<PublicAccountId, Service> {
    let mut expected = public_cash(opening);
    let mut actual = Pairs::new();
    let mut service = BTreeMap::<PublicAccountId, Service>::new();
    for movement in &receipts.money_transfers {
        let amount = movement.credit.delta.micro_units();
        assert_eq!(movement.debit.delta.micro_units(), -amount);
        for post in [&movement.debit, &movement.credit] {
            if let MoneyLocation::Cash(AccountId::Public(account)) = post.location {
                *expected.get_mut(&account).expect("known account") += post.delta.micro_units();
            }
        }
        let MoneyTransferPurpose::Cash(purpose) = movement.purpose else {
            continue;
        };
        let (MoneyLocation::Cash(from), MoneyLocation::Cash(to)) =
            (movement.debit.location, movement.credit.location)
        else {
            panic!("cash accounts")
        };
        match (purpose, from, to) {
            (
                CashTransferPurpose::PublicTransfer,
                AccountId::Public(payer),
                AccountId::Public(recipient),
            ) => {
                assert!(actual.insert((payer, recipient), amount).is_none());
            }
            (CashTransferPurpose::PublicDebtSale, _, AccountId::Public(account)) => {
                service.entry(account).or_default().sold += amount;
            }
            (CashTransferPurpose::PublicDebtInterest, AccountId::Public(account), _) => {
                service.entry(account).or_default().interest += amount;
            }
            (CashTransferPurpose::PublicDebtRepayment, AccountId::Public(account), _) => {
                service.entry(account).or_default().repaid += amount;
            }
            _ => {}
        }
    }
    assert_eq!(&actual, returns);
    assert_eq!(expected, public_cash(closing));
    report.public_cash = expected.values().sum();
    let total = |e: &MonetaryCircuit| e.book.total_cash_and_reserves().expect("sum").micro_units();
    report.cash_and_reserves = total(closing);
    assert_eq!(total(opening), report.cash_and_reserves);
    service
}

/// A transfer between governments is not a tax, owner payout or loan.
fn debt(
    catalog: &babylon_material_circuit::MaterialCatalog,
    opening: &MonetaryCircuit,
    closing: &MonetaryCircuit,
    receipts: &MaterialTickReceipts,
    mut payments: BTreeMap<PublicAccountId, Service>,
    report: &mut Report,
) {
    let mut income = Cash::new();
    for t in &receipts.taxes {
        *income.entry(t.public_recipient).or_default() += t.collected.micro_units();
    }
    let payouts = receipts
        .distributions
        .iter()
        .map(|r| (r.beneficiary, r.paid))
        .chain(
            receipts
                .company_distributions
                .iter()
                .map(|r| (r.beneficiary, r.paid)),
        );
    for (beneficiary, amount) in payouts {
        if let AccountId::Public(a) = beneficiary {
            *income.entry(a).or_default() += amount.micro_units();
        }
    }
    // Wayne has an opening principal. Other borrowers first acquire zero-debt
    // books at the funding step. Build the expected set from the policy alone.
    let mut before = opening.financial.debt_books.clone();
    if let Some(terms) = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.public_debt.as_ref())
    {
        for borrower in &terms.borrowers {
            let account = borrower.account;
            if let Err(at) = before
                .binary_search_by_key(&account, babylon_material_circuit::DebtBook::public_account)
            {
                before.insert(
                    at,
                    babylon_material_circuit::DebtBook::opening(account, terms),
                );
            }
        }
    }
    let after = &closing.financial.debt_books;
    assert_eq!(before.len(), after.len());
    for (prior, book) in before.iter().zip(after) {
        let id = book.public_account();
        assert_eq!(id, prior.public_account());
        assert_eq!(
            book.receipts().micro_units(),
            income.get(&id).copied().unwrap_or(0)
        );
        let last = book.last;
        assert_eq!(last.service_due, prior.service_due().expect("opening due"));
        assert!(last.service_paid <= last.service_due);
        let paid = Service {
            sold: last.sold.micro_units(),
            interest: last.service_paid.micro_units(),
            repaid: last.repaid.micro_units(),
        };
        assert_eq!(payments.remove(&id).unwrap_or_default(), paid);
        let prior_owed = prior.owed().expect("prior debt").micro_units();
        let charged: i128 = book.claims.iter().map(|c| c.due.micro_units()).sum();
        let owed = book.owed().expect("debt").micro_units();
        assert_eq!(
            owed,
            prior_owed + paid.sold - paid.interest - paid.repaid + charged
        );
        report.debt += owed;
        report.sold += paid.sold;
        report.paid_interest += paid.interest;
        report.repaid += paid.repaid;
    }
    assert!(payments.is_empty());
}

/// Check the usable force fraction against each stage’s selected policy.
fn police(
    opening: &MaterialWorldRegister,
    closing: &MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
    report: &mut Report,
    cap: bool,
) {
    let pd = closing.city_pd().expect("Wayne City PD");
    let config = &pd.config;
    let county = PublicAccountId::from_bytes(config.public_account_id);
    let e = money(closing);
    let book = e
        .financial
        .debt_books
        .iter()
        .find(|b| b.public_account() == county)
        .expect("Wayne keeps a debt book");
    report.wayne_debt = book.owed().expect("county debt").micro_units();
    report.wayne_cash = e
        .book
        .cash(AccountId::Public(county))
        .expect("county cash")
        .micro_units();
    let payroll = receipts
        .public_budgets
        .iter()
        .find(|r| {
            r.public_account == county && r.treatment == PublicTransferTreatment::AgencyPayroll
        })
        .expect("agency payroll");
    report.police_grant = (payroll.paid.micro_units(), payroll.requested.micro_units());
    let shift = opening
        .state()
        .labor
        .iter()
        .find(|r| {
            r.period == receipts.resolve_tick
                && r.site_id.as_bytes() == config.payroll_site_account_id
                && r.unit_id.as_bytes() == config.labor_unit_id
        })
        .expect("City PD opening shift");
    assert_eq!(payroll.recipient, AccountId::Site(shift.site_id));
    let paid = receipts
        .labor_use
        .iter()
        .find(|r| {
            r.period == shift.period && r.site_id == shift.site_id && r.unit_id == shift.unit_id
        })
        .map_or(0, |r| r.funded_hours);
    report.office_hours = (paid, shift.available);
    let normal = i128::from(shift.available.max(1));
    let used = i128::from(paid.min(shift.available));
    let (sent, asked) = report.police_grant;
    if receipts.resolve_tick == 1 {
        // The opening pays standing rows before there are any prior receipts.
        // Neither the county ledger nor the force carries a fraction yet.
        assert_eq!(book.force_share(), None);
        assert_eq!(pd.paid_share(closing.state()), None);
        assert_eq!((sent, used), (asked, normal), "first shift fully covered");
        report.paid_share = (1, 1);
        return;
    }
    assert_eq!(book.force_share(), Some(report.police_grant));
    let expected = if cap && used * asked < normal * sent {
        (used, normal)
    } else {
        (sent, asked)
    };
    report.paid_share = pd.paid_share(closing.state()).expect("usable police share");
    assert_eq!(report.paid_share, expected);
}

fn advance(
    live: &mut Live,
    roster: &GrantOpening,
    period: u64,
    trial: Option<&city::Trial>,
) -> Report {
    let frame = live.material();
    let actions = babylon_practice_contract::organizer_action_batch(
        frame.organizer_config().expect("organizer"),
        frame.organizer_state().expect("organizer"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("no new organizer order");
    let tick = live
        .prepare_advance_with_organizer(&actions, None)
        .expect("national period");
    let raw = tick.material().receipt_bytes();
    assert_eq!(
        tick.identity().receipt_digest(),
        content_digest::sha256_of(raw)
    );
    let receipts = material_world::decode_material_receipts(raw).expect("receipt validation");
    assert_eq!(receipts.resolve_tick, period);
    let next = tick.material().register();
    let mut report = Report::default();
    let before = money(frame);
    let after = money(next);
    let transfers = budget_rows(before, roster, &receipts, &mut report);
    let payments = match_cash(before, after, &receipts, &transfers, &mut report);
    debt(
        live.catalog(),
        before,
        after,
        &receipts,
        payments,
        &mut report,
    );
    police(
        frame,
        next,
        &receipts,
        &mut report,
        trial.is_none_or(city::Trial::cap),
    );
    report.fund_cash = after
        .book
        .cash(AccountId::Public(roster.fund))
        .expect("fund")
        .micro_units();
    if let Some(trial) = trial {
        trial.record(frame, next, &receipts, &report);
    }
    drop(receipts);
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("memory commit");
    assert_eq!(live.completed_tick(), period);
    report
}

fn reopen(live: &Live) {
    let frame = live.material();
    let restored = MaterialWorldRegister::decode_stored_form(
        live.catalog(),
        frame.stored_form().expect("save").into_owned(),
        frame.digest(),
        Some(live.graph_session().stable_resolver()),
    )
    .expect("read the last closed period");
    assert_eq!(restored.digest(), frame.digest());
    assert_eq!(public_cash(money(&restored)), public_cash(money(frame)));
    assert_eq!(
        money(&restored).financial.debt_books,
        money(frame).financial.debt_books
    );
    let share = |r: &MaterialWorldRegister| r.city_pd().expect("City PD").paid_share(r.state());
    assert_eq!(share(&restored), share(frame));
}

struct Run {
    opening: [u8; 32],
    reports: Vec<Report>,
}

fn play(catalog: CapturedEconomicCatalog, periods: u64, returns: bool) -> Run {
    let roster = super::capture(catalog.opening()).expect("national roster");
    let foundation = catalog
        .create_foundation(
            ReplaySessionId::try_from("national/grant-trial").expect("session id"),
            ReplaySeed::new(319),
        )
        .expect("national foundation");
    let mut live = foundation.into_session().expect("an in-memory session");
    let opening = live.current_world_hash().expect("opening hash");
    if returns {
        live = live.with_grant_opening(roster.clone());
    }
    let mut reports = Vec::new();
    for period in 1..=periods {
        let report = advance(&mut live, &roster, period, None);
        eprintln!("grant trial returns={returns} period={period} {report:?}");
        reports.push(report);
    }
    reopen(&live);
    Run { opening, reports }
}

#[test]
#[ignore = "two national campaigns of one to three periods, several minutes in release"]
fn national_grants_redirect_only_backed_cash() {
    let periods = std::env::var("BABYLON_GRANT_PERIODS")
        .map_or(2, |s| s.parse::<u64>().expect("period count"));
    assert!((1..=3).contains(&periods));
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("capture the national game");
    let content = captured.canonical_bytes().to_vec();
    let digest = captured.digest();
    let old = play(captured, periods, false);
    let same = CapturedEconomicCatalog::decode(&content, digest).expect("same campaign");
    drop(content);
    let trial = play(same, periods, true);
    assert_eq!(old.opening, trial.opening);
    for (before, after) in old.reports.iter().zip(&trial.reports) {
        assert_eq!((before.state, before.federal), (0, 0));
        assert_eq!(before.cash_and_reserves, after.cash_and_reserves);
    }
    let before = &old.reports[0];
    let after = &trial.reports[0];
    assert_eq!(
        before.fund_paid, after.fund_paid,
        "credits arrive after ordinary payments"
    );
    assert_eq!(
        before.police_grant, after.police_grant,
        "ordinary agency funding is protected"
    );
    assert!(
        trial.reports.iter().any(|r| r.federal > 0),
        "the comparison must exercise a real federal return"
    );
    assert!(
        trial.reports.iter().any(|r| r.state > 0),
        "the comparison must exercise a real state transfer"
    );
}
