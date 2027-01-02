//! The strike fund's money as a period opens (ADR323 PF3): what the organization's account holds, and what the
//! last close's weighings ordered for the period. The practice contract holds no money, so the notice of the call
//! carries these only where this module discloses them.
//!
//! What the fund took and paid in the period that closed is read from that period's committed receipts
//! (PER-403). The register keeps none of them, so the runtime holds the two families of the last period it
//! committed or restored, and the register cannot answer for those figures: the receipts do.

use super::holding::HoldingReceipts;
use super::levels::{self, Buyers, StrikeLevels};
use super::{county_debt, county_review};
use crate::national_economy::government::CountySpending;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FundPaymentReceipt, MaterialCircuitState, OrganizationAccountId,
    SiteId, WageShareReceipt,
};
use babylon_practice_contract::{
    CountyPayments, MembershipDecision, OrganizerConfig, OrganizerPeriodJournal, OrganizerState,
    OrganizerStrikeFundClosed, OrganizerStrikeFundFlows, OrganizerStrikeNotice, OrganizerView,
};
use babylon_tick::material_world::{
    self, MaterialTickReceipts, MaterialWorldError, MaterialWorldRegister, OpeningPay,
    PayCutReceipts, PayFightRegister, PreparedMaterialWorld, StrikeForecastReceipts,
};
use std::collections::{BTreeMap, BTreeSet};

/// The organizer's state and its journal, as the register that discloses the fund holds them.
pub(super) type Organizer<'a> = (&'a OrganizerState, &'a OrganizerPeriodJournal);

/// A group, and the workplace and unit of one of its member shares.
type ShareKey = ([u8; 32], [u8; 32], [u8; 32]);

/// A workplace: its site and its unit of hours.
type Place = ([u8; 32], [u8; 32]);

/// The households of each group's member share at each workplace (ADR348 R6, ADR360 R5), keyed by the group and
/// the workplace and unit. With `closed`, the period whose receipts are read, the shares as the orders of that
/// period named them: the slices that joined before its meeting and those its meeting let go. Without, the
/// shares as the roster holds them, which are the shares the orders for the period that opens name. Empty where
/// the campaign has no organization or call; `None` when a sum leaves `u64`.
fn share_households(
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    journal: Option<&OrganizerPeriodJournal>,
    closed: Option<u64>,
) -> Option<BTreeMap<ShareKey, u64>> {
    let mut shares = BTreeMap::new();
    let (Some(_), Some(book)) = (config.strike, organizer.organization.as_ref()) else {
        return Some(shares);
    };
    let mut add = |household: [u8; 32], slice: &babylon_practice_contract::MemberSlice| {
        let total = shares
            .entry((household, slice.site_id, slice.unit_id))
            .or_insert(0_u64);
        *total = total.checked_add(slice.households)?;
        Some(())
    };
    for member in book.roster.members() {
        let Some(slice) = member.slice.as_ref().filter(|slice| !slice.is_at_home()) else {
            continue;
        };
        if closed.is_none_or(|period| member.joined_period < period) {
            add(member.household, slice)?;
        }
    }
    let Some(period) = closed else {
        return Some(shares);
    };
    let meeting = journal
        .into_iter()
        .flat_map(|journal| &journal.periods)
        .filter(|entries| entries.period == period)
        .filter_map(|entries| entries.meeting.as_ref())
        .filter(|meeting| meeting.period == period);
    for row in meeting.flat_map(|meeting| &meeting.membership) {
        if let Some(slice) = row.slice.as_ref().filter(|slice| !slice.is_at_home()) {
            if row.decision == MembershipDecision::Leave {
                add(row.household, slice)?;
            }
        }
    }
    Some(shares)
}

/// The households `household`'s rows of dues name: its member shares' at every workplace, counted once for the
/// group (a share of wages names no workplace, ADR360 R5), or one for a whole group. `None` when the sum leaves
/// `u64`.
fn households_of(shares: &BTreeMap<ShareKey, u64>, household: [u8; 32]) -> Option<u64> {
    households_at(shares, household, &BTreeSet::new())
}

/// The households a payment of strike pay to `household` names: its member shares' at `called`, the workplaces
/// where the strike stands, which is where the fund pays shares (ADR349 R4); its shares' at every workplace where it
/// has none there or no call stands; one for a whole group. `None` when the sum leaves `u64`.
fn households_at(
    shares: &BTreeMap<ShareKey, u64>,
    household: [u8; 32],
    called: &BTreeSet<Place>,
) -> Option<u64> {
    let group: Vec<(Place, u64)> = shares
        .range((household, [0; 32], [0; 32])..=(household, [0xff; 32], [0xff; 32]))
        .map(|((_, site, unit), households)| ((*site, *unit), *households))
        .collect();
    if group.is_empty() {
        return Some(1);
    }
    let there = group.iter().any(|(place, _)| called.contains(place));
    group
        .iter()
        .filter(|(place, _)| !there || called.contains(place))
        .try_fold(0_u64, |sum, (_, households)| sum.checked_add(*households))
}

/// The workplaces where the organizer's strike stands (ADR506).
fn called_workplaces(
    config: &OrganizerConfig,
    organizer: Option<&OrganizerState>,
) -> BTreeSet<Place> {
    organizer
        .into_iter()
        .flat_map(|state| babylon_practice_contract::strike_stands_at(config, state))
        .map(|place| (place.site_id, place.unit_id))
        .collect()
}

/// The receipts of one committed period that name a fund (PF3): the shares of wages taken as dues and the
/// payments made from a fund, as the period's receipt family holds them; what the forecast of a call reads
/// of the period (ADR349 R7); and the rates it was paid at, which the news of pay cuts reads (ADR323, PF4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedFundReceipts {
    period: u64,
    wage_shares: Vec<WageShareReceipt>,
    fund_payments: Vec<FundPaymentReceipt>,
    forecast: StrikeForecastReceipts,
    pay: PayCutReceipts,
    /// What the counts of who holds the county read of the period (ADR521).
    holding: Option<HoldingReceipts>,
    /// The county's payments at this close (ADR362 R8).
    pub(super) county: Option<CountyPayments>,
    /// Requests behind the public totals. Only a held government ledger can show them.
    pub(super) spending: Option<CountySpending>,
    /// Who bought from each workplace of the county (ADR426).
    buyers: Option<BTreeMap<SiteId, Buyers>>,
}

impl ClosedFundReceipts {
    /// The two families of an admitted period's receipts, and what the forecast and the news of pay read of it.
    pub(crate) fn of(receipts: &MaterialTickReceipts) -> Self {
        Self {
            period: receipts.resolve_tick,
            wage_shares: receipts.wage_shares.clone(),
            fund_payments: receipts.fund_payments.clone(),
            forecast: StrikeForecastReceipts::of(receipts),
            pay: PayCutReceipts::of(receipts),
            holding: None,
            county: None,
            spending: None,
            buyers: None,
        }
    }

    /// Include the holdings and public payments for the period `register` closed.
    ///
    /// # Errors
    /// Refuses a different period, an overflowing total or inconsistent force payments.
    pub(crate) fn of_register(
        register: &MaterialWorldRegister,
        receipts: &MaterialTickReceipts,
    ) -> Result<Self, MaterialWorldError> {
        Ok(Self {
            holding: HoldingReceipts::of(register, receipts),
            county: county_debt::payments(register, receipts)?,
            spending: county_review::spending(register, receipts)?,
            buyers: levels::buyers(register, receipts),
            ..Self::of(receipts)
        })
    }

    /// The figures of the counts of who holds the county, where the receipts are of `period`.
    pub(super) fn holding(&self, period: u64) -> Option<&HoldingReceipts> {
        self.holding.as_ref().filter(|_| self.period == period)
    }

    /// Where a strike at each workplace of the county stands and would be decided, where the receipts are of the period
    /// `register` closed.
    pub(super) fn strike_levels(&self, register: &MaterialWorldRegister) -> Vec<StrikeLevels> {
        self.buyers
            .as_ref()
            .filter(|_| self.period == register.completed_tick())
            .map_or_else(Vec::new, |buyers| {
                levels::strikes(register, &self.forecast, buyers)
            })
    }

    /// Who bought from each workplace of the county.
    #[cfg(test)]
    pub(super) const fn buyers(&self) -> Option<&BTreeMap<SiteId, Buyers>> {
        self.buyers.as_ref()
    }

    /// A campaign that keeps the county's ledger or offers a strike
    /// needs the same receipts both while playing and when reopened.
    pub(crate) fn kept_by(register: &MaterialWorldRegister) -> bool {
        register.county_review().is_some()
            || (register.pay_fight().is_some()
                && register
                    .organizer_config()
                    .is_some_and(|config| config.strike.is_some()))
    }

    /// The receipts of the period `prepared` closed, where the runtime keeps them ([`Self::kept_by`]). Any
    /// other close reads nothing, so it decodes nothing more.
    ///
    /// # Errors
    /// The refusal of the close's own receipt bytes.
    pub(crate) fn of_close(
        prepared: &PreparedMaterialWorld,
    ) -> Result<Option<Self>, MaterialWorldError> {
        if !Self::kept_by(prepared.register()) {
            return Ok(None);
        }
        let receipts = material_world::decode_material_receipts(prepared.receipt_bytes())?;
        Self::of_register(prepared.register(), &receipts).map(Some)
    }

    /// As [`Self::of_close`], from the receipts that the caller has decoded already.
    ///
    /// # Errors
    /// As [`Self::of_register`].
    pub(crate) fn of_decoded(
        register: &MaterialWorldRegister,
        receipts: &MaterialTickReceipts,
    ) -> Result<Option<Self>, MaterialWorldError> {
        Self::kept_by(register)
            .then(|| Self::of_register(register, receipts))
            .transpose()
    }
}

/// What the organization's own fund took in dues and paid in strike pay in the period `receipts` are of. A
/// household whose share of wages took nothing paid no dues. A member share of a group counts its households
/// as the period's orders named them (ADR348 R6); a whole group counts one. None where the campaign offers no
/// call, the organization has no account of its own, the world does not weigh the pay fight, a row is of
/// another period, or a sum does not fit.
pub(super) fn closed(
    config: &OrganizerConfig,
    section: Option<&PayFightRegister>,
    organizer: Option<Organizer<'_>>,
    receipts: &ClosedFundReceipts,
) -> Option<OrganizerStrikeFundClosed> {
    config.strike?;
    let collection = config.collection.as_ref()?;
    section?;
    let organization = OrganizationAccountId::from_bytes(collection.organization_account_id);
    let shares = match organizer {
        Some((state, journal)) => {
            share_households(config, state, Some(journal), Some(receipts.period))?
        }
        None => BTreeMap::new(),
    };
    let called = called_workplaces(config, organizer.map(|(state, _)| state));
    let mut paid_dues = BTreeSet::new();
    let mut figures = OrganizerStrikeFundClosed {
        period: receipts.period,
        dues_households: 0,
        dues_micros: 0,
        strike_pay_households: 0,
        strike_pay_micros: 0,
    };
    for row in receipts
        .wage_shares
        .iter()
        .filter(|row| row.order.organization == organization)
    {
        let taken = row.amount.micro_units();
        if row.period != receipts.period || taken < 0 {
            return None;
        }
        if taken > 0 {
            // A group with shares at several workplaces has a row for each; its households count once.
            if paid_dues.insert(row.order.payer) {
                let households =
                    u32::try_from(households_of(&shares, row.order.payer.as_bytes())?).ok()?;
                figures.dues_households = figures.dues_households.checked_add(households)?;
            }
            figures.dues_micros = figures.dues_micros.checked_add(taken)?;
        }
    }
    for row in receipts
        .fund_payments
        .iter()
        .filter(|row| row.order.organization == organization)
    {
        let paid = row.order.amount.micro_units();
        if row.period != receipts.period || paid < 0 {
            return None;
        }
        let households = u32::try_from(households_at(
            &shares,
            row.order.household.as_bytes(),
            &called,
        )?)
        .ok()?;
        figures.strike_pay_households = figures.strike_pay_households.checked_add(households)?;
        figures.strike_pay_micros = figures.strike_pay_micros.checked_add(paid)?;
    }
    Some(figures)
}

/// Put on the notice of the call what the fund took and paid in `period`, the period the view is of, where
/// `receipts` are that period's. Receipts of another period, or none, disclose nothing.
pub(super) fn disclose_closed(
    notice: &mut Option<OrganizerStrikeNotice>,
    config: &OrganizerConfig,
    section: Option<&PayFightRegister>,
    organizer: Option<Organizer<'_>>,
    period: u64,
    receipts: Option<&ClosedFundReceipts>,
) {
    let Some(notice) = notice else {
        return;
    };
    let Some(figures) = receipts
        .filter(|receipts| receipts.period == period)
        .and_then(|receipts| closed(config, section, organizer, receipts))
    else {
        return;
    };
    notice.fund.get_or_insert_default().closed = Some(figures);
}

/// Carry onto the notice the register answers for the closed period's figures a disclosed notice holds. The
/// register keeps no receipt of a closed period, so it answers for everything else on the view and
/// [`closed_answers`] answers for these. A notice that already holds figures read from receipts keeps them.
pub(super) fn carry_closed(
    expected: &mut Option<OrganizerStrikeNotice>,
    disclosed: Option<&OrganizerStrikeNotice>,
) {
    let (Some(expected), Some(figures)) = (
        expected,
        disclosed
            .and_then(|notice| notice.fund)
            .and_then(|fund| fund.closed),
    ) else {
        return;
    };
    if expected.fund.is_none_or(|fund| fund.closed.is_none()) {
        expected.fund.get_or_insert_default().closed = Some(figures);
    }
}

/// Put on the view the forecast of a call at each workplace where the organization may call (ADR349 R5, R7),
/// and at each other workplace of its county the campaign captured (ADR360 R7), read from `register` and
/// `receipts`, where they are of the period the view is of. Receipts of another period, or none, disclose
/// nothing, and so does a forecast the weighings' code refuses. The view carries every county workplace's; the
/// player's known view shows one only once the organization has investigated it. What each cadre's job gives them, the
/// price of having them full time (ADR505), is read the same way.
pub(super) fn disclose_forecast(
    view: &mut OrganizerView,
    register: &MaterialWorldRegister,
    receipts: Option<&ClosedFundReceipts>,
) {
    let Some(receipts) = receipts.filter(|receipts| receipts.period == view.period) else {
        return;
    };
    if let Ok(rows) = material_world::strike_forecasts(register, &receipts.forecast) {
        view.strike_forecast = rows;
    }
    if let Ok(rows) = material_world::county_forecasts(register, &receipts.forecast) {
        view.county_forecast = rows;
    }
    if let Ok(rows) = material_world::cadre_jobs(register, &receipts.forecast) {
        view.cadre_jobs = rows;
    }
}

/// Put on the view the cuts of pay at the close (ADR323, PF4), read from `register` and `receipts`, where they are of the period the view is of, beside the rates the campaign
/// opened with. Receipts of another period, or none, disclose nothing.
pub(super) fn disclose_pay_cuts(
    view: &mut OrganizerView,
    register: &MaterialWorldRegister,
    receipts: Option<&ClosedFundReceipts>,
    opening: &OpeningPay,
) {
    let Some(receipts) = receipts.filter(|receipts| receipts.period == view.period) else {
        return;
    };
    if let Ok(rows) = material_world::pay_cuts(register, &receipts.pay, opening) {
        view.pay_cuts = rows;
    }
}

/// Carry onto a view made from a register alone the pay cuts a disclosed view holds, as [`carry_forecast`] does:
/// [`pay_cuts_answer`] answers for them.
pub(super) fn carry_pay_cuts(expected: &mut OrganizerView, disclosed: &OrganizerView) {
    if expected.pay_cuts.is_none() {
        expected.pay_cuts.clone_from(&disclosed.pay_cuts);
    }
}

/// Whether the pay cuts on a disclosed view are the ones `register` and `receipts` give. A view that carries none
/// claims nothing.
pub(super) fn pay_cuts_answer(
    register: &MaterialWorldRegister,
    receipts: &ClosedFundReceipts,
    disclosed: &OrganizerView,
) -> bool {
    disclosed
        .pay_cuts
        .as_ref()
        .is_none_or(|cuts| material_world::pay_cuts_answer(register, &receipts.pay, cuts))
}

/// Carry onto a view made from a register alone the forecasts a disclosed view holds: the register keeps no
/// receipt of a closed period, so [`forecast_answers`] answers for them. A view that read its own keeps them.
pub(super) fn carry_forecast(expected: &mut OrganizerView, disclosed: &OrganizerView) {
    if expected.strike_forecast.is_empty() {
        expected
            .strike_forecast
            .clone_from(&disclosed.strike_forecast);
    }
    if expected.county_forecast.is_empty() {
        expected
            .county_forecast
            .clone_from(&disclosed.county_forecast);
    }
    if expected.cadre_jobs.is_empty() {
        expected.cadre_jobs.clone_from(&disclosed.cadre_jobs);
    }
}

/// Whether the forecasts on a disclosed view are the ones `register` and `receipts` give. A view that carries
/// none claims nothing.
pub(super) fn forecast_answers(
    register: &MaterialWorldRegister,
    receipts: &ClosedFundReceipts,
    disclosed: &OrganizerView,
) -> bool {
    (disclosed.strike_forecast.is_empty()
        || material_world::strike_forecasts(register, &receipts.forecast)
            .is_ok_and(|rows| rows == disclosed.strike_forecast))
        && (disclosed.county_forecast.is_empty()
            || material_world::county_forecasts(register, &receipts.forecast)
                .is_ok_and(|rows| rows == disclosed.county_forecast))
        && (disclosed.cadre_jobs.is_empty()
            || material_world::cadre_jobs(register, &receipts.forecast)
                .is_ok_and(|rows| rows == disclosed.cadre_jobs))
}

/// Whether the closed period's figures on a disclosed notice are those of `receipts`. A notice that carries
/// none claims nothing.
pub(super) fn closed_answers(
    config: &OrganizerConfig,
    section: Option<&PayFightRegister>,
    organizer: Option<Organizer<'_>>,
    receipts: &ClosedFundReceipts,
    disclosed: Option<&OrganizerStrikeNotice>,
) -> bool {
    disclosed
        .and_then(|notice| notice.fund)
        .and_then(|fund| fund.closed)
        .is_none_or(|figures| closed(config, section, organizer, receipts) == Some(figures))
}

/// The fund's cash and the orders on it for the period that opens: the member households ordered to pay dues,
/// and the strike pay ordered, by household and in money. A member share of a group counts its households as
/// the roster holds them, the share the orders name (ADR348 R6); a whole group counts one. None where the
/// campaign offers no call, the organization has no account of its own, the world does not weigh the pay
/// fight, it holds no money, or a sum does not fit.
///
/// Dues are a share of wages the period has yet to pay, so no order names their amount, and the register keeps
/// no receipt of a closed period: [`closed`] reads what the dues of the period that closed took.
pub(super) fn disclosed(
    config: &OrganizerConfig,
    organizer: Option<&OrganizerState>,
    state: &MaterialCircuitState,
    section: Option<&PayFightRegister>,
) -> Option<OrganizerStrikeFundFlows> {
    config.strike?;
    let collection = config.collection.as_ref()?;
    let section = section?;
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return None;
    };
    let organization = OrganizationAccountId::from_bytes(collection.organization_account_id);
    let cash_micros = economy
        .book
        .cash(AccountId::Organization(organization))
        .ok()?
        .micro_units();
    if cash_micros < 0 {
        return None;
    }
    let shares = match organizer {
        Some(organizer) => share_households(config, organizer, None, None)?,
        None => BTreeMap::new(),
    };
    let orders = section.orders();
    let called = called_workplaces(config, organizer);
    let mut dues_households: u32 = 0;
    let mut payers = BTreeSet::new();
    for payer in orders
        .into_iter()
        .flat_map(|orders| {
            let whole = orders
                .wage_shares
                .iter()
                .map(|order| (order.organization, order.payer));
            whole.chain(
                orders
                    .share_dues
                    .iter()
                    .map(|order| (order.organization, order.payer)),
            )
        })
        .filter_map(|(paid_to, payer)| (paid_to == organization).then_some(payer))
    {
        // A group ordered dues for shares at several workplaces counts its households once.
        if !payers.insert(payer) {
            continue;
        }
        let households = u32::try_from(households_of(&shares, payer.as_bytes())?).ok()?;
        dues_households = dues_households.checked_add(households)?;
    }
    let mut strike_pay_households: u32 = 0;
    let mut strike_pay_micros: i128 = 0;
    for order in orders
        .into_iter()
        .flat_map(|orders| &orders.fund_payments)
        .filter(|order| order.organization == organization)
    {
        let households =
            u32::try_from(households_at(&shares, order.household.as_bytes(), &called)?).ok()?;
        strike_pay_households = strike_pay_households.checked_add(households)?;
        strike_pay_micros = strike_pay_micros.checked_add(order.amount.micro_units())?;
    }
    Some(OrganizerStrikeFundFlows {
        period: state.period,
        cash_micros,
        dues_households,
        strike_pay_households,
        strike_pay_micros,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        carry_closed, closed, closed_answers, disclose_closed, disclosed, ClosedFundReceipts,
    };
    use crate::organizer_aid_fixture as fixture;
    use crate::test_support;
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        AccountId, CircuitAccounting, FinalDemandPrincipalId, FundPaymentOrder, FundPaymentReceipt,
        OrganizationAccountId, PayFightBook, PeriodOrders, WageShareOrder, WageShareReceipt,
    };
    use babylon_material_circuit::{ShareDuesOrder, StaffingMemberId};
    use babylon_practice_contract::{
        EventId, MemberRole, MemberSlice, MembershipDecision, OrganizationBook, OrganizationMember,
        OrganizationRoster, OrganizerCollectionMandate, OrganizerConfig, OrganizerGiftConsent,
        OrganizerMeetingReceipt, OrganizerMembershipRow, OrganizerPeriodJournal,
        OrganizerPeriodJournalEntries, OrganizerState, OrganizerStrikeFund,
        OrganizerStrikeFundClosed, OrganizerStrikeFundFlows, OrganizerStrikeNotice,
        OrganizerStrikeTerms, SlideRecord,
    };
    use babylon_tick::material_world::PayFightRegister;
    use fixture::Session;

    fn session() -> Session {
        fixture::authored_session(
            crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
            fixture::config(),
            false,
            false,
        )
    }

    /// The account of the fixture's organization and the cash it holds.
    fn fund(session: &Session) -> (OrganizationAccountId, i128) {
        let AccountId::Organization(organization) = session.catalog().aid_mandates[0].payer else {
            panic!("the fixture's payer is an organization");
        };
        let CircuitAccounting::Monetary(economy) = &session.material().state().accounting else {
            panic!("the fixture holds money");
        };
        let cash = economy
            .book
            .cash(AccountId::Organization(organization))
            .expect("the organization's account")
            .micro_units();
        (organization, cash)
    }

    /// The fixture's campaign offering a call, with `organization` the account its collections fill.
    fn calling(session: &Session, organization: OrganizationAccountId) -> OrganizerConfig {
        let mut config = fixture::config();
        let binding = config.aid_bindings[0].clone();
        config.strike = Some(OrganizerStrikeTerms {
            site_id: fixture::site(1).as_bytes(),
            unit_id: fixture::hours().as_bytes(),
        });
        config.collection = Some(OrganizerCollectionMandate {
            mandate_id: [93; 32],
            source_hash: [94; 32],
            actor_id: config.controlled_actor_id,
            contributor_id: binding.donor_contributor_id,
            household_principal_id: binding.donor_principal_id,
            organization_account_id: organization.as_bytes(),
            social_class_target: binding.social_class_target,
            labor_unit_id: session.catalog().aid_mandates[0].labor_unit_id.as_bytes(),
            cash_consent: OrganizerGiftConsent::Accept,
            initial_cash_micros: 8,
            maximum_cash_micros: 8,
            protected_cash_floor_micros: 2,
            collection_hours: 2,
        });
        config
    }

    #[test]
    fn the_fund_is_disclosed_only_where_a_call_an_account_and_the_weighings_stand() {
        let session = session();
        let state = session.material().state();
        let (organization, cash) = fund(&session);
        let config = calling(&session, organization);
        let opening = PayFightRegister::opening();
        assert_eq!(
            disclosed(&config, None, state, Some(&opening)),
            Some(OrganizerStrikeFundFlows {
                period: state.period,
                cash_micros: cash,
                dues_households: 0,
                strike_pay_households: 0,
                strike_pay_micros: 0,
            }),
            "before any close weighs, the fund holds its cash and nothing is ordered"
        );
        assert_eq!(
            disclosed(&config, None, state, None),
            None,
            "a world that does not weigh the pay fight orders nothing on the fund"
        );
        let mut no_account = config.clone();
        no_account.collection = None;
        assert_eq!(
            disclosed(&no_account, None, state, Some(&opening)),
            None,
            "an organization with no account of its own has no fund"
        );
        let mut no_call = config;
        no_call.strike = None;
        assert_eq!(
            disclosed(&no_call, None, state, Some(&opening)),
            None,
            "a campaign that offers no call has no strike fund"
        );
    }

    #[test]
    fn the_fund_discloses_only_the_orders_on_the_organizations_own_account() {
        let session = session();
        let state = session.material().state();
        let (organization, cash) = fund(&session);
        let config = calling(&session, organization);
        let member = FinalDemandPrincipalId::from_bytes(
            config
                .collection
                .as_ref()
                .expect("the collection terms")
                .household_principal_id,
        );
        let other = OrganizationAccountId::from_bytes([250; 32]);
        let mut orders = PeriodOrders::none(state.period);
        orders.wage_shares = [organization, other]
            .into_iter()
            .map(|organization| WageShareOrder {
                payer: member,
                organization,
                share_bps: 200,
            })
            .collect();
        orders
            .wage_shares
            .sort_by_key(|order| (order.payer, order.organization));
        orders.fund_payments = [(organization, 3), (other, 5)]
            .into_iter()
            .map(|(organization, micros)| FundPaymentOrder {
                organization,
                household: member,
                amount: Currency::from_micro_units(micros),
            })
            .collect();
        orders
            .fund_payments
            .sort_by_key(|order| (order.organization, order.household));
        let ordered = PayFightRegister::try_new(PayFightBook::default(), Some(orders))
            .expect("the orders are the weighings' own");
        assert_eq!(
            disclosed(&config, None, state, Some(&ordered)),
            Some(OrganizerStrikeFundFlows {
                period: state.period,
                cash_micros: cash,
                dues_households: 1,
                strike_pay_households: 1,
                strike_pay_micros: 3,
            })
        );
    }

    /// The receipts of period 4: three shares of wages, one of them the organization's with money, one the
    /// organization's that took nothing, one another organization's; and two payments, one of them its own.
    fn receipts_of_a_close(
        member: FinalDemandPrincipalId,
        organization: OrganizationAccountId,
    ) -> ClosedFundReceipts {
        let other = OrganizationAccountId::from_bytes([250; 32]);
        let unpaid = FinalDemandPrincipalId::from_bytes([251; 32]);
        let share = |payer, organization, micros: i128| WageShareReceipt {
            period: 4,
            order: WageShareOrder {
                payer,
                organization,
                share_bps: 200,
            },
            net_wages: Currency::from_micro_units(micros * 50),
            amount: Currency::from_micro_units(micros),
            transfer_ordinal: (micros > 0).then_some(1),
        };
        let payment = |organization, micros| FundPaymentReceipt {
            period: 4,
            order: FundPaymentOrder {
                organization,
                household: member,
                amount: Currency::from_micro_units(micros),
            },
            transfer_ordinal: 2,
        };
        let mut all = test_support::material_receipts(4);
        all.wage_shares = vec![
            share(member, organization, 7),
            share(member, other, 11),
            share(unpaid, organization, 0),
        ];
        all.fund_payments = vec![payment(organization, 3), payment(other, 5)];
        ClosedFundReceipts::of(&all)
    }

    #[test]
    fn a_close_of_a_campaign_that_keeps_no_strike_fund_reads_no_receipt() {
        let session = session();
        let candidate = fixture::prepare(&session, None);
        assert_eq!(
            ClosedFundReceipts::of_close(candidate.material()),
            Ok(None),
            "the fixture's campaign offers no call, so its close decodes nothing for a fund"
        );
    }

    #[test]
    fn the_closed_period_discloses_only_what_the_organizations_own_account_took_and_paid() {
        let session = session();
        let (organization, _) = fund(&session);
        let config = calling(&session, organization);
        let member = FinalDemandPrincipalId::from_bytes(
            config
                .collection
                .as_ref()
                .expect("the collection terms")
                .household_principal_id,
        );
        let receipts = receipts_of_a_close(member, organization);
        let opening = PayFightRegister::opening();
        assert_eq!(
            closed(&config, Some(&opening), None, &receipts),
            Some(OrganizerStrikeFundClosed {
                period: 4,
                dues_households: 1,
                dues_micros: 7,
                strike_pay_households: 1,
                strike_pay_micros: 3,
            }),
            "a household whose share took nothing paid no dues, and another fund's money is not ours"
        );
        assert_eq!(
            closed(
                &config,
                Some(&opening),
                None,
                &ClosedFundReceipts::of(&test_support::material_receipts(9))
            ),
            Some(OrganizerStrikeFundClosed {
                period: 9,
                dues_households: 0,
                dues_micros: 0,
                strike_pay_households: 0,
                strike_pay_micros: 0,
            }),
            "a close with no receipt on the fund took and paid nothing"
        );
        assert_eq!(
            closed(&config, None, None, &receipts),
            None,
            "a world that does not weigh the pay fight has no receipt on the fund"
        );
        let mut no_account = config.clone();
        no_account.collection = None;
        assert_eq!(closed(&no_account, Some(&opening), None, &receipts), None);
        let mut no_call = config;
        no_call.strike = None;
        assert_eq!(closed(&no_call, Some(&opening), None, &receipts), None);
    }

    #[test]
    fn the_notice_carries_the_closed_period_only_for_the_period_the_view_is_of() {
        let session = session();
        let (organization, _) = fund(&session);
        let config = calling(&session, organization);
        let member = FinalDemandPrincipalId::from_bytes([9; 32]);
        let receipts = receipts_of_a_close(member, organization);
        let opening = PayFightRegister::opening();
        let figures = closed(&config, Some(&opening), None, &receipts);
        let bare = OrganizerStrikeNotice {
            call: None,
            pay: None,
            fund: None,
        };
        let mut notice = Some(bare);
        disclose_closed(
            &mut notice,
            &config,
            Some(&opening),
            None,
            4,
            Some(&receipts),
        );
        assert_eq!(
            notice.and_then(|notice| notice.fund),
            Some(OrganizerStrikeFund {
                dues_share_bps: None,
                flows: None,
                closed: figures,
            })
        );
        for (period, held) in [(5, Some(&receipts)), (4, None)] {
            let mut notice = Some(bare);
            disclose_closed(&mut notice, &config, Some(&opening), None, period, held);
            assert_eq!(
                notice,
                Some(bare),
                "receipts of another period, or none, disclose nothing"
            );
        }
        let mut absent = None;
        disclose_closed(
            &mut absent,
            &config,
            Some(&opening),
            None,
            4,
            Some(&receipts),
        );
        assert_eq!(
            absent, None,
            "a campaign with no call has no notice to carry it"
        );
    }

    #[test]
    fn the_register_answers_for_the_rest_of_a_view_that_carries_the_closed_period() {
        let figures = OrganizerStrikeFundClosed {
            period: 4,
            dues_households: 1,
            dues_micros: 7,
            strike_pay_households: 1,
            strike_pay_micros: 3,
        };
        let from_register = OrganizerStrikeNotice {
            call: None,
            pay: None,
            fund: Some(OrganizerStrikeFund {
                dues_share_bps: Some(200),
                flows: None,
                closed: None,
            }),
        };
        let mut shown = from_register;
        shown.fund.get_or_insert_default().closed = Some(figures);
        let mut expected = Some(from_register);
        carry_closed(&mut expected, Some(&shown));
        assert_eq!(expected, Some(shown));
        let mut expected = Some(from_register);
        carry_closed(&mut expected, Some(&from_register));
        assert_eq!(
            expected,
            Some(from_register),
            "nothing carried, nothing added"
        );
        let mut expected = None;
        carry_closed(&mut expected, Some(&shown));
        assert_eq!(expected, None, "a register with no call carries no fund");
        // A disclosure that read the period's receipts keeps its own figures.
        let mut read = shown;
        read.fund.get_or_insert_default().closed = Some(OrganizerStrikeFundClosed {
            dues_micros: 8,
            ..figures
        });
        let mut expected = Some(read);
        carry_closed(&mut expected, Some(&shown));
        assert_eq!(
            expected,
            Some(read),
            "figures already read are not replaced"
        );
    }

    #[test]
    fn the_committed_receipts_answer_for_the_closed_period_a_view_carries() {
        let session = session();
        let (organization, _) = fund(&session);
        let config = calling(&session, organization);
        let member = FinalDemandPrincipalId::from_bytes([9; 32]);
        let receipts = receipts_of_a_close(member, organization);
        let opening = PayFightRegister::opening();
        let notice = |closed| {
            Some(OrganizerStrikeNotice {
                call: None,
                pay: None,
                fund: Some(OrganizerStrikeFund {
                    dues_share_bps: None,
                    flows: None,
                    closed,
                }),
            })
        };
        let figures =
            closed(&config, Some(&opening), None, &receipts).expect("the close's figures");
        assert!(closed_answers(
            &config,
            Some(&opening),
            None,
            &receipts,
            notice(None).as_ref()
        ));
        assert!(closed_answers(
            &config,
            Some(&opening),
            None,
            &receipts,
            None
        ));
        assert!(closed_answers(
            &config,
            Some(&opening),
            None,
            &receipts,
            notice(Some(figures)).as_ref()
        ));
        let richer = OrganizerStrikeFundClosed {
            dues_micros: 8,
            ..figures
        };
        assert!(
            !closed_answers(
                &config,
                Some(&opening),
                None,
                &receipts,
                notice(Some(richer)).as_ref()
            ),
            "a figure the receipts do not hold is refused"
        );
    }

    /// A roster of the organizer's own group whole and two slices of `group` at the call's workplace:
    /// three households that joined at period 2 and five that joined at the meeting of period 4. The
    /// journal's meeting of period 4 let go a slice of two households of the same group.
    fn a_book_with_slices(
        config: &OrganizerConfig,
        group: [u8; 32],
    ) -> (OrganizerState, OrganizerPeriodJournal) {
        let strike = config.strike.expect("the call");
        let slice = |households, invited_period| MemberSlice {
            site_id: strike.site_id,
            unit_id: strike.unit_id,
            households,
            invited_period,
            apart: None,
        };
        let organizer = OrganizationMember::new(1, [9; 32], 0, MemberRole::Organizer, 4);
        let members = [
            organizer,
            OrganizationMember::slice_of(1, group, slice(3, 1), 2),
            OrganizationMember::slice_of(1, group, slice(5, 3), 4),
        ]
        .into_iter()
        .map(|member| (member.id, member))
        .collect();
        let mut state =
            babylon_practice_contract::initial_organizer_state(config).expect("the campaign opens");
        state.organization = Some(OrganizationBook {
            roster: OrganizationRoster::new(1, 8, members).expect("the roster"),
            slide_record: SlideRecord::new(),
            agenda: vec![],
            pending_invitations: vec![],
            detentions: vec![],
            cold: vec![],
            brought: vec![],
            contracts: vec![],
            whole_member_workplaces: vec![],
            investigated_workplaces: vec![],
            organizing_demands: vec![],
        });
        let row = |households, invited_period, decision| OrganizerMembershipRow {
            would_bring_micros: 0,
            hour_micros: 0,
            hours_given: 0,
            let_down: 0,
            household: group,
            slice: Some(slice(households, invited_period)),
            decision,
            decision_receipt: [3; 32],
            prompted_by: EventId([4; 32]),
            pay_per_period_micros: 0,
            brought_micros: 0,
        };
        let mut entries = OrganizerPeriodJournalEntries::new(4);
        entries.meeting = Some(OrganizerMeetingReceipt {
            members_give: Vec::new(),
            hours_left_over: 0,
            receipt_id: [5; 32],
            period: 4,
            decision_digest: [6; 32],
            first_ordinal: 0,
            choices: vec![],
            hours_spent: 0,
            time_use: vec![],
            leads: vec![],
            split_pressures: vec![],
            membership: vec![
                row(5, 3, MembershipDecision::Join),
                row(2, 0, MembershipDecision::Leave),
                row(3, 1, MembershipDecision::Stay),
            ],
            invitations: vec![],
            assigned_work: vec![],
            acts: vec![],
            detentions: vec![],
            member_contacts: vec![],
            learners: vec![],
            full_time: vec![],
        });
        let mut journal = OrganizerPeriodJournal::empty();
        journal.append(entries).expect("the journal");
        (state, journal)
    }

    #[test]
    fn a_member_share_counts_its_households_as_the_orders_named_them() {
        let session = session();
        let state = session.material().state();
        let (organization, cash) = fund(&session);
        let config = calling(&session, organization);
        let group = FinalDemandPrincipalId::from_bytes([77; 32]);
        let (organizer, journal) = a_book_with_slices(&config, group.as_bytes());
        let mut all = test_support::material_receipts(4);
        all.wage_shares = vec![WageShareReceipt {
            period: 4,
            order: WageShareOrder {
                payer: group,
                organization,
                share_bps: 200,
            },
            net_wages: Currency::from_micro_units(350),
            amount: Currency::from_micro_units(7),
            transfer_ordinal: Some(1),
        }];
        all.fund_payments = vec![FundPaymentReceipt {
            period: 4,
            order: FundPaymentOrder {
                organization,
                household: group,
                amount: Currency::from_micro_units(3),
            },
            transfer_ordinal: 2,
        }];
        let opening = PayFightRegister::opening();
        assert_eq!(
            closed(
                &config,
                Some(&opening),
                Some((&organizer, &journal)),
                &ClosedFundReceipts::of(&all)
            ),
            Some(OrganizerStrikeFundClosed {
                period: 4,
                dues_households: 5,
                dues_micros: 7,
                strike_pay_households: 5,
                strike_pay_micros: 3,
            }),
            "the period's orders named the three households that joined before it and the two its \
             meeting let go, not the five that joined at its meeting"
        );
        let mut orders = PeriodOrders::none(state.period);
        orders.share_dues = vec![ShareDuesOrder {
            payer: group,
            organization,
            member_id: StaffingMemberId::from_bytes([78; 32]),
            hours: 1_280,
            share_bps: 200,
        }];
        orders.fund_payments = vec![FundPaymentOrder {
            organization,
            household: group,
            amount: Currency::from_micro_units(11),
        }];
        let ordered = PayFightRegister::try_new(PayFightBook::default(), Some(orders))
            .expect("the orders are the weighings' own");
        assert_eq!(
            disclosed(&config, Some(&organizer), state, Some(&ordered)),
            Some(OrganizerStrikeFundFlows {
                period: state.period,
                cash_micros: cash,
                dues_households: 8,
                strike_pay_households: 8,
                strike_pay_micros: 11,
            }),
            "the orders for the period that opens name the share as the roster holds it"
        );
    }
}
