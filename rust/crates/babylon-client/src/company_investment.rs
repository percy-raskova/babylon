//! Explain which of a company's workplaces may buy machines next and what pays for them, by their rate of profit.
use crate::human_numbers;
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_io::ObservationCache;
use crate::observer_ui::ObserverFrame;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CompanyId, CompanyPortfolioEvidence, CompanyProcessEvidence, CompanyProcessPlan, ProcessId,
    SiteId,
};
use babylon_persistence::money_journal::JournalError;
use babylon_persistence::observer_reader::{CompanyDecisionReport, ObserverEconomyError};
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProcessLabel {
    pub(crate) id: ProcessId,
    pub(crate) output_good: String,
    pub(crate) unit: String,
}

#[derive(Clone, Copy)]
pub(crate) enum Subject<'a> {
    Company(CompanyId),
    Site(SiteId, &'a [ProcessLabel]),
}

pub(crate) fn read(
    cache: Option<&ObservationCache>,
    session: &ObserverSession,
    frame: &ObserverFrame,
    context: &ObservationContext,
    foundation: [u8; 32],
    tick_hash: [u8; 32],
    subject: Subject<'_>,
) -> Result<String, JournalError> {
    let cursor = cache
        .ok_or(JournalError::SourceChanged)?
        .full_evidence_for_frame(session, frame, context, foundation, tick_hash)
        .map_err(journal_error)?;
    let response = match subject {
        Subject::Company(company) => cursor
            .company_decision_for_frame(
                context.campaign,
                context.tick,
                company,
                foundation,
                tick_hash,
            )
            .map(Some),
        Subject::Site(site, _) => cursor.site_company_decision_for_frame(
            context.campaign,
            context.tick,
            site,
            foundation,
            tick_hash,
        ),
    };
    let report = match response {
        Ok(Some(report)) => report,
        Ok(None) => return Ok("No parent company was recorded for this site.".into()),
        Err(ObserverEconomyError::CompanyPortfoliosNotCaptured) => {
            return Ok(EACH_FOR_ITSELF.into());
        }
        Err(error) => return Err(journal_error(error)),
    };
    committed_reading(&report, context, foundation, tick_hash, subject)
}

/// What the page says where each business judges for itself (ADR463) and its company ranks nothing.
const EACH_FOR_ITSELF: &str = "The company doesn't share out money for machines. Each of its workplaces puts its own \
profit where it earns most in a year: more machines, machines that save labor, or its owners' pockets.\n\
Each workplace's page says what it did and why.";

fn journal_error(error: ObserverEconomyError) -> JournalError {
    match error {
        ObserverEconomyError::SourceChanged => JournalError::SourceChanged,
        other => JournalError::Observer(other),
    }
}

fn committed_reading(
    report: &CompanyDecisionReport,
    context: &ObservationContext,
    foundation: [u8; 32],
    tick_hash: [u8; 32],
    subject: Subject<'_>,
) -> Result<String, JournalError> {
    if report.campaign != context.campaign
        || report.evidence.period != context.tick
        || report.foundation_sha256 != foundation
        || report.tick_content_hash != tick_hash
        || matches!(subject, Subject::Company(id) if report.evidence.company != id)
    {
        return Err(JournalError::SourceChanged);
    }
    describe(
        &report.company_label,
        &report.evidence,
        report.least_rate_ppm,
        subject,
    )
}

/// What the page says of technique: no campaign a player can start switches mechanization on (PER-392), so the
/// tendency of the rate of profit to fall (Capital III, ch. 13) has no cause in play.
const TECHNIQUE_NOTE: &str =
    "New machines work the way the old ones did. Businesses do not replace workers with \
machines in this version, so mechanization cannot push the rate of profit down yet.";

fn describe(
    company: &str,
    evidence: &CompanyPortfolioEvidence,
    least_rate_ppm: u64,
    subject: Subject<'_>,
) -> Result<String, JournalError> {
    let period = evidence.period;
    let next = period.checked_add(1).ok_or(JournalError::Projection)?;
    let plan = evidence
        .plan(least_rate_ppm)
        .map_err(|_| JournalError::Projection)?;
    let order = if least_rate_ppm == 0 {
        "if it made no loss".to_owned()
    } else {
        format!("if it made {} or more", percent(i128::from(least_rate_ppm)))
    };
    // A company passes on all it is paid, so today it holds nothing and its ranking shares out nothing (ADR421 C7).
    let own = evidence.treasury_available.micro_units();
    let own = if own == 0 {
        "The company itself has no money to add.".to_owned()
    } else {
        format!(
            "The company adds up to {}, to the highest rate of profit first.",
            human_numbers::money(own)
        )
    };
    let mut text = format!(
        "{company}\nP{period} order · Each workplace buys machines with its own money, {order}.\n{own}\n"
    );
    match subject {
        Subject::Site(site, labels) => {
            place_in_line(&mut text, evidence, site);
            site_processes(&mut text, evidence, site, labels);
        }
        Subject::Company(_) => standing(&mut text, evidence, least_rate_ppm),
    }
    limits(&mut text, &plan, next, subject)?;
    text.push_str("\n\n");
    text.push_str(TECHNIQUE_NOTE);
    Ok(text)
}

/// Each workplace's first use, the highest rate of profit first.
fn workplaces(evidence: &CompanyPortfolioEvidence) -> Vec<&CompanyProcessEvidence> {
    let mut uses = evidence.ranked();
    uses.dedup_by_key(|row| row.site);
    uses
}

/// What a workplace made on the money tied up in it.
fn rate(row: &CompanyProcessEvidence) -> String {
    row.rate_ppm()
        .map_or_else(|| "no money in it".to_owned(), percent)
}

/// Where one workplace stands among its company's.
fn place_in_line(text: &mut String, evidence: &CompanyPortfolioEvidence, site: SiteId) {
    let all = workplaces(evidence);
    let Some(place) = all.iter().position(|row| row.site == site) else {
        return;
    };
    writeln!(
        text,
        "Rate of profit this period  {}\nPlace by that rate among the company's workplaces  {} of {}",
        rate(all[place]),
        place + 1,
        all.len()
    )
    .expect("String write");
}

/// How the company's workplaces stand: the best and the worst rate, and how many get nothing.
fn standing(text: &mut String, evidence: &CompanyPortfolioEvidence, least_rate_ppm: u64) {
    let all = workplaces(evidence);
    let (Some(best), Some(worst)) = (all.first(), all.last()) else {
        text.push_str("No workplace was recorded for this company.\n");
        return;
    };
    let below = all
        .iter()
        .filter(|row| {
            row.rate_ppm()
                .is_none_or(|made| made < i128::from(least_rate_ppm))
        })
        .count();
    writeln!(
        text,
        "Workplaces  {}\nHighest rate of profit  {}\nLowest rate of profit  {}\n\
         Too low for new machines  {below}",
        all.len(),
        rate(best),
        rate(worst),
    )
    .expect("String write");
}

fn limits(
    text: &mut String,
    plan: &[CompanyProcessPlan],
    next: u64,
    subject: Subject<'_>,
) -> Result<(), JournalError> {
    let mut replacement = 0_u128;
    let mut expansion = 0_u128;
    let mut funding = Currency::from_micro_units(0);
    for row in plan {
        if matches!(subject, Subject::Site(site, _) if site != row.site) {
            continue;
        }
        replacement += u128::from(row.replacement);
        expansion += u128::from(row.expansion);
        funding = funding
            .checked_add(row.funding)
            .map_err(|_| JournalError::Projection)?;
    }
    let scope = match subject {
        Subject::Site(_, _) => "this site",
        Subject::Company(_) => "all company sites",
    };
    write!(text, "\nP{next} limits · {scope}\nUp to {} machines to replace worn ones\nUp to {} machines more\nFrom the company itself, up to  {}\nLater accounts show what was paid.",
        human_numbers::grouped(replacement), human_numbers::grouped(expansion), human_numbers::money(funding.micro_units())).expect("String write");
    Ok(())
}

fn site_processes(
    text: &mut String,
    evidence: &CompanyPortfolioEvidence,
    site: SiteId,
    labels: &[ProcessLabel],
) {
    let mut rows = evidence
        .processes
        .iter()
        .filter(|row| row.site == site)
        .peekable();
    if rows.peek().is_none() {
        text.push_str("No process evidence was recorded for this site.\n");
        return;
    }
    for (i, row) in rows.by_ref().take(3).enumerate() {
        let label = labels.iter().find(|label| label.id == row.process);
        let name = label.map_or_else(
            || format!("Process {}", i + 1),
            |label| label.output_good.clone(),
        );
        let unit = label.map_or("units", |label| label.unit.as_str());
        writeln!(
            text,
            "{name} · {} of {} batches\nAccepted demand unfilled · {} ({unit})",
            human_numbers::grouped(u128::from(row.produced_batches)),
            human_numbers::grouped(u128::from(row.capacity_batches)),
            human_numbers::grouped(u128::from(row.unmet_accepted_units))
        )
        .expect("String write");
    }
    let others = rows.count();
    if others > 0 {
        writeln!(text, "{others} more processes at this site").expect("String write");
    }
}

/// A rate in millionths as a percentage with two decimals, rounded down.
fn percent(rate_ppm: i128) -> String {
    let hundredths = rate_ppm.div_euclid(100);
    format!(
        "{}{}.{:02}%",
        if hundredths < 0 { "-" } else { "" },
        hundredths.abs() / 100,
        hundredths.abs() % 100
    )
}

#[cfg(test)]
mod tests {
    use super::{ProcessLabel, Subject, TECHNIQUE_NOTE};
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        CompanyId, CompanyPortfolioEvidence, CompanyProcessEvidence, ProcessId, SiteId,
    };

    const COMPANY: CompanyId = CompanyId::from_bytes([3; 32]);
    const BEST: SiteId = SiteId::from_bytes([1; 32]);

    fn dollars(n: i128) -> Currency {
        Currency::from_micro_units(n * 1_000_000)
    }

    /// Three workplaces that made 5, 2 and -1 per cent, with a treasury of $400,000.
    fn evidence() -> CompanyPortfolioEvidence {
        let best = CompanyProcessEvidence {
            site: BEST,
            process: ProcessId::from_bytes([4; 32]),
            produced_batches: 400,
            capacity_batches: 400,
            unmet_accepted_units: 20_812,
            used_service_batches: 0,
            replacement: 0,
            expansion: 22,
            unit_price: dollars(16_000),
            free_cash: dollars(0),
            earnings_budget: dollars(500_000),
            income: dollars(5),
            capital: dollars(100),
        };
        let second = CompanyProcessEvidence {
            site: SiteId::from_bytes([2; 32]),
            replacement: 9,
            expansion: 0,
            income: dollars(2),
            ..best.clone()
        };
        let losing = CompanyProcessEvidence {
            site: SiteId::from_bytes([5; 32]),
            income: dollars(-1),
            ..second.clone()
        };
        CompanyPortfolioEvidence {
            company: COMPANY,
            period: 4,
            treasury_available: dollars(400_000),
            processes: vec![best, second, losing],
        }
    }

    fn reading(least_rate_ppm: u64, subject: Subject<'_>) -> String {
        super::describe("National 1", &evidence(), least_rate_ppm, subject)
            .expect("an authenticated order")
    }

    fn holds(text: &str, lines: &[&str]) {
        for line in lines {
            assert!(text.lines().any(|s| s == *line), "{line}\nin\n{text}");
        }
    }

    #[test]
    fn a_company_s_page_says_what_pays_for_machines_and_what_gets_none() {
        let all = reading(0, Subject::Company(COMPANY));
        holds(
            &all,
            &[
                "P4 order · Each workplace buys machines with its own money, if it made no loss.",
                "The company adds up to $400,000, to the highest rate of profit first.",
                "Workplaces  3",
                "Highest rate of profit  5.00%",
                "Lowest rate of profit  -1.00%",
                "Too low for new machines  1",
                "P5 limits · all company sites",
                "Up to 3 machines to replace worn ones",
                "Up to 22 machines more",
                "From the company itself, up to  $400,000",
            ],
        );
        assert!(all.ends_with(TECHNIQUE_NOTE));
    }

    /// The state of every company in play: it passes on all it is paid.
    #[test]
    fn a_company_that_holds_nothing_adds_nothing() {
        let mut spent = evidence();
        spent.treasury_available = dollars(0);
        let all = super::describe("National 1", &spent, 0, Subject::Company(COMPANY))
            .expect("an authenticated order");
        holds(
            &all,
            &[
                "The company itself has no money to add.",
                "Up to 0 machines more",
                "From the company itself, up to  $0.00",
            ],
        );
    }

    #[test]
    fn where_each_business_judges_for_itself_the_page_ranks_nothing() {
        assert!(
            super::EACH_FOR_ITSELF.starts_with("The company doesn't share out money for machines.")
        );
        for word in ["highest rate", "Place by that rate", "order"] {
            assert!(!super::EACH_FOR_ITSELF.contains(word));
        }
    }

    #[test]
    fn a_higher_least_rate_leaves_more_workplaces_without() {
        let all = reading(25_000, Subject::Company(COMPANY));
        holds(
            &all,
            &[
                "P4 order · Each workplace buys machines with its own money, if it made 2.50% or more.",
                "Too low for new machines  2",
                "Up to 0 machines to replace worn ones",
                "From the company itself, up to  $352,000",
            ],
        );
    }

    #[test]
    fn a_workplace_s_page_gives_its_rate_and_its_place() {
        let labels = [ProcessLabel {
            id: ProcessId::from_bytes([4; 32]),
            output_good: "Supplies".into(),
            unit: "supplies bundle".into(),
        }];
        let site = reading(0, Subject::Site(BEST, &labels));
        holds(
            &site,
            &[
                "Rate of profit this period  5.00%",
                "Place by that rate among the company's workplaces  1 of 3",
                "Supplies · 400 of 400 batches",
                "Accepted demand unfilled · 20,812 (supplies bundle)",
                "P5 limits · this site",
                "Up to 22 machines more",
                "From the company itself, up to  $352,000",
            ],
        );
        let shop = reading(0, Subject::Site(SiteId::from_bytes([9; 32]), &[]));
        assert!(shop.contains("No process evidence was recorded for this site."));
        assert!(!shop.contains("20,812"));
    }

    #[test]
    fn a_rate_reads_as_a_percentage_rounded_down() {
        assert_eq!(super::percent(50_000), "5.00%");
        assert_eq!(super::percent(1_234), "0.12%");
        assert_eq!(super::percent(-50), "-0.01%");
        assert_eq!(super::percent(0), "0.00%");
    }
}
