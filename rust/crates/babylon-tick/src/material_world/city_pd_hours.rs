//! The grant is a ceiling on the force's payroll. Its office can pay even fewer
//! hours after its other bills. Measure that once, as the period closes.

use super::CityPdRegisterError as Error;
use crate::material_world::state_tree_turn;
use babylon_material_circuit::{
    LaborCapacityRow, LaborUseReceipt, MaterialCircuitState, MaterialCircuitTransition,
};
use babylon_practice_contract::{CityPdConfig, EventCost};

/// Kept only when the workplace paid a smaller fraction than the county sent.
/// The opening and the wage receipts are no longer available after a checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OfficeHours {
    pub(super) funded: u64,
    pub(super) normal: u64,
}

impl OfficeHours {
    pub(super) fn share(self) -> (i128, i128) {
        (i128::from(self.funded), i128::from(self.normal))
    }

    /// Neither a second payment nor a second cut when the same shortfall is
    /// already reflected in the county's appropriation.
    pub(super) fn binds(self, grant: (i128, i128)) -> Result<bool, Error> {
        let (paid, asked) = grant;
        if self.normal == 0
            || self.funded > self.normal
            || asked <= 0
            || !(0..=asked).contains(&paid)
        {
            return Err(Error::Payroll);
        }
        let (funded, normal) = self.share();
        Ok(funded.checked_mul(asked).ok_or(Error::Limit)?
            < normal.checked_mul(paid).ok_or(Error::Limit)?)
    }

    pub(super) fn at_close(
        config: &CityPdConfig,
        opening: &MaterialCircuitState,
        close: &MaterialCircuitTransition,
    ) -> Result<Option<Self>, Error> {
        let Some(grant) = state_tree_turn::force_share(config, &close.state) else {
            return Ok(None);
        };
        Self::measured(
            config,
            opening.period,
            &opening.labor,
            &close.labor_use,
            grant,
        )
    }

    fn measured(
        config: &CityPdConfig,
        period: u64,
        capacity: &[LaborCapacityRow],
        receipts: &[LaborUseReceipt],
        grant: (i128, i128),
    ) -> Result<Option<Self>, Error> {
        // The whole is the crew of the game's first period, so an office that
        // has let people go pays fewer officers too. A campaign that did not
        // count that crew measures against the period's own, before any hours
        // are withheld, added or cut from the attendance plan. Paid idle
        // counts. Unpaid family work, working owners and the investigator's
        // visit do not.
        let mut shifts = capacity.iter().filter(|row| {
            row.period == period
                && row.site_id.as_bytes() == config.payroll_site_account_id
                && row.unit_id.as_bytes() == config.labor_unit_id
        });
        let mut wages = receipts.iter().filter(|row| {
            row.period == period
                && row.site_id.as_bytes() == config.payroll_site_account_id
                && row.unit_id.as_bytes() == config.labor_unit_id
        });
        let hours = match (shifts.next(), wages.next()) {
            (None, None) if capacity.is_empty() && receipts.is_empty() => return Ok(None),
            // An empty shift cannot staff a patrol, even with a full grant.
            (Some(shift), _) if shift.available == 0 => Self {
                funded: 0,
                normal: 1,
            },
            (Some(shift), Some(wage)) => {
                let normal = config
                    .payroll_site_hours
                    .filter(|hours| *hours > 0)
                    .unwrap_or(shift.available);
                Self {
                    funded: wage.funded_hours.min(normal),
                    normal,
                }
            }
            _ => return Err(Error::Payroll),
        };
        if shifts.next().is_some() || wages.next().is_some() {
            return Err(Error::Payroll);
        }
        Ok(hours.binds(grant)?.then_some(hours))
    }
}

/// The time of `config`'s officers that is paid for: the share its office could pay where that is less than `grant`, the
/// county's own, and the grant's otherwise.
pub(super) fn paid_time(
    config: &CityPdConfig,
    office: Option<OfficeHours>,
    grant: Option<(i128, i128)>,
) -> Result<EventCost, Error> {
    state_tree_turn::force_budget_paid(config, office.map(OfficeHours::share).or(grant))
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::{SiteId, UnitId};

    fn office() -> (CityPdConfig, LaborCapacityRow, LaborUseReceipt) {
        let pd = state_tree_turn::tests::config(100);
        let site_id = SiteId::from_bytes(pd.payroll_site_account_id);
        let unit_id = UnitId::from_bytes(pd.labor_unit_id);
        let shift = LaborCapacityRow {
            site_id,
            unit_id,
            period: 12,
            available: 40_000,
        };
        let wage = LaborUseReceipt {
            site_id,
            unit_id,
            period: 12,
            available_hours: 38_000,
            planned_hours: 30_000,
            unplanned_hours: 8_000,
            funded_hours: 20_000,
            unfunded_hours: 9_000,
            non_wage_hours: 1_000,
            used_hours: 18_000,
            paid_idle_hours: 3_000,
            unpaid_idle_hours: 0,
        };
        (pd, shift, wage)
    }

    #[test]
    fn a_fully_funded_grant_cannot_staff_unpaid_shifts() {
        let (pd, shift, wage) = office();
        let mut elsewhere = wage.clone();
        elsewhere.site_id = SiteId::from_bytes([19; 32]);
        let mut earlier = wage.clone();
        earlier.period -= 1;
        let mut different_unit = wage.clone();
        different_unit.unit_id = UnitId::from_bytes([8; 32]);
        let receipts = [elsewhere, earlier, different_unit, wage];
        let grant = (pd.payroll_micros, pd.payroll_micros);
        let hours = OfficeHours::measured(&pd, 12, &[shift], &receipts, grant)
            .expect("one office")
            .expect("its attendance binds");
        let budget = state_tree_turn::force_budget_paid(&pd, Some(hours.share())).expect("budget");
        assert_eq!(budget.hours, 50 * 160);
        assert_eq!(budget.money_micros, pd.payroll_micros / 2);
    }

    /// The county granted all that was asked and the office could pay half of its shifts: half the officers are out.
    #[test]
    fn the_street_has_the_officers_the_office_paid_and_not_those_the_county_granted() {
        let (pd, shift, wage) = office();
        let whole = (pd.payroll_micros, pd.payroll_micros);
        let limited = OfficeHours::measured(&pd, 12, &[shift], &[wage], whole).expect("one office");
        let hours = |office, grant| paid_time(&pd, office, grant).expect("a time").hours;
        assert_eq!(hours(limited, Some(whole)), 50 * 160);
        assert_eq!(hours(None, Some(whole)), 100 * 160);
        assert_eq!(hours(None, Some((1, 4))), 25 * 160);
    }

    #[test]
    fn the_smaller_paid_share_binds_once_and_a_recovery_clears_the_cap() {
        let (pd, shift, mut wage) = office();
        let capacity = [shift];
        let read = |wage: &LaborUseReceipt, grant| {
            OfficeHours::measured(&pd, 12, &capacity, std::slice::from_ref(wage), grant)
                .expect("one office")
                .map(OfficeHours::share)
        };
        assert_eq!(read(&wage, (3, 4)), Some((20_000, 40_000)));
        assert_eq!(read(&wage, (1, 2)), None);
        assert_eq!(read(&wage, (1, 4)), None);
        wage.funded_hours = 0;
        assert_eq!(read(&wage, (1, 1)), Some((0, 40_000)));
        wage.funded_hours = 40_000;
        assert_eq!(read(&wage, (1, 1)), None);
    }

    /// An office that let half its crew go and pays everyone who stayed still pays half its officers.
    #[test]
    fn an_office_that_let_people_go_pays_fewer_officers() {
        let (mut pd, mut shift, mut wage) = office();
        pd.payroll_site_hours = Some(40_000);
        let whole = (pd.payroll_micros, pd.payroll_micros);
        let read = |pd: &CityPdConfig, shift: &LaborCapacityRow, wage: &LaborUseReceipt| {
            OfficeHours::measured(
                pd,
                12,
                std::slice::from_ref(shift),
                std::slice::from_ref(wage),
                whole,
            )
            .expect("one office")
            .map(OfficeHours::share)
        };
        shift.available = 20_000;
        wage.funded_hours = 20_000;
        let half = read(&pd, &shift, &wage);
        assert_eq!(half, Some((20_000, 40_000)));
        let budget = state_tree_turn::force_budget_paid(&pd, half).expect("budget");
        assert_eq!(budget.hours, 50 * 160);
        // Hired back past its first crew, it pays the whole force and no more.
        shift.available = 50_000;
        wage.funded_hours = 45_000;
        assert_eq!(read(&pd, &shift, &wage), None);
        // A campaign that never counted its first crew keeps the period's own.
        pd.payroll_site_hours = None;
        assert_eq!(read(&pd, &shift, &wage), Some((45_000, 50_000)));
    }

    #[test]
    fn a_modeled_office_requires_one_matching_receipt() {
        let (pd, mut shift, wage) = office();
        let read = |shift: &LaborCapacityRow, rows: &[LaborUseReceipt]| {
            OfficeHours::measured(&pd, 12, std::slice::from_ref(shift), rows, (1, 1))
        };
        assert_eq!(read(&shift, &[]), Err(Error::Payroll));
        assert_eq!(read(&shift, &[wage.clone(), wage]), Err(Error::Payroll));
        shift.available = 0;
        assert_eq!(
            read(&shift, &[])
                .expect("zero shift")
                .map(OfficeHours::share),
            Some((0, 1))
        );
        assert_eq!(OfficeHours::measured(&pd, 12, &[], &[], (1, 1)), Ok(None));
    }
}
