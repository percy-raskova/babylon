//! The strike fund's money as a period opens (ADR323 PF3): what the organization's account holds, and what the
//! last close's weighings ordered for the period. The practice contract holds no money, so the notice of the call
//! carries these only where this module discloses them.

use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitState, OrganizationAccountId,
};
use babylon_practice_contract::{OrganizerConfig, OrganizerStrikeFundFlows};
use babylon_tick::material_world::PayFightRegister;

/// The fund's cash and the orders on it for the period that opens: the member households ordered to pay dues,
/// and the strike pay ordered, by household and in money. None where the campaign offers no call, the
/// organization has no account of its own, the world does not weigh the pay fight, or it holds no money.
///
/// Dues are a share of wages the period has yet to pay, so no order names their amount, and the register keeps
/// no receipt of a closed period: what the dues of a past period took is not disclosed.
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
    use super::disclosed;
    use crate::organizer_aid_fixture as fixture;
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        AccountId, CircuitAccounting, FinalDemandPrincipalId, FundPaymentOrder,
        OrganizationAccountId, PayFightBook, PeriodOrders, WageShareOrder,
    };
    use babylon_practice_contract::{
        OrganizerCollectionMandate, OrganizerConfig, OrganizerGiftConsent,
        OrganizerStrikeFundFlows, OrganizerStrikeTerms,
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
}
