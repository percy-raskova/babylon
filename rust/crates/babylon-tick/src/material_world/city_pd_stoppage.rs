//! City PD opens a case from a stoppage in its period (ADR344 R3, PER-403).
//!
//! The State's node watch-the-workplace sets the tag `state-cases-from-strikes`. While the State
//! holds it as City PD's period opens, a call of a stoppage standing at a workplace that City
//! PD's file links to the organization opens one case, once for each call. The node the State
//! adopts at a close opens cases from the next period.
//!
//! The organization puts its call at the workplace, in the open: its people stop work there.
//! City PD reads the call that stands when its period resolves, after the organizer's period of
//! the same tick, and nothing of what the call asks. Its file links the workplace to the
//! organization when it holds a case on the workplace whose public record its detention file
//! shows to name a member of the organization, so a campaign that keeps no detention file
//! opens no such case.

use babylon_practice_contract::{
    CityPdCase, CityPdDetentionRecord, ObservedStoppage, OrganizerConfig, OrganizerState,
    StateTreeRecord, StoppageCaseBasis,
};

use super::city_pd_detention::DetentionSubject;
use super::CityPdRegisterError;

/// The call standing at the organization's own workplace, as City PD observes it: where it stands
/// and the period it was put, and never what it asks. None where no call stands there: City PD's
/// file links only that workplace to the organization, so a call elsewhere opens no case
/// (ADR349 R4).
#[must_use]
pub fn observed_stoppage(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Option<ObservedStoppage> {
    let terms = config.strike?;
    let call = state
        .standing_calls()
        .find(|call| call.workplace.is_none())?;
    Some(ObservedStoppage {
        site_id: terms.site_id,
        unit_id: terms.unit_id,
        called_period: call.called_period,
    })
}

/// What City PD reads when its period resolves and a call may stand.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StoppageWatch<'a> {
    pub(crate) campaign_id: [u8; 16],
    /// The State's tree as City PD's period opened, when the campaign plays it.
    pub(crate) tree: Option<&'a StateTreeRecord>,
    /// City PD's detention file after the period's records were filed, when the campaign keeps one.
    pub(crate) detention: Option<&'a CityPdDetentionRecord>,
    /// The organization and its workplace, when the campaign has an organization book.
    pub(crate) subject: Option<&'a DetentionSubject>,
    /// The call standing at the workplace, if one stands.
    pub(crate) stoppage: Option<ObservedStoppage>,
}

/// Open City PD's case from the stoppage `watch` shows, in `period`, and keep `cases` in case
/// order. Returns whether a case opened.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::History`] when the call was put after `period` or the case's
/// identity cannot be formed.
pub(crate) fn open_case(
    cases: &mut Vec<CityPdCase>,
    watch: &StoppageWatch<'_>,
    period: u64,
) -> Result<bool, CityPdRegisterError> {
    let (Some(tree), Some(detention), Some(subject), Some(stoppage)) =
        (watch.tree, watch.detention, watch.subject, watch.stoppage)
    else {
        return Ok(false);
    };
    let opened = babylon_practice_contract::stoppage_case(
        &StoppageCaseBasis {
            campaign_id: watch.campaign_id,
            holding: &tree.holding,
            cases,
            records: &detention.records,
            organization_id: subject.organization_id,
            workplace_id: subject.workplace_id,
        },
        &stoppage,
        period,
    )
    .map_err(|_| CityPdRegisterError::History)?;
    let Some(case) = opened else {
        return Ok(false);
    };
    cases.push(case);
    cases.sort_by_key(|case| case.case_id);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use babylon_practice_contract::{
        CityPdCaseSource, CityPdCaseStatus, DetentionTerms, DocumentedRecord, EventCost,
        OrganizationMemberId, StateTreeMemory, TreeNodeId, DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
    };

    use super::super::state_tree_turn::tests as tree_fixture;
    use super::*;

    const ORGANIZATION: u64 = 77;
    const WORKPLACE: u64 = 41;

    fn subject() -> DetentionSubject {
        DetentionSubject {
            organization_id: ORGANIZATION,
            workplace_id: WORKPLACE,
            organizer_member: OrganizationMemberId::derive(ORGANIZATION, [1; 32]).to_bytes(),
            members: None,
        }
    }

    /// The State's tree holding the line through `last`.
    fn tree(last: &str) -> StateTreeRecord {
        let catalog = babylon_practice_contract::state_tree_catalog();
        let mut record = tree_fixture::opening();
        for slug in [DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE] {
            record.holding = babylon_practice_contract::adopt(
                &catalog,
                &record.holding,
                &TreeNodeId::new(slug).expect("an authored slug"),
                EventCost {
                    hours: 100_000,
                    money_micros: 1_000_000_000_000,
                },
            )
            .expect("the line adopts in order");
            if slug == last {
                break;
            }
        }
        StateTreeRecord {
            memory: StateTreeMemory::default(),
            ..record
        }
    }

    /// City PD's file with the fixture case's record naming one member of the organization.
    fn file(cases: &[CityPdCase]) -> CityPdDetentionRecord {
        let mut record = CityPdDetentionRecord::opening(DetentionTerms {
            price: EventCost::default(),
            support_hourly_micros: 0,
        });
        record.records = vec![DocumentedRecord {
            member: OrganizationMemberId::derive(ORGANIZATION, [5; 32]),
            record: cases[0].source_id,
            organization_id: ORGANIZATION,
            acquired_period: 0,
        }];
        record
    }

    const fn call(called_period: u64) -> ObservedStoppage {
        ObservedStoppage {
            site_id: [3; 32],
            unit_id: [4; 32],
            called_period,
        }
    }

    #[test]
    fn a_standing_call_at_the_linked_workplace_opens_one_case_while_the_node_is_held() {
        let mut cases = tree_fixture::open_cases(1);
        let detention = file(&cases);
        let held = tree(WATCH_THE_WORKPLACE);
        let subject = subject();
        let watch = StoppageWatch {
            campaign_id: [1; 16],
            tree: Some(&held),
            detention: Some(&detention),
            subject: Some(&subject),
            stoppage: Some(call(5)),
        };
        assert_eq!(open_case(&mut cases, &watch, 5), Ok(true));
        assert_eq!(cases.len(), 2);
        assert!(
            cases
                .windows(2)
                .all(|pair| pair[0].case_id < pair[1].case_id),
            "the register keeps its cases in case order"
        );
        let opened = cases
            .iter()
            .find(|case| case.source_kind == CityPdCaseSource::ObservedStoppage)
            .expect("the case opened from the stoppage");
        assert_eq!(
            (
                opened.subject_id,
                opened.observed_period,
                opened.acquired_period
            ),
            (WORKPLACE, 5, 5)
        );
        assert_eq!(opened.status, CityPdCaseStatus::Open);
        // The call stands for a second period: it has its case.
        assert_eq!(open_case(&mut cases, &watch, 6), Ok(false));
        assert_eq!(cases.len(), 2);
        // The organization calls again later: a new stoppage, a new case.
        let again = StoppageWatch {
            stoppage: Some(call(9)),
            ..watch
        };
        assert_eq!(open_case(&mut cases, &again, 9), Ok(true));
        assert_eq!(cases.len(), 3);
    }

    #[test]
    fn nothing_opens_without_the_node_the_file_the_organization_or_a_call() {
        let cases = tree_fixture::open_cases(1);
        let detention = file(&cases);
        let held = tree(WATCH_THE_WORKPLACE);
        let detain_only = tree(DETAIN_KNOWN_ORGANIZERS);
        let subject = subject();
        let watch = StoppageWatch {
            campaign_id: [1; 16],
            tree: Some(&held),
            detention: Some(&detention),
            subject: Some(&subject),
            stoppage: Some(call(5)),
        };
        let unlinked = CityPdDetentionRecord {
            records: vec![],
            ..detention.clone()
        };
        for (reason, refused) in [
            (
                "the State holds detain-known-organizers and not watch-the-workplace",
                StoppageWatch {
                    tree: Some(&detain_only),
                    ..watch
                },
            ),
            (
                "the campaign does not play the State's tree",
                StoppageWatch {
                    tree: None,
                    ..watch
                },
            ),
            (
                "the campaign keeps no detention file",
                StoppageWatch {
                    detention: None,
                    ..watch
                },
            ),
            (
                "the file names no member of the organization",
                StoppageWatch {
                    detention: Some(&unlinked),
                    ..watch
                },
            ),
            (
                "the campaign has no organization book",
                StoppageWatch {
                    subject: None,
                    ..watch
                },
            ),
            (
                "no call stands",
                StoppageWatch {
                    stoppage: None,
                    ..watch
                },
            ),
        ] {
            let mut same = cases.clone();
            assert_eq!(open_case(&mut same, &refused, 5), Ok(false), "{reason}");
            assert_eq!(same, cases, "{reason}");
        }
        let mut same = cases.clone();
        assert_eq!(
            open_case(&mut same, &watch, 4),
            Err(CityPdRegisterError::History),
            "a call put after the period is no history"
        );
    }
}
