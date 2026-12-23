//! Why work changed at a close (ADR343, criterion 5): one reading of a production snapshot, for the whole
//! country, one county or one workplace. It reads only what the snapshot holds: the staffing accounts' people,
//! the workplaces' causes and the households' needs left unmet. God mode shows the lines as written.

use super::{ProductionSite, ProductionSnapshot, ProductionStaffingAccount};
use crate::{
    ProductionHiringLimit, ProductionHouseholdAccount, ProductionRestartOutcome,
    ProductionTechniqueStage, ProductionTechniqueStep, ProductionWorkplaceCause,
};
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::EconomicLocation;
use std::collections::BTreeMap;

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

/// People at work at one workplace or kind of work: at the open, at the close, hired and let go.
#[derive(Clone, Copy, Default)]
struct People {
    open: u64,
    close: u64,
    hired: u64,
    let_go: u64,
}

impl People {
    fn add(&mut self, account: &ProductionStaffingAccount) {
        if let Some(done) = &account.completed {
            self.open = self.open.saturating_add(done.opening_employed);
            self.close = self.close.saturating_add(account.employed);
            self.hired = self.hired.saturating_add(done.hires);
            self.let_go = self.let_go.saturating_add(done.separations);
        }
    }

    fn fell(self) -> u64 {
        self.open.saturating_sub(self.close)
    }
}

/// A count with thousands set apart.
fn grouped(value: u64) -> String {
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

fn moved(people: People) -> String {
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
        ProductionHiringLimit::Inputs => "inputs",
        ProductionHiringLimit::Money => "money",
        ProductionHiringLimit::Other => "another rule",
    }
}

const fn outcome_name(outcome: ProductionRestartOutcome) -> &'static str {
    match outcome {
        ProductionRestartOutcome::Failed => "failed its restart",
        ProductionRestartOutcome::NoBuyer => "passed its restart with no owner's money",
        ProductionRestartOutcome::Restarted => "was restarted by its owner",
        ProductionRestartOutcome::WithoutCash => "asked its owner for wages",
    }
}

/// A step to a technique of fewer hours a batch, in words.
fn technique_words(step: &ProductionTechniqueStep) -> String {
    let (before, after) = (grouped(step.hours_before), grouped(step.hours_after));
    match step.stage {
        ProductionTechniqueStage::PaidFor => format!(
            "chose machines that make a batch in {after} hours in place of {before}, and waits for them"
        ),
        ProductionTechniqueStage::CameIn => {
            format!("its new machines are in, and make a batch in {after} hours in place of {before}")
        }
        ProductionTechniqueStage::InUse => {
            format!("its machines make a batch in {after} hours that took {before} at the start")
        }
    }
}

/// What acted on one workplace, in words; empty when nothing did.
fn cause_words(cause: &ProductionWorkplaceCause) -> Vec<String> {
    let mut words: Vec<String> = cause.techniques.iter().map(technique_words).collect();
    if let Some(stop) = &cause.stop {
        if stop.could_not_pay {
            words.push("could not pay all its people".to_owned());
        }
        if stop.held {
            words.push("is held back from hiring until it pays everyone".to_owned());
        }
        if let Some(limit) = stop.limit {
            words.push(format!("may employ at most {}", grouped(limit)));
        }
    }
    if let Some(restart) = &cause.restart {
        let inputs = if restart.inputs_short {
            " for want of a batch's inputs"
        } else {
            ""
        };
        words.push(format!("{}{inputs}", outcome_name(restart.outcome)));
    }
    for cut in &cause.hiring_cuts {
        words.push(format!(
            "hiring cut by {} from {} to {} hours",
            limit_name(cut.limit),
            grouped(cut.asked_hours),
            grouped(cut.bound_hours)
        ));
    }
    for plan in &cause.plans_fell {
        words.push(format!(
            "plans {} batches after making {}: sold {}, holds {} against a buffer of {}",
            grouped(plan.planned_batches),
            grouped(plan.produced_batches),
            grouped(plan.sold),
            grouped(plan.closing_stock),
            grouped(plan.buffer)
        ));
    }
    for service in &cause.services_fell {
        let could = service.could.map_or_else(String::new, |could| {
            format!("its people at the open could make {}; ", grouped(could))
        });
        words.push(format!(
            "{could}made {} {} of {}, its buyers asked {}, and it plans {} for the next period",
            grouped(service.made),
            service.unit,
            service.good,
            grouped(service.asked),
            grouped(service.planned)
        ));
    }
    let mut shorts: BTreeMap<&str, Short> = BTreeMap::new();
    for short in &cause.inputs_short {
        let row = shorts.entry(short.good.as_str()).or_default();
        row.unit.clone_from(&short.unit);
        row.wanted = row.wanted.saturating_add(short.wanted);
        row.had = row.had.saturating_add(short.had);
        row.by += 1;
    }
    for (good, short) in shorts {
        let suppliers = if short.by == 1 {
            String::new()
        } else {
            format!(" from {} suppliers", short.by)
        };
        words.push(format!(
            "short of {good}: had {} of {} {} wanted{suppliers}",
            grouped(short.had),
            grouped(short.wanted),
            short.unit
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
    cut: [u64; 4],
    plans_fell: u64,
    services: u64,
    short: u64,
    /// Workplaces that chose machines of fewer hours a batch, got them, or let people go while they use them.
    machines: [u64; 3],
}

impl Rules {
    fn add(&mut self, cause: &ProductionWorkplaceCause) {
        if let Some(stop) = &cause.stop {
            self.could_not_pay += u64::from(stop.could_not_pay);
            self.held += u64::from(stop.held);
        }
        if let Some(restart) = &cause.restart {
            *self.restarts.entry(restart.outcome).or_default() += 1;
            self.for_inputs += u64::from(restart.inputs_short);
        }
        for cut in &cut_rows(cause) {
            self.cut[cut.0] = self.cut[cut.0].saturating_add(cut.1);
        }
        self.plans_fell += u64::from(!cause.plans_fell.is_empty());
        self.services += u64::from(!cause.services_fell.is_empty());
        self.short += u64::from(!cause.inputs_short.is_empty());
        for (count, stage) in self.machines.iter_mut().zip([
            ProductionTechniqueStage::PaidFor,
            ProductionTechniqueStage::CameIn,
            ProductionTechniqueStage::InUse,
        ]) {
            *count += u64::from(cause.techniques.iter().any(|step| step.stage == stage));
        }
    }

    /// The machines that take over work; `None` where no workplace of the scope has any this close.
    fn machines_line(&self) -> Option<String> {
        let [chose, came_in, in_use] = self.machines;
        (chose + came_in + in_use > 0).then(|| {
            format!(
                "Machines in place of workers: {} workplaces chose machines that need fewer hours, {} got theirs, and {} that already use them let people go.",
                grouped(chose),
                grouped(came_in),
                grouped(in_use)
            )
        })
    }

    fn line(&self) -> String {
        let restarts = self.restarts.values().sum::<u64>();
        let count = |outcome| self.restarts.get(&outcome).copied().unwrap_or(0);
        format!(
            "The rules: {} workplaces could not pay all their people and {} are held back; {} quiet workplaces were tested for a restart: {} restarted, {} failed ({} for want of inputs), {} passed with no owner's money; bounds on hiring cut {} hours by capacity, {} by inputs, {} by money and {} by another rule; {} workplaces plan to make less than they made, or nothing while they employ people; {} service workplaces let people go or plan nothing while they employ people; {} could not get an input in full.",
            grouped(self.could_not_pay),
            grouped(self.held),
            grouped(restarts),
            grouped(count(ProductionRestartOutcome::Restarted)),
            grouped(count(ProductionRestartOutcome::Failed)),
            grouped(self.for_inputs),
            grouped(count(ProductionRestartOutcome::NoBuyer)),
            grouped(self.cut[0]),
            grouped(self.cut[1]),
            grouped(self.cut[2]),
            grouped(self.cut[3]),
            grouped(self.plans_fell),
            grouped(self.services),
            grouped(self.short),
        )
    }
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

/// A good some went short of: what was wanted and had, and by how many.
#[derive(Default)]
struct Short {
    unit: String,
    wanted: u64,
    had: u64,
    by: u64,
}

fn short_line(title: &str, whom: &str, goods: BTreeMap<String, Short>) -> String {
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
        return format!("{title}: nothing.");
    }
    let listed: Vec<String> = rows
        .iter()
        .take(LISTED)
        .map(|(good, s)| {
            format!(
                "{good}, had {} of {} {} wanted ({} {whom})",
                grouped(s.had),
                grouped(s.wanted),
                s.unit,
                grouped(s.by)
            )
        })
        .collect();
    format!("{title}: {}.", listed.join("; "))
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

/// The workplaces that let the most go, each with what acted on it; nothing when none fell.
fn workplace_lines(
    sites: &BTreeMap<&str, &ProductionSite>,
    by_site: &BTreeMap<&str, People>,
    causes: &BTreeMap<&str, &ProductionWorkplaceCause>,
) -> Vec<String> {
    let mut losers: Vec<(&str, People)> = by_site
        .iter()
        .filter(|(_, p)| p.fell() > 0)
        .map(|(site, p)| (*site, *p))
        .collect();
    losers.sort_by(|a, b| b.1.fell().cmp(&a.1.fell()).then(a.0.cmp(b.0)));
    let mut lines = Vec::new();
    if !losers.is_empty() {
        lines.push("The workplaces that let the most go:".to_owned());
    }
    for (id, people) in losers.iter().take(WORKPLACES) {
        let site = sites[id];
        let place = site
            .county_geoid()
            .map_or_else(String::new, |geoid| format!(", county {geoid}"));
        let words = causes
            .get(id)
            .map(|cause| cause_words(cause))
            .unwrap_or_default();
        let why = if words.is_empty() {
            "no rule acted on it this close".to_owned()
        } else {
            words.join("; ")
        };
        lines.push(format!(
            "  {} ({}{place}): {}; {why}.",
            site.name,
            kind_of(site),
            moved(*people)
        ));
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
            row.unit.clone_from(&account.unit);
            row.wanted = row.wanted.saturating_add(done.required);
            row.had = row
                .had
                .saturating_add(done.required.saturating_sub(done.unmet));
            row.by += u64::from(done.unmet > 0);
        }
    }
    short_line(
        "Households went short of",
        "household groups short",
        households,
    )
}

/// The inputs the scope's workplaces ordered and could not get in full.
fn inputs_line(causes: &BTreeMap<&str, &ProductionWorkplaceCause>) -> String {
    let mut inputs: BTreeMap<String, Short> = BTreeMap::new();
    for cause in causes.values() {
        for short in &cause.inputs_short {
            let row = inputs.entry(short.good.clone()).or_default();
            row.unit.clone_from(&short.unit);
            row.wanted = row.wanted.saturating_add(short.wanted);
            row.had = row.had.saturating_add(short.had);
            row.by += 1;
        }
    }
    short_line("Workplaces went short of inputs", "orders short", inputs)
}

/// The reading's lines for one scope of a snapshot, in the order god mode shows them.
#[must_use]
pub fn work_change_lines(
    production: &ProductionSnapshot,
    scope: WorkChangeScope<'_>,
) -> Vec<String> {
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
                .to_owned(),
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
    let mut lines = vec![
        format!(
            "{}; hired {}, let go {}.",
            moved(total),
            grouped(total.hired),
            grouped(total.let_go)
        ),
        kinds_line(&sites, &by_site),
        rules.line(),
    ];
    lines.extend(rules.machines_line());
    lines.extend(workplace_lines(&sites, &by_site, &causes));
    if !matches!(scope, WorkChangeScope::Workplace(_)) {
        lines.push(households_line(production, scope));
    }
    lines.push(inputs_line(&causes));
    lines
}

#[cfg(test)]
#[path = "work_change_tests.rs"]
mod tests;
