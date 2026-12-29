//! The `[street]` table (ADR490): a county's street economy, its figures, and who runs and supplies its trade.

use super::NationalGamePolicyError as Error;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use serde::Deserialize;
use std::collections::BTreeMap;

/// A county's street economy as the game opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameStreetPolicy {
    pub county: CountyGeoid,
    /// In basis points, in the order of `babylon_tick::street::FIGURES`: of what buyers pay, the sellers' part and the
    /// part of whoever runs the trade; of what people lack, the most that selling makes up; of what they still lack,
    /// the part they take; the part of that from shops; and of all pay, what employers keep by paying under the legal minimum.
    pub figures: [u64; 6],
    /// The hours on the street that go with the arrests the county's jail opens with (ADR491).
    pub hours_known: u64,
    /// What an hour on the street brings.
    pub hour_pay: Currency,
    /// The household group that runs the trade, by its budget label.
    pub runners: String,
    /// Where the households that supply it live.
    pub supplier: EconomicLocation,
    /// The part of each household group's adults who have a felony record as the game opens, in basis points, by the
    /// group's budget label (ADR495).
    pub record_bps: BTreeMap<String, u64>,
}

/// Who has a felony record as the game opens (ADR495). No count says it by kind of household, so it is the national
/// share of Black adults and that of everyone else, by the part of each kind's people who are Black.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecord {
    black_bps: u64,
    other_bps: u64,
    source: String,
    black_share_bps: BTreeMap<String, u64>,
    black_share_source: String,
}

impl RawRecord {
    /// The part of each group's adults with a record, to the nearest basis point.
    fn admit(self) -> Option<BTreeMap<String, u64>> {
        let share = |bps: &u64| *bps <= 10_000;
        let sound = [&self.black_bps, &self.other_bps].into_iter().all(share)
            && self.black_share_bps.values().all(share)
            && !self.black_share_bps.is_empty()
            && [&self.source, &self.black_share_source]
                .iter()
                .all(|text| !text.trim().is_empty());
        sound.then(|| {
            self.black_share_bps
                .into_iter()
                .map(|(label, black)| {
                    let parts = black * self.black_bps + (10_000 - black) * self.other_bps;
                    (label, (parts + 5_000) / 10_000)
                })
                .collect()
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawStreet {
    evidence_class: String,
    county: String,
    sellers_bps: u64,
    runners_bps: u64,
    split_source: String,
    runners: String,
    supplier: EconomicLocation,
    selling_bps: u64,
    taken_bps: u64,
    shops_bps: u64,
    /// Whole dollars.
    hour_pay_usd: u64,
    hour_pay_source: String,
    stolen_pay_bps: u64,
    stolen_pay_source: String,
    hours_known: u64,
    hours_known_source: String,
    record: RawRecord,
}

impl RawStreet {
    /// The table admitted: its shares whole, every figure with its source, its supplier outside the counties.
    pub(super) fn admit(self) -> Result<GameStreetPolicy, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        let county = CountyGeoid::try_from(self.county.as_str()).map_err(|_| Error::Location)?;
        let sources = [
            &self.split_source,
            &self.hour_pay_source,
            &self.stolen_pay_source,
            &self.hours_known_source,
        ];
        let sound = sources.iter().all(|text| !text.trim().is_empty())
            && self.sellers_bps > 0
            && self.sellers_bps.saturating_add(self.runners_bps) <= 10_000
            && [
                self.selling_bps,
                self.taken_bps,
                self.shops_bps,
                self.stolen_pay_bps,
            ]
            .into_iter()
            .all(|share| share <= 10_000)
            && self.hours_known > 0
            && (1..=1_000).contains(&self.hour_pay_usd)
            && matches!(self.supplier, EconomicLocation::Foreign(_));
        let record_bps = self.record.admit().filter(|_| sound);
        let record_bps = record_bps.ok_or_else(|| Error::Profile("street".into()))?;
        Ok(GameStreetPolicy {
            county,
            figures: [
                self.sellers_bps,
                self.runners_bps,
                self.selling_bps,
                self.taken_bps,
                self.shops_bps,
                self.stolen_pay_bps,
            ],
            hours_known: self.hours_known,
            hour_pay: Currency::from_micro_units(i128::from(self.hour_pay_usd) * 1_000_000),
            runners: self.runners,
            supplier: self.supplier,
            record_bps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = r#"
evidence_class = "Designed"
county = "26163"
sellers_bps = 5000
runners_bps = 2500
split_source = "a source"
runners = "earning-owner"
supplier = "foreign:mexico"
selling_bps = 4000
taken_bps = 2500
shops_bps = 1000
hour_pay_usd = 7
hour_pay_source = "a source"
stolen_pay_bps = 14
stolen_pay_source = "a source"
hours_known = 3900000
hours_known_source = "a source"

[record]
black_bps = 2342
other_bps = 592
source = "a source"
black_share_bps = { earning-owner = 1466, no-earner-nonowner = 5447 }
black_share_source = "a source"
"#;

    fn admitted(table: &str) -> Result<GameStreetPolicy, Error> {
        let raw: RawStreet = toml::from_str(table).expect("the table's shape");
        raw.admit()
    }

    #[test]
    fn a_street_admits_its_figures_in_order() {
        let policy = admitted(TABLE).expect("the table is sound");
        assert_eq!(policy.figures, [5_000, 2_500, 4_000, 2_500, 1_000, 14]);
        assert_eq!(policy.hour_pay, Currency::from_micro_units(7_000_000));
    }

    #[test]
    fn a_street_that_does_not_add_up_is_refused() {
        for (sound, broken) in [
            ("sellers_bps = 5000", "sellers_bps = 0"),
            ("runners_bps = 2500", "runners_bps = 5001"),
            ("selling_bps = 4000", "selling_bps = 10001"),
            ("taken_bps = 2500", "taken_bps = 10001"),
            ("hour_pay_usd = 7", "hour_pay_usd = 0"),
            ("hours_known = 3900000", "hours_known = 0"),
            ("split_source = \"a source\"", "split_source = \" \""),
            ("foreign:mexico", "county:26125"),
            ("\"Designed\"", "\"Observed\""),
        ] {
            assert_eq!(TABLE.matches(sound).count(), 1, "{sound}");
            assert!(admitted(&TABLE.replace(sound, broken)).is_err(), "{broken}");
        }
    }
}
