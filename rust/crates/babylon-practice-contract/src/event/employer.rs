//! What an employer's act writes (ADR420 R1), by which a reader tells one act from another.

/// An employer that gave way to a strike (PF7), before the workplace.
pub const EMPLOYER_GAVE_WAY: &str = "pay-fight/GaveWay";
/// An employer that refused what a strike asks (PF7), before the workplace, what stoppages there
/// cost it within the year and a year of what is asked.
pub const EMPLOYER_REFUSED: &str = "pay-fight/Refused";
/// An employer that raised pay by a step because it could not fill its hours (PF4).
pub const EMPLOYER_RAISED_PAY: &str = "business/raised-pay";
/// An employer that left nobody employed at a workplace where people were, before the persons let go.
pub const EMPLOYER_CLOSED_WORKPLACE: &str = "business/closed-workplace";
/// An employer that put in the money to open a closed workplace again (ADR314).
pub const EMPLOYER_REOPENED_WORKPLACE: &str = "business/reopened-workplace";
/// An employer that ordered machines for a workplace, before the machines ordered (ADR314 A19).
pub const EMPLOYER_BOUGHT_MACHINES: &str = "business/bought-machines";
/// An employer that chose machines that need fewer hours for the same work (PER-388).
pub const EMPLOYER_MECHANIZED: &str = "business/mechanized";
