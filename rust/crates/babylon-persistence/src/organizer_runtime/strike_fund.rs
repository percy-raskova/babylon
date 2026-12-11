//! The strike fund's money as a period opens (ADR323 PF3): what the organization's account holds, and what the
//! last close's weighings ordered for the period. The practice contract holds no money, so the notice of the call
//! carries these only where this module discloses them.
//!
//! What the fund took and paid in the period that closed is read from that period's committed receipts
//! (PER-403). The register keeps none of them, so the runtime holds the two families of the last period it
//! committed or restored, and the register cannot answer for those figures: the receipts do.

use babylon_material_circuit::{
    AccountId, CircuitAccounting, FundPaymentReceipt, MaterialCircuitState, OrganizationAccountId,
    WageShareReceipt,
};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerStrikeFundClosed, OrganizerStrikeFundFlows, OrganizerStrikeNotice,
};
use babylon_tick::material_world::{
    self, MaterialTickReceipts, MaterialWorldError, PayFightRegister, PreparedMaterialWorld,
};

/// The receipts of one committed period that name a fund (PF3): the shares of wages taken as dues and the
/// payments made from a fund, as the period's receipt family holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedFundReceipts {
    period: u64,
    wage_shares: Vec<WageShareReceipt>,
    fund_payments: Vec<FundPaymentReceipt>,
}

impl ClosedFundReceipts {
    /// The two families of an admitted period's receipts.
    pub(crate) fn of(receipts: &MaterialTickReceipts) -> Self {
        Self {
            period: receipts.resolve_tick,
            wage_shares: receipts.wage_shares.clone(),
            fund_payments: receipts.fund_payments.clone(),
        }
    }

    /// The two families of the period `prepared` closed, where its campaign keeps a strike fund in a world
    /// that weighs the pay fight. Any other close reads nothing, so it decodes nothing more.
    ///
    /// # Errors
    /// The refusal of the close's own receipt bytes.
    pub(crate) fn of_close(
        prepared: &PreparedMaterialWorld,
    ) -> Result<Option<Self>, MaterialWorldError> {
        let register = prepared.register();
        let keeps_a_fund = register.pay_fight().is_some()
            && register
                .organizer_config()
                .is_some_and(|config| config.strike.is_some() && config.collection.is_some());
        if !keeps_a_fund {
            return Ok(None);
        }
        material_world::decode_material_receipts(prepared.receipt_bytes())
            .map(|receipts| Some(Self::of(&receipts)))
    }
}

/// What the organization's own fund took in dues and paid in strike pay in the period `receipts` are of. A
/// household whose share of wages took nothing paid no dues. None where the campaign offers no call, the
/// organization has no account of its own, the world does not weigh the pay fight, a row is of another period,
/// or a sum does not fit.
pub(super) fn closed(
    config: &OrganizerConfig,
    section: Option<&PayFightRegister>,
    receipts: &ClosedFundReceipts,
) -> Option<OrganizerStrikeFundClosed> {
    config.strike?;
    let collection = config.collection.as_ref()?;
    section?;
    let organization = OrganizationAccountId::from_bytes(collection.organization_account_id);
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
            figures.dues_households = figures.dues_households.checked_add(1)?;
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
        figures.strike_pay_households = figures.strike_pay_households.checked_add(1)?;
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
    period: u64,
    receipts: Option<&ClosedFundReceipts>,
) {
    let Some(notice) = notice else {
        return;
    };
    let Some(figures) = receipts
        .filter(|receipts| receipts.period == period)
        .and_then(|receipts| closed(config, section, receipts))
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

/// Whether the closed period's figures on a disclosed notice are those of `receipts`. A notice that carries
/// none claims nothing.
pub(super) fn closed_answers(
    config: &OrganizerConfig,
    section: Option<&PayFightRegister>,
    receipts: &ClosedFundReceipts,
    disclosed: Option<&OrganizerStrikeNotice>,
) -> bool {
    disclosed
        .and_then(|notice| notice.fund)
        .and_then(|fund| fund.closed)
        .is_none_or(|figures| closed(config, section, receipts) == Some(figures))
}

/// The fund's cash and the orders on it for the period that opens: the member households ordered to pay dues,
/// and the strike pay ordered, by household and in money. None where the campaign offers no call, the
/// organization has no account of its own, the world does not weigh the pay fight, or it holds no money.
///
/// Dues are a share of wages the period has yet to pay, so no order names their amount, and the register keeps
/// no receipt of a closed period: [`closed`] reads what the dues of the period that closed took.
pub(super) fn disclosed(
    config: &OrganizerConfig,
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
    let orders = section.orders();
    let dues_households = orders
        .into_iter()
        .flat_map(|orders| &orders.wage_shares)
        .filter(|order| order.organization == organization)
        .count();
    let mut strike_pay_households: u32 = 0;
    let mut strike_pay_micros: i128 = 0;
    for order in orders
        .into_iter()
        .flat_map(|orders| &orders.fund_payments)
        .filter(|order| order.organization == organization)
    {
        strike_pay_households = strike_pay_households.checked_add(1)?;
        strike_pay_micros = strike_pay_micros.checked_add(order.amount.micro_units())?;
    }
    Some(OrganizerStrikeFundFlows {
        period: state.period,
        cash_micros,
        dues_households: u32::try_from(dues_households).ok()?,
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
    use babylon_practice_contract::{
        OrganizerCollectionMandate, OrganizerConfig, OrganizerGiftConsent, OrganizerStrikeFund,
        OrganizerStrikeFundClosed, OrganizerStrikeFundFlows, OrganizerStrikeNotice,
        OrganizerStrikeTerms,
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
            disclosed(&config, state, Some(&opening)),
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
            disclosed(&config, state, None),
            None,
            "a world that does not weigh the pay fight orders nothing on the fund"
        );
        let mut no_account = config.clone();
        no_account.collection = None;
        assert_eq!(
            disclosed(&no_account, state, Some(&opening)),
            None,
            "an organization with no account of its own has no fund"
        );
        let mut no_call = config;
        no_call.strike = None;
        assert_eq!(
            disclosed(&no_call, state, Some(&opening)),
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
            disclosed(&config, state, Some(&ordered)),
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
            closed(&config, Some(&opening), &receipts),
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
            closed(&config, None, &receipts),
            None,
            "a world that does not weigh the pay fight has no receipt on the fund"
        );
        let mut no_account = config.clone();
        no_account.collection = None;
        assert_eq!(closed(&no_account, Some(&opening), &receipts), None);
        let mut no_call = config;
        no_call.strike = None;
        assert_eq!(closed(&no_call, Some(&opening), &receipts), None);
    }

    #[test]
    fn the_notice_carries_the_closed_period_only_for_the_period_the_view_is_of() {
        let session = session();
        let (organization, _) = fund(&session);
        let config = calling(&session, organization);
        let member = FinalDemandPrincipalId::from_bytes([9; 32]);
        let receipts = receipts_of_a_close(member, organization);
        let opening = PayFightRegister::opening();
        let figures = closed(&config, Some(&opening), &receipts);
        let bare = OrganizerStrikeNotice {
            call: None,
            pay: None,
            fund: None,
        };
        let mut notice = Some(bare);
        disclose_closed(&mut notice, &config, Some(&opening), 4, Some(&receipts));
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
            disclose_closed(&mut notice, &config, Some(&opening), period, held);
            assert_eq!(
                notice,
                Some(bare),
                "receipts of another period, or none, disclose nothing"
            );
        }
        let mut absent = None;
        disclose_closed(&mut absent, &config, Some(&opening), 4, Some(&receipts));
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
        let figures = closed(&config, Some(&opening), &receipts).expect("the close's figures");
        assert!(closed_answers(
            &config,
            Some(&opening),
            &receipts,
            notice(None).as_ref()
        ));
        assert!(closed_answers(&config, Some(&opening), &receipts, None));
        assert!(closed_answers(
            &config,
            Some(&opening),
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
                &receipts,
                notice(Some(richer)).as_ref()
            ),
            "a figure the receipts do not hold is refused"
        );
    }
}
