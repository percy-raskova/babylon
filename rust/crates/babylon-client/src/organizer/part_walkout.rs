//! Every word Where to strike has for a walkout of only some of the people paid at a workplace. The forecast can't
//! know what such a period costs the employer, so it counts it both ways: as what a full stoppage costs, and as
//! nothing (ADR349 R5, premise 3). A change to that rule changes the words here and nowhere else.

use super::strike_sites;
use babylon_practice_contract::OrganizerStrikeAskForecast;

/// The counts of the most and of the least, as the figures head them.
pub(super) const MOST: &str = "if a part stoppage makes no profit";
pub(super) const LEAST: &str = "if a part stoppage makes the usual profit";

/// The end of the forecast's third premise.
pub(super) const PREMISE: &str = "A period with only some hours withheld is struck too, and what it costs the employer is not known: the forecast counts it both ways, as what a full stoppage costs and as nothing.";

/// The rule in the box over "How a strike wins".
pub(super) const RULE: &str = "When only some of the people there stop, the forecast can't know what it costs the employer. It shows the least and the most.";

/// What the board's sentence says of the best place, where the two counts part.
pub(super) const UNSURE: &str = "The forecast can't say whether a strike there would win.";

/// The verdict above a workplace's figures, where no ask wins by both counts and one wins by either.
pub(super) const VERDICT: &str =
    "No ask is sure to win here now. One may, by how a part stoppage goes.";

/// Whether the call wins, and at the close of which period, by both counts.
pub(super) fn outcome(ask: &OrganizerStrikeAskForecast) -> String {
    let after = strike_sites::periods;
    match (ask.wins_after, ask.wins_after_full_only) {
        (None, None) => "LOSES".into(),
        (Some(first), Some(last)) if first == last => format!("WINS after {}", after(first)),
        (Some(first), Some(last)) => format!(
            "WINS after {} {MOST}, after {} if it makes the usual profit",
            after(first),
            after(last)
        ),
        (Some(first), None) => format!(
            "WINS after {} {MOST}; LOSES if it makes the usual profit",
            after(first)
        ),
        (None, Some(last)) => format!(
            "LOSES {MOST}; WINS after {} if it makes the usual profit",
            after(last)
        ),
    }
}
