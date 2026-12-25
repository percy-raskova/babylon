//! What this county's land is used for: the parts of the whole that are built up, farmed, wooded or wet.
//!
//! One card over the packaged land cover table (the land and raw materials design, step 1): the Geological Survey's
//! map of 2024. It is the county as the satellites found it, not the committed period, and it says so. A county the
//! map doesn't show says that nobody publishes the figure.

use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::county_land::{self, LandUse};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What is this county's land used for?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("county-land");

/// The honest line for a county the map doesn't show.
const NONE: &str =
    "The Geological Survey's yearly map covers the lower 48 states, so there is no figure for this county.";

/// What the figures are and are not.
const SOURCE: &str =
    "Counted from the Geological Survey's satellite map of 2024, square by square. It doesn't change \
    as you play.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::County],
    question: QUESTION,
    render,
};

fn render(request: &CardRequest) -> CardOutcome {
    let Ok(county) = CountyGeoid::try_from(request.subject.id()) else {
        return CardOutcome::Refused("This page names no county.".to_owned());
    };
    match county_land::county_land() {
        Ok(table) => outcome(table.county(county)),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

fn outcome(uses: Option<Vec<(LandUse, u16)>>) -> CardOutcome {
    uses.map_or_else(
        || CardOutcome::Missing(NONE.to_owned()),
        |uses| CardOutcome::Rows(compose(&uses)),
    )
}

const fn label(land_use: LandUse) -> &'static str {
    match land_use {
        LandUse::BuiltUp => "Homes, workplaces, roads and yards",
        LandUse::Crops => "Crops",
        LandUse::PastureAndHay => "Pasture and hay",
        LandUse::Forest => "Forest",
        LandUse::GrassAndBrush => "Grass and brush",
        LandUse::Wetland => "Wetland",
        LandUse::Water => "Lakes and rivers",
        LandUse::Bare => "Bare rock, sand and pits",
    }
}

/// Pure composition: where the figures come from, then a line a use.
fn compose(uses: &[(LandUse, u16)]) -> Vec<Vec<DossierSegment>> {
    let source = vec![access::segment(SOURCE.to_owned(), DossierTone::BoneDim)];
    std::iter::once(source)
        .chain(uses.iter().map(|(land_use, part)| {
            vec![
                access::segment(format!("{}: ", label(*land_use)), DossierTone::Bone),
                access::segment(share(*part), DossierTone::BoneDim),
            ]
        }))
        .collect()
}

/// Tenths of a percent in words. A use the county has never reads as none.
fn share(tenths: u16) -> String {
    if tenths == 0 {
        "under 0.1%".to_owned()
    } else {
        format!("{}.{}%", tenths / 10, tenths % 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_part_of_the_land_it_is() {
        let rows = compose(&[
            (LandUse::BuiltUp, 805),
            (LandUse::Forest, 195),
            (LandUse::Bare, 0),
        ]);
        let lines: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|part| part.text.as_str()).collect())
            .collect();
        assert_eq!(
            lines,
            [
                SOURCE,
                "Homes, workplaces, roads and yards: 80.5%",
                "Forest: 19.5%",
                "Bare rock, sand and pits: under 0.1%",
            ]
        );
    }

    #[test]
    fn a_county_off_the_map_says_there_is_no_figure() {
        assert_eq!(outcome(None), CardOutcome::Missing(NONE.to_owned()));
    }
}
