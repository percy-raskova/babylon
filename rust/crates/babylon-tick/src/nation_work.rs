//! Who works and who looks for work, by nation and by prison record (ADR482).
//!
//! The Director, 2026-12-25, asked whether hiring should count a worker's nation and prison record: "Count both".
//! Employers call back people of some nations less often than others who are as well suited, call back people with a
//! record less often still, and let people of some nations go more often. How often stands on each nation's own node, as
//! data of the scenario (`nation-body/called-bps` and the fields beside it), so a rule can change it.
//!
//! The engine that staffs a place knows none of this. It gets each household group's average (`Work::chances`), hires
//! and lets go in whole people, and says how many of each group. This book then deals those people over the group's
//! nations by the same chances, and remembers for how long each has looked, so that whoever looked for all of a year can
//! be counted. Every deal is in whole people by largest remainder and nothing is drawn by dice.
//!
//! The record changes who is called back and not who is let go: no measured figure was found for that.

use crate::material_world::YEAR_PERIODS;
use babylon_material_circuit::{
    self as circuit, ChancesByHousehold, FinalDemandPrincipalId, HouseholdChances,
    HouseholdLifecycleReceipt, PlaceStaffing, PoolMembers, StaffingError, ORDINARY_CHANCE,
};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

/// How one nation's people fare with employers, in ten-thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NationChances {
    /// How often one of them is called back, beside someone nobody turns away.
    pub called: u64,
    /// How often one with a prison record is, beside one of the same nation without.
    pub called_with_record: u64,
    /// How often one of them is let go, beside anyone else.
    pub let_go: u64,
    /// Of those who work or look for work as the game opens, who look; 0 where no count says.
    pub looking_at_first: u64,
    /// Of them all, who have a record as the game opens.
    pub record_at_first: u64,
    /// How often the police arrest one of them, beside anyone else (ADR486).
    pub arrested: u64,
}

impl Default for NationChances {
    fn default() -> Self {
        Self {
            called: ORDINARY_CHANCE,
            called_with_record: ORDINARY_CHANCE,
            let_go: ORDINARY_CHANCE,
            looking_at_first: 0,
            record_at_first: 0,
            arrested: ORDINARY_CHANCE,
        }
    }
}

impl NationChances {
    const fn called_back(self, record: bool) -> u64 {
        if record {
            self.called * self.called_with_record / ORDINARY_CHANCE
        } else {
            self.called
        }
    }
}

/// Some people in the labor force.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workers {
    pub at_work: u64,
    /// Those who look for work, by the period closes at which they did: once, twice and so on. The last of
    /// `YEAR_PERIODS` holds everyone who has looked for all of a year or longer. No zero stands last.
    pub looking: Vec<u64>,
}

impl Workers {
    #[must_use]
    pub fn all_looking(&self) -> u64 {
        self.looking.iter().sum()
    }

    /// Those who have looked for work at every close of a year.
    #[must_use]
    pub fn shut_out(&self) -> u64 {
        self.looking.get(YEAR_PERIODS - 1).copied().unwrap_or(0)
    }

    pub(crate) fn is_canonical(&self) -> bool {
        self.looking.len() <= YEAR_PERIODS && self.looking.last() != Some(&0)
    }
}

/// One nation's people of a household group: those without a prison record and those with one.
pub type NationWorkers = [Workers; 2];

/// Each household group's people of each nation, in the order in which the graph holds the nations.
pub type WorkBook = BTreeMap<FinalDemandPrincipalId, Vec<NationWorkers>>;

/// A closed refusal of the book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkError {
    /// The staffing's people and the book's do not agree.
    People,
    Arithmetic,
}

impl From<StaffingError> for WorkError {
    fn from(error: StaffingError) -> Self {
        match error {
            StaffingError::Arithmetic => Self::Arithmetic,
            _ => Self::People,
        }
    }
}

type Result<T> = StdResult<T, WorkError>;

/// The book of a period, with what decides it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    nations: Vec<NationChances>,
    /// Each group's persons of each nation, by which a group's people are dealt as the book opens.
    persons: BTreeMap<FinalDemandPrincipalId, Vec<u64>>,
    book: WorkBook,
    /// Each account's people who come home from prison with their first record at this close.
    new_records: BTreeMap<FinalDemandPrincipalId, u64>,
    /// Each account's people who came of age and look for work for the first time at this close.
    young: BTreeMap<FinalDemandPrincipalId, u64>,
    /// The same, dealt over the account's nations.
    dealt: BTreeMap<FinalDemandPrincipalId, Vec<u64>>,
    /// Each account's people who come home from jail or prison at this close, by nation.
    home: BTreeMap<FinalDemandPrincipalId, Vec<u64>>,
}

/// What a group's people did at a close: at work and looking as it began, let go and taken on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Flow {
    at_work: u64,
    looking: u64,
    let_go: u64,
    taken_on: u64,
}

impl Work {
    pub(crate) const fn new(
        nations: Vec<NationChances>,
        persons: BTreeMap<FinalDemandPrincipalId, Vec<u64>>,
        book: WorkBook,
    ) -> Self {
        Self {
            nations,
            persons,
            book,
            new_records: BTreeMap::new(),
            young: BTreeMap::new(),
            dealt: BTreeMap::new(),
            home: BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn book(&self) -> &WorkBook {
        &self.book
    }

    /// Take in how many people of each account come home from prison with their first record as the period closes
    /// (ADR495). They look for work among everyone else who does, and employers call them back less often.
    pub(crate) fn come_home(&mut self, new_records: BTreeMap<FinalDemandPrincipalId, u64>) {
        self.new_records = new_records;
    }

    /// Take in how many people of each account come of age at the close and look for work from now on (ADR476). They have
    /// no record and have not looked before, and they are of each nation as the account's people are.
    pub(crate) fn grow_up(&mut self, lifecycle: &[HouseholdLifecycleReceipt]) {
        self.young = lifecycle
            .iter()
            .map(|row| (row.principal_id, row.workforce_joined))
            .filter(|(_, people)| *people > 0)
            .collect();
    }

    /// How often the police arrest someone of each nation, beside anyone else.
    pub(crate) fn arrested(&self) -> Vec<u64> {
        self.nations.iter().map(|nation| nation.arrested).collect()
    }

    /// Take the people whom the police jail at this close out of an account's book and bring home those who come back,
    /// `home` of each nation (ADR486). `at_work` and `looking` are those taken from either. Returns those of each nation
    /// it took. Whom the book does not hold it leaves to the caller.
    ///
    /// # Errors
    /// `Arithmetic` past the integers' range.
    pub(crate) fn jail(
        &mut self,
        household: FinalDemandPrincipalId,
        [at_work, looking]: [u64; 2],
        home: Vec<u64>,
    ) -> Result<Vec<u64>> {
        let mut taken = vec![0; self.nations.len()];
        if let Some(rows) = self.book.get_mut(&household) {
            let arrested: Vec<u64> = self
                .nations
                .iter()
                .flat_map(|nation| [nation.arrested; 2])
                .collect();
            let mut held: Vec<Vec<&mut u64>> =
                cells(rows).map(|cell| vec![&mut cell.at_work]).collect();
            take(&mut held, at_work, &arrested, &mut taken)?;
            let mut held: Vec<Vec<&mut u64>> = cells(rows)
                .map(|cell| cell.looking.iter_mut().collect())
                .collect();
            take(&mut held, looking, &arrested, &mut taken)?;
            for (pair, home) in rows.iter_mut().zip(&home) {
                let mut held: Vec<&mut u64> =
                    pair.iter_mut().flat_map(|cell| &mut cell.looking).collect();
                let looking = held.iter().map(|people| **people).sum::<u64>();
                if looking == 0 {
                    pair[0].looking = vec![*home];
                } else {
                    rescale(&mut held, looking + home)?;
                }
                pair.iter_mut().for_each(trim);
            }
        }
        self.home.insert(household, home);
        Ok(taken)
    }

    /// Bring the book to the people who stand in the pools before the close is staffed: it opens with them, and later
    /// follows whoever died, left or came of age, each part of a group by its share.
    ///
    /// # Errors
    /// `People` for a book of other nations; `Arithmetic` past the integers' range.
    pub(crate) fn meet(&mut self, pools: &[PoolMembers]) -> Result<()> {
        let mut now: BTreeMap<_, [u64; 2]> = BTreeMap::new();
        for member in pools.iter().flat_map(|pool| &pool.members) {
            let household = member.binding().household_id();
            if self.persons.contains_key(&household) {
                let row = now.entry(household).or_default();
                row[0] += member.employed();
                row[1] += member.reserve();
            }
        }
        let opens = self.book.is_empty();
        if opens {
            self.book = opened(&self.nations, &self.persons, &now)?;
        }
        self.dealt.clear();
        for (household, [at_work, looking]) in now {
            let young = self.young.get(&household).copied().unwrap_or(0);
            let young = if opens { 0 } else { young.min(looking) };
            let looking = looking - young;
            let rows = self
                .book
                .get_mut(&household)
                .filter(|rows| rows.len() == self.nations.len())
                .ok_or(WorkError::People)?;
            let mut held: Vec<&mut u64> = cells(rows).map(|cell| &mut cell.at_work).collect();
            rescale(&mut held, at_work)?;
            let mut held: Vec<&mut u64> = cells(rows).flat_map(|cell| &mut cell.looking).collect();
            if held.iter().all(|people| **people == 0) && looking > 0 {
                // Nobody of the group looked and somebody does now, without having been let go.
                let weights: Vec<u64> = cells(rows).map(|cell| cell.at_work.max(1)).collect();
                let dealt = deal(looking, &weights)?;
                for (cell, people) in cells(rows).zip(dealt) {
                    cell.looking = vec![people];
                }
            } else {
                rescale(&mut held, looking)?;
            }
            let new = self.new_records.get(&household).copied().unwrap_or(0);
            give_records(rows, new, self.home.get(&household))?;
            if young > 0 {
                let dealt = deal(young, &self.persons[&household])?;
                for ([clean, _], young) in rows.iter_mut().zip(&dealt) {
                    match clean.looking.first_mut() {
                        Some(people) => *people += young,
                        None => clean.looking = vec![*young],
                    }
                }
                self.dealt.insert(household, dealt);
            }
            cells(rows).for_each(trim);
        }
        Ok(())
    }

    /// Each group's average chances, for the staffing.
    pub(crate) fn chances(&self) -> ChancesByHousehold {
        let mut chances = ChancesByHousehold::new();
        for (household, rows) in &self.book {
            let (mut looking, mut at_work, mut let_go) = ([0_u128; 2], [0_u128; 2], [0_u128; 2]);
            for (nation, pair) in self.nations.iter().zip(rows) {
                for (record, cell) in [false, true].into_iter().zip(pair) {
                    let called = u128::from(nation.called_back(record));
                    let seeking = u128::from(cell.all_looking());
                    looking[0] += seeking * called;
                    looking[1] += seeking;
                    let lost = u128::from(cell.at_work) * u128::from(nation.let_go);
                    at_work[0] += lost;
                    at_work[1] += u128::from(cell.at_work);
                    let_go[0] += lost * called;
                    let_go[1] += lost;
                }
            }
            let average = |[sum, people]: [u128; 2]| {
                (2 * sum + people)
                    .checked_div(2 * people)
                    .and_then(|average| u64::try_from(average).ok())
                    .unwrap_or(ORDINARY_CHANCE)
            };
            let row = HouseholdChances {
                taken_on: average(looking),
                taken_on_again: average(let_go),
                let_go: average(at_work),
            };
            if row != HouseholdChances::default() {
                chances.insert(*household, row);
            }
        }
        chances
    }

    /// Follow a close: deal whom each group lost and whom it placed over its nations, and count one more close for
    /// everyone who still looks.
    ///
    /// # Errors
    /// `People` where the staffing let go or took on more than the book holds, or left other people behind.
    pub(crate) fn follow(&mut self, placed: &PlaceStaffing) -> Result<()> {
        let mut flows: BTreeMap<_, Flow> = BTreeMap::new();
        for row in &placed.member_receipts {
            let flow = flows.entry(row.member.household_id()).or_default();
            flow.at_work += row.opening_employed;
            flow.looking += row.opening_reserve;
            flow.let_go += row.separations;
            flow.taken_on += row.hires;
        }
        for row in &placed.moves {
            flows.entry(row.household_id).or_default().taken_on += row.persons;
        }
        for (household, rows) in &mut self.book {
            let flow = flows.get(household).copied().unwrap_or_default();
            let young = self.dealt.get(household).map_or(&[][..], Vec::as_slice);
            follow_group(&self.nations, rows, flow, young)?;
        }
        Ok(())
    }
}

/// Every part of a group, nation by nation, those without a record first.
fn cells(rows: &mut [NationWorkers]) -> impl Iterator<Item = &mut Workers> {
    rows.iter_mut().flatten()
}

fn trim(cell: &mut Workers) {
    while cell.looking.last() == Some(&0) {
        cell.looking.pop();
    }
}

/// `total` people by weight, however many they are.
fn deal(total: u64, weights: &[u64]) -> Result<Vec<u64>> {
    Ok(circuit::capped_shares(
        total,
        weights,
        &vec![total; weights.len()],
    )?)
}

/// Take `total` people out of the counts of a group's parts, nation by nation, each part by its people and how often
/// the police arrest one of them, and add them to `taken` by nation.
fn take(held: &mut [Vec<&mut u64>], total: u64, arrested: &[u64], taken: &mut [u64]) -> Result<()> {
    let of = |part: &Vec<&mut u64>| part.iter().map(|people| **people).sum::<u64>();
    let most: Vec<u64> = held.iter().map(of).collect();
    let weights = most
        .iter()
        .zip(arrested)
        .map(|(people, often)| people.checked_mul(*often).ok_or(WorkError::Arithmetic))
        .collect::<Result<Vec<_>>>()?;
    let total = total.min(most.iter().sum());
    let gone = circuit::capped_shares(total, &weights, &most)?;
    for (at, ((part, most), gone)) in held.iter_mut().zip(most).zip(gone).enumerate() {
        rescale(part, most - gone)?;
        taken[at / 2] += gone;
    }
    Ok(())
}

/// `new` people who look for work and had no record have one from now on: dealt over the nations by who of each came
/// `home` from jail or prison, or where nobody counts that by who of each looks without one, those first who have
/// looked the shortest.
fn give_records(rows: &mut [NationWorkers], new: u64, home: Option<&Vec<u64>>) -> Result<()> {
    let clean: Vec<u64> = rows.iter().map(|[clean, _]| clean.all_looking()).collect();
    let new = new.min(clean.iter().sum());
    if new == 0 {
        return Ok(());
    }
    let weights = home.unwrap_or(&clean);
    for ([clean, record], mut given) in rows
        .iter_mut()
        .zip(circuit::capped_shares(new, weights, &clean)?)
    {
        if record.looking.len() < clean.looking.len() {
            record.looking.resize(clean.looking.len(), 0);
        }
        for (from, to) in clean.looking.iter_mut().zip(&mut record.looking) {
            let moved = given.min(*from);
            *from -= moved;
            *to += moved;
            given -= moved;
        }
    }
    Ok(())
}

/// Bring some counts to a new total, each by its share.
fn rescale(held: &mut [&mut u64], total: u64) -> Result<()> {
    let before: Vec<u64> = held.iter().map(|people| **people).collect();
    if before.iter().sum::<u64>() == total {
        return Ok(());
    }
    if before.is_empty() {
        return Err(WorkError::People);
    }
    for (people, now) in held.iter_mut().zip(deal(total, &before)?) {
        **people = now;
    }
    Ok(())
}

/// `young` are the people of each nation, without a record, who look for the first time.
fn follow_group(
    nations: &[NationChances],
    rows: &mut [NationWorkers],
    flow: Flow,
    young: &[u64],
) -> Result<()> {
    let sum = |of: fn(&Workers) -> u64| rows.iter().flatten().map(of).sum::<u64>();
    if (sum(|cell| cell.at_work), sum(Workers::all_looking)) != (flow.at_work, flow.looking) {
        return Err(WorkError::People);
    }
    let most: Vec<u64> = rows.iter().flatten().map(|cell| cell.at_work).collect();
    let weights = nations
        .iter()
        .zip(&*rows)
        .flat_map(|(nation, pair)| pair.iter().map(|cell| (cell.at_work, nation.let_go)))
        .map(|(people, often)| people.checked_mul(often).ok_or(WorkError::Arithmetic))
        .collect::<Result<Vec<_>>>()?;
    let gone = circuit::capped_shares(flow.let_go, &weights, &most)?;
    for (cell, gone) in cells(rows).zip(&gone) {
        cell.at_work -= gone;
        // Whoever was let go at this close stands before all who looked already.
        cell.looking.insert(0, *gone);
    }
    // Those who came of age stand with them: this is their first close too.
    for ([clean, _], young) in rows.iter_mut().zip(young) {
        if let [first, second, ..] = &mut clean.looking[..] {
            let young = (*young).min(*second);
            *second -= young;
            *first += young;
        }
    }
    // Of the people of one nation, with a record or without, everyone who looks has the same chance.
    let (mut weights, mut most) = (Vec::new(), Vec::new());
    for (nation, pair) in nations.iter().zip(&*rows) {
        for (record, cell) in [false, true].into_iter().zip(pair) {
            for people in &cell.looking {
                let weight = people.checked_mul(nation.called_back(record));
                weights.push(weight.ok_or(WorkError::Arithmetic)?);
                most.push(*people);
            }
        }
    }
    let mut placed = circuit::capped_shares(flow.taken_on, &weights, &most)?.into_iter();
    for cell in cells(rows) {
        for people in &mut cell.looking {
            let hired = placed.next().ok_or(WorkError::People)?;
            *people -= hired;
            cell.at_work += hired;
        }
        // A year is as long as the book counts.
        if cell.looking.len() > YEAR_PERIODS {
            let longer = cell.looking.pop().unwrap_or(0);
            cell.looking[YEAR_PERIODS - 1] += longer;
        }
        trim(cell);
    }
    Ok(())
}

/// The parts of a person in the fitting of the opening counts.
const FINE: u128 = 1 << 32;

/// Deal each group's people over its nations as the book opens. The groups' people at work and looking are the
/// staffing's. Who looks is fitted to both, the groups' counts and each nation's own share of people who look, so that
/// neither a poor group nor a nation is counted twice. Nothing says for how long they have looked, so all start at one
/// close, and people with a record look as often as others of their nation until the game has played.
fn opened(
    nations: &[NationChances],
    persons: &BTreeMap<FinalDemandPrincipalId, Vec<u64>>,
    now: &BTreeMap<FinalDemandPrincipalId, [u64; 2]>,
) -> Result<WorkBook> {
    let mut force = Vec::new();
    for (household, [at_work, looking]) in now {
        let weights = persons
            .get(household)
            .filter(|row| row.len() == nations.len())
            .ok_or(WorkError::People)?;
        force.push(deal(at_work + looking, weights)?);
    }
    let looking: Vec<u64> = now.values().map(|row| row[1]).collect();
    let fitted = fit(nations, &force, &looking);
    let mut book = WorkBook::new();
    for (((household, _), force), (looking, fitted)) in
        now.iter().zip(&force).zip(looking.iter().zip(fitted))
    {
        let seeking = circuit::capped_shares(*looking, &fitted, force)?;
        let rows = nations.iter().zip(force.iter().zip(seeking));
        let rows = rows.map(|(nation, (force, seeking))| {
            let of = |people: u64| {
                let part = u128::from(people) * u128::from(nation.record_at_first)
                    / u128::from(ORDINARY_CHANCE);
                u64::try_from(part).map_err(|_| WorkError::Arithmetic)
            };
            let at_work = force - seeking;
            let (working, waiting) = (of(at_work)?, of(seeking)?);
            let mut pair = [
                Workers {
                    at_work: at_work - working,
                    looking: vec![seeking - waiting],
                },
                Workers {
                    at_work: working,
                    looking: vec![waiting],
                },
            ];
            pair.iter_mut().for_each(trim);
            Ok(pair)
        });
        book.insert(*household, rows.collect::<Result<_>>()?);
    }
    Ok(book)
}

/// Each group's and nation's part of the people who look, as weights within the group: the groups' totals and the
/// nations' shares fitted by turns.
fn fit(nations: &[NationChances], force: &[Vec<u64>], looking: &[u64]) -> Vec<Vec<u64>> {
    let all: u128 = looking.iter().map(|people| u128::from(*people)).sum();
    let forces: u128 = force
        .iter()
        .flatten()
        .map(|people| u128::from(*people))
        .sum();
    // A nation with no count of its own looks as often as everyone together.
    let rate = |nation: &NationChances| match nation.looking_at_first {
        0 => all * FINE / forces.max(1),
        known => u128::from(known) * FINE / u128::from(ORDINARY_CHANCE),
    };
    let targets: Vec<u128> = nations
        .iter()
        .enumerate()
        .map(|(at, nation)| {
            let of: u128 = force.iter().map(|row| u128::from(row[at])).sum();
            of * rate(nation)
        })
        .collect();
    let wanted: u128 = targets.iter().sum::<u128>().max(1);
    let mut cells: Vec<Vec<u128>> = force
        .iter()
        .map(|row| {
            row.iter()
                .map(|people| u128::from(*people) * FINE)
                .collect()
        })
        .collect();
    for _ in 0..64 {
        for (at, target) in targets.iter().enumerate() {
            let held: u128 = cells.iter().map(|row| row[at] / FINE).sum::<u128>().max(1);
            // The nations' counts are of another year than the game's opening: they are brought to its total.
            let target = target / FINE * all * FINE / wanted;
            for (row, force) in cells.iter_mut().zip(force) {
                row[at] = (row[at] / held * target).min(u128::from(force[at]) * FINE);
            }
        }
        for (row, looking) in cells.iter_mut().zip(looking) {
            let held = (row.iter().sum::<u128>() / FINE).max(1);
            for cell in row {
                *cell = *cell / held * u128::from(*looking);
            }
        }
    }
    let parts = |cell: u128| u64::try_from(cell >> 20).unwrap_or(u64::MAX);
    cells
        .into_iter()
        .map(|row| row.into_iter().map(parts).collect())
        .collect()
}

#[cfg(test)]
#[path = "nation_work_tests.rs"]
mod tests;
