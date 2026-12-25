//! Which industries that work on raw materials sit in this county, and how many people work in each.
//!
//! One card over the packaged county industries (the land and raw materials design, step 1): the jobs bureau's
//! 2024 count. It is the county as the bureau found it, not the committed period, and it says so. A count the
//! bureau withholds is called an estimate where a published total bounds it and is left out where none does.

use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::county_industries::{self, CountyIndustry, IndustryJobs};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str =
    "Which mines, mills and plants sit in this county, and how many people work in each?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("county-industries");

/// The honest line for a county with none of them.
const NONE: &str =
    "The Bureau of Labor Statistics counted no mine, mill, plant or power station here in 2024.";

/// What the figures are and are not.
const SOURCE: &str =
    "The Bureau of Labor Statistics counted these in 2024, and a company's office \
    can count as a mine or a plant. They don't change as you play.";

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
    match county_industries::county_industries() {
        Ok(table) => outcome(table.county(county)),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

fn outcome(industries: &[CountyIndustry]) -> CardOutcome {
    if industries.is_empty() {
        CardOutcome::Missing(NONE.to_owned())
    } else {
        CardOutcome::Rows(compose(industries))
    }
}

/// Pure composition: where the figures come from, then a line an industry.
fn compose(industries: &[CountyIndustry]) -> Vec<Vec<DossierSegment>> {
    let source = vec![access::segment(SOURCE.to_owned(), DossierTone::BoneDim)];
    std::iter::once(source)
        .chain(industries.iter().map(|industry| {
            vec![
                access::segment(format!("{}: ", industry.label), DossierTone::Bone),
                access::segment(counts(industry), DossierTone::BoneDim),
            ]
        }))
        .collect()
}

fn counts(industry: &CountyIndustry) -> String {
    let noun = |count: u64, one: &str, many: &str| {
        let name = if count == 1 { one } else { many };
        format!("{} {name}", human_numbers::grouped(u128::from(count)))
    };
    let workplaces = noun(industry.workplaces, "workplace", "workplaces");
    match industry.jobs {
        IndustryJobs::Published(jobs) => {
            format!("{workplaces}, {}", noun(jobs, "person", "people"))
        }
        IndustryJobs::Placed(jobs) => format!(
            "{workplaces}, about {} (an estimate)",
            noun(jobs, "person", "people")
        ),
        IndustryJobs::Withheld => format!("{workplaces}. The bureau withholds how many people"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn industry(label: &str, workplaces: u64, jobs: IndustryJobs) -> CountyIndustry {
        CountyIndustry {
            label: label.to_owned(),
            workplaces,
            jobs,
        }
    }

    #[test]
    fn a_line_says_whose_count_it_is() {
        let rows = compose(&[
            industry("Car and truck plants", 28, IndustryJobs::Published(25_938)),
            industry("Aluminum works", 1, IndustryJobs::Placed(182)),
            industry("Power stations", 20, IndustryJobs::Withheld),
        ]);
        let lines: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|part| part.text.as_str()).collect())
            .collect();
        assert_eq!(
            lines,
            [
                SOURCE,
                "Car and truck plants: 28 workplaces, 25,938 people",
                "Aluminum works: 1 workplace, about 182 people (an estimate)",
                "Power stations: 20 workplaces. The bureau withholds how many people",
            ]
        );
    }

    #[test]
    fn a_county_with_none_says_so() {
        assert_eq!(outcome(&[]), CardOutcome::Missing(NONE.to_owned()));
    }
}
