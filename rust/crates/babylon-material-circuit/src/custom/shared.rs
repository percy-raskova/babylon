//! The rows of every shared key and the split of an ask over them.

use std::collections::BTreeMap;

use crate::{
    FinalDemandPrincipalId, GoodId, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    OrderId, SiteId, UnitId,
};

use crate::custom::carry::{Carry, RowFigures};
use crate::custom::{reach, split};

/// One account's product: the account, the good and the unit.
pub(crate) type CustomKey = (FinalDemandPrincipalId, GoodId, UnitId);

/// The rows of every shared key, their sellers in site id order with their weights for the period.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct SharedCustom {
    pub(super) rows: BTreeMap<CustomKey, Vec<(SiteId, u64)>>,
    /// The posted cost of what each row asks in the moment, by key and seller (C5).
    pub(super) asked: BTreeMap<(CustomKey, SiteId), u128>,
    /// The purse dealt at each key's first market of the moment, by seller.
    pub(super) purses: BTreeMap<CustomKey, Vec<(SiteId, u128)>>,
    /// What waits for each key's next row while a product's run of markets is walked (C6).
    pub(super) carries: BTreeMap<CustomKey, Carry>,
    /// Where the units that wait came from, oldest first, so that the household's list takes them back there.
    pub(super) origins: BTreeMap<CustomKey, Vec<(SiteId, [u64; 3])>>,
    /// The units moved into each service need request by the carry.
    pub(super) moved: BTreeMap<OrderId, u64>,
    /// What each key's current row saw of its money and its reserves.
    pub(super) row: BTreeMap<CustomKey, RowFigures>,
}

impl SharedCustom {
    /// Every key with share rows, its sellers' weights read from `state` (the period it plays, before its
    /// attendance is funded). Each seller's reach is read once.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a share whose seller has no opening reach; `Arithmetic` on overflow.
    pub(crate) fn open(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Self, MaterialCircuitError> {
        let Some(policy) = &catalog.market_clearing else {
            return Ok(Self::default());
        };
        let mut reaches = BTreeMap::<(SiteId, GoodId, UnitId), u64>::new();
        let mut rows = BTreeMap::<CustomKey, Vec<(SiteId, u64)>>::new();
        for share in &policy.household_shares {
            let seller = (share.seller_site_id, share.good_id, share.unit_id);
            let reach = if let Some(&reach) = reaches.get(&seller) {
                reach
            } else {
                let reach = reach::seller_reach(
                    catalog,
                    state,
                    state.period,
                    share.seller_site_id,
                    share.good_id,
                    share.unit_id,
                )?;
                reaches.insert(seller, reach);
                reach
            };
            let opening = policy
                .reach_of(share.seller_site_id, share.good_id, share.unit_id)
                .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
            let weight = split::row_weight(share.weight, opening, reach)?;
            rows.entry((share.principal_id, share.good_id, share.unit_id))
                .or_default()
                .push((share.seller_site_id, weight));
        }
        Ok(Self {
            rows,
            ..Self::default()
        })
    }

    /// A custom of the given rows, for a test of a reader.
    #[cfg(test)]
    pub(crate) fn with_rows(rows: BTreeMap<CustomKey, Vec<(SiteId, u64)>>) -> Self {
        Self {
            rows,
            ..Self::default()
        }
    }

    /// Whether the key has share rows.
    pub(crate) fn is_shared(&self, key: &CustomKey) -> bool {
        self.rows.contains_key(key)
    }

    /// The ask `total` dealt over the key's sellers by their weights, in seller id order.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a key with no share rows; `Arithmetic` on overflow.
    pub(crate) fn parts(
        &self,
        key: &CustomKey,
        total: u64,
    ) -> Result<Vec<(SiteId, u64)>, MaterialCircuitError> {
        let rows = self
            .rows
            .get(key)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let weights: Vec<u128> = rows.iter().map(|&(_, weight)| u128::from(weight)).collect();
        split::largest_remainder(u128::from(total), &weights)?
            .into_iter()
            .zip(rows)
            .map(|(part, &(site, _))| {
                u64::try_from(part)
                    .map(|part| (site, part))
                    .map_err(|_| MaterialCircuitError::Arithmetic)
            })
            .collect()
    }
}

/// The parts of an ask over a key's rows, dealt once for each ask as a key's rows come in order, so that
/// a row finds its own part without the split being worked out again for every row.
#[derive(Debug, Default)]
pub(crate) struct Dealing {
    asked: Option<(CustomKey, u64)>,
    parts: Vec<(SiteId, u64)>,
}

impl Dealing {
    /// The part of the ask `total` of `key` that falls to the row at `seller`.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a key with no share rows; `FinalDemandInvariant` for a seller that
    /// holds no share row of the key; `Arithmetic` on overflow.
    pub(crate) fn part(
        &mut self,
        custom: &SharedCustom,
        key: CustomKey,
        total: u64,
        seller: SiteId,
    ) -> Result<u64, MaterialCircuitError> {
        if self.asked != Some((key, total)) {
            self.parts = custom.parts(&key, total)?;
            self.asked = Some((key, total));
        }
        self.parts
            .binary_search_by_key(&seller, |&(site, _)| site)
            .map(|at| self.parts[at].1)
            .map_err(|_| MaterialCircuitError::FinalDemandInvariant)
    }
}

#[cfg(test)]
mod tests {

    use std::collections::BTreeMap;

    use super::SharedCustom;
    use crate::custom::{reach, split};
    use crate::{
        CapacityReservations, CapacityRow, CapacitySupply, CircuitAccounting, CommodityDefinition,
        CommodityKind, CorridorId, FinalDemandPrincipalId, GoodId, InputOutputCoefficient,
        LaborCapacityRow, LaborCoefficient, LogisticsNodeId, MaterialCatalog,
        MaterialCatalogDefinition, MaterialCircuitError, MaterialCircuitState, MerchantHandling,
        MerchantRole, ProcessId, ProcessOutput, ProductionCommitment, SiteId, SiteLogisticsNode,
        UnitId,
    };

    fn good(n: u8) -> GoodId {
        GoodId::from_bytes([n; 32])
    }
    fn unit(n: u8) -> UnitId {
        UnitId::from_bytes([n; 32])
    }
    fn site(n: u8) -> SiteId {
        SiteId::from_bytes([n; 32])
    }

    fn definition() -> MaterialCatalogDefinition {
        MaterialCatalogDefinition {
            company_portfolios: None,
            company_payouts: vec![],
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![],
            process_outputs: vec![],
            input_coefficients: Vec::<InputOutputCoefficient>::new(),
            storing_shares: vec![],
            labor_coefficients: vec![],
            commodities: vec![CommodityDefinition {
                good_id: good(1),
                unit_id: unit(1),
                kind: CommodityKind::Storable { grams_per_unit: 1 },
            }],
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![],
            handling_coefficients: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![],
            market_clearing: None,
        }
    }

    fn state() -> MaterialCircuitState {
        MaterialCircuitState {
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
        }
    }

    /// A clinic: one process, 10 labor hours a batch, one unit of the product a batch.
    fn clinic() -> MaterialCatalog {
        let mut definition = definition();
        definition.process_outputs = vec![ProcessOutput {
            process_id: ProcessId::from_bytes([2; 32]),
            site_id: site(1),
            good_id: good(1),
            unit_id: unit(1),
            quantity_per_batch: 1,
        }];
        definition.labor_coefficients = vec![LaborCoefficient {
            process_id: ProcessId::from_bytes([2; 32]),
            unit_id: unit(3),
            quantity_per_batch: 10,
        }];
        MaterialCatalog::try_new(definition).expect("the clinic catalog is valid")
    }

    fn clinic_state(batches: u64, hours: u64, planned: u64) -> MaterialCircuitState {
        let mut state = state();
        state.capacities = vec![CapacityRow {
            process_id: ProcessId::from_bytes([2; 32]),
            site_id: site(1),
            period: 1,
            available_batches: batches,
        }];
        state.labor = vec![LaborCapacityRow {
            site_id: site(1),
            unit_id: unit(3),
            period: 1,
            available: hours,
        }];
        state.production_commitments = vec![ProductionCommitment {
            process_id: ProcessId::from_bytes([2; 32]),
            site_id: site(1),
            period: 1,
            planned_batches: planned,
        }];
        state
    }

    #[test]
    fn a_rows_weight_is_cut_by_its_reach() {
        assert_eq!(split::row_weight(60, 100, 50), Ok(30));
        assert_eq!(split::row_weight(60, 100, 150), Ok(60));
        assert_eq!(split::row_weight(60, 100, 0), Ok(0));
        assert_eq!(
            split::row_weight(60, 0, 5),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }

    #[test]
    fn the_split_floors_then_gives_the_rest_to_the_largest_remainders() {
        assert_eq!(split::largest_remainder(10, &[3, 3, 1]), Ok(vec![4, 4, 2]));
        assert_eq!(split::largest_remainder(1, &[1, 1]), Ok(vec![1, 0]));
        assert_eq!(split::largest_remainder(5, &[0, 0]), Ok(vec![0, 0]));
        assert_eq!(
            split::largest_remainder(u128::MAX, &[2, 1]),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    #[test]
    fn the_split_agrees_with_input_shares_on_a_cap_free_row() {
        use crate::services::{self, ServiceInputPolicy};
        use babylon_kernel::currency::Currency;
        let rows_of = |weights: &[u64]| -> Vec<ServiceInputPolicy> {
            weights
                .iter()
                .enumerate()
                .map(|(index, weight)| ServiceInputPolicy {
                    buyer_site_id: site(1),
                    provider_site_id: site(u8::try_from(index).unwrap_or(0) + 2),
                    good_id: good(1),
                    unit_id: unit(1),
                    quantity_per_period: *weight,
                    maximum_purchase: u64::MAX,
                    cash_floor: Currency::from_micro_units(0),
                })
                .collect()
        };
        for (weights, total) in [
            (vec![3_u64, 3, 1], 5_u64),
            (vec![3, 3, 1], 7),
            (vec![1, 1], 1),
            (vec![6, 2], 5),
        ] {
            let rows = rows_of(&weights);
            let refs: Vec<&ServiceInputPolicy> = rows.iter().collect();
            let wide: Vec<u128> = weights.iter().map(|w| u128::from(*w)).collect();
            let dealt = split::largest_remainder(u128::from(total), &wide).map(|shares| {
                shares
                    .into_iter()
                    .map(|share| u64::try_from(share).unwrap_or(u64::MAX))
                    .collect::<Vec<u64>>()
            });
            assert_eq!(
                services::input_shares(u128::from(total), &refs).ok(),
                dealt.ok()
            );
        }
    }

    #[test]
    fn an_ask_is_dealt_by_weights_the_lower_id_taking_the_tie() {
        let key = (
            FinalDemandPrincipalId::from_bytes([9; 32]),
            good(1),
            unit(1),
        );
        let custom = SharedCustom {
            rows: BTreeMap::from([(key, vec![(site(1), 6), (site(2), 2)])]),
            ..SharedCustom::default()
        };
        assert!(custom.is_shared(&key));
        assert_eq!(custom.parts(&key, 10), Ok(vec![(site(1), 8), (site(2), 2)]));
        let other = (key.0, good(2), unit(1));
        assert!(!custom.is_shared(&other));
        assert_eq!(
            custom.parts(&other, 10),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }

    #[test]
    fn a_low_plan_keeps_the_weight() {
        let catalog = clinic();
        let reach = |state: &MaterialCircuitState| {
            reach::seller_reach(&catalog, state, 1, site(1), good(1), unit(1))
        };
        // The plan is one batch; the people could run six and the machines nine.
        assert_eq!(reach(&clinic_state(9, 60, 1)), Ok(6));
        assert_eq!(reach(&clinic_state(9, 60, 0)), Ok(6));
        // The machines bind.
        assert_eq!(reach(&clinic_state(4, 60, 1)), Ok(4));
        // Hours short of a batch are not a batch.
        assert_eq!(reach(&clinic_state(9, 59, 1)), Ok(5));
        // A period with no rows is a shut seller.
        assert_eq!(reach(&state()), Ok(0));
        assert_eq!(
            reach::seller_reach(&catalog, &state(), 1, site(7), good(1), unit(1)),
            Err(MaterialCircuitError::ProcessInvariant)
        );
    }

    #[test]
    fn a_shops_reach_is_its_periods_hours() {
        let mut definition = definition();
        definition.site_logistics_nodes = vec![SiteLogisticsNode {
            site_id: site(5),
            node_id: LogisticsNodeId::from_bytes([5; 32]),
        }];
        definition.merchants = vec![MerchantHandling {
            site_id: site(5),
            location: "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type"),
            role: MerchantRole::Retail,
            capacity_id: CorridorId::from_bytes([6; 32]),
            labor_unit_id: unit(7),
        }];
        let catalog = MaterialCatalog::try_new(definition).expect("the shop catalog is valid");
        let mut state = state();
        state.labor = vec![
            LaborCapacityRow {
                site_id: site(5),
                unit_id: unit(7),
                period: 1,
                available: 480,
            },
            LaborCapacityRow {
                site_id: site(5),
                unit_id: unit(7),
                period: 2,
                available: 100,
            },
        ];
        let reach =
            |period| reach::seller_reach(&catalog, &state, period, site(5), good(1), unit(1));
        assert_eq!([reach(1), reach(2), reach(3)], [Ok(480), Ok(100), Ok(0)]);
    }
}
