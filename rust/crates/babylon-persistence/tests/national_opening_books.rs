//! The business books on the game's own tick: the national game's opening and first closes, read in memory as
//! the journal's publisher reads a committed period. The company books open on the founding register, and each
//! close is read into the company books and into the sites' statements; no database takes part.
//!
//! The game opens with equipment on order that its buyers have paid an advance on (PER-379), and Wayne County
//! owes its lenders (ADR362). The circuit's net-asset law counts an advance, a bill between businesses
//! (PER-393) and a public debt claim beside cash and carrying cost. A balance sheet must name them too, or the
//! sheets of the buyers, the makers and the lenders do not reconcile and the observer publishes no journal for
//! a national game.
//!
//! `cargo test -p babylon-persistence --test national_opening_books -- --ignored --nocapture`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::currency::Currency;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{CircuitAccounting, MaterialCircuitState};
use babylon_persistence::company_statements::{self, CompanyBalance, CompanyBooks};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::MaterialRuntimeFoundation;
use babylon_persistence::site_financial_statements::{self, SiteBalanceSheet};
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

/// Two closes: the second opens on the book the first closed, and Wayne repays in it.
const PERIODS: u64 = 2;

fn founded() -> MaterialRuntimeFoundation {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1216_b00c)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("national-world").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the foundation")
}

fn money(micros: i128) -> Currency {
    Currency::from_micro_units(micros)
}

/// What the public accounts owe their lenders at this register.
fn public_debt_owed(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps monetary books");
    };
    economy
        .financial
        .debt_books
        .iter()
        .flat_map(|book| &book.claims)
        .map(|claim| {
            claim.principal.micro_units() + claim.arrears.micro_units() + claim.due.micro_units()
        })
        .sum()
}

/// The sums of the claim lines over every site's sheet.
#[derive(Debug, Default, PartialEq, Eq)]
struct ClaimLines {
    advances_paid: i128,
    advances_received: i128,
    bills_receivable: i128,
    bills_payable: i128,
    public_debt_held: i128,
}

impl ClaimLines {
    fn over<'a>(sheets: impl Iterator<Item = &'a SiteBalanceSheet>) -> Self {
        let mut lines = Self::default();
        for sheet in sheets {
            assert_eq!(
                sheet
                    .total_assets
                    .checked_sub(sheet.total_liabilities)
                    .expect("in range"),
                sheet.total_equity,
                "a sheet's assets less its debts are its equity"
            );
            lines.advances_paid += sheet.equipment_advances_paid.micro_units();
            lines.advances_received += sheet.equipment_advances_received.micro_units();
            lines.bills_receivable += sheet.bills_receivable.micro_units();
            lines.bills_payable += sheet.bills_payable.micro_units();
            lines.public_debt_held += sheet.public_debt_held.micro_units();
        }
        lines
    }

    /// Every buyer, maker and lender is a site, so each claim between businesses is on two sheets, and what
    /// the sites hold of the public debt is what the public accounts owe.
    fn check(&self, label: &str, state: &MaterialCircuitState) {
        assert_eq!(
            self.advances_paid, self.advances_received,
            "{label}: an advance is its buyer's asset and its maker's debt"
        );
        assert_eq!(
            self.bills_receivable, self.bills_payable,
            "{label}: a bill is its maker's asset and its buyer's debt"
        );
        assert_eq!(
            self.public_debt_held,
            public_debt_owed(state),
            "{label}: the lenders hold what the public accounts owe"
        );
    }
}

fn balanced(label: &str, balance: &CompanyBalance) {
    assert_eq!(
        balance
            .assets
            .checked_sub(balance.liabilities)
            .expect("in range"),
        balance.equity,
        "{label}: a company's assets less its debts are its equity"
    );
    let lines = [
        balance.cash,
        balance.reserves,
        balance.receivables,
        balance.advances,
        balance.inventory,
        balance.freight,
        balance.equipment,
        balance.investments,
        balance.public_debt,
    ];
    assert_eq!(
        lines
            .into_iter()
            .try_fold(money(0), Currency::checked_add)
            .expect("in range"),
        balance.assets,
        "{label}: a company's asset lines are its assets"
    );
}

#[test]
#[ignore = "the national game's foundation twice and two closes, about three minutes"]
fn the_national_game_s_site_and_company_books_reconcile_from_the_opening() {
    let foundation = founded();
    let capture = foundation
        .graph_foundation()
        .content_bundle()
        .economic_catalog()
        .expect("a national foundation holds its catalog");
    let mut live = founded().into_session().expect("a typed replay session");

    let opening = live.material().state().clone();
    assert!(
        public_debt_owed(&opening) > 0,
        "the game opens with Wayne County in debt"
    );
    let groups = company_statements::project_opening(capture, &opening)
        .unwrap_or_else(|error| panic!("the opening company books are refused: {error:?}"));
    assert!(!groups.is_empty(), "the game has companies");
    for group in &groups {
        balanced("opening parent", &group.parent);
        balanced("opening subsidiaries", &group.subsidiaries);
        balanced("opening consolidated", &group.consolidated);
    }
    let mut books = CompanyBooks::open(capture, &opening)
        .unwrap_or_else(|error| panic!("the company books do not open: {error:?}"));

    for period in 1..=PERIODS {
        let before = live.material().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            before
                .organizer_config()
                .expect("the game has an organizer"),
            before.organizer_state().expect("the current organizer"),
            None,
            live.graph_session().session_identity().clone(),
        )
        .expect("an ordinary organizer period");
        let tick = live.prepare_advance(&actions).expect("a closed period");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("the period's stored receipts decode");
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period publishes");
        let after = live.material();

        let sites =
            site_financial_statements::project_period(before.state(), after.state(), &receipts)
                .unwrap_or_else(|error| {
                    panic!("the sites' statements of period {period} are refused: {error:?}")
                });
        let statements = sites.statements.expect("the game keeps monetary books");
        let opened = ClaimLines::over(statements.iter().map(|row| &row.opening));
        let closed = ClaimLines::over(statements.iter().map(|row| &row.closing));
        opened.check("opening", before.state());
        closed.check("closing", after.state());
        if period == 1 {
            assert!(
                opened.advances_paid > 0,
                "the game opens with advances paid on equipment on order"
            );
        }

        let companies = books
            .close(before.state(), after.state(), &receipts)
            .unwrap_or_else(|error| {
                panic!("the company books of period {period} are refused: {error:?}")
            });
        assert_eq!(companies.len(), groups.len(), "every company closes");
        for company in &companies {
            for (scope, book) in [
                ("parent", &company.parent),
                ("subsidiaries", &company.subsidiaries),
                ("consolidated", &company.consolidated),
            ] {
                balanced(&format!("period {period} {scope} opening"), &book.opening);
                balanced(&format!("period {period} {scope} closing"), &book.closing);
            }
        }
        println!(
            "NATIONAL BOOKS {period}: {} sites, {} companies; advances {} -> {}, bills {} -> {}, public debt held {} -> {} micro-dollars",
            statements.len(),
            companies.len(),
            opened.advances_paid,
            closed.advances_paid,
            opened.bills_receivable,
            closed.bills_receivable,
            opened.public_debt_held,
            closed.public_debt_held,
        );
    }
}
