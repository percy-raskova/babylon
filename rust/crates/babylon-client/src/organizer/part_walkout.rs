//! Every word Where to strike has for how a call goes, and for a walkout of only some of the people paid at a
//! workplace: it costs the employer what those hours stop (ADR349 R5, premise 3; the Director, 2026-12-24). A change
//! to that rule changes the words here and nowhere else.

use super::strike_sites;
use babylon_practice_contract::OrganizerStrikeAskForecast;

/// The end of the forecast's third premise.
pub(super) const PREMISE: &str = "A period with only some hours withheld is struck too, and it costs the employer the part of that profit and wear that those hours make. The close counts it the same way.";

/// The rule in the box over "How a strike wins".
pub(super) const RULE: &str = "A strike costs the employer what it stops: when only some of the people there walk out, it costs only their part.";

/// Whether the call wins, and at the close of which period.
pub(super) fn outcome(ask: &OrganizerStrikeAskForecast) -> String {
    ask.wins_after.map_or_else(
        || "LOSES".into(),
        |first| format!("WINS after {}", strike_sites::periods(first)),
    )
}
