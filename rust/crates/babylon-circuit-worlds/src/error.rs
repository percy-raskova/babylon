//! What a small world's builder refuses with.

use babylon_material_circuit::{MaterialCircuitError, StaffingError};
use std::error::Error;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// A refusal while a small world is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    /// A constructor of the engine refused.
    Engine(MaterialCircuitError),
    /// A staffing constructor of the engine refused.
    Staffing(StaffingError),
    /// The location text did not parse.
    Location(String),
    /// A checked sum or product overflowed.
    Arithmetic,
    /// A push this world cannot take: the fund's taxes in the plain world.
    PushNotInThisWorld,
    /// The fund's taxes struck in one place: there is one fund.
    PushOnOnePlace,
    /// A world asked for the pay fight without people who look for work in their place.
    FightNeedsSeekers,
    /// A world asked for more organization accounts than it can name.
    TooManyOrganizations,
}

impl Display for WorldError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Engine(error) => write!(f, "the engine refused the world: {error:?}"),
            Self::Staffing(error) => write!(f, "{error}"),
            Self::Location(text) => write!(f, "the place {text:?} is not a location"),
            Self::Arithmetic => write!(f, "a sum or product in the world's opening overflowed"),
            Self::PushNotInThisWorld => {
                write!(f, "this world has no fund to take the fund's taxes down")
            }
            Self::PushOnOnePlace => {
                write!(f, "there is one fund: its taxes are lowered in both places")
            }
            Self::FightNeedsSeekers => write!(
                f,
                "the pay fight needs people who look for work in their place: open the world with the seekers"
            ),
            Self::TooManyOrganizations => {
                write!(f, "a world keeps at most 88 organization accounts")
            }
        }
    }
}

impl Error for WorldError {}

impl From<MaterialCircuitError> for WorldError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::Engine(error)
    }
}

impl From<StaffingError> for WorldError {
    fn from(error: StaffingError) -> Self {
        Self::Staffing(error)
    }
}
