//! Read the workplace stock card from the last saved view. Derive its four rows independently from
//! the reopened inventory and recipes, the admitted supplier routes and the committed plans.
use babylon_material_circuit::{
    CommodityKind, GoodId, InputOutputCoefficient, ProcessId, ProcessOutput, SiteId, UnitId,
};
use babylon_persistence::material_runtime::DurableMaterialRuntime;
use babylon_persistence::observer_reader::{
    CommittedMaterialReceipts, ObserverEconomyReader, ObserverVisibility, SavedViews,
};
use babylon_persistence::production_observation::{
    self, ProductionProcess, ProductionSite, ProductionSnapshot,
};
use babylon_persistence::qualification_audit::policy;
use std::collections::{BTreeMap, BTreeSet};

type Product = (GoodId, UnitId);
type Shelf = (SiteId, GoodId, UnitId);
type Plans = BTreeMap<ProcessId, u64>;

/// Keep just the tables needed after dropping the reopened session.
pub(super) struct Reopened {
    held: BTreeMap<Shelf, u64>,
    makes: BTreeMap<ProcessId, ProcessOutput>,
    needs: Vec<InputOutputCoefficient>,
    storable: BTreeSet<Product>,
    buyers: BTreeMap<Shelf, BTreeSet<SiteId>>,
}

fn id(text: &str) -> [u8; 32] {
    policy::canonical_digest(text).expect("a stable identity")
}

fn periods(bps: u128) -> String {
    format!("{}.{} periods", bps / 10_000, bps / 1_000 % 10)
}

fn cover(held: u64, amount: u64, plan: u64) -> u128 {
    assert!(amount > 0 && plan > 0, "the plan uses this good");
    u128::from(held) * 10_000 / (u128::from(amount) * u128::from(plan))
}

impl Reopened {
    pub(super) fn from_game(runtime: &DurableMaterialRuntime) -> Self {
        let session = runtime.session();
        let catalog = session.catalog();
        let mut buyers = BTreeMap::<Shelf, BTreeSet<SiteId>>::new();
        for route in &catalog.supplier_routes {
            buyers
                .entry((route.supplier_site_id, route.good_id, route.unit_id))
                .or_default()
                .insert(route.buyer_site_id);
        }
        Self {
            held: session
                .material()
                .state()
                .inventory
                .iter()
                .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
                .collect(),
            makes: catalog
                .process_outputs
                .iter()
                .map(|row| (row.process_id, row.clone()))
                .collect(),
            needs: catalog.input_coefficients.clone(),
            storable: catalog
                .commodities
                .iter()
                .filter(|row| matches!(row.kind, CommodityKind::Storable { .. }))
                .map(|row| (row.good_id, row.unit_id))
                .collect(),
            buyers,
        }
    }

    pub(super) fn check(
        &self,
        observer: &ObserverEconomyReader,
        views: &SavedViews,
        source: &CommittedMaterialReceipts,
    ) {
        let tick = source.identity.resolve_tick();
        let saved = observer
            .saved_view(views, source.campaign_id, tick)
            .expect("the closing view is sound")
            .expect("the game saved the view on commit");
        let snapshot = &saved.snapshot;
        assert_eq!(
            snapshot.campaign_id,
            source.campaign_id.as_uuid().to_string()
        );
        assert_eq!(snapshot.visibility, ObserverVisibility::FullObserver);
        assert_eq!(snapshot.resolve_tick, tick);
        assert_eq!(
            snapshot.foundation_digest,
            super::super::identity_hex(source.identity.foundation_digest())
        );
        assert_eq!(
            snapshot.tick_content_hash,
            Some(super::super::identity_hex(
                *source.identity.tick_content_hash().as_bytes()
            ))
        );
        assert_eq!(
            snapshot.nominal_world_hash,
            Some(super::super::identity_hex(
                source.identity.result_world_hash()
            ))
        );
        let production = snapshot.production.as_ref().expect("saved production");
        let plans: Plans = source
            .receipts
            .production
            .iter()
            .filter(|row| row.planned_batches > 0)
            .map(|row| (row.process_id, row.planned_batches))
            .collect();
        let (site, rows) = production
            .sites
            .iter()
            .filter(|site| site.is_in_county("26163"))
            .find_map(|site| {
                self.expected(production, site, &plans)
                    .map(|rows| (site, rows))
            })
            .expect("a Wayne maker with supplies, finished goods and active workplace customers");
        assert!(production
            .staffing_accounts
            .iter()
            .any(|row| row.site_id == site.id));
        assert_eq!(
            production_observation::stock_cover_lines(production, &site.id),
            rows,
            "the four lines of the saved stock card for {}",
            site.name
        );
        println!(
            "ADJUSTED DB STOCK {tick}: {} {} | {}",
            site.id,
            site.name,
            rows.join(" | ")
        );
    }

    /// National makers have one process. Shops have none.
    fn expected(
        &self,
        production: &ProductionSnapshot,
        site: &ProductionSite,
        plans: &Plans,
    ) -> Option<[String; 4]> {
        let [process] = site.processes.as_slice() else {
            return None;
        };
        let maker = SiteId::from_bytes(id(&site.id));
        let key = ProcessId::from_bytes(id(&process.id));
        let plan = *plans.get(&key)?;
        let output = &self.makes[&key];
        assert_eq!(maker, output.site_id);
        let product = (output.good_id, output.unit_id);
        let output_key = (maker, product.0, product.1);
        let finished = *self.held.get(&output_key)?;
        if finished == 0 {
            return None;
        }
        let eligible = self.buyers.get(&output_key)?;
        let customers = self.customers(maker, product, eligible, plans);
        if customers.is_empty() {
            return None;
        }
        let mut buyers: Vec<_> = production
            .sites
            .iter()
            .filter_map(|buyer| {
                let buyer_id = SiteId::from_bytes(id(&buyer.id));
                Some((*customers.get(&buyer_id)?, &buyer.name))
            })
            .collect();
        assert_eq!(buyers.len(), customers.len());
        buyers.sort_by_key(|row| row.0);
        let (soonest, first) = buyers[0];
        let middle = periods(buyers[(buyers.len() - 1) / 2].0);
        let under = buyers.iter().filter(|row| row.0 < 10_000).count();
        let (lasts, input) = self.first_supply(output, process, plan)?;
        assert_eq!(process.planned_batches, Some(plan));
        assert_eq!(
            process.output_good_id,
            super::super::identity_hex(product.0.as_bytes())
        );
        assert_eq!(
            process.output_unit_id,
            super::super::identity_hex(product.1.as_bytes())
        );
        assert_eq!(process.output_per_batch, output.quantity_per_batch);
        let held = site
            .inventory
            .iter()
            .find(|row| {
                row.good_id == process.output_good_id && row.unit_id == process.output_unit_id
            })
            .expect("the saved view shows the maker's stock");
        assert_eq!(held.quantity, finished);
        let good = &process.output_good;
        let finished = periods(cover(finished, output.quantity_per_batch, plan));
        Some([
            format!("Its supplies last {}; {input} runs out first.", periods(lasts)),
            format!("It holds {finished} of finished {good}."),
            format!("Workplaces that can buy its {good}: {}. The middle one holds {middle} of {good}; {under} hold less than one.", buyers.len()),
            format!("The first to run out is {first}, which holds {}.", periods(soonest)),
        ])
    }

    fn first_supply<'a>(
        &self,
        output: &ProcessOutput,
        process: &'a ProductionProcess,
        plan: u64,
    ) -> Option<(u128, &'a str)> {
        let needs: BTreeMap<_, _> = self
            .needs
            .iter()
            .filter(|row| row.process_id == output.process_id)
            .map(|row| ((row.good_id, row.unit_id), row.quantity_per_batch))
            .collect();
        assert_eq!(
            needs.len(),
            process.inputs.len(),
            "the whole recipe is present"
        );
        if !needs.keys().any(|&(good, unit)| {
            self.held
                .get(&(output.site_id, good, unit))
                .is_some_and(|value| *value > 0)
        }) {
            return None;
        }
        process
            .inputs
            .iter()
            .filter_map(|input| {
                let product = (
                    GoodId::from_bytes(id(&input.good_id)),
                    UnitId::from_bytes(id(&input.unit_id)),
                );
                let amount = needs[&product];
                assert_eq!(input.quantity_per_batch, amount);
                if !self.storable.contains(&product) {
                    assert_eq!(input.on_hand, None);
                    return None;
                }
                let held = self
                    .held
                    .get(&(output.site_id, product.0, product.1))
                    .copied()
                    .unwrap_or(0);
                assert_eq!(input.on_hand, Some(held));
                Some((cover(held, amount, plan), input.good.as_str()))
            })
            .min_by_key(|row| row.0)
    }

    /// A route alone does not make a customer. The buyer plans to use this exact good in this unit.
    fn customers(
        &self,
        maker: SiteId,
        product: Product,
        eligible: &BTreeSet<SiteId>,
        plans: &Plans,
    ) -> BTreeMap<SiteId, u128> {
        let mut customers = BTreeMap::<SiteId, u128>::new();
        for row in &self.needs {
            if (row.good_id, row.unit_id) != product {
                continue;
            }
            let buyer = self.makes[&row.process_id].site_id;
            if buyer == maker || !eligible.contains(&buyer) {
                continue;
            }
            let Some(&plan) = plans.get(&row.process_id) else {
                continue;
            };
            let held = self
                .held
                .get(&(buyer, product.0, product.1))
                .copied()
                .unwrap_or(0);
            let lasts = cover(held, row.quantity_per_batch, plan);
            customers
                .entry(buyer)
                .and_modify(|first| *first = (*first).min(lasts))
                .or_insert(lasts);
        }
        customers
    }
}
