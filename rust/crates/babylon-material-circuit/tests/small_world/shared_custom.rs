//! A place with two clinics: each account's care is shared between them (C1), and what one cannot serve moves
//! to the other (C6). The design's proofs 2 and 3, played through the engine's own periods.

use super::support::{self, World, CARE, CLINIC};
use babylon_material_circuit::{AccountId, MaterialCircuitTransition, MoneyLocation};
use std::collections::BTreeMap;

/// The second clinic's site index.
const SECOND: usize = 4;

/// What one clinic did for one account in one period, summed over its orders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Dealt {
    requested: u64,
    performed: u64,
    /// What the account paid the clinic, in micro-dollars.
    paid: i128,
}

/// A closed period read for the care of the place: what each clinic did for each account, what each account
/// left unmet, and the plans each clinic left for the next period.
#[derive(Debug, Default)]
struct Care {
    dealt: BTreeMap<(usize, u8), Dealt>,
    unmet: BTreeMap<u8, u64>,
    plans: [u64; 2],
    /// Each clinic's posted price this period, in micro-dollars.
    prices: [i128; 2],
    /// The unit prices each clinic's care orders were paid at.
    paid_at: BTreeMap<usize, Vec<i128>>,
    /// The batches each clinic ran this period, and the units of its output that expired.
    ran: [u64; 2],
    expired: [u64; 2],
    /// What each account was credited in cash this period, an upper bound on what it gained before a market.
    credited: BTreeMap<u8, i128>,
}

impl Care {
    fn read(closed: &MaterialCircuitTransition) -> Self {
        let mut care = Self::default();
        for row in &closed.service_performance {
            let AccountId::Household(principal) = row.buyer else {
                continue;
            };
            if row.good_id != support::good_of(CARE) {
                continue;
            }
            let at = (
                support::site_name(row.provider_site_id),
                principal.as_bytes()[0],
            );
            let dealt = care.dealt.entry(at).or_default();
            dealt.requested += row.requested_quantity;
            dealt.performed += row.performed_quantity;
            dealt.paid += row.unit_price.micro_units() * i128::from(row.performed_quantity);
            if row.performed_quantity > 0 {
                let prices = care.paid_at.entry(at.0).or_default();
                if !prices.contains(&row.unit_price.micro_units()) {
                    prices.push(row.unit_price.micro_units());
                }
            }
        }
        for row in &closed.household_services {
            if row.good_id == support::good_of(CARE) {
                *care
                    .unmet
                    .entry(row.principal_id.as_bytes()[0])
                    .or_default() += row.unmet_quantity;
            }
        }
        for transfer in &closed.money_transfers {
            if let MoneyLocation::Cash(AccountId::Household(principal)) = transfer.credit.location {
                if transfer.credit.delta.micro_units() > 0 {
                    *care.credited.entry(principal.as_bytes()[0]).or_default() +=
                        transfer.credit.delta.micro_units();
                }
            }
        }
        for row in &closed.service_markets {
            match support::site_name(row.site_id) {
                CLINIC => care.prices[0] = row.old_price.micro_units(),
                SECOND => care.prices[1] = row.old_price.micro_units(),
                _ => {}
            }
        }
        for row in &closed.production {
            match support::site_name(row.site_id) {
                CLINIC => care.ran[0] = row.produced_batches,
                SECOND => care.ran[1] = row.produced_batches,
                _ => {}
            }
        }
        for row in &closed.service_outputs {
            match support::site_name(row.site_id) {
                CLINIC => care.expired[0] = row.expired_quantity,
                SECOND => care.expired[1] = row.expired_quantity,
                _ => {}
            }
        }
        let recurring = support::economy(&closed.state)
            .recurring
            .as_ref()
            .expect("the world is recurring");
        for row in &recurring.production {
            match support::site_name(row.site_id) {
                CLINIC => care.plans[0] = row.planned_batches,
                SECOND => care.plans[1] = row.planned_batches,
                _ => {}
            }
        }
        care
    }

    fn at(&self, clinic: usize) -> Dealt {
        self.dealt
            .iter()
            .filter(|((site, _), _)| *site == clinic)
            .fold(Dealt::default(), |sum, (_, row)| Dealt {
                requested: sum.requested + row.requested,
                performed: sum.performed + row.performed,
                paid: sum.paid + row.paid,
            })
    }

    /// What each account paid the clinic, by account.
    fn paid_by_account(&self, clinic: usize) -> BTreeMap<u8, i128> {
        self.dealt
            .iter()
            .filter(|((site, _), _)| *site == clinic)
            .map(|((_, account), row)| (*account, row.paid))
            .collect()
    }

    fn unmet_total(&self) -> u64 {
        self.unmet.values().sum()
    }
}

fn play(world: &World, employed: impl Fn(u64) -> Vec<u64>) -> Vec<Care> {
    let mut periods = Vec::new();
    support::run_staffed_sites(world, Some(&employed), &mut |_, closed| {
        periods.push(Care::read(closed));
    });
    periods
}

/// Proof 2. Clinic 2's people are 0 from period 3.
#[test]
fn a_seller_that_shuts_hands_its_custom_on() {
    let world = World::two_clinics().for_periods(5);
    let periods = play(&world, |p| vec![15, 5, 5, 5, if p >= 2 { 0 } else { 5 }]);
    let need = 40;
    let snapshots =
        support::run_driven_sites(&world, |p| vec![15, 5, 5, 5, if p >= 2 { 0 } else { 5 }]);
    for (index, care) in periods.iter().enumerate() {
        let period = index + 1;
        assert_eq!(snapshots[index].unmet[CARE], care.unmet_total());
        if period < 3 {
            assert_eq!(
                (care.at(CLINIC).requested, care.at(SECOND).requested),
                (24, 16)
            );
            continue;
        }
        // Clinic 1 is asked every account's whole need and clinic 2 nothing.
        assert_eq!(care.at(SECOND).requested, 0, "period {period}");
        assert_eq!(care.at(CLINIC).requested, need, "period {period}");
        // Literals of the three periods (plans, performed units, unmet units), as the engine gives them.
        let (plans, performed, unmet) = match period {
            3 => ([39, 0], 24, 16),
            4 => ([40, 0], 32, 8),
            _ => ([40, 0], 39, 1),
        };
        assert_eq!(care.plans, plans, "period {period} plans");
        assert_eq!(
            care.at(CLINIC).performed,
            performed,
            "period {period} performed"
        );
        assert_eq!(care.unmet_total(), unmet, "period {period} unmet");
        // Clinic 1's reach (its people's forty hours) covers the whole need, so what it serves is its plan
        // alone, and nothing goes unmet for want of a seller.
        assert_eq!(
            care.unmet_total(),
            need - care.at(CLINIC).performed,
            "period {period}"
        );
    }
}

/// Proof 3. One clinic plans half of what it is asked; the other's plan stands above its own asks by what the
/// first cannot serve. Run with the short clinic first and last.
#[test]
fn a_short_seller_takes_only_its_share() {
    let short_first = play(
        &World::two_clinics()
            .with_clinic_plans((12, 28))
            .for_periods(2),
        |_| vec![15, 5, 5, 5, 5],
    );
    let short_last = play(
        &World::two_clinics()
            .with_clinic_plans((32, 8))
            .for_periods(2),
        |_| vec![15, 5, 5, 5, 5],
    );
    for (name, care) in [
        ("short first", &short_first[0]),
        ("short last", &short_last[0]),
    ] {
        println!(
            "{name}: asked ({}, {}) performed ({}, {}) paid ({}, {}) plans {:?} unmet {:?}",
            care.at(CLINIC).requested,
            care.at(SECOND).requested,
            care.at(CLINIC).performed,
            care.at(SECOND).performed,
            care.at(CLINIC).paid,
            care.at(SECOND).paid,
            care.plans,
            care.unmet
        );
    }
    // The short clinic serves its half, the other serves the rest in the same period: nothing goes unmet.
    let first = &short_first[0];
    assert_eq!(first.at(CLINIC).performed, 12);
    assert_eq!(first.at(SECOND).performed, 28);
    assert_eq!(first.unmet_total(), 0, "the other clinic had the room");
    let last = &short_last[0];
    assert_eq!(last.at(SECOND).performed, 8);
    assert_eq!(last.at(CLINIC).performed, 32);
    assert_eq!(last.unmet_total(), 0, "the other clinic had the room");
    // No account's outcome differs with the short clinic first or last.
    assert_eq!(first.unmet, last.unmet);
    // The posted prices are the same at both clinics, so the asks of an account split six to four (C5): the
    // short clinic is paid at most its purse share of the account's cash, and the units carried to the other
    // clinic are paid at that clinic's own posted price.
    for (name, care, short) in [("first", first, CLINIC), ("last", last, SECOND)] {
        assert_eq!(
            care.prices[0], care.prices[1],
            "{name}: equal posted prices"
        );
        let (share, other) = if short == CLINIC { (6, 4) } else { (4, 6) };
        for (account, paid) in care.paid_by_account(short) {
            // The most an account could hold at the product's first market: the opening cash (1,500 dollars,
            // the owner's 800) and every credit of the period.
            let opening = if account == 20 { 800 } else { 1_500 };
            let cash = support::dollars(opening).micro_units()
                + care.credited.get(&account).copied().unwrap_or(0);
            assert!(
                paid <= cash * share / (share + other),
                "{name}: account {account} paid the short clinic {paid}"
            );
        }
        let room = if short == CLINIC { SECOND } else { CLINIC };
        let price = care.prices[usize::from(room == SECOND)];
        assert_eq!(
            care.paid_at[&room],
            vec![price],
            "{name}: carried at the posted price"
        );
    }
}

/// The design's third failure condition for services: the order of the clinics' ids does not decide. The
/// first case's world and its mirror, the two ids swapping their shares and their plans.
#[test]
fn the_order_of_clinic_ids_does_not_decide() {
    let plain = play(
        &World::two_clinics()
            .with_clinic_plans((12, 28))
            .for_periods(1),
        |_| vec![15, 5, 5, 5, 5],
    );
    let mut mirror = World::two_clinics()
        .with_clinic_plans((28, 12))
        .for_periods(1);
    mirror.second_clinic.as_mut().expect("two clinics").shares = (4, 6);
    let mirrored = play(&mirror, |_| vec![15, 5, 5, 5, 5]);
    let (plain, mirrored) = (&plain[0], &mirrored[0]);
    println!("plain {plain:?}\nmirror {mirrored:?}");
    // By role: the heavy short clinic (clinic 1, then clinic 2 in the mirror) and the light clinic with room.
    // What each clinic was asked and performed, in all, is the same; so is what the accounts leave unmet and the
    // price at the clinic with room. What each account was dealt, and the price the short clinic's market
    // rose to, are NOT: clinic 1's staff (account 13) consume and are paid for the hours its plan calls in, so
    // that account holds less when the short clinic is clinic 1. See the hand-off.
    for (a, b) in [(CLINIC, SECOND), (SECOND, CLINIC)] {
        assert_eq!(plain.at(a).requested, mirrored.at(b).requested);
        assert_eq!(plain.at(a).performed, mirrored.at(b).performed);
        assert_eq!(plain.paid_at[&a].len(), 1);
        assert_eq!(mirrored.paid_at[&b].len(), 1);
    }
    assert_eq!(plain.paid_at[&SECOND], mirrored.paid_at[&CLINIC]);
    assert_eq!(plain.at(SECOND).paid, mirrored.at(CLINIC).paid);
    assert_eq!(plain.unmet, mirrored.unmet);
}

/// Decision 2: a clinic with room runs only the batches the units it is asked need.
#[test]
fn a_clinic_with_room_runs_only_what_it_is_asked() {
    let periods = play(
        &World::two_clinics()
            .with_clinic_plans((24, 28))
            .for_periods(1),
        |_| vec![15, 5, 5, 5, 5],
    );
    let care = &periods[0];
    println!(
        "performed ({}, {}) ran {:?} expired {:?} plans {:?}",
        care.at(CLINIC).performed,
        care.at(SECOND).performed,
        care.ran,
        care.expired,
        care.plans
    );
    assert_eq!(care.at(SECOND).performed, 16);
    // The one unit unmet is the owner's account (20), which spends its cash at the earlier markets: no seller
    // was short, and each clinic served what it was asked.
    assert_eq!(care.unmet_total(), care.unmet[&20]);
    assert_eq!(
        care.at(CLINIC).performed,
        care.at(CLINIC).requested - care.unmet[&20]
    );
    assert_eq!(care.ran[1], 16, "one unit a batch: only what was asked");
    assert_eq!(care.expired[1], 0);
}
