//! A world asks for the fight at its opening: the accounts it opens, and the step of pay of each workplace.

use crate::doubled::opening;
use crate::doubled::world::{Scale, World};
use crate::fight::organization::Line;
use crate::ids::{self, OrganizationSlot};
use crate::{Household, Workplace, WorldError};
use babylon_kernel::currency::Currency;
use babylon_material_circuit as engine;
use babylon_material_circuit::OrganizationAccountId;

/// Whether a world asks for the fight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fight {
    /// It does not: every byte of the world is as before the fight.
    Absent,
    /// It does, with the organizations it opens.
    Asked(FightOpening),
}

/// What a world that asks opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FightOpening {
    /// The organizations asked for, in slot order.
    pub organizations: Vec<OrganizationOpening>,
    /// How the employers answer.
    pub employers: Employers,
}

/// How the employers of a world that asks answer what their people would ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Employers {
    /// PF7: each employer by its own count over the last year (the game's rule; `scene_with_fight()`).
    ByTheirCount,
    /// Designed, a labelled figure of the bench and never of the scene: what the people of a workplace would ask
    /// is offered at once, with no stoppage. It measures what rises that follow needs do; it is no rule of the
    /// game.
    OfferAtOnce,
}

/// One organization a world opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrganizationOpening {
    /// Whose line.
    pub line: Line,
    /// The cash its account opens with.
    pub fund: Currency,
    /// The households that belong to it.
    pub members: Vec<Household>,
}

/// Designed (PF18, call 28): accounts kept for founding, a ceiling of the build.
pub const FOUNDING_ACCOUNTS_PER_WORKPLACE: usize = 2;

/// Designed (A15, call 38): a step of pay at the small figures, millionths of a dollar ($1 an hour).
pub const PAY_STEP_MICRO: i128 = 1_000_000;

/// Designed (call 38): at the national figures a step is 250 basis points of the workplace's opening wage; the
/// engine's pay fight owns the figure and the step (`babylon_material_circuit::national_pay_step`).
pub use babylon_material_circuit::NATIONAL_PAY_STEP_BPS;

impl World {
    /// This world, asking for the fight with `opening`.
    #[must_use]
    pub fn with_fight(self, opening: FightOpening) -> Self {
        Self {
            fight: Fight::Asked(opening),
            ..self
        }
    }
}

/// The step of pay at a workplace: $1 small; 250 bps of its opening wage (`doubled::opening::wage`), rounded
/// down to the micro-unit, national ($0.25 at $10, $0.275 at the clinic's $11 under P4).
#[must_use]
pub fn pay_step(world: &World, workplace: Workplace) -> Currency {
    match world.scale {
        Scale::Small => Currency::from_micro_units(PAY_STEP_MICRO),
        Scale::National => {
            let wage = opening::wage(world, workplace);
            engine::national_pay_step(wage).unwrap_or_else(|_| {
                Currency::from_micro_units(wage.micro_units() / 10_000 * NATIONAL_PAY_STEP_BPS)
            })
        }
    }
}

/// The organization accounts a world opens, asked ones first in their order, then the kept ones, each with its
/// opening cash (a kept account opens with none). Empty for `Fight::Absent`.
///
/// # Errors
/// `WorldError::TooManyOrganizations` past the slots of `OrganizationSlot::new`.
pub(crate) fn organization_accounts(
    world: &World,
) -> Result<Vec<(OrganizationAccountId, Currency)>, WorldError> {
    let Fight::Asked(asked) = &world.fight else {
        return Ok(Vec::new());
    };
    let kept = FOUNDING_ACCOUNTS_PER_WORKPLACE * Workplace::ALL.len();
    let funds = asked
        .organizations
        .iter()
        .map(|organization| organization.fund)
        .chain((0..kept).map(|_| Currency::from_micro_units(0)));
    funds
        .enumerate()
        .map(|(index, cash)| {
            let slot = OrganizationSlot::new(index)?;
            Ok((ids::organization_account(slot), cash))
        })
        .collect()
}
