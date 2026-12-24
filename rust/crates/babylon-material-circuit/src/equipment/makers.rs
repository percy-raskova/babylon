//! Which maker an equipment order goes to (PER-379, part 1): any maker with stock may fill it, and the buyer
//! chooses again at every close.
//!
//! A market policy that sets `equipment_from_any_maker` binds no order to a maker for longer than one pass of
//! sending. At each close the units a maker did not send are withdrawn, and each process's new order goes to
//! one of the makers its site has a supply way to: the cheapest whose spare stock covers the order, else the
//! one with the most spare stock. Where the policy also sets `equipment_soonest_maker_first` (ADR466), a new order
//! goes to the makers whose machines come soonest, whatever they hold, and only an order one of them did not send
//! turns to a later maker with stock. A policy may keep a buyer to its own maker while the way to it is open, and
//! leave the others for when a rule holds it shut (`others_only_while_shut`). Every number is whole.

use std::collections::{BTreeMap, BTreeSet};

use super::{ProductiveEquipment, Result};
use crate::{
    CircuitAccounting, CorridorId, GoodId, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MoneyTransferReceipt, OrderId, OutboundOrderId, ProcessId, RouteId,
    SharedCapacitySupply, SiteId, SupplierTransport, UnitId,
};
use babylon_kernel::currency::Currency;

/// One seller's product, or one buyer's want: the site, the good and the unit.
type Product = (SiteId, GoodId, UnitId);

/// One supply way: the buyer, the maker, the good and the unit.
pub(crate) type Way = (SiteId, SiteId, GoodId, UnitId);

/// The supply ways that pass a corridor a rule holds at nothing in the period (`limits`), as
/// `imperial-rent/labour-access` holds the lane of a region that broke away (ADR392 A3): nothing ordered over them
/// can be sent.
pub(crate) fn behind_shut_corridors(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    limits: &[SharedCapacitySupply],
) -> BTreeSet<Way> {
    let shut: BTreeSet<CorridorId> = limits
        .iter()
        .filter(|limit| limit.grams_per_period == 0)
        .map(|limit| limit.corridor_id)
        .collect();
    if shut.is_empty() {
        return BTreeSet::new();
    }
    let routes: BTreeSet<RouteId> = state
        .route_stage_capacities
        .iter()
        .filter(|row| shut.contains(&row.corridor_id))
        .map(|row| row.route_id)
        .collect();
    catalog
        .supplier_routes
        .iter()
        .filter(|way| routes.contains(&way.route_id))
        .map(|way| {
            (
                way.buyer_site_id,
                way.supplier_site_id,
                way.good_id,
                way.unit_id,
            )
        })
        .collect()
}

/// Whether the catalog's market policy lets any maker with stock fill an equipment order.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_from_any_maker)
}

/// The units of last close's equipment orders that their makers did not send are withdrawn: the order shrinks
/// to what was sent and the money reserved for the rest returns to the buyer. An order of which nothing was
/// sent leaves no row. An order paid at delivery has no money reserved for its unsent units and only shrinks.
/// Where the buyer advanced a part of the price, the maker pays the advance of the unsent units back as far as
/// its cash pays, and the units whose advance it cannot pay back stay on order with it. Answers the processes
/// whose order was not sent whole.
///
/// # Errors
/// `OrderInvariant` for an order sent beyond what was ordered; the book's refusals.
pub(crate) fn withdraw_unsent(
    content: &ProductiveEquipment,
    state: &mut MaterialCircuitState,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<BTreeSet<ProcessId>> {
    let mut unsent_of = BTreeSet::new();
    let Some(last) = state.period.checked_sub(1) else {
        return Ok(unsent_of);
    };
    let standing: BTreeMap<OrderId, ProcessId> = content
        .investment_policies
        .iter()
        .map(|policy| {
            (
                super::equipment_purchase_order_id(last, policy.process_id),
                policy.process_id,
            )
        })
        .collect();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::EquipmentInvariant);
    };
    for order in &mut state.orders {
        let Some(&process) = standing.get(&order.order_id) else {
            continue;
        };
        let unsent = order
            .ordered
            .checked_sub(order.shipped)
            .ok_or(MaterialCircuitError::OrderInvariant)?;
        if unsent == 0 {
            continue;
        }
        unsent_of.insert(process);
        let id = OutboundOrderId::Delivery(order.order_id);
        // The money reserved for units not sent: all of them, or none for an order paid at delivery.
        let reserved = economy
            .book
            .purchase(id)
            .map_or(0, |row| row.quantity.saturating_sub(order.shipped));
        if reserved > 0 {
            transfers.push(economy.book.cancel_purchase_units(id, reserved)?.transfer);
        }
        // The maker pays back the advance of the units withdrawn; those it cannot pay back stay on order.
        let returned =
            super::advance::pay_back(&mut economy.book, order, unsent, state.period, transfers)?;
        order.ordered = order
            .shipped
            .checked_add(unsent - returned)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if order.ordered == 0 {
            super::advance::retire(&mut economy.book, order.order_id)?;
        }
    }
    state.orders.retain(|order| order.ordered > 0);
    Ok(unsent_of)
}

/// The makers each buyer may choose, and what each maker has to spare.
pub(crate) struct Makers {
    /// By buyer's want, the makers its site has a supply way to that post a price, in the order it turns to them:
    /// where the market policy sets `equipment_soonest_maker_first`, by the periods the way takes, else 0 for all;
    /// then the cheapest first and the lower site id on a tie. The buyer itself is never one.
    ways: BTreeMap<Product, Vec<(u32, Currency, SiteId)>>,
    /// By maker's product, its stock less the units asked of it and not sent. It may be under zero.
    spare: BTreeMap<Product, i128>,
}

impl Makers {
    /// Read the ways, the stocks and the standing orders. Where the soonest maker comes first, a way in `shut`, which
    /// a rule holds at nothing (ADR392 A3), is no way for a buyer that has another. A buyer whose policy says
    /// `others_only_while_shut` has its own maker alone while the way to it is open.
    ///
    /// # Errors
    /// `OrderInvariant` for an order sent beyond what was ordered; `Arithmetic` on overflow.
    pub(crate) fn read(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        content: &ProductiveEquipment,
        offers: &BTreeMap<Product, Currency>,
        shut: &BTreeSet<Way>,
    ) -> Result<Self> {
        let goods: BTreeSet<(GoodId, UnitId)> = content
            .definitions
            .iter()
            .map(|row| (row.equipment_good_id, row.equipment_unit_id))
            .collect();
        let soonest_first = catalog
            .market_clearing
            .as_ref()
            .is_some_and(|policy| policy.equipment_soonest_maker_first);
        let mut ways = BTreeMap::<Product, Vec<(u32, Currency, SiteId)>>::new();
        let mut behind_shut = BTreeMap::<Product, Vec<(u32, Currency, SiteId)>>::new();
        for way in &catalog.supplier_routes {
            if !goods.contains(&(way.good_id, way.unit_id))
                || way.supplier_site_id == way.buyer_site_id
            {
                continue;
            }
            let Some(price) = offers.get(&(way.supplier_site_id, way.good_id, way.unit_id)) else {
                continue;
            };
            let mut periods = 0_u32;
            if soonest_first && way.transport_kind != SupplierTransport::Local {
                for stage in catalog.route_stages(way.route_id) {
                    periods += u32::from(stage.travel_periods);
                }
            }
            let key = (
                way.buyer_site_id,
                way.supplier_site_id,
                way.good_id,
                way.unit_id,
            );
            let kept = if soonest_first && shut.contains(&key) {
                &mut behind_shut
            } else {
                &mut ways
            };
            kept.entry((way.buyer_site_id, way.good_id, way.unit_id))
                .or_default()
                .push((periods, *price, way.supplier_site_id));
        }
        for (want, makers) in behind_shut {
            ways.entry(want).or_insert(makers);
        }
        keep_to_own(content, &mut ways);
        for makers in ways.values_mut() {
            makers.sort_unstable();
        }
        let mut spare = BTreeMap::<Product, i128>::new();
        for row in &state.inventory {
            if goods.contains(&(row.good_id, row.unit_id)) {
                add(
                    &mut spare,
                    (row.site_id, row.good_id, row.unit_id),
                    i128::from(row.quantity),
                )?;
            }
        }
        for order in &state.orders {
            if goods.contains(&(order.good_id, order.unit_id)) {
                let unsent = order
                    .ordered
                    .checked_sub(order.shipped)
                    .ok_or(MaterialCircuitError::OrderInvariant)?;
                add(
                    &mut spare,
                    (order.supplier_site_id, order.good_id, order.unit_id),
                    -i128::from(unsent),
                )?;
            }
        }
        Ok(Self { ways, spare })
    }

    /// The maker a buyer's order goes to and the price it posts, with what `reckon` answered at that price.
    /// `reckon` gives the units the buyer orders at a price, with whatever else the caller keeps of the
    /// reckoning. The makers whose ways take the same periods are read together, the soonest first. Of them the
    /// cheapest whose spare stock covers the units gets the order; where none covers them, the one with the most
    /// spare stock, the cheaper then the lower site id on a tie. A new order goes no further: the soonest makers
    /// are asked whatever they hold, so that they make it. Where it is asked `again`, because a maker did not send
    /// the last whole, and none of the soonest has any, the buyer turns to the next; where no maker has any, the one
    /// with the least asked of it beyond its stock gets it. What a maker cannot send is withdrawn and asked again at
    /// the next close.
    ///
    /// # Errors
    /// `EquipmentInvariant` for a buyer with no maker to choose; the refusals of `reckon`.
    pub(crate) fn choose<T>(
        &self,
        want: Product,
        again: bool,
        mut reckon: impl FnMut(Currency) -> Result<(u64, T)>,
    ) -> Result<(SiteId, Currency, T)> {
        let makers = self
            .ways
            .get(&want)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let mut most: Option<(i128, SiteId, Currency)> = None;
        for group in makers.chunk_by(|one, next| one.0 == next.0) {
            for &(_, price, maker) in group {
                let spare = self
                    .spare
                    .get(&(maker, want.1, want.2))
                    .copied()
                    .unwrap_or(0);
                let (units, kept) = reckon(price)?;
                if spare >= i128::from(units) {
                    return Ok((maker, price, kept));
                }
                if most.is_none_or(|(best, _, _)| spare > best) {
                    most = Some((spare, maker, price));
                }
            }
            if !again || most.is_some_and(|(best, _, _)| best > 0) {
                break;
            }
        }
        let (_, maker, price) = most.ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let (_, kept) = reckon(price)?;
        Ok((maker, price, kept))
    }

    /// The price posted to a buyer's want by the first maker it turns to; none where it has no maker.
    pub(crate) fn first_price(&self, want: Product) -> Option<Currency> {
        self.ways.get(&want)?.first().map(|&(_, price, _)| price)
    }

    /// Units asked of a maker in this pass come off its spare stock.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn take(&mut self, maker: Product, units: u64) -> Result<()> {
        add(&mut self.spare, maker, -i128::from(units))
    }
}

/// A buyer whose policy says `others_only_while_shut` keeps its own maker alone where the way to it is among those it
/// may use (ADR466 R4).
fn keep_to_own(
    content: &ProductiveEquipment,
    usable: &mut BTreeMap<Product, Vec<(u32, Currency, SiteId)>>,
) {
    let sites: BTreeMap<ProcessId, SiteId> = content
        .bindings
        .iter()
        .map(|row| (row.process_id, row.site_id))
        .collect();
    let own: BTreeMap<SiteId, SiteId> = content
        .investment_policies
        .iter()
        .filter(|policy| policy.others_only_while_shut)
        .filter_map(|policy| Some((*sites.get(&policy.process_id)?, policy.supplier_site_id)))
        .collect();
    for ((buyer, _, _), makers) in usable {
        let Some(own) = own.get(buyer) else {
            continue;
        };
        if makers.iter().any(|row| row.2 == *own) {
            makers.retain(|row| row.2 == *own);
        }
    }
}

fn add(map: &mut BTreeMap<Product, i128>, key: Product, value: i128) -> Result<()> {
    let sum = map.entry(key).or_default();
    *sum = sum
        .checked_add(value)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Makers, Product};
    use crate::{GoodId, MaterialCircuitError, SiteId, UnitId};
    use babylon_kernel::currency::Currency;
    use std::collections::BTreeMap;

    fn site(byte: u8) -> SiteId {
        SiteId::from_bytes([byte; 32])
    }

    fn product(byte: u8) -> Product {
        (
            site(byte),
            GoodId::from_bytes([1; 32]),
            UnitId::from_bytes([1; 32]),
        )
    }

    fn price(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    /// A buyer at site 1 with ways to the makers given as `(site, price, spare)`.
    fn makers(rows: &[(u8, i128, i128)]) -> Makers {
        makers_of(rows, None)
    }

    /// The same, where the way to the maker at `near`, if any, takes no period and every other one.
    fn makers_of(rows: &[(u8, i128, i128)], near: Option<u8>) -> Makers {
        let mut ways: Vec<(u32, Currency, SiteId)> = rows
            .iter()
            .map(|&(byte, micros, _)| {
                let periods = u32::from(near.is_some_and(|near| near != byte));
                (periods, price(micros), site(byte))
            })
            .collect();
        ways.sort_unstable();
        Makers {
            ways: BTreeMap::from([(product(1), ways)]),
            spare: rows
                .iter()
                .map(|&(byte, _, spare)| (product(byte), spare))
                .collect(),
        }
    }

    /// A buyer that orders two units at any price.
    const TWO_UNITS: fn(Currency) -> Result<(u64, ()), MaterialCircuitError> = |_| Ok((2, ()));

    #[test]
    fn the_cheapest_maker_that_covers_the_order_gets_it() {
        let chosen = makers(&[(2, 30, 5), (3, 20, 1), (4, 25, 2)])
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((chosen.0, chosen.1), (site(4), price(25)));
    }

    #[test]
    fn the_lower_site_gets_it_at_one_price() {
        let chosen = makers(&[(3, 20, 2), (2, 20, 2)])
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!(chosen.0, site(2));
    }

    #[test]
    fn where_none_covers_it_the_shortest_queue_gets_it() {
        let chosen = makers(&[(2, 20, -4), (3, 30, -1), (4, 25, -1)])
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((chosen.0, chosen.1), (site(4), price(25)));
    }

    #[test]
    fn the_soonest_maker_that_covers_the_order_gets_it_though_dearer() {
        let own = makers_of(&[(2, 30, 2), (3, 20, 5)], Some(2));
        let chosen = own
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((chosen.0, chosen.1), (site(2), price(30)));
        assert_eq!(own.first_price(product(1)), Some(price(30)));
    }

    #[test]
    fn a_soonest_maker_with_any_stock_is_asked_before_a_later_one_that_covers_the_order() {
        let mut makers = makers_of(&[(2, 30, 1), (3, 25, 5), (4, 20, 2)], Some(2));
        let first = makers
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((first.0, first.1), (site(2), price(30)));
        // The next buyer finds its stock spoken for, and turns to the cheapest of the others that covers it.
        makers.take(product(2), 2).expect("the units are taken");
        let next = makers
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((next.0, next.1), (site(4), price(20)));
    }

    #[test]
    fn a_new_order_goes_to_the_soonest_maker_whatever_it_holds() {
        let makers = makers_of(&[(2, 30, 0), (3, 20, 5)], Some(2));
        let new = makers
            .choose(product(1), false, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((new.0, new.1), (site(2), price(30)));
        // What it did not send is asked of the next, which has stock.
        let again = makers
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((again.0, again.1), (site(3), price(20)));
    }

    #[test]
    fn where_no_maker_near_or_far_has_stock_the_shortest_queue_gets_it() {
        let chosen = makers_of(&[(2, 10, -3), (3, 25, 0), (4, 20, -1)], Some(2))
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!((chosen.0, chosen.1), (site(3), price(25)));
    }

    #[test]
    fn the_units_are_reckoned_at_each_makers_price() {
        // Sixty buys three at 20 and two at 30: the cheaper maker cannot cover three, the dearer covers two.
        let chosen = makers(&[(2, 20, 2), (3, 30, 2)])
            .choose(product(1), true, |at| {
                let units = u64::try_from(60 / at.micro_units()).expect("a small number");
                Ok((units, units))
            })
            .expect("a maker is chosen");
        assert_eq!(chosen, (site(3), price(30), 2));
    }

    #[test]
    fn units_taken_come_off_the_spare_stock() {
        let mut makers = makers(&[(2, 20, 2), (3, 30, 2)]);
        makers.take(product(2), 2).expect("the units are taken");
        let chosen = makers
            .choose(product(1), true, TWO_UNITS)
            .expect("a maker is chosen");
        assert_eq!(chosen.0, site(3));
    }

    #[test]
    fn a_buyer_with_no_way_is_refused() {
        let chosen = makers(&[(2, 20, 2)]).choose(product(9), true, TWO_UNITS);
        assert_eq!(chosen.err(), Some(MaterialCircuitError::EquipmentInvariant));
    }
}
