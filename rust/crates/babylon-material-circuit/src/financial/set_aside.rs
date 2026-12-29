//! A public program that pays some households out of its account's payroll for a force (ADR484, R1.2 of ADR367): a
//! county's contracts for a few owners, out of what it would have given its police. It makes no money, and the force
//! goes without what the households are paid.
use super::{preference, PublicProgram, PublicProgramReceipt, PublicProgramTerms, Result};
use crate::{FinalDemandPrincipalId, MaterialCircuitError, SiteId};
use babylon_kernel::currency::Currency;
use std::collections::BTreeSet;

/// What a set-aside takes this period, and whom it pays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAsideClaim {
    /// The workplace whose payroll for a force it comes out of.
    pub site: SiteId,
    /// What it takes, above 0: all of the payroll where the account pays less.
    pub asked: Currency,
    /// The household accounts it pays, each once, by the weight of the people it pays there, above 0.
    pub to: Vec<(FinalDemandPrincipalId, u64)>,
}

/// A set-aside with the program it is paid under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SetAside {
    pub program: PublicProgram,
    claim: SetAsideClaim,
}

impl SetAside {
    /// The set-aside of a period, where one is claimed.
    ///
    /// # Errors
    /// `PublicProgramInvariant` for a claim with no such program, or one that breaks its own rules.
    pub(super) fn admit(
        programs: &[PublicProgram],
        claim: Option<&SetAsideClaim>,
    ) -> Result<Option<Self>> {
        let Some(claim) = claim else {
            return Ok(None);
        };
        let mut seen = BTreeSet::new();
        let sound = claim.asked > super::zero()
            && !claim.to.is_empty()
            && claim
                .to
                .iter()
                .all(|(household, weight)| *weight > 0 && seen.insert(*household));
        let program = programs.iter().find(|program| is_set_aside(program));
        match program.filter(|_| sound) {
            Some(program) => Ok(Some(Self {
                program: program.clone(),
                claim: claim.clone(),
            })),
            None => Err(MaterialCircuitError::PublicProgramInvariant),
        }
    }

    /// The workplace it takes from.
    pub(super) const fn site(&self) -> SiteId {
        self.claim.site
    }

    /// What it takes out of a grant of `paid`, and what each household is owed of it.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn take(
        &self,
        period: u64,
        paid: Currency,
    ) -> Result<(Currency, Vec<PublicProgramReceipt>)> {
        let taken = self.claim.asked.min(paid);
        let parts = preference::deal(taken.micro_units(), &self.claim.to)?;
        let owed = self
            .claim
            .to
            .iter()
            .zip(parts)
            .filter(|(_, micros)| *micros > 0)
            .map(|((household, persons), micros)| {
                let due = Currency::from_micro_units(micros);
                PublicProgramReceipt {
                    period,
                    public_account: self.program.payer,
                    program: self.program.key.clone(),
                    recipient: *household,
                    rank: self.program.rank,
                    covered_persons: *persons,
                    due,
                    paid: super::zero(),
                    unfunded: due,
                }
            })
            .collect();
        Ok((taken, owed))
    }
}

pub(super) const fn is_set_aside(program: &PublicProgram) -> bool {
    matches!(program.terms, PublicProgramTerms::SetAside)
}

#[cfg(test)]
mod tests {
    use super::{SetAside, SetAsideClaim};
    use crate::{
        FinalDemandPrincipalId, MaterialCircuitError, PublicAccountId, PublicProgram,
        PublicProgramKey, PublicProgramTerms, SiteId,
    };
    use babylon_kernel::currency::Currency;

    fn household(n: u8) -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([n; 32])
    }

    fn contracts() -> PublicProgram {
        PublicProgram {
            key: PublicProgramKey::new("county_contracts").expect("a key"),
            payer: PublicAccountId::from_bytes([9; 32]),
            rank: 0,
            terms: PublicProgramTerms::SetAside,
            recipients: vec![],
            own_amounts: vec![],
        }
    }

    fn claim(asked: i128, to: &[(u8, u64)]) -> SetAsideClaim {
        SetAsideClaim {
            site: SiteId::from_bytes([7; 32]),
            asked: Currency::from_micro_units(asked),
            to: to
                .iter()
                .map(|&(n, weight)| (household(n), weight))
                .collect(),
        }
    }

    #[test]
    fn it_pays_out_exactly_what_it_takes_and_never_more_than_the_grant() {
        let claim = claim(100, &[(1, 2), (2, 1)]);
        let aside = SetAside::admit(&[contracts()], Some(&claim)).expect("sound");
        let aside = aside.expect("one is claimed");
        for (grant, parts) in [(1_000, vec![67, 33]), (40, vec![27, 13]), (0, vec![])] {
            let (taken, owed) = aside
                .take(4, Currency::from_micro_units(grant))
                .expect("in range");
            let dues: Vec<_> = owed.iter().map(|row| row.due.micro_units()).collect();
            assert_eq!(dues, parts);
            assert_eq!(taken.micro_units(), parts.iter().sum::<i128>());
        }
    }

    #[test]
    fn it_refuses_a_claim_with_no_program_or_nobody_to_pay() {
        let good = claim(100, &[(1, 2)]);
        for (programs, claim) in [
            (vec![], good.clone()),
            (vec![contracts()], claim(0, &[(1, 2)])),
            (vec![contracts()], claim(100, &[])),
            (vec![contracts()], claim(100, &[(1, 0)])),
            (vec![contracts()], claim(100, &[(1, 1), (1, 2)])),
        ] {
            assert_eq!(
                SetAside::admit(&programs, Some(&claim)),
                Err(MaterialCircuitError::PublicProgramInvariant)
            );
        }
        assert_eq!(SetAside::admit(&[contracts()], None), Ok(None));
    }
}
