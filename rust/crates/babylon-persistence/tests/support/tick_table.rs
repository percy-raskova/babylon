//! What each industry and each kind of money holder did in a period of the country on the tick, as two tables of
//! tab-separated rows. `BABYLON_TICK_TABLES` names the folder they are written to, a row flushed as its period closes.
use babylon_kernel::content_digest;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, CommodityKind, FinalDemandPrincipalId, GoodId, MaterialCatalog,
    MaterialCircuitState, ProcessId, PublicAccountId, SiteId, UnitId,
};
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_tick::material_world::{MaterialTickReceipts, PlaceMoves};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;

pub type Prices = BTreeMap<(SiteId, GoodId, UnitId), i128>;

/// What an industry of a place did in a period. The money figures are micros at the prices posted at the open.
#[derive(Default)]
struct Row {
    at_work: u64,
    available_hours: u64,
    planned_hours: u64,
    used_hours: u64,
    unfunded_hours: u64,
    made: i128,
    wanted: i128,
    sold: i128,
    stock: i128,
    machines_ordered: u64,
    sales: i128,
    net_income: i128,
    cash: i128,
}

/// The place and the industry of every workplace, the place of every household, and the two files.
pub struct Tables {
    sites: BTreeMap<SiteId, (String, String)>,
    households: BTreeMap<FinalDemandPrincipalId, String>,
    /// The public accounts abroad and in the dependencies; every other public account is the counties'.
    publics: BTreeMap<PublicAccountId, String>,
    storable: BTreeSet<(GoodId, UnitId)>,
    outputs: BTreeMap<ProcessId, (GoodId, UnitId, u64)>,
    industries: File,
    money: File,
}

/// The counties are one place; each region abroad and each dependency is its own.
fn place(location: &str) -> String {
    if location.starts_with("county:") {
        "counties".to_owned()
    } else {
        location.to_owned()
    }
}

/// The public account of a place that keeps one budget, as the national opening names it.
fn public_account(location: EconomicLocation) -> PublicAccountId {
    let mut bytes = b"NationalPublicProvisioningV1\0".to_vec();
    bytes.extend_from_slice(&location.canonical_bytes());
    PublicAccountId::from_bytes(content_digest::sha256_of(&bytes))
}

impl Tables {
    /// The tables, when the run names a folder for them.
    pub fn from_env(opening: &EconomicOpening, catalog: &MaterialCatalog) -> Option<Self> {
        let folder = PathBuf::from(std::env::var_os("BABYLON_TICK_TABLES")?);
        let keys: BTreeMap<_, _> = opening
            .commodity_labels
            .iter()
            .map(|label| ((label.good_id, label.unit_id), label.key.as_str()))
            .collect();
        let mut industries = BTreeMap::new();
        for output in &catalog.process_outputs {
            industries.entry(output.site_id).or_insert_with(|| {
                keys.get(&(output.good_id, output.unit_id))
                    .copied()
                    .unwrap_or("unlabelled")
                    .to_owned()
            });
        }
        let open = |name: &str, head: &str| {
            let mut file = File::create(folder.join(name)).expect("the table opens");
            writeln!(file, "{head}").expect("the head is written");
            file
        };
        Some(Self {
            sites: opening
                .sites
                .iter()
                .map(|site| {
                    let industry = industries.get(&site.site_id).cloned();
                    (
                        site.site_id,
                        (
                            place(&site.location.to_string()),
                            industry.unwrap_or_else(|| "trade".to_owned()),
                        ),
                    )
                })
                .collect(),
            households: opening
                .households
                .iter()
                .map(|row| (row.principal_id, place(&row.location.to_string())))
                .collect(),
            publics: opening
                .sites
                .iter()
                .map(|site| (public_account(site.location), place(&site.location.to_string())))
                .collect(),
            storable: catalog
                .commodities
                .iter()
                .filter(|c| matches!(c.kind, CommodityKind::Storable { .. }))
                .map(|c| (c.good_id, c.unit_id))
                .collect(),
            outputs: catalog
                .process_outputs
                .iter()
                .map(|o| (o.process_id, (o.good_id, o.unit_id, o.quantity_per_batch)))
                .collect(),
            industries: open(
                "industries.tsv",
                "turn\tplace\tindustry\tpeople_at_work\thours_available\thours_planned\thours_used\thours_unfunded\tmade_musd\twanted_musd\tsold_musd\tstock_musd\tmachines_ordered\tsales_musd\tnet_income_musd\tcash_musd",
            ),
            money: open("money.tsv", "turn\tplace\tholder\tcash_musd"),
        })
    }

    fn site(&self, site: SiteId) -> (String, String) {
        self.sites
            .get(&site)
            .cloned()
            .unwrap_or_else(|| ("unplaced".to_owned(), "unplaced".to_owned()))
    }

    /// Writes one closed period: its receipts, the prices posted at its open and the state at its close.
    pub fn write(
        &mut self,
        period: u64,
        receipts: &MaterialTickReceipts,
        prices: &Prices,
        state: &MaterialCircuitState,
    ) {
        let rows = self.rows(receipts, prices, state);
        for ((place, industry), row) in rows {
            writeln!(
                self.industries,
                "{period}\t{place}\t{industry}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                row.at_work,
                row.available_hours,
                row.planned_hours,
                row.used_hours,
                row.unfunded_hours,
                millions(row.made),
                millions(row.wanted),
                millions(row.sold),
                millions(row.stock),
                row.machines_ordered,
                millions(row.sales),
                millions(row.net_income),
                millions(row.cash),
            )
            .expect("the industry's row is written");
        }
        for ((place, holder), cash) in self.holders(state) {
            writeln!(
                self.money,
                "{period}\t{place}\t{holder}\t{}",
                millions(cash)
            )
            .expect("the holder's row is written");
        }
    }

    fn rows(
        &self,
        receipts: &MaterialTickReceipts,
        prices: &Prices,
        state: &MaterialCircuitState,
    ) -> BTreeMap<(String, String), Row> {
        let mut rows: BTreeMap<(String, String), Row> = BTreeMap::new();
        let moves = PlaceMoves::new(&receipts.adjustments).expect("the period's moves");
        for member in &receipts.staffing_members {
            let (at_work, _) = moves.closing(member).expect("a member's close");
            rows.entry(self.site(member.site_id)).or_default().at_work += at_work;
        }
        for hours in &receipts.labor_use {
            let row = rows.entry(self.site(hours.site_id)).or_default();
            row.available_hours += hours.available_hours;
            row.planned_hours += hours.planned_hours;
            row.used_hours += hours.used_hours;
            row.unfunded_hours += hours.unfunded_hours;
        }
        let worth = |site, good, unit, quantity: u64| {
            prices.get(&(site, good, unit)).copied().unwrap_or(0) * i128::from(quantity)
        };
        for made in &receipts.production {
            if let Some((good, unit, per_batch)) = self
                .outputs
                .get(&made.process_id)
                .copied()
                .filter(|(good, unit, _)| self.storable.contains(&(*good, *unit)))
            {
                let quantity = made.produced_batches * per_batch;
                rows.entry(self.site(made.site_id)).or_default().made +=
                    worth(made.site_id, good, unit, quantity);
            }
        }
        for plan in &receipts.production_plans {
            if let Some((good, unit, _)) = self.outputs.get(&plan.process_id).copied() {
                let of = |quantity| worth(plan.site_id, good, unit, quantity);
                let row = rows.entry(self.site(plan.site_id)).or_default();
                row.sold += of(plan.dispatched_quantity);
                row.wanted += of(plan.dispatched_quantity) + of(plan.unshipped_quantity);
                row.stock += of(plan.closing_output_stock);
            }
        }
        for service in &receipts.service_outputs {
            rows.entry(self.site(service.site_id)).or_default().made += worth(
                service.site_id,
                service.good_id,
                service.unit_id,
                service.produced_quantity,
            );
        }
        for service in &receipts.service_markets {
            let of = |quantity| worth(service.site_id, service.good_id, service.unit_id, quantity);
            let row = rows.entry(self.site(service.site_id)).or_default();
            row.sold += of(service.performed_quantity);
            row.wanted += of(service.requested_quantity);
        }
        for order in &receipts.investment {
            rows.entry(self.site(order.site_id))
                .or_default()
                .machines_ordered +=
                order.replacement_requested_units + order.expansion_requested_units;
        }
        for income in &receipts.income {
            if let AccountId::Site(site) = income.account {
                let row = rows.entry(self.site(site)).or_default();
                row.sales += income.statement.sales.micro_units();
                row.net_income += income.net_income.micro_units();
            }
        }
        if let CircuitAccounting::Monetary(economy) = &state.accounting {
            for (account, cash) in economy.book.cash_accounts() {
                if let AccountId::Site(site) = account {
                    rows.entry(self.site(*site)).or_default().cash += cash.micro_units();
                }
            }
        }
        rows
    }

    fn holders(&self, state: &MaterialCircuitState) -> BTreeMap<(String, &'static str), i128> {
        let mut held = BTreeMap::new();
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return held;
        };
        for (account, cash) in economy.book.cash_accounts() {
            let holder = match account {
                AccountId::Site(site) => (self.site(*site).0, "workplaces"),
                AccountId::Household(principal) => (
                    self.households
                        .get(principal)
                        .cloned()
                        .unwrap_or_else(|| "unplaced".to_owned()),
                    "households",
                ),
                AccountId::Organization(_) => ("everywhere".to_owned(), "organizations"),
                AccountId::Public(public) => (
                    self.publics
                        .get(public)
                        .cloned()
                        .unwrap_or_else(|| "counties".to_owned()),
                    "public bodies",
                ),
                AccountId::Company(_) => ("everywhere".to_owned(), "companies"),
            };
            *held.entry(holder).or_default() += cash.micro_units();
        }
        held
    }
}

/// Micros as millions of dollars, to three places.
fn millions(micros: i128) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    let thousands = micros.unsigned_abs() / 1_000_000_000;
    format!("{sign}{}.{:03}", thousands / 1000, thousands % 1000)
}
