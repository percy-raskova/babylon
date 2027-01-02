//! What the rules of ADR314 did at one close.

use super::standing::StopHold;
use crate::BillReceipt;
use crate::MoneyUseReceipt;
use crate::PublicDebtReceipt;
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

use crate::{
    AccountId, FinalDemandPrincipalId, GoodId, OrderId, ProcessId, SiteId, StaffingMemberId,
    StaffingPoolId, UnitId,
};

/// What the rules of ADR314 did at one close, in the order they acted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdjustmentReceipt {
    /// What a workplace may ask of people for the next period, and what set the cut (A6, the bound on hiring).
    HiringBound(HiringBoundReceipt),
    /// Persons moved from one workplace's people looking for work to another that needed hands (A14).
    PlaceMove(PlaceMoveReceipt),
    /// What the stop rule decided of one workplace at the close (A17).
    Stop(StopReceipt),
    /// A workplace that employed nobody and offered nothing held a price at this close (A17, A19).
    RestingPrice(RestingPriceReceipt),
    /// A resting price under one unit's cost was raised to it (A19).
    RestingPriceToCost(RestingPriceToCostReceipt),
    /// The restart's test of one stopped workplace, and its money when it passed (A17, A19, ADR318 L1).
    Restart(RestartReceipt),
    /// What an owner has beyond one period of its own need: the money a restart may use.
    OwnerSpare(OwnerSpareReceipt),
    /// What a goods seller offered and sold at its markets, and the plan it made for the price it posted (A1).
    GoodsOffer(GoodsOfferReceipt),
    /// A maker paid back the advance of units of an equipment order that were withdrawn or lost (PER-379).
    AdvanceReturn(AdvanceReturnReceipt),
    /// A buyer funded units of an equipment order paid at delivery, and what of them the maker sent (PER-379).
    DeliveryPayment(DeliveryPaymentReceipt),
    /// What the restocking pass decided of one row beyond its stored figures: the target and the most a
    /// purchase buys as it sized them, and what the row asked of its maker for the buyer's other makers.
    RestockSizing(RestockSizingReceipt),
    /// What happened to the bill of one maker and one buyer: drawn at restocking, returned for goods not sent,
    /// cancelled against a bill the other way, paid, made overdue or written off at the open (PER-393).
    Bill(BillReceipt),
    /// What happened to one holder's claim on a public account at the opening: bonds sold, interest paid or
    /// overdue, principal repaid, interest charged (ADR362).
    PublicDebt(PublicDebtReceipt),
    /// What a business did with the money one of its processes could take, and the yearly profit rates it weighed
    /// (ADR463).
    MoneyUse(MoneyUseReceipt),
    /// The adults of one household account who were taken to jail, and those who came home (ADR493).
    Jail(JailReceipt),
    /// What a workplace's batches of the period were made without: an input whose lack stops half or none of the
    /// work (`InputStop`).
    WentWithout(WentWithoutReceipt),
}

/// The adults of one household account who were taken to jail at one close, and those who came home from jail or
/// prison. They are the difference `from_jail` of the account's `HouseholdLifecycleReceipt` of the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JailReceipt {
    /// The period that closed.
    pub period: u64,
    /// The household account.
    pub principal_id: FinalDemandPrincipalId,
    pub taken: u64,
    /// Those of the taken who were looking for work, and those in no work at all, who were held already and counted
    /// where they were held (ADR493 J8). The others were at work.
    pub looking: u64,
    pub idle: u64,
    pub home: u64,
}

/// The units of one good or service that a process's batches needed and didn't have. The batches were made all the
/// same, so the period used `quantity_per_batch` times its batches less these units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WentWithoutReceipt {
    /// The period that closed.
    pub period: u64,
    /// The process that worked.
    pub process_id: ProcessId,
    /// Its workplace.
    pub site_id: SiteId,
    /// The good it lacked.
    pub good_id: GoodId,
    /// The good's unit.
    pub unit_id: UnitId,
    /// The units it lacked, more than zero.
    pub units: u64,
}

/// Units by process, workplace and good.
pub type GoneWithout = BTreeMap<(ProcessId, SiteId, GoodId, UnitId), u64>;

/// The units each process's batches were made without in one period: whoever works out what a recipe used takes them
/// off. `None` where two rows name one good of one process.
#[must_use]
pub fn gone_without(adjustments: &[AdjustmentReceipt]) -> Option<GoneWithout> {
    let mut without = GoneWithout::new();
    for row in adjustments {
        if let AdjustmentReceipt::WentWithout(row) = row {
            let key = (row.process_id, row.site_id, row.good_id, row.unit_id);
            if without.insert(key, row.units).is_some() {
                return None;
            }
        }
    }
    Some(without)
}

/// What one restocking row's decision used in place of its stored policy at one close. Written only where the
/// pass sized the row to the labour employed (`inputs_follow_labour`) to a figure other than the stored one, or
/// the row asked its maker for what the buyer's other makers did not sell (`restock_moves_to_other_makers`).
/// The procurement receipt of `order_id` holds `target_stock` as its target, and what it asked is no more than
/// `maximum_purchase` and `moved_ask` together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestockSizingReceipt {
    /// The period that closed.
    pub period: u64,
    /// The row's procurement order of the period.
    pub order_id: OrderId,
    /// The row's target stock as the pass read it.
    pub target_stock: u64,
    /// The most one purchase of the row buys as the pass read it.
    pub maximum_purchase: u64,
    /// What the row asked of its maker in the pass that moves unmet restocking, added to what it asked.
    pub moved_ask: u64,
}

/// The money one buyer put behind one equipment order paid at delivery at one close. Before the makers
/// send, the buyer reserves `funded_units` at `unit_price` under the order's own principal; after they have
/// sent, the money of the units not sent returns to it, so the principal keeps `sent_units`. The price of a
/// unit is the maker's price less `advance_per_unit`, which the buyer paid when it ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryPaymentReceipt {
    /// The period that closed.
    pub period: u64,
    /// The equipment order.
    pub order_id: OrderId,
    /// The maker, which is paid.
    pub maker_site_id: SiteId,
    /// The buyer, which pays.
    pub buyer_site_id: SiteId,
    /// The units the buyer's cash paid for before the makers sent.
    pub funded_units: u64,
    /// The units of those the maker sent: the rest were refunded.
    pub sent_units: u64,
    /// What the buyer reserved for one unit: the maker's price less the advance.
    pub unit_price: Currency,
    /// The advance of one unit, paid at the order; nothing where the order had none.
    pub advance_per_unit: Currency,
}

/// The advance a maker paid back at one close on the units of one equipment order that were withdrawn from
/// it or lost on the way. The money moved through the principal `equipment_advance_return_order_id` gives
/// the order and the period: reserved from the maker's cash and settled to the buyer, the units at the
/// advance of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvanceReturnReceipt {
    /// The period that closed.
    pub period: u64,
    /// The equipment order.
    pub order_id: OrderId,
    /// The maker, which paid.
    pub maker_site_id: SiteId,
    /// The buyer, which was paid.
    pub buyer_site_id: SiteId,
    /// The units whose advance came back.
    pub units: u64,
    /// The advance of one unit.
    pub advance_per_unit: Currency,
}

/// What one goods seller offered and sold of a product at its goods markets in the period that closed, when a
/// catalog that asks for the step down quotes goods before plans. A seller with no goods market has no receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoodsOfferReceipt {
    /// The period that closed.
    pub period: u64,
    /// The seller.
    pub site_id: SiteId,
    /// Its product.
    pub good_id: GoodId,
    /// The product's unit.
    pub unit_id: UnitId,
    /// What its goods markets offered to new buyers.
    pub offered: u64,
    /// What they sold.
    pub sold: u64,
    /// What its production policy keeps as a buffer; goods beyond it that were not sold are unsold.
    pub kept: u64,
    /// What its buyers could pay for at the price it posted for the next period, beyond what they could pay
    /// for at the old one; 0 unless the price stepped down. The seller's plan adds it.
    pub planned_gain: u64,
}

/// A resting price raised to the cost of one unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestingPriceToCostReceipt {
    /// The period that closed.
    pub period: u64,
    /// The seller.
    pub site_id: SiteId,
    /// The good whose price was raised.
    pub good_id: GoodId,
    /// The unit it is priced in.
    pub unit_id: UnitId,
    /// The price that stood.
    pub old: Currency,
    /// The price now: one unit's cost, rounded up to the micro-unit.
    pub raised: Currency,
}

/// What the restart's test made of a workplace that employed nobody, and what owners who put in wages made of a
/// workplace without cash: the bench writes 0 to 4 in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartTest {
    /// Not tested: it works, or it has not been quiet long enough.
    NotTested,
    /// Tested and not restarted: what the buyers it turned away would pay does not cover one batch, the
    /// inputs of a batch cannot be had, or the restart would put in nothing.
    Failed,
    /// It passed, and its owner has not the spare money.
    NoBuyer,
    /// Its owner put money in.
    Restarted,
    /// Not tested by the restart: it held under one dollar, held the stocked inputs of a batch and turned buyers
    /// away, so its owner was asked for the wages its inputs on hand can use (`owners_put_in_wages`). `money` is
    /// what the owner put in: 0 when its spare did not cover the wages.
    WithoutCash,
}

/// The restart's test of one workplace at one close. A workplace that was not tested has no receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartReceipt {
    /// The period that closed.
    pub period: u64,
    /// The workplace.
    pub site_id: SiteId,
    /// What the test made of it.
    pub test: RestartTest,
    /// Whether it passed on its sales and failed because the inputs of one batch could not be had.
    pub inputs_short: bool,
    /// The owner whose money it was tested against; `None` when it did not pass.
    pub owner: Option<AccountId>,
    /// The money the owner put in; 0 unless restarted or put in for wages.
    pub money: Currency,
    /// The cost of one batch; for a workplace without cash, the wages of one batch.
    pub batch_cost: Currency,
    /// The units its buyers could pay for at its price and were not sold.
    pub turned: u64,
}

/// One owner's money beyond one period of its own need, at a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerSpareReceipt {
    /// The period that closed.
    pub period: u64,
    /// The owner.
    pub owner: AccountId,
    /// Its cash less one period of the goods and services it requires, at posted prices.
    pub spare: Currency,
}

/// One price held at a close because its seller employed nobody and offered nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestingPriceReceipt {
    /// The period that closed: the one in which the seller employed nobody and offered nothing.
    pub period: u64,
    /// The seller.
    pub site_id: SiteId,
    /// Its product.
    pub good_id: GoodId,
    /// The product's unit.
    pub unit_id: UnitId,
    /// The posted price, which stays.
    pub price: Currency,
}

/// One workplace's test of the stop rule at one close: whether it could not pay, whether it is held back after
/// it, and how many persons it may employ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopReceipt {
    /// The period that closed: the one whose attendance was tested.
    pub period: u64,
    /// The workplace.
    pub site_id: SiteId,
    /// Whether some of its people's hours were not paid this period.
    pub could_not_pay: bool,
    /// Whether it is held back after this close.
    pub hold: StopHold,
    /// The most persons it may employ after this close; `None` when not limited.
    pub limit: Option<u64>,
}

/// Persons of one household who left the people looking for work at one workplace of their place and were
/// taken on at another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceMoveReceipt {
    /// The period whose staffing moved them.
    pub period: u64,
    /// The pool that took them on.
    pub host_pool: StaffingPoolId,
    /// The host's member of their household.
    pub host_member: StaffingMemberId,
    /// The pool they left.
    pub from_pool: StaffingPoolId,
    /// The member of their household they left.
    pub from_member: StaffingMemberId,
    /// Their household.
    pub household_id: FinalDemandPrincipalId,
    /// How many persons.
    pub persons: u64,
    /// `None`: no record of layoffs covered them. `Some(age)`: from the cohort laid off `age` periods before.
    pub covered_age: Option<u8>,
}

/// One workplace's bound on hiring at one close: the hours its plan asked of people for the next period and the
/// hours it can work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiringBoundReceipt {
    /// The period whose hours the bound cuts: the one that opens after the close.
    pub period: u64,
    /// The workplace.
    pub site_id: SiteId,
    /// Its labor unit.
    pub unit_id: UnitId,
    /// The hours asked before the bound: batches' labor, handling and other work.
    pub asked_hours: u64,
    /// The hours it can work: what was asked less what the bound cut.
    pub bound_hours: u64,
    /// What set the cut; `None` where nothing was cut.
    pub limit: HiringLimit,
}

/// What set a cut: the bench writes 0 to 4 in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiringLimit {
    /// The request is within every limit.
    None,
    /// The batches its capacity can run.
    Capacity,
    /// The batches its inputs can feed, or what there is to handle.
    Inputs,
    /// The hours and inputs its money can pay for.
    Money,
    /// The hours asked were not a whole number of batches, or another rule's limit cut them.
    Other,
}
