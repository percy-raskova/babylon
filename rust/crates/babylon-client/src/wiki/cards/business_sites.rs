//! Business sites: the opening member sites the owning company reports.
//!
//! One card over the captured company opening statements: the read must belong
//! to the page's committed foundation, and the bound site must select exactly
//! one owning company from the returned member rows. The workplaces go by name;
//! zero or several owners say what is missing instead of guessing one.

use babylon_material_circuit::SiteId;
use babylon_persistence::company_statements::{
    CompanyOpening, CompanyOpeningReport, EliminatedMember,
};
use babylon_persistence::ArchiveSubjectKind;
use std::cmp::Reverse;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Which other workplaces does its company own?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-sites");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the opening report names no single owning company.
const NO_SINGLE_OWNER: &str =
    "The opening report names no single owning company for the bound site.";

/// The refusal when the returned opening report belongs to another capture.
const FOUNDATION_DRIFT: &str =
    "The report of who owns what was made for another game than this page's.";

/// The refusal when the page's company binding disagrees with the member scan.
const COMPANY_MISMATCH: &str =
    "This page and the report of who owns what name different companies as the owner.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    match reader.company_opening_statements(request.campaign) {
        Ok(report) => opening_outcome(&report, request, site),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// Bind the returned report to the page identity, select the one owning
/// company from its member rows, and compose that company's sites.
#[must_use]
fn opening_outcome(
    report: &CompanyOpeningReport,
    request: &CardRequest,
    site: SiteId,
) -> CardOutcome {
    if report.foundation != request.foundation {
        return CardOutcome::Refused(FOUNDATION_DRIFT.to_owned());
    }
    let Some(company) = single_owner(report, site) else {
        return CardOutcome::Missing(NO_SINGLE_OWNER.to_owned());
    };
    if request
        .workplace_company
        .is_some_and(|bound| bound != company.company)
    {
        return CardOutcome::Refused(COMPANY_MISMATCH.to_owned());
    }
    CardOutcome::Rows(compose(company, site))
}

/// The one company whose members carry the site; zero or several owners are
/// absent rather than an arbitrary pick.
#[must_use]
fn single_owner(report: &CompanyOpeningReport, site: SiteId) -> Option<&CompanyOpening> {
    let mut owners = report
        .companies
        .iter()
        .filter(|company| company.members.iter().any(|member| member.site == site));
    let owner = owners.next()?;
    owners.next().is_none().then_some(owner)
}

/// The most workplaces the card lists. A national company holds hundreds.
const LISTED: usize = 12;

/// Pure composition: the company heading, then the bound workplace, then the company's others by their opening
/// cash, the most first, and how many more there are.
#[must_use]
pub(crate) fn compose(company: &CompanyOpening, bound_site: SiteId) -> Vec<Vec<DossierSegment>> {
    let mut members: Vec<_> = company.members.iter().collect();
    // The sort keeps the returned order among equals.
    members.sort_by_key(|member| {
        (
            member.site != bound_site,
            Reverse(member.cash.micro_units()),
        )
    });
    let mut rows = vec![vec![
        DossierSegment {
            text: "Company  ".to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: company_label(company),
            tone: DossierTone::Gold,
        },
    ]];
    rows.extend(
        members
            .iter()
            .take(LISTED)
            .map(|member| member_row(member, bound_site)),
    );
    if let Some(more) = members.len().checked_sub(LISTED).filter(|more| *more > 0) {
        rows.push(vec![DossierSegment {
            text: format!(
                "and {} more workplaces",
                human_numbers::grouped(u128::try_from(more).unwrap_or(u128::MAX))
            ),
            tone: DossierTone::BoneDim,
        }]);
    }
    rows
}

/// The modeled company label, exactly as its key spells it.
///
/// The key separates its words with a middle dot the exact-role font does not
/// carry; the ASCII pipe keeps the same words in the same order.
fn company_label(company: &CompanyOpening) -> String {
    company.key.label().replace('\u{00b7}', "|")
}

/// One member row: the workplace's name, its opening cash and what the company put into it, with the bound site
/// marked by identity alone.
fn member_row(member: &EliminatedMember, bound_site: SiteId) -> Vec<DossierSegment> {
    let mut row = vec![
        DossierSegment {
            text: format!("{}  ", member.name),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: "opening cash  ".to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: human_numbers::money(member.cash.micro_units()),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: " | the company's investment  ".to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: human_numbers::money(member.investment.micro_units()),
            tone: DossierTone::Bone,
        },
    ];
    if member.site == bound_site {
        row.push(DossierSegment {
            text: " (this workplace)".to_owned(),
            tone: DossierTone::Gold,
        });
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_kernel::currency::Currency;
    use babylon_kernel::economic_identity::EconomicFunction;
    use babylon_material_circuit::CompanyId;
    use babylon_persistence::company_statements::CompanyBalance;
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::national_economy::companies::{CompanyBand, CompanyKey};
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    fn member(site_byte: u8, cash: i128, investment: i128) -> EliminatedMember {
        EliminatedMember {
            site: SiteId::from_bytes([site_byte; 32]),
            name: format!("County {site_byte}: Business services (private)"),
            cash: money(cash),
            investment: money(investment),
        }
    }

    fn company(company_byte: u8, members: Vec<EliminatedMember>) -> CompanyOpening {
        CompanyOpening {
            company: CompanyId::from_bytes([company_byte; 32]),
            key: CompanyKey {
                function: EconomicFunction::BusinessServices,
                band: CompanyBand::FirstNational,
                experiment_partition: None,
            },
            parent: CompanyBalance::default(),
            subsidiaries: CompanyBalance::default(),
            eliminated_member_investment: money(0),
            consolidated: CompanyBalance::default(),
            members,
        }
    }

    fn report(foundation: [u8; 32], companies: Vec<CompanyOpening>) -> CompanyOpeningReport {
        CompanyOpeningReport {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            foundation,
            companies,
        }
    }

    fn request() -> CardRequest {
        CardRequest {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn a_company_s_workplaces_go_by_name_with_the_bound_one_first() {
        let company = company(
            1,
            vec![
                member(9, 0, 0),
                member(4, 1_500_000, 250_000),
                member(5, 91_102_923_453_438, 0),
            ],
        );
        let rows: Vec<_> = compose(&company, SiteId::from_bytes([4; 32]))
            .iter()
            .map(|row| row_text(row))
            .collect();
        assert_eq!(
            rows,
            [
                "Company  Business services | National 1",
                "County 4: Business services (private)  opening cash  $1.50 | the company's investment  $0.25 (this workplace)",
                "County 5: Business services (private)  opening cash  $91.1 million | the company's investment  $0.00",
                "County 9: Business services (private)  opening cash  $0.00 | the company's investment  $0.00",
            ]
        );
    }

    #[test]
    fn a_company_of_many_workplaces_lists_a_dozen_and_counts_the_rest() {
        let members = (1..=20).map(|site| member(site, 0, 0)).collect();
        let rows = compose(&company(1, members), SiteId::from_bytes([15; 32]));
        assert_eq!(rows.len(), 1 + LISTED + 1);
        assert!(row_text(&rows[1]).starts_with("County 15: "));
        assert_eq!(row_text(&rows[LISTED + 1]), "and 8 more workplaces");
    }

    #[test]
    fn an_unowned_site_is_a_named_missing_owner() {
        let report = report([0xab; 32], vec![company(1, vec![member(9, 0, 0)])]);
        assert_eq!(
            opening_outcome(&report, &request(), SiteId::from_bytes([4; 32])),
            CardOutcome::Missing(NO_SINGLE_OWNER.to_owned())
        );
    }

    #[test]
    fn two_companies_claiming_one_site_are_a_named_missing_owner() {
        let report = report(
            [0xab; 32],
            vec![
                company(1, vec![member(4, 0, 0)]),
                company(2, vec![member(4, 0, 0)]),
            ],
        );
        assert_eq!(
            opening_outcome(&report, &request(), SiteId::from_bytes([4; 32])),
            CardOutcome::Missing(NO_SINGLE_OWNER.to_owned())
        );
    }

    #[test]
    fn an_opening_report_from_another_foundation_refuses_and_names_the_drift() {
        let report = report([0xcd; 32], vec![company(1, vec![member(4, 0, 0)])]);
        assert_eq!(
            opening_outcome(&report, &request(), SiteId::from_bytes([4; 32])),
            CardOutcome::Refused(FOUNDATION_DRIFT.to_owned())
        );
    }

    #[test]
    fn a_page_company_binding_that_disagrees_with_the_members_refuses() {
        let report = report([0xab; 32], vec![company(1, vec![member(4, 0, 0)])]);
        let request = CardRequest {
            workplace_company: Some(CompanyId::from_bytes([7; 32])),
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
            ..request()
        };
        assert_eq!(
            opening_outcome(&report, &request, SiteId::from_bytes([4; 32])),
            CardOutcome::Refused(COMPANY_MISMATCH.to_owned())
        );
    }

    #[test]
    fn render_reports_a_missing_binding_before_any_read() {
        let request = CardRequest {
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(
                reason,
                "No economy site is published for this workplace in this view at the committed period."
            ),
            other => panic!("expected a missing binding, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_observer_credential_is_a_named_refusal_not_content() {
        let observer = EnvVarGuard::lock("BABYLON_OBSERVER_DSN");
        observer.remove();
        match render(&request()) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_known_credential_refuses_without_inventing_content() {
        let known = EnvVarGuard::lock("BABYLON_READER_DSN");
        known.remove();
        let request = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..request()
        };
        match render(&request) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }
}
