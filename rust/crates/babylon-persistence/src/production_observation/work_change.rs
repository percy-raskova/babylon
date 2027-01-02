//! Why work changed at a close (ADR343, criterion 5): one reading of a production snapshot, for the whole
//! country, one county or one workplace. It reads only what the snapshot holds: the staffing accounts' people,
//! the workplaces' causes and the households' needs left unmet. God mode shows the lines as written.

use super::{ProductionSite, ProductionSnapshot, ProductionStaffingAccount};
use crate::{
    ProductionHiringLimit, ProductionHouseholdAccount, ProductionRestartCause,
    ProductionRestartOutcome, ProductionWentWithout, ProductionWorkplaceCause,
};
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// The workplaces that let the most people go, at most this many.
const WORKPLACES: usize = 8;
/// The kinds of work, goods households went short of, and inputs workplaces went short of, at most this many.
const LISTED: usize = 5;

/// What one reading covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkChangeScope<'a> {
    /// Every workplace and household of the view that is in a county: the country, without abroad.
    Country,
    /// The workplaces and households of one county, by its five-digit identity.
    County(&'a str),
    /// One workplace, by its site identity as the snapshot spells it.
    Workplace(&'a str),
}

impl WorkChangeScope<'_> {
    fn holds_site(self, site: &ProductionSite) -> bool {
        match self {
            Self::Country => site.county_geoid().is_some(),
            Self::County(geoid) => site.is_in_county(geoid),
            Self::Workplace(id) => site.id == id,
        }
    }

    fn holds_household(self, account: &ProductionHouseholdAccount) -> bool {
        match self {
            Self::Country => matches!(account.location, EconomicLocation::County(_)),
            Self::County(geoid) => matches!(
                account.location,
                EconomicLocation::County(county) if county.geoid().as_str() == geoid
            ),
            Self::Workplace(_) => false,
        }
    }
}

/// People at work at one workplace or kind of work: at the open, at the close, and every way the count moved
/// between them.
#[derive(Clone, Copy, Default)]
struct People {
    open: u64,
    close: u64,
    /// Taken on from the people looking for work at the workplace itself.
    hired: u64,
    /// Taken on from the people looking for work at other workplaces, here or where they live (ADR550).
    arrived: u64,
    let_go: u64,
    /// At work at the open and gone from the workforce, dead, retired or taken to jail, before the staffing decision.
    died: u64,
    previous_hours: u64,
    requested_hours: u64,
    retained_hours: u64,
    target: u64,
    pools: u64,
    schedule: u64,
}

impl People {
    fn add(&mut self, account: &ProductionStaffingAccount) {
        if let Some(done) = &account.completed {
            self.open = self.open.saturating_add(done.opening_employed);
            self.close = self.close.saturating_add(account.employed);
            self.hired = self.hired.saturating_add(done.hires);
            self.arrived = self.arrived.saturating_add(done.arrived);
            self.let_go = self.let_go.saturating_add(done.separations);
            self.died = self.died.saturating_add(done.employed_removed);
            self.previous_hours = self
                .previous_hours
                .saturating_add(done.previous_unretained_hours);
            self.requested_hours = self
                .requested_hours
                .saturating_add(done.current_unretained_hours);
            // Sum the recorded maxima. Different pools can peak on different turns.
            self.retained_hours = self.retained_hours.saturating_add(done.retained_hours);
            self.target = self.target.saturating_add(done.target_employed);
            self.pools += 1;
            self.schedule = account.hours_per_person;
        }
    }

    fn staffing(&self) -> String {
        let kept = if self.pools == 1 {
            format!(
                "It keeps people for the higher of the two, {} hours at {} a person: {} people, before any changed workplaces.",
                grouped(self.retained_hours),
                grouped(self.schedule),
                grouped(self.target)
            )
        } else {
            format!(
                "Each of its {} crews keeps people for its own higher request, {} hours in all: {} people, before any changed workplaces.",
                grouped(self.pools),
                grouped(self.retained_hours),
                grouped(self.target)
            )
        };
        format!(
            "It asked for {} hours of work last turn and {} this turn. {kept}",
            grouped(self.previous_hours),
            grouped(self.requested_hours)
        )
    }

    fn fell(&self) -> u64 {
        self.open.saturating_sub(self.close)
    }
}

/// A count with thousands set apart.
pub(crate) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The change from `from` to `to` in tenths of a percent, signed; `None` from nothing.
fn change(from: u64, to: u64) -> Option<String> {
    if from == 0 {
        return None;
    }
    let tenths = (i128::from(to) - i128::from(from)) * 1000 / i128::from(from);
    let sign = if tenths < 0 { "-" } else { "+" };
    let size = tenths.unsigned_abs();
    Some(format!("{sign}{}.{}%", size / 10, size % 10))
}

/// How the count at the open became the count at the close: every flow that is not zero, so that they add up.
fn flows(people: People) -> String {
    let told: Vec<String> = [
        (people.hired, "hired where they were looking for work"),
        (
            people.arrived,
            "hired from those looking at other workplaces",
        ),
        (people.let_go, "let go"),
        (people.died, "died, retired or were taken to jail"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, what)| format!("{} {what}", grouped(count)))
    .collect();
    if told.is_empty() {
        "nobody hired or let go".to_owned()
    } else {
        told.join(", ")
    }
}

fn moved(people: People) -> String {
    if people.open == people.close {
        return match people.open {
            0 => "nobody at work at the open or the close".to_owned(),
            same => format!("{} at work at the open and at the close", grouped(same)),
        };
    }
    let change = change(people.open, people.close).map_or_else(String::new, |c| format!(" ({c})"));
    format!(
        "{} at work at the open, {} at the close{change}",
        grouped(people.open),
        grouped(people.close)
    )
}

fn kind_of(site: &ProductionSite) -> String {
    EconomicFunction::from_source_key(&site.function).map_or_else(
        || site.function.clone(),
        |function| function.label().to_owned(),
    )
}

const fn limit_name(limit: ProductionHiringLimit) -> &'static str {
    match limit {
        ProductionHiringLimit::Capacity => "capacity",
        ProductionHiringLimit::Inputs => "available inputs or stock",
        ProductionHiringLimit::Money => "money",
        ProductionHiringLimit::Other => "another rule",
    }
}

fn outcome_name(restart: &ProductionRestartCause) -> &'static str {
    match restart.outcome {
        ProductionRestartOutcome::Failed if restart.inputs_short => {
            "It failed its restart for want of a batch's inputs"
        }
        ProductionRestartOutcome::Failed => "It failed its restart",
        ProductionRestartOutcome::NoBuyer => {
            "It passed its restart but the owner lacked spare money"
        }
        ProductionRestartOutcome::Restarted => "Its owner funded a restart",
        ProductionRestartOutcome::WithoutCash if restart.owner_money_micro_units > 0 => {
            "It asked its owner for wages and received funds"
        }
        ProductionRestartOutcome::WithoutCash => {
            "It asked its owner for wages and received nothing"
        }
    }
}

/// What one missing good did to the work: how much of it was there, and the part of the work that stopped.
fn without_words(row: &ProductionWentWithout) -> String {
    let had = format!(
        "{}: it had {} of the {} its work needed",
        row.good,
        grouped(row.had),
        grouped(row.needed)
    );
    let whole = u128::from(row.made) + u128::from(row.left_out);
    if row.left_out == 0 || whole == 0 {
        return format!("{had}, and went on without the rest");
    }
    let lost = u128::from(row.left_out) * 100 / whole;
    format!("{had}, and left {lost}% of its work undone for want of the rest")
}

/// What acted on one workplace, in words; empty when nothing did.
fn cause_words(cause: &ProductionWorkplaceCause) -> Vec<String> {
    let mut words = Vec::new();
    if let Some(stop) = &cause.stop {
        if stop.could_not_pay {
            words.push("Could not pay all its people".to_owned());
        }
        if stop.held {
            words.push("Hiring blocked until it pays everyone".to_owned());
        }
        if let Some(limit) = stop.limit {
            words.push(format!("May employ at most {}", grouped(limit)));
        }
    }
    if let Some(restart) = &cause.restart {
        words.push(outcome_name(restart).to_owned());
    }
    for cut in &cause.hiring_cuts {
        words.push(format!(
            "Next turn's hiring plan is held by {} to {} of {} hours",
            limit_name(cut.limit),
            grouped(cut.bound_hours),
            grouped(cut.asked_hours)
        ));
    }
    words.extend(cause.went_without.iter().map(without_words));
    for plan in &cause.plans_fell {
        words.push(format!(
            "Plans {} batches after making {}. Sold {}, holds {} against a buffer of {}",
            grouped(plan.planned_batches),
            grouped(plan.produced_batches),
            grouped(plan.sold),
            grouped(plan.closing_stock),
            grouped(plan.buffer)
        ));
    }
    for service in &cause.services_fell {
        let could = service.could.map_or_else(String::new, |could| {
            if could > service.asked {
                format!(
                    ", {} less than its people at the open could supply ({})",
                    grouped(could - service.asked),
                    grouped(could)
                )
            } else {
                format!(
                    ", and its people at the open could supply {}",
                    grouped(could)
                )
            }
        });
        words.push(format!(
            "{}: buyers asked for {}{could}. It made {}, and next turn's plan is {}",
            service.good,
            grouped(service.asked),
            grouped(service.made),
            grouped(service.planned)
        ));
    }
    let mut shorts: BTreeMap<&str, Short> = BTreeMap::new();
    for short in &cause.inputs_short {
        let row = shorts.entry(short.good.as_str()).or_default();
        row.wanted = row.wanted.saturating_add(short.wanted);
        row.had = row.had.saturating_add(short.had);
        row.by += 1;
    }
    for (good, short) in shorts {
        let suppliers = if short.by == 1 {
            "a supplier".to_owned()
        } else {
            format!("{} suppliers", short.by)
        };
        words.push(format!(
            "{good}: {} approved of the {} it asked {suppliers} for",
            grouped(short.had),
            grouped(short.wanted)
        ));
    }
    words
}

/// What the rules did across the scope's workplaces.
#[derive(Default)]
struct Rules {
    could_not_pay: u64,
    held: u64,
    restarts: BTreeMap<ProductionRestartOutcome, u64>,
    for_inputs: u64,
    wage_requests: u64,
    funded_requests: u64,
    cut: [u64; 4],
    plans_fell: u64,
    services: u64,
    short: u64,
    /// Workplaces that made their batches without some good.
    without: u64,
}

impl Rules {
    fn add(&mut self, cause: &ProductionWorkplaceCause) {
        if let Some(stop) = &cause.stop {
            self.could_not_pay += u64::from(stop.could_not_pay);
            self.held += u64::from(stop.held);
        }
        if let Some(restart) = &cause.restart {
            // The owner can put in wages even at a staffed site. This is separate from a restart test.
            if restart.outcome == ProductionRestartOutcome::WithoutCash {
                self.wage_requests += 1;
                self.funded_requests += u64::from(restart.owner_money_micro_units > 0);
            } else {
                *self.restarts.entry(restart.outcome).or_default() += 1;
                self.for_inputs += u64::from(restart.inputs_short);
            }
        }
        for cut in &cut_rows(cause) {
            self.cut[cut.0] = self.cut[cut.0].saturating_add(cut.1);
        }
        self.plans_fell += u64::from(!cause.plans_fell.is_empty());
        self.services += u64::from(!cause.services_fell.is_empty());
        self.short += u64::from(!cause.inputs_short.is_empty());
        self.without += u64::from(!cause.went_without.is_empty());
    }

    /// What the rules did, a line for each kind.
    fn lines(&self) -> Vec<String> {
        let restarts = self.restarts.values().sum::<u64>();
        let count = |outcome| self.restarts.get(&outcome).copied().unwrap_or(0);
        let mut details = Vec::new();
        if self.could_not_pay + self.held > 0 {
            details.push(format!(
                "{} couldn't pay everyone, and {} can't hire before paying everyone.",
                workplaces(self.could_not_pay),
                grouped(self.held)
            ));
        }
        if restarts > 0 {
            details.push(format!(
                "Of {} that stood idle and got a test for a restart, {} restarted, {} failed the test ({} for want of inputs) and {} passed it but got no money from the owner.",
                workplaces(restarts),
                grouped(count(ProductionRestartOutcome::Restarted)),
                grouped(count(ProductionRestartOutcome::Failed)),
                grouped(self.for_inputs),
                grouped(count(ProductionRestartOutcome::NoBuyer)),
            ));
        }
        if self.wage_requests > 0 {
            details.push(format!(
                "{} asked the owner for money to pay wages, and {} got some.",
                workplaces(self.wage_requests),
                grouped(self.funded_requests),
            ));
        }
        let cuts = self
            .cut
            .iter()
            .zip([
                "capacity",
                "inputs or stock",
                "the money to pay them",
                "another rule",
            ])
            .filter(|(hours, _)| **hours > 0)
            .map(|(hours, reason)| format!("{} for want of {reason}", grouped(*hours)))
            .collect::<Vec<_>>();
        if !cuts.is_empty() {
            details.push(format!(
                "Hours cut from next turn's hiring plans: {}.",
                cuts.join(", ")
            ));
        }
        for (count, reason) in [
            (
                self.plans_fell,
                "planned to make less, or nothing, with people on hand",
            ),
            (
                self.services,
                "gave services with fewer people, or planned none with people on hand",
            ),
            (self.short, "had at least one order for supplies cut"),
            (self.without, "worked without some of the goods it needs"),
        ] {
            if count > 0 {
                details.push(format!("{} {reason}.", workplaces(count)));
            }
        }
        if details.is_empty() {
            details.push("No additional limits or cuts were recorded.".to_owned());
        }
        details
    }
}

/// A count of workplaces with its noun.
fn workplaces(count: u64) -> String {
    format!(
        "{} {}",
        grouped(count),
        if count == 1 {
            "workplace"
        } else {
            "workplaces"
        }
    )
}

fn cut_rows(cause: &ProductionWorkplaceCause) -> Vec<(usize, u64)> {
    cause
        .hiring_cuts
        .iter()
        .map(|cut| {
            let index = match cut.limit {
                ProductionHiringLimit::Capacity => 0,
                ProductionHiringLimit::Inputs => 1,
                ProductionHiringLimit::Money => 2,
                ProductionHiringLimit::Other => 3,
            };
            (index, cut.asked_hours.saturating_sub(cut.bound_hours))
        })
        .collect()
}

/// A good some went short of: what was wanted and had, and by how many. Its name says what one of it is.
#[derive(Default)]
struct Short {
    wanted: u64,
    had: u64,
    by: u64,
}

#[derive(Clone, Copy)]
enum Shortage {
    Household,
    Order,
}

fn short_line(kind: Shortage, goods: BTreeMap<String, Short>) -> String {
    let mut rows: Vec<(String, Short)> = goods
        .into_iter()
        .filter(|(_, s)| s.had < s.wanted)
        .collect();
    // The largest share left wanting first, then the larger amount, then the name.
    rows.sort_by(|(a_name, a), (b_name, b)| {
        let a_left = u128::from(a.wanted - a.had) * u128::from(b.wanted);
        let b_left = u128::from(b.wanted - b.had) * u128::from(a.wanted);
        b_left
            .cmp(&a_left)
            .then(b.wanted.cmp(&a.wanted))
            .then(a_name.cmp(b_name))
    });
    if rows.is_empty() {
        return match kind {
            Shortage::Household => "No recorded household shortages.",
            Shortage::Order => "No recorded cuts to orders for supplies.",
        }
        .to_owned();
    }
    let listed: Vec<String> = rows
        .iter()
        .take(LISTED)
        .map(|(good, s)| {
            let plural = if s.by == 1 { "" } else { "s" };
            let (verb, unit) = match kind {
                Shortage::Household => ("had", "household group"),
                Shortage::Order => ("approved", "order"),
            };
            format!(
                "{good}: {verb} {} of {} wanted ({} {unit}{plural} short)",
                grouped(s.had),
                grouped(s.wanted),
                grouped(s.by)
            )
        })
        .collect();
    match kind {
        Shortage::Household => format!("What households went short of. {}.", listed.join(". ")),
        Shortage::Order => format!("Orders for supplies that were cut. {}.", listed.join(". ")),
    }
}

/// The kinds of work that fell most, by the people they let go.
fn kinds_line(sites: &BTreeMap<&str, &ProductionSite>, by_site: &BTreeMap<&str, People>) -> String {
    let mut kinds: BTreeMap<String, People> = BTreeMap::new();
    for (site, people) in by_site {
        let kind = kinds.entry(kind_of(sites[site])).or_default();
        kind.open += people.open;
        kind.close += people.close;
    }
    let mut falling: Vec<(&String, &People)> = kinds.iter().filter(|(_, p)| p.fell() > 0).collect();
    falling.sort_by(|a, b| b.1.fell().cmp(&a.1.fell()).then(a.0.cmp(b.0)));
    if falling.is_empty() {
        return "No kind of work fell.".to_owned();
    }
    let listed: Vec<String> = falling
        .iter()
        .take(LISTED)
        .map(|(kind, people)| format!("{kind}, {}", moved(**people)))
        .collect();
    format!("Where work fell most: {}.", listed.join("; "))
}

/// Rank by net employment loss. A selected workplace can also explain why it stayed idle.
fn workplace_lines(
    scope: WorkChangeScope<'_>,
    sites: &BTreeMap<&str, &ProductionSite>,
    by_site: &BTreeMap<&str, People>,
    causes: &BTreeMap<&str, &ProductionWorkplaceCause>,
) -> Vec<WorkChangeLine> {
    let mut ranked: Vec<(&str, People)> = by_site
        .iter()
        .filter(|(id, p)| {
            p.fell() > 0
                || (matches!(scope, WorkChangeScope::Workplace(_)) && causes.contains_key(**id))
        })
        .map(|(site, p)| (*site, *p))
        .collect();
    ranked.sort_by(|a, b| b.1.fell().cmp(&a.1.fell()).then(a.0.cmp(b.0)));
    let mut lines = Vec::new();
    let one = matches!(scope, WorkChangeScope::Workplace(_));
    if !one && ranked.first().is_some_and(|(_, p)| p.fell() > 0) {
        lines.push(
            "Workplaces with the largest drops in employment:"
                .to_owned()
                .into(),
        );
    }
    for (id, people) in ranked.iter().take(WORKPLACES) {
        let site = sites[id];
        let words = causes
            .get(id)
            .map(|cause| cause_words(cause))
            .unwrap_or_default();
        let why = if words.is_empty() {
            "No further cause was recorded".to_owned()
        } else {
            words.join(". ")
        };
        // The game's own names say the trade already: "Wayne County: Food (private)".
        let kind = kind_of(site);
        let name = if site.name.contains(&format!(": {kind} (")) {
            site.name.clone()
        } else {
            format!("{} ({kind})", site.name)
        };
        lines.push(WorkChangeLine {
            workplace: Some(NamedWorkplace {
                id: site.id.clone(),
                name,
            }),
            words: format!(": {}. {} {why}.", moved(*people), people.staffing()),
        });
    }
    lines
}

/// What the households of the scope went short of.
fn households_line(production: &ProductionSnapshot, scope: WorkChangeScope<'_>) -> String {
    let mut households: BTreeMap<String, Short> = BTreeMap::new();
    for account in production
        .household_accounts
        .iter()
        .filter(|account| scope.holds_household(account))
    {
        if let Some(done) = &account.completed {
            let row = households.entry(account.good.clone()).or_default();
            row.wanted = row.wanted.saturating_add(done.required);
            row.had = row
                .had
                .saturating_add(done.required.saturating_sub(done.unmet));
            row.by += u64::from(done.unmet > 0);
        }
    }
    short_line(Shortage::Household, households)
}

/// These receipts compare desired quantities with quantities admitted to purchase.
/// Delivery and the input bound on next period's hiring are separate observations.
fn inputs_line(causes: &BTreeMap<&str, &ProductionWorkplaceCause>) -> String {
    let mut inputs: BTreeMap<String, Short> = BTreeMap::new();
    for cause in causes.values() {
        for short in &cause.inputs_short {
            let row = inputs.entry(short.good.clone()).or_default();
            row.wanted = row.wanted.saturating_add(short.wanted);
            row.had = row.had.saturating_add(short.had);
            row.by += 1;
        }
    }
    short_line(Shortage::Order, inputs)
}

/// A workplace that a line is about: whose it is and the name the line gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedWorkplace {
    pub id: String,
    pub name: String,
}

/// One line of the reading: the workplace it is about, where it is about one, and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkChangeLine {
    pub workplace: Option<NamedWorkplace>,
    /// What the line says after the name.
    pub words: String,
}

impl From<String> for WorkChangeLine {
    fn from(words: String) -> Self {
        Self {
            workplace: None,
            words,
        }
    }
}

/// The line as it reads: a workplace's stands in from the margin.
impl Display for WorkChangeLine {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        if let Some(workplace) = &self.workplace {
            write!(f, "  {}", workplace.name)?;
        }
        f.write_str(&self.words)
    }
}

/// The reading's lines for one scope of a snapshot, in the order god mode shows them.
#[must_use]
pub fn work_change_lines(
    production: &ProductionSnapshot,
    scope: WorkChangeScope<'_>,
) -> Vec<WorkChangeLine> {
    let sites: BTreeMap<&str, &ProductionSite> = production
        .sites
        .iter()
        .filter(|site| scope.holds_site(site))
        .map(|site| (site.id.as_str(), site))
        .collect();
    let mut total = People::default();
    let mut by_site: BTreeMap<&str, People> = BTreeMap::new();
    for account in &production.staffing_accounts {
        if sites.contains_key(account.site_id.as_str()) && account.completed.is_some() {
            total.add(account);
            by_site
                .entry(account.site_id.as_str())
                .or_default()
                .add(account);
        }
    }
    if by_site.is_empty() {
        return vec![
            "No committed staffing in this view: the foundation, or a period that published none here."
                .to_owned()
                .into(),
        ];
    }
    let causes: BTreeMap<&str, &ProductionWorkplaceCause> = production
        .workplace_causes
        .iter()
        .filter(|cause| sites.contains_key(cause.site_id.as_str()))
        .map(|cause| (cause.site_id.as_str(), cause))
        .collect();
    let mut rules = Rules::default();
    for cause in causes.values() {
        rules.add(cause);
    }
    let mut lines: Vec<WorkChangeLine> =
        vec![format!("{}: {}.", moved(total), flows(total)).into()];
    // One workplace is told whole below: a count of workplaces and kinds of work says nothing more of it.
    if !matches!(scope, WorkChangeScope::Workplace(_)) {
        lines.push(kinds_line(&sites, &by_site).into());
        lines.extend(rules.lines().into_iter().map(WorkChangeLine::from));
    }
    lines.extend(workplace_lines(scope, &sites, &by_site, &causes));
    if !matches!(scope, WorkChangeScope::Workplace(_)) {
        lines.push(households_line(production, scope).into());
    }
    lines.push(inputs_line(&causes).into());
    lines
}

#[cfg(test)]
#[path = "work_change_tests.rs"]
mod tests;
