//! A public program that takes what the other programs owe one people and pays it to another (ADR480, R2 of
//! ADR367). It holds no money of its own: a period owes in all what it would have owed without it.
use super::programs::Due;
use super::{PublicProgram, PublicProgramReceipt, PublicProgramTerms, Result};
use crate::{FinalDemandPrincipalId, MaterialCircuitError};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// What a preference does to one household account this period: the people it takes from, among those the other
/// programs pay for, and the people it pays, by their counts in the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreferenceClaim {
    /// The household account.
    pub household: FinalDemandPrincipalId,
    /// The account's persons, above 0.
    pub persons: u64,
    /// Those of them the other programs pay for, above 0: whoever is out of work where the account's people work.
    pub on_relief: u64,
    /// Those on relief whom the program takes from.
    pub taken_from: u64,
    /// Those of all the account's persons whom the program pays.
    pub paid_to: u64,
    /// Of what the other programs owe the people it takes from, the part it takes, in basis points.
    pub cut_bps: u16,
}

/// What a preference took out of one program's payment to one household account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferenceTaking {
    pub program: super::PublicProgramKey,
    pub household: FinalDemandPrincipalId,
    pub taken: Currency,
}

/// Move part of each due from the people a preference takes from to those it pays, and return what it took from
/// each. The sum of the dues of each payer does not change: a payer whose dues have nobody to go to keeps them
/// as they stand.
///
/// # Errors
/// `PublicProgramInvariant` for claims with no such program, a repeated account or counts that do not add up;
/// `Arithmetic` on overflow.
pub(super) fn redirect(
    period: u64,
    programs: &[PublicProgram],
    claims: &[PreferenceClaim],
    dues: &mut Vec<Due>,
) -> Result<Vec<PreferenceTaking>> {
    let Some(preference) = programs.iter().find(|row| is_preference(row)) else {
        return if claims.is_empty() {
            Ok(Vec::new())
        } else {
            Err(MaterialCircuitError::PublicProgramInvariant)
        };
    };
    let by_household = admitted(claims)?;
    let weights: Vec<(FinalDemandPrincipalId, u64)> = by_household
        .values()
        .filter(|claim| claim.paid_to > 0)
        .map(|claim| (claim.household, claim.paid_to))
        .collect();
    if weights.is_empty() {
        return Ok(Vec::new());
    }
    let mut takings = Vec::new();
    let mut pot = 0_i128;
    for (receipt, due) in dues.iter_mut() {
        if receipt.public_account != preference.payer {
            continue;
        }
        let Some(claim) = by_household.get(&receipt.recipient) else {
            continue;
        };
        let taken = part(due.micro_units(), claim)?;
        if taken == 0 {
            continue;
        }
        pot = pot
            .checked_add(taken)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        *due = Currency::from_micro_units(due.micro_units() - taken);
        (receipt.due, receipt.unfunded) = (*due, *due);
        takings.push(PreferenceTaking {
            program: receipt.program.clone(),
            household: receipt.recipient,
            taken: Currency::from_micro_units(taken),
        });
    }
    for ((household, persons), micros) in weights.iter().zip(deal(pot, &weights)?) {
        if micros > 0 {
            let due = Currency::from_micro_units(micros);
            dues.push((
                PublicProgramReceipt {
                    period,
                    public_account: preference.payer,
                    program: preference.key.clone(),
                    recipient: *household,
                    rank: preference.rank,
                    covered_persons: *persons,
                    due,
                    paid: super::zero(),
                    unfunded: due,
                },
                due,
            ));
        }
    }
    Ok(takings)
}

pub(super) const fn is_preference(program: &PublicProgram) -> bool {
    matches!(program.terms, PublicProgramTerms::Preference)
}

fn admitted(
    claims: &[PreferenceClaim],
) -> Result<BTreeMap<FinalDemandPrincipalId, &PreferenceClaim>> {
    let mut seen = BTreeSet::new();
    let sound = claims.iter().all(|claim| {
        claim.persons > 0
            && claim.cut_bps <= 10_000
            && claim.on_relief > 0
            && claim.taken_from <= claim.on_relief
            && claim.paid_to <= claim.persons
            && seen.insert(claim.household)
    });
    if !sound {
        return Err(MaterialCircuitError::PublicProgramInvariant);
    }
    Ok(claims
        .iter()
        .map(|claim| (claim.household, claim))
        .collect())
}

/// `floor(due x taken_from x cut_bps / (on_relief x 10_000))`.
fn part(due: i128, claim: &PreferenceClaim) -> Result<i128> {
    due.checked_mul(i128::from(claim.taken_from))
        .and_then(|n| n.checked_mul(i128::from(claim.cut_bps)))
        .map(|n| n / (i128::from(claim.on_relief) * 10_000))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The pot over the accounts by their persons, whole micro-units, what rounding leaves going one each to the
/// first accounts.
pub(super) fn deal(pot: i128, weights: &[(FinalDemandPrincipalId, u64)]) -> Result<Vec<i128>> {
    let whole: i128 = weights
        .iter()
        .map(|(_, persons)| i128::from(*persons))
        .sum();
    let mut parts = weights
        .iter()
        .map(|(_, persons)| {
            pot.checked_mul(i128::from(*persons))
                .map(|n| n / whole)
                .ok_or(MaterialCircuitError::Arithmetic)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut left = pot - parts.iter().sum::<i128>();
    for part in &mut parts {
        if left == 0 {
            break;
        }
        *part += 1;
        left -= 1;
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::{redirect, PreferenceClaim};
    use crate::{
        FinalDemandPrincipalId, MaterialCircuitError, PublicAccountId, PublicProgram,
        PublicProgramKey, PublicProgramReceipt, PublicProgramTerms,
    };
    use babylon_kernel::currency::Currency;

    fn household(n: u8) -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([n; 32])
    }

    fn program(key: &str, terms: PublicProgramTerms) -> PublicProgram {
        PublicProgram {
            key: PublicProgramKey::new(key).expect("a key"),
            payer: PublicAccountId::from_bytes([9; 32]),
            rank: 0,
            terms,
            recipients: vec![],
            own_amounts: vec![],
        }
    }

    fn due(key: &str, n: u8, micros: i128) -> (PublicProgramReceipt, Currency) {
        let due = Currency::from_micro_units(micros);
        (
            PublicProgramReceipt {
                period: 4,
                public_account: PublicAccountId::from_bytes([9; 32]),
                program: PublicProgramKey::new(key).expect("a key"),
                recipient: household(n),
                rank: 0,
                covered_persons: 1,
                due,
                paid: Currency::from_micro_units(0),
                unfunded: due,
            },
            due,
        )
    }

    fn claim(n: u8, taken_from: u64, paid_to: u64, cut_bps: u16) -> PreferenceClaim {
        PreferenceClaim {
            household: household(n),
            persons: 10,
            on_relief: 10,
            taken_from,
            paid_to,
            cut_bps,
        }
    }

    fn rows(
        dues: &[(PublicProgramReceipt, Currency)],
    ) -> Vec<(&str, FinalDemandPrincipalId, i128)> {
        dues.iter()
            .map(|(row, due)| {
                assert_eq!((row.due, row.unfunded), (*due, *due));
                (row.program.as_str(), row.recipient, due.micro_units())
            })
            .collect()
    }

    /// ADR480: what one people is owed goes to the other, and no money is added.
    #[test]
    fn a_preference_pays_out_exactly_what_it_takes() {
        let programs = [program("preference", PublicProgramTerms::Preference)];
        let mut dues = vec![
            due("relief", 1, 1_000),
            due("relief", 2, 401),
            due("relief", 3, 50),
        ];
        // Six of ten in the first account are taken from, one of ten in the second, and the third holds neither.
        let claims = [claim(1, 6, 2, 5_000), claim(2, 1, 7, 5_000)];
        let takings = redirect(4, &programs, &claims, &mut dues).expect("the dues are redirected");
        let taken: Vec<_> = takings
            .iter()
            .map(|row| (row.household, row.taken.micro_units()))
            .collect();
        assert_eq!(taken, [(household(1), 300), (household(2), 20)]);
        assert_eq!(
            rows(&dues),
            [
                ("relief", household(1), 700),
                ("relief", household(2), 381),
                ("relief", household(3), 50),
                ("preference", household(1), 72),
                ("preference", household(2), 248),
            ]
        );
        let whole: i128 = dues.iter().map(|(_, due)| due.micro_units()).sum();
        assert_eq!(whole, 1_451, "no money is added");
    }

    /// Four of the account's hundred are out of work, and it takes from three of them: its people's shares of the
    /// account say nothing of who is on relief.
    #[test]
    fn a_preference_takes_by_who_is_on_relief() {
        let programs = [program("preference", PublicProgramTerms::Preference)];
        let mut dues = vec![due("relief", 1, 1_000)];
        let claims = [PreferenceClaim {
            persons: 100,
            on_relief: 4,
            ..claim(1, 3, 60, 10_000)
        }];
        redirect(4, &programs, &claims, &mut dues).expect("the dues are redirected");
        assert_eq!(
            rows(&dues),
            [
                ("relief", household(1), 250),
                ("preference", household(1), 750)
            ]
        );
    }

    #[test]
    fn with_no_cut_or_nobody_to_pay_nothing_moves() {
        let programs = [program("preference", PublicProgramTerms::Preference)];
        for claims in [
            vec![],
            vec![claim(1, 6, 2, 0)],
            vec![claim(1, 6, 0, 10_000)],
        ] {
            let mut dues = vec![due("relief", 1, 1_000)];
            let takings = redirect(4, &programs, &claims, &mut dues).expect("nothing to redirect");
            assert_eq!(takings, []);
            assert_eq!(rows(&dues), [("relief", household(1), 1_000)]);
        }
    }

    #[test]
    fn claims_that_do_not_add_up_are_refused() {
        let preference = program("preference", PublicProgramTerms::Preference);
        for (programs, claims) in [
            (vec![], vec![claim(1, 1, 1, 1)]),
            (vec![preference.clone()], vec![claim(1, 11, 1, 1)]),
            (vec![preference.clone()], vec![claim(1, 1, 11, 1)]),
            (vec![preference.clone()], vec![claim(1, 1, 1, 10_001)]),
            (vec![preference], vec![claim(1, 1, 1, 1), claim(1, 2, 1, 1)]),
        ] {
            assert_eq!(
                redirect(4, &programs, &claims, &mut vec![due("relief", 1, 9)]).err(),
                Some(MaterialCircuitError::PublicProgramInvariant)
            );
        }
    }
}
