//! One shape for every force the State fields (ADR347 B.1, PER-411).
//!
//! City PD, the state force (Michigan State Police) and the federal force share
//! what a force is: an actor, a jurisdiction, sourced positions, the QCEW owner
//! of the workplace whose payroll pays them, their paid hours a period at one
//! wage, and the terms of their detention act. [`ForcePayroll`] holds that shared
//! part. City PD keeps [`CityPdConfig`], whose visit, investigator and agency
//! fields apply to no other force, and gives its shared part through
//! [`CityPdConfig::payroll`]. The state and federal settings are recomputed from
//! the captured defines and the opening each time a campaign is admitted, and
//! are never stored. A force's payroll is named, not moved: no money moves until
//! real state budgets exist.

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FormatResult};

use babylon_kernel::economic_identity::QcewOwnership;
use serde::{Deserialize, Serialize};

use crate::{CityPdConfig, DetentionTerms, EventCost, CITY_PD_MAX_COST};
use crate::{DETAIN_KNOWN_ORGANIZERS, DETAIN_KNOWN_ORGANIZER_TAG};
use crate::{DETENTION_LENGTH_DOMAIN, DETENTION_LONGEST_PERIODS};
use crate::{FEDERAL_CHARGES, FEDERAL_CHARGES_TAG, FUSION_CENTER, FUSION_CENTER_TAG};

/// Domain of the state force's detention-length draws (ADR347 C.6).
pub const STATE_FORCE_DETENTION_LENGTH_DOMAIN: &str = "state-force/detention-length";
/// Domain of the federal force's detention-length draws (ADR347 C.6).
pub const FEDERAL_FORCE_DETENTION_LENGTH_DOMAIN: &str = "federal-force/detention-length";
/// The longest federal detention, in periods (ADR347 C.6).
///
/// Calibrated: the Eastern District of Michigan's median pretrial detention,
/// 176 days in the year to 30 September 2025 (US Courts, table H-9A), against a
/// uniform draw of 1 to 12 periods of 28 days, whose median is 182 days. This is
/// the design's recommended answer to its question Q2, which the Director has
/// not ruled; no rule reads it before the detention step (ADR347 F, step 4).
pub const FEDERAL_DETENTION_LONGEST_PERIODS: u64 = 12;

/// The order in which the forces weigh the organization's members at a close: the
/// highest tier first (ADR347 C.4). Each force takes the first documented member no
/// force before it took at that close, so the federal force takes the best-documented
/// member, the state force the next and City PD the one after.
///
/// This is the design's recommended answer to its question Q4, which the Director has
/// not ruled. Under the alternative, every force weighs the same member, and only this
/// order and [`crate::decide_force_detentions`]'s taking would change.
pub const DETENTION_WEIGHING_ORDER: [ForceKind; 3] = [
    ForceKind::Federal,
    ForceKind::StatePolice,
    ForceKind::CityPd,
];

/// Which force: the State's three tiers, from the city up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForceKind {
    /// Detroit's police department, acting for Wayne County.
    CityPd,
    /// The Michigan State Police.
    StatePolice,
    /// The federal force, modelled on the FBI's Detroit field office.
    Federal,
}

impl ForceKind {
    /// The QCEW owner of the workplace whose payroll pays the force.
    #[must_use]
    pub const fn owner(self) -> QcewOwnership {
        match self {
            Self::CityPd => QcewOwnership::LocalGovernment,
            Self::StatePolice => QcewOwnership::StateGovernment,
            Self::Federal => QcewOwnership::FederalGovernment,
        }
    }

    /// The longest detention the force's act draws, in periods: three for City PD
    /// and the state force, whose charges go to the same courts (ADR344 R2), and
    /// [`FEDERAL_DETENTION_LONGEST_PERIODS`] for the federal force.
    #[must_use]
    pub const fn longest_detention_periods(self) -> u64 {
        match self {
            Self::CityPd | Self::StatePolice => DETENTION_LONGEST_PERIODS,
            Self::Federal => FEDERAL_DETENTION_LONGEST_PERIODS,
        }
    }

    /// The domain of the force's detention-length draws, so no two forces share a
    /// stream.
    #[must_use]
    pub const fn length_domain(self) -> &'static str {
        match self {
            Self::CityPd => DETENTION_LENGTH_DOMAIN,
            Self::StatePolice => STATE_FORCE_DETENTION_LENGTH_DOMAIN,
            Self::Federal => FEDERAL_FORCE_DETENTION_LENGTH_DOMAIN,
        }
    }

    /// Whether the organization may pay support to shorten the force's detention.
    /// Federal law sets no financial condition that detains (18 U.S.C. 3142(c)(2)),
    /// so the federal force allows none (the design's recommended answer to Q3).
    #[must_use]
    pub const fn allows_support(self) -> bool {
        match self {
            Self::CityPd | Self::StatePolice => true,
            Self::Federal => false,
        }
    }

    /// Whether the force watches its candidate while any member of the organization still
    /// yields records, rather than only while the candidate does (ADR347 C.5).
    ///
    /// The federal force does: this is its lean toward watching, the design's
    /// recommended answer to its question Q1, which the Director has not ruled. It reads
    /// the same window as City PD's rule and adds no number.
    #[must_use]
    pub const fn watches_the_organization(self) -> bool {
        match self {
            Self::CityPd | Self::StatePolice => false,
            Self::Federal => true,
        }
    }

    /// The byte a force above City PD adds to the digest of a decision it pays for or
    /// makes: 2 for the state force and 3 for the federal force. City PD adds none, so
    /// its digests keep the bytes they had before the other forces (ADR347 E.1).
    #[must_use]
    pub const fn digest_byte(self) -> Option<u8> {
        match self {
            Self::CityPd => None,
            Self::StatePolice => Some(2),
            Self::Federal => Some(3),
        }
    }

    /// The force one tier below: City PD under the state force and the state force under
    /// the federal force; none under City PD. A tier joins the State's tree only once the
    /// tier below it has detained (the Director's ruling of 2026-12-16).
    #[must_use]
    pub const fn tier_below(self) -> Option<Self> {
        match self {
            Self::CityPd => None,
            Self::StatePolice => Some(Self::CityPd),
            Self::Federal => Some(Self::StatePolice),
        }
    }

    /// The State tree node whose tag opens the force's detention act (ADR347 C.1).
    #[must_use]
    pub const fn detention_node(self) -> &'static str {
        match self {
            Self::CityPd => DETAIN_KNOWN_ORGANIZERS,
            Self::StatePolice => FUSION_CENTER,
            Self::Federal => FEDERAL_CHARGES,
        }
    }

    /// The tag that opens the force's detention act.
    #[must_use]
    pub const fn detention_tag(self) -> &'static str {
        match self {
            Self::CityPd => DETAIN_KNOWN_ORGANIZER_TAG,
            Self::StatePolice => FUSION_CENTER_TAG,
            Self::Federal => FEDERAL_CHARGES_TAG,
        }
    }

    /// The first segment of the writes the force's detention outcomes record.
    #[must_use]
    pub const fn write_prefix(self) -> &'static str {
        match self {
            Self::CityPd => "city-pd",
            Self::StatePolice => "state-force",
            Self::Federal => "federal-force",
        }
    }
}

/// The tier a force acts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ForceJurisdiction {
    /// A county, by its five-digit code.
    Place([u8; 5]),
    /// A state, by its two-digit code.
    State([u8; 2]),
    /// The nation.
    Nation,
}

/// The terms of a force's detention act, priced at the force's wage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ForceDetention {
    /// What one detention costs the force: its paid hours, at its hourly wage.
    pub price: EventCost,
    /// What the organization pays for each hour a period the detained member can
    /// give it, to release the member one period early. None where the force
    /// allows no support.
    pub support_hourly_micros: Option<i128>,
}

/// What every force shares: who it is, where it acts, and its paid time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ForcePayroll {
    pub kind: ForceKind,
    /// The actor the force's acts name, derived from its stable actor key.
    pub actor_id: u64,
    pub jurisdiction: ForceJurisdiction,
    /// Sourced positions: Observed for City PD and the state force, Derived for
    /// the federal force.
    pub positions: u64,
    /// Paid hours of one position in a period.
    pub hours_per_position: u64,
    /// The hourly wage of the force's payroll site.
    pub hourly_wage_micros: i128,
    /// Positions × hours per position × wage: named, never moved.
    pub payroll_micros: i128,
    /// The public-administration site whose payroll the force's is.
    pub payroll_site_account_id: [u8; 32],
    /// The detention act's terms, where the campaign's content authors them.
    pub detention: Option<ForceDetention>,
}

/// A malformed force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceError {
    /// A zero actor or payroll site.
    InvalidId,
    /// No position, no hour, or no wage.
    Empty,
    /// The payroll is not positions × hours × wage.
    Payroll,
    /// The detention price is not its hours at the wage, or support is not what
    /// the force allows.
    Detention,
    /// A count or an amount does not fit its type.
    Arithmetic,
}

impl Display for ForceError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "force: {self:?}")
    }
}

impl std::error::Error for ForceError {}

/// The exact payroll of `positions` × `hours_per_position` at `hourly_wage_micros`.
///
/// # Errors
///
/// Returns [`ForceError::Arithmetic`] on overflow.
pub fn force_payroll_micros(
    positions: u64,
    hours_per_position: u64,
    hourly_wage_micros: i128,
) -> Result<i128, ForceError> {
    i128::from(positions)
        .checked_mul(i128::from(hours_per_position))
        .and_then(|hours| hours.checked_mul(hourly_wage_micros))
        .ok_or(ForceError::Arithmetic)
}

impl ForceDetention {
    /// `force_hours` of the force's paid time at `hourly_wage_micros`, with support
    /// where the force allows it: the member's hours of `support_periods` periods at
    /// `local_hourly_wage_micros`, the going wage where the member lives.
    ///
    /// # Errors
    ///
    /// Returns [`ForceError::Detention`] for zero hours, support offered by a force
    /// that allows none or withheld by one that allows it, or a price past the
    /// largest exact money, and [`ForceError::Arithmetic`] on overflow.
    pub fn priced(
        kind: ForceKind,
        force_hours: u64,
        hourly_wage_micros: i128,
        support: Option<(u64, i128)>,
    ) -> Result<Self, ForceError> {
        let money_micros = hourly_wage_micros
            .checked_mul(i128::from(force_hours))
            .ok_or(ForceError::Arithmetic)?;
        let support_hourly_micros = match support {
            Some((periods, local_wage)) => Some(
                local_wage
                    .checked_mul(i128::from(periods))
                    .ok_or(ForceError::Arithmetic)?,
            ),
            None => None,
        };
        let terms = Self {
            price: EventCost {
                hours: force_hours,
                money_micros,
            },
            support_hourly_micros,
        };
        terms.validate(kind, hourly_wage_micros)?;
        Ok(terms)
    }

    fn validate(&self, kind: ForceKind, hourly_wage_micros: i128) -> Result<(), ForceError> {
        let support_ok = match self.support_hourly_micros {
            Some(micros) => kind.allows_support() && (0..=CITY_PD_MAX_COST).contains(&micros),
            None => !kind.allows_support(),
        };
        if self.price.hours == 0
            || !support_ok
            || self.price.money_micros > CITY_PD_MAX_COST
            || i128::from(self.price.hours)
                .checked_mul(hourly_wage_micros)
                .ok_or(ForceError::Arithmetic)?
                != self.price.money_micros
        {
            return Err(ForceError::Detention);
        }
        Ok(())
    }
}

impl ForcePayroll {
    /// Check the force's identity, its paid time and its detention terms.
    ///
    /// # Errors
    ///
    /// Returns the [`ForceError`] of the first field that fails.
    pub fn validate(&self) -> Result<(), ForceError> {
        if self.actor_id == 0 || self.payroll_site_account_id == [0; 32] {
            return Err(ForceError::InvalidId);
        }
        if self.positions == 0 || self.hours_per_position == 0 || self.hourly_wage_micros <= 0 {
            return Err(ForceError::Empty);
        }
        if force_payroll_micros(
            self.positions,
            self.hours_per_position,
            self.hourly_wage_micros,
        )? != self.payroll_micros
        {
            return Err(ForceError::Payroll);
        }
        if let Some(detention) = &self.detention {
            detention.validate(self.kind, self.hourly_wage_micros)?;
        }
        Ok(())
    }

    /// The QCEW owner of the force's payroll site.
    #[must_use]
    pub const fn owner(&self) -> QcewOwnership {
        self.kind.owner()
    }

    /// The longest detention the force's act draws, in periods.
    #[must_use]
    pub const fn longest_detention_periods(&self) -> u64 {
        self.kind.longest_detention_periods()
    }

    /// The domain of the force's detention-length draws.
    #[must_use]
    pub const fn length_domain(&self) -> &'static str {
        self.kind.length_domain()
    }

    /// The force's paid time in one period: its positions' hours, at its payroll.
    ///
    /// # Errors
    ///
    /// Returns [`ForceError::Arithmetic`] when the hours overflow.
    pub fn paid_time(&self) -> Result<EventCost, ForceError> {
        Ok(EventCost {
            hours: self
                .positions
                .checked_mul(self.hours_per_position)
                .ok_or(ForceError::Arithmetic)?,
            money_micros: self.payroll_micros,
        })
    }
}

impl CityPdConfig {
    /// City PD's shared part as a force, with the detention terms its record holds
    /// where the campaign plays the act. Its bytes do not change.
    #[must_use]
    pub fn payroll(&self, detention: Option<&DetentionTerms>) -> ForcePayroll {
        ForcePayroll {
            kind: ForceKind::CityPd,
            actor_id: self.actor_id,
            jurisdiction: ForceJurisdiction::Place(self.county),
            positions: self.payroll_positions,
            hours_per_position: self.payroll_hours_per_position,
            hourly_wage_micros: self.hourly_wage_micros,
            payroll_micros: self.payroll_micros,
            payroll_site_account_id: self.payroll_site_account_id,
            detention: detention.map(|terms| ForceDetention {
                price: terms.price,
                support_hourly_micros: Some(terms.support_hourly_micros),
            }),
        }
    }
}

/// The forces above City PD that a campaign carries to the tick (ADR347 E.2).
///
/// A campaign whose content authors neither table carries neither force, and a
/// State tree node whose force is absent can never be paid for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct StateForces {
    pub state_police: Option<ForcePayroll>,
    pub federal: Option<ForcePayroll>,
}

impl StateForces {
    /// The force of this kind above City PD, if the campaign carries it.
    #[must_use]
    pub const fn get(&self, kind: ForceKind) -> Option<&ForcePayroll> {
        match kind {
            ForceKind::CityPd => None,
            ForceKind::StatePolice => self.state_police.as_ref(),
            ForceKind::Federal => self.federal.as_ref(),
        }
    }

    /// Check each force carried, and that each is the kind its slot names.
    ///
    /// # Errors
    ///
    /// Returns [`ForceError::InvalidId`] for a force in the wrong slot, or the
    /// force's own [`ForceError`].
    pub fn validate(&self) -> Result<(), ForceError> {
        for (kind, force) in [
            (ForceKind::StatePolice, &self.state_police),
            (ForceKind::Federal, &self.federal),
        ] {
            if let Some(force) = force {
                if force.kind != kind {
                    return Err(ForceError::InvalidId);
                }
                force.validate()?;
            }
        }
        Ok(())
    }

    /// Every force's paid time in one period, City PD's from `city_pd` and each
    /// carried force's own, in kind order.
    ///
    /// # Errors
    ///
    /// Returns [`ForceError::Arithmetic`] when a force's hours overflow.
    pub fn paid_time(
        &self,
        city_pd: &ForcePayroll,
    ) -> Result<BTreeMap<ForceKind, EventCost>, ForceError> {
        let mut budgets = BTreeMap::from([(ForceKind::CityPd, city_pd.paid_time()?)]);
        for force in [&self.state_police, &self.federal].into_iter().flatten() {
            budgets.insert(force.kind, force.paid_time()?);
        }
        Ok(budgets)
    }
}
