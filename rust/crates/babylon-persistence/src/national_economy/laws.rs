//! A read-only register of the laws each jurisdiction owns, mirrored from the captured
//! financial institutions. Nothing in the game reads it, so no state, hash, rule or receipt
//! depends on it.

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, FinancialInstitutions, PublicAccountId, PublicProgramKey,
    PublicProgramTerms, PublicSpendingRule, TaxBasis,
};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// A government that owns laws: the nation, a state, a place, or a location outside the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Jurisdiction {
    /// The national government.
    Nation,
    /// A state or DC, by its two-byte Census prefix (DC is `11`).
    State([u8; 2]),
    /// A place of the economy: today one domestic county.
    Place(CountyGeoid),
    /// Abroad or a US dependency; outside the jurisdiction tree.
    Outside(EconomicLocation),
}

/// The tier of a jurisdiction inside the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JurisdictionLevel {
    /// The national tier.
    Nation,
    /// The state tier.
    State,
    /// The local tier.
    Place,
}

impl Jurisdiction {
    /// The tier of this jurisdiction, or `None` for one outside the tree.
    #[must_use]
    pub const fn level(self) -> Option<JurisdictionLevel> {
        match self {
            Self::Nation => Some(JurisdictionLevel::Nation),
            Self::State(_) => Some(JurisdictionLevel::State),
            Self::Place(_) => Some(JurisdictionLevel::Place),
            Self::Outside(_) => None,
        }
    }

    /// The jurisdiction of whatever stands at a location: a domestic county is a place, and a
    /// location abroad or in a dependency is outside the tree.
    #[must_use]
    pub const fn located(location: EconomicLocation) -> Self {
        match location {
            EconomicLocation::County(county) => Self::Place(county.geoid()),
            EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_) => {
                Self::Outside(location)
            }
        }
    }

    /// The jurisdiction directly above this one: a place's state, a state's nation. The nation
    /// and a jurisdiction outside the tree have none.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Place(county) => Some(Self::State(county.state_fips())),
            Self::State(_) => Some(Self::Nation),
            Self::Nation | Self::Outside(_) => None,
        }
    }
}

/// One tax rate a jurisdiction levies, with the number of payers it applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaxRateLaw {
    /// The jurisdiction of the recipient account.
    pub jurisdiction: Jurisdiction,
    /// The public account the tax is paid to.
    pub recipient: PublicAccountId,
    /// What the tax is levied on.
    pub basis: TaxBasis,
    /// The rate, in basis points.
    pub rate_bps: u16,
    /// The number of tax rows with this recipient, basis and rate.
    pub payers: u64,
}

/// One named program a jurisdiction pays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramLaw {
    /// The jurisdiction of the paying account.
    pub jurisdiction: Jurisdiction,
    /// The public account that pays the program.
    pub payer: PublicAccountId,
    /// The program's name.
    pub key: PublicProgramKey,
    /// The program's funding rank.
    pub rank: u32,
    /// What the program pays.
    pub terms: PublicProgramTerms,
    /// The household principals the program pays, in the program's own order.
    pub recipients: Vec<FinalDemandPrincipalId>,
}

/// How one jurisdiction's public account spends its budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BudgetLaw {
    /// The jurisdiction of the account.
    pub jurisdiction: Jurisdiction,
    /// The public account the budget governs.
    pub account: PublicAccountId,
    /// How the budget is spent.
    pub rule: PublicSpendingRule,
    /// The most the account spends in a period under a capped rule.
    pub period_cap: Currency,
    /// The cash the account keeps back.
    pub cash_floor: Currency,
}

/// The jurisdiction tree and the laws each jurisdiction owns, each list sorted and free of
/// duplicates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LawRegister {
    /// Every jurisdiction a law names, with its ancestors.
    pub jurisdictions: Vec<Jurisdiction>,
    /// Tax rates, sorted by their fields' order.
    pub tax_rates: Vec<TaxRateLaw>,
    /// Programs, sorted by jurisdiction, payer and key.
    pub programs: Vec<ProgramLaw>,
    /// Budgets, sorted by their fields' order.
    pub budgets: Vec<BudgetLaw>,
}

/// Why the register cannot be built.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LawRegisterError {
    /// A law names a public account that is neither national nor given a location.
    UnlocatedPublicAccount(PublicAccountId),
    /// A public account is given two different locations.
    ConflictingLocation(PublicAccountId),
    /// A payer count does not fit in `u64`.
    CountOverflow,
}

impl Display for LawRegisterError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "law register refused: {self:?}")
    }
}

impl Error for LawRegisterError {}

/// Mirror the laws of the captured institutions. `national` is the nation's own account; every
/// other public account is placed by its institution location.
///
/// # Errors
/// `UnlocatedPublicAccount` for a public account a law names that has no location,
/// `ConflictingLocation` for a public account with two different locations, and
/// `CountOverflow` if a payer count overflows.
pub fn law_register(
    institutions: &FinancialInstitutions,
    national: PublicAccountId,
) -> Result<LawRegister, LawRegisterError> {
    let locations = public_locations(institutions)?;
    let place = |account: PublicAccountId| -> Result<Jurisdiction, LawRegisterError> {
        if account == national {
            return Ok(Jurisdiction::Nation);
        }
        locations
            .get(&account)
            .map(|location| Jurisdiction::located(*location))
            .ok_or(LawRegisterError::UnlocatedPublicAccount(account))
    };

    let mut payer_counts: BTreeMap<(Jurisdiction, PublicAccountId, TaxBasis, u16), u64> =
        BTreeMap::new();
    for row in &institutions.taxes {
        let jurisdiction = place(row.public_recipient)?;
        let count = payer_counts
            .entry((jurisdiction, row.public_recipient, row.basis, row.rate_bps))
            .or_insert(0);
        *count = count
            .checked_add(1)
            .ok_or(LawRegisterError::CountOverflow)?;
    }
    let tax_rates: Vec<TaxRateLaw> = payer_counts
        .into_iter()
        .map(
            |((jurisdiction, recipient, basis, rate_bps), payers)| TaxRateLaw {
                jurisdiction,
                recipient,
                basis,
                rate_bps,
                payers,
            },
        )
        .collect();

    let mut programs = Vec::with_capacity(institutions.programs.len());
    for program in &institutions.programs {
        programs.push(ProgramLaw {
            jurisdiction: place(program.payer)?,
            payer: program.payer,
            key: program.key.clone(),
            rank: program.rank,
            terms: program.terms,
            recipients: program.recipients.clone(),
        });
    }
    programs.sort_by(|left, right| {
        (left.jurisdiction, left.payer, &left.key).cmp(&(
            right.jurisdiction,
            right.payer,
            &right.key,
        ))
    });

    let mut budgets = Vec::with_capacity(institutions.public_budgets.len());
    for budget in &institutions.public_budgets {
        budgets.push(BudgetLaw {
            jurisdiction: place(budget.public_account)?,
            account: budget.public_account,
            rule: budget.rule,
            period_cap: budget.period_cap,
            cash_floor: budget.cash_floor,
        });
    }
    budgets.sort_unstable();

    let named = tax_rates
        .iter()
        .map(|law| law.jurisdiction)
        .chain(programs.iter().map(|law| law.jurisdiction))
        .chain(budgets.iter().map(|law| law.jurisdiction));
    let mut jurisdictions = BTreeSet::new();
    for jurisdiction in named {
        let mut next = Some(jurisdiction);
        while let Some(current) = next {
            jurisdictions.insert(current);
            next = current.parent();
        }
    }

    Ok(LawRegister {
        jurisdictions: jurisdictions.into_iter().collect(),
        tax_rates,
        programs,
        budgets,
    })
}

/// The location of each public account, refusing an account given two different ones.
fn public_locations(
    institutions: &FinancialInstitutions,
) -> Result<BTreeMap<PublicAccountId, EconomicLocation>, LawRegisterError> {
    let mut locations = BTreeMap::new();
    for row in &institutions.locations {
        let AccountId::Public(account) = row.account else {
            continue;
        };
        if let Some(previous) = locations.insert(account, row.location) {
            if previous != row.location {
                return Err(LawRegisterError::ConflictingLocation(account));
            }
        }
    }
    Ok(locations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::economic_location::ForeignCounterpart;
    use babylon_material_circuit::{
        InstitutionLocation, PublicBudget, PublicProgram, SiteId, TaxPolicy,
    };

    fn county(text: &str) -> CountyGeoid {
        CountyGeoid::try_from(text).expect("the fixture county is five digits")
    }

    fn located(account: PublicAccountId, location: EconomicLocation) -> InstitutionLocation {
        InstitutionLocation {
            account: AccountId::Public(account),
            location,
        }
    }

    fn domestic(text: &str) -> EconomicLocation {
        EconomicLocation::domestic_county(county(text)).expect("the fixture county is domestic")
    }

    fn tax(payer: u8, recipient: PublicAccountId, rate_bps: u16) -> TaxPolicy {
        TaxPolicy {
            payer: AccountId::Site(SiteId::from_bytes([payer; 32])),
            public_recipient: recipient,
            basis: TaxBasis::WageIncome,
            rate_bps,
            cash_floor: Currency::from_micro_units(0),
        }
    }

    fn budget(account: PublicAccountId, cap: i128) -> PublicBudget {
        PublicBudget {
            public_account: account,
            period_cap: Currency::from_micro_units(cap),
            cash_floor: Currency::from_micro_units(0),
            rule: PublicSpendingRule::CappedInOrder,
        }
    }

    fn program(key: &str, payer: PublicAccountId) -> PublicProgram {
        PublicProgram {
            key: PublicProgramKey::new(key).expect("the fixture key is well formed"),
            payer,
            rank: 1,
            terms: PublicProgramTerms::PerPerson {
                amount_per_person: Currency::from_micro_units(5),
            },
            recipients: vec![FinalDemandPrincipalId::from_bytes([9; 32])],
            own_amounts: vec![],
        }
    }

    const NATIONAL: PublicAccountId = PublicAccountId::from_bytes([1; 32]);
    const WAYNE: PublicAccountId = PublicAccountId::from_bytes([2; 32]);
    const COOK: PublicAccountId = PublicAccountId::from_bytes([3; 32]);
    const ABROAD: PublicAccountId = PublicAccountId::from_bytes([4; 32]);

    /// Accounts at Wayne (26163) and Cook (17031), the national account (which also carries a
    /// county location, as the fund does), and one foreign account.
    fn institutions() -> FinancialInstitutions {
        let mut institutions = FinancialInstitutions::empty();
        institutions.locations = vec![
            located(COOK, domestic("17031")),
            located(NATIONAL, domestic("11001")),
            located(WAYNE, domestic("26163")),
            located(
                ABROAD,
                EconomicLocation::Foreign(ForeignCounterpart::Canada),
            ),
        ];
        institutions.taxes = vec![
            tax(10, WAYNE, 240),
            tax(11, NATIONAL, 1_500),
            tax(12, WAYNE, 240),
            tax(13, WAYNE, 100),
            tax(14, NATIONAL, 1_500),
            tax(15, COOK, 300),
            tax(16, WAYNE, 240),
        ];
        institutions.public_budgets =
            vec![budget(WAYNE, 70), budget(ABROAD, 10), budget(NATIONAL, 900)];
        institutions.programs = vec![
            program("relief", COOK),
            program("aid", NATIONAL),
            program("child", NATIONAL),
        ];
        institutions
    }

    #[test]
    fn levels_and_parents_form_the_tree() {
        let place = Jurisdiction::Place(county("26163"));
        let michigan = Jurisdiction::State(*b"26");
        let outside = Jurisdiction::Outside(EconomicLocation::Foreign(ForeignCounterpart::Canada));
        assert_eq!(
            place.level(),
            Some(JurisdictionLevel::Place),
            "a county is a place"
        );
        assert_eq!(
            michigan.level(),
            Some(JurisdictionLevel::State),
            "a prefix is a state"
        );
        assert_eq!(
            Jurisdiction::Nation.level(),
            Some(JurisdictionLevel::Nation)
        );
        assert_eq!(outside.level(), None, "abroad is outside the tree");
        assert_eq!(place.parent(), Some(michigan), "a place sits in its state");
        assert_eq!(
            michigan.parent(),
            Some(Jurisdiction::Nation),
            "a state sits in the nation"
        );
        assert_eq!(
            Jurisdiction::Nation.parent(),
            None,
            "the nation is the root"
        );
        assert_eq!(outside.parent(), None, "abroad has no parent");
        assert_eq!(
            Jurisdiction::Place(county("11001")).parent(),
            Some(Jurisdiction::State(*b"11")),
            "DC's county sits in DC"
        );
    }

    #[test]
    fn jurisdictions_are_every_named_one_with_ancestors() {
        let register = law_register(&institutions(), NATIONAL).expect("every account is located");
        assert_eq!(
            register.jurisdictions,
            vec![
                Jurisdiction::Nation,
                Jurisdiction::State(*b"17"),
                Jurisdiction::State(*b"26"),
                Jurisdiction::Place(county("17031")),
                Jurisdiction::Place(county("26163")),
                Jurisdiction::Outside(EconomicLocation::Foreign(ForeignCounterpart::Canada)),
            ],
            "the national account is the nation by identity, not by its DC location"
        );
    }

    #[test]
    fn tax_rows_group_by_rate_and_count_payers() {
        let register = law_register(&institutions(), NATIONAL).expect("every account is located");
        let wayne = Jurisdiction::Place(county("26163"));
        let law = |jurisdiction, recipient, rate_bps, payers| TaxRateLaw {
            jurisdiction,
            recipient,
            basis: TaxBasis::WageIncome,
            rate_bps,
            payers,
        };
        assert_eq!(
            register.tax_rates,
            vec![
                law(Jurisdiction::Nation, NATIONAL, 1_500, 2),
                law(Jurisdiction::Place(county("17031")), COOK, 300, 1),
                law(wayne, WAYNE, 100, 1),
                law(wayne, WAYNE, 240, 3),
            ],
            "one row for each jurisdiction, recipient, basis and rate"
        );
    }

    #[test]
    fn budgets_and_programs_are_placed_and_sorted() {
        let register = law_register(&institutions(), NATIONAL).expect("every account is located");
        let jurisdictions: Vec<_> = register.budgets.iter().map(|b| b.jurisdiction).collect();
        assert_eq!(
            jurisdictions,
            vec![
                Jurisdiction::Nation,
                Jurisdiction::Place(county("26163")),
                Jurisdiction::Outside(EconomicLocation::Foreign(ForeignCounterpart::Canada)),
            ],
            "budgets sort by jurisdiction first"
        );
        assert_eq!(register.budgets[0].account, NATIONAL);
        assert_eq!(
            register.budgets[0].period_cap,
            Currency::from_micro_units(900)
        );
        let programs: Vec<_> = register
            .programs
            .iter()
            .map(|p| (p.jurisdiction, p.payer, p.key.as_str()))
            .collect();
        assert_eq!(
            programs,
            vec![
                (Jurisdiction::Nation, NATIONAL, "aid"),
                (Jurisdiction::Nation, NATIONAL, "child"),
                (Jurisdiction::Place(county("17031")), COOK, "relief"),
            ],
            "programs sort by jurisdiction, payer and key"
        );
        assert_eq!(
            register.programs[2].recipients,
            vec![FinalDemandPrincipalId::from_bytes([9; 32])]
        );
    }

    #[test]
    fn an_unlocated_public_account_is_refused() {
        let unlocated = PublicAccountId::from_bytes([7; 32]);
        let mut institutions = institutions();
        institutions.taxes.push(tax(20, unlocated, 50));
        assert_eq!(
            law_register(&institutions, NATIONAL),
            Err(LawRegisterError::UnlocatedPublicAccount(unlocated)),
            "a tax recipient with no location cannot be placed"
        );
    }

    #[test]
    fn two_locations_for_one_account_are_refused() {
        let mut institutions = institutions();
        institutions
            .locations
            .push(located(WAYNE, domestic("17031")));
        assert_eq!(
            law_register(&institutions, NATIONAL),
            Err(LawRegisterError::ConflictingLocation(WAYNE)),
            "an account cannot sit in two places"
        );
    }
}
