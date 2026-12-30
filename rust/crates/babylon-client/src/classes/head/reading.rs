//! What the head of the empire shows of one period.

/// What an hour's pay is worth in one country.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::classes) struct Sight {
    pub(in crate::classes) name: String,
    /// The labour an hour's pay stands for at the world's average, in millionths of an hour.
    pub(in crate::classes) micro_hours: u64,
    /// Its people hold it now, so its hours no longer come here and its eye is out of the mouth.
    pub(in crate::classes) free: bool,
}

/// Whose hours a tooth holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::classes) enum ToothKind {
    /// Work at home that no one pays.
    Home,
    /// Work paid less than its hours.
    Work,
    /// What a country's workplaces got beyond the hours they gave.
    Got,
}

/// One country's hours in one jaw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::classes) struct Tooth {
    pub(in crate::classes) kind: ToothKind,
    pub(in crate::classes) name: String,
    pub(in crate::classes) micro_hours: u64,
}

/// What the plate shows of one period.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::classes) struct Head {
    pub(in crate::classes) here: Sight,
    /// The most an hour here paid past the hour worked, in the campaign's opening. Φ burns by it.
    pub(in crate::classes) brightest: u64,
    /// The share of Φ lost against the best of its last two years, from 0 to 1.
    pub(in crate::classes) lost: f32,
    /// The third world together.
    pub(in crate::classes) third: Sight,
    /// The rest of the first world.
    pub(in crate::classes) crown: Vec<Sight>,
    /// Each country of the third world.
    pub(in crate::classes) grip: Vec<Sight>,
    /// Who gives hours.
    pub(in crate::classes) upper: Vec<Tooth>,
    /// Who takes them.
    pub(in crate::classes) lower: Vec<Tooth>,
}

impl Head {
    /// How brightly Φ burns here, out of `whole`.
    pub(super) fn fire(&self, whole: u64) -> u64 {
        let phi = self.here.micro_hours.saturating_sub(1_000_000);
        phi.saturating_mul(whole)
            .checked_div(self.brightest)
            .unwrap_or(0)
            .min(whole)
    }
}
