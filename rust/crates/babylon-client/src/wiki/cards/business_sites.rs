//! Business sites: the opening member sites the owning company reports.
//!
//! One card over the captured company opening statements: the read must belong
//! to the page's committed foundation, and the bound site must select exactly
//! one owning company from the returned member rows. The rows keep the
//! returned member order with exact opening money; zero or several owners say
//! what is missing instead of guessing one.

use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::company_statements::{
    CompanyOpening, CompanyOpeningReport, EliminatedMember,
};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Which sites belong to the owning company?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-sites");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the opening report names no single owning company.
const NO_SINGLE_OWNER: &str =
    "The opening report names no single owning company for the bound site.";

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
        return CardOutcome::Refused(foundation_drift(report.foundation, request.foundation));
    }
    let Some(company) = single_owner(report, site) else {
        return CardOutcome::Missing(NO_SINGLE_OWNER.to_owned());
    };
    if let Some(reason) = company_binding_refusal(request, company.company) {
        return CardOutcome::Refused(reason);
    }
    CardOutcome::Rows(compose(company, site))
}

/// The refusal when the page's company binding, present or absent, disagrees
/// with the member scan's single owner.
fn company_binding_refusal(request: &CardRequest, owning: CompanyId) -> Option<String> {
    request
        .workplace_company
        .filter(|bound| *bound != owning)
        .map(|bound| company_mismatch(bound, owning))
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

/// The refusal when the returned opening report belongs to another capture.
fn foundation_drift(report: [u8; 32], page: [u8; 32]) -> String {
    format!(
        "The opening report belongs to another foundation: report {} | page {}.",
        crate::dossier::hex_bytes(report),
        crate::dossier::hex_bytes(page)
    )
}

/// The refusal when the page's company binding disagrees with the member scan.
fn company_mismatch(bound: CompanyId, owning: CompanyId) -> String {
    format!(
        "The page bound company {} but the opening report names {} as the site's owner.",
        crate::dossier::hex_bytes(bound.as_bytes()),
        crate::dossier::hex_bytes(owning.as_bytes())
    )
}

/// Pure composition: the company heading, then one row per returned member in
/// the returned order, with the bound site marked by identity alone.
#[must_use]
pub(crate) fn compose(company: &CompanyOpening, bound_site: SiteId) -> Vec<Vec<DossierSegment>> {
    let mut rows = Vec::with_capacity(company.members.len() + 1);
    rows.push(vec![
        DossierSegment {
            text: "Company  ".to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: company_label(company),
            tone: DossierTone::Gold,
        },
    ]);
    rows.extend(
        company
            .members
            .iter()
            .map(|member| member_row(member, bound_site)),
    );
    rows
}

/// The modeled company label, exactly as its key spells it.
///
/// The key separates its words with a middle dot the exact-role font does not
/// carry; the ASCII pipe keeps the same words in the same order.
fn company_label(company: &CompanyOpening) -> String {
    company.key.label().replace('\u{00b7}', "|")
}

/// One returned member row: its exact site identity, opening cash, and
/// eliminated investment, with the bound site marked by identity alone.
fn member_row(member: &EliminatedMember, bound_site: SiteId) -> Vec<DossierSegment> {
    let mut row = vec![
        DossierSegment {
            text: format!("{}  ", crate::dossier::hex_bytes(member.site.as_bytes())),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: "opening cash  ".to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: human_numbers::currency(member.cash.micro_units()),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: " | eliminated investment  ".to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: human_numbers::currency(member.investment.micro_units()),
            tone: DossierTone::Bone,
        },
    ];
    if member.site == bound_site {
        row.push(DossierSegment {
            text: " (this site)".to_owned(),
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
    use babylon_persistence::company_statements::CompanyBalance;
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::national_economy::companies::{CompanyBand, CompanyKey};
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    fn identity_hex(byte: u8) -> String {
        format!("{byte:02x}").repeat(32)
    }

    fn member(site_byte: u8, cash: i128, investment: i128) -> EliminatedMember {
        EliminatedMember {
            site: SiteId::from_bytes([site_byte; 32]),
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
    fn member_rows_keep_the_returned_order_and_mark_only_the_bound_site() {
        let company = company(1, vec![member(4, 1_500_000, 250_000), member(9, 0, 0)]);
        let rows = compose(&company, SiteId::from_bytes([4; 32]));
        assert_eq!(rows.len(), 3);
        assert_eq!(
            row_text(&rows[0]),
            "Company  Business services | National 1"
        );
        assert_eq!(
            row_text(&rows[1]),
            format!(
                "{}  opening cash  $1.50 | eliminated investment  $0.25 (this site)",
                identity_hex(4)
            )
        );
        assert_eq!(
            row_text(&rows[2]),
            format!(
                "{}  opening cash  $0.00 | eliminated investment  $0.00",
                identity_hex(9)
            )
        );
        let marked: Vec<String> = rows
            .iter()
            .map(|row| row_text(row))
            .filter(|text| text.contains("(this site)"))
            .collect();
        assert_eq!(marked.len(), 1, "exactly the bound row is marked");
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
        match opening_outcome(&report, &request(), SiteId::from_bytes([4; 32])) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains(&identity_hex(0xcd)) && reason.contains(&identity_hex(0xab)),
                    "refusal names both foundations: {reason}"
                );
            }
            other => panic!("expected a foundation refusal, got {other:?}"),
        }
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
        match opening_outcome(&report, &request, SiteId::from_bytes([4; 32])) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains(&identity_hex(1)) && reason.contains(&identity_hex(7)),
                    "refusal names both companies: {reason}"
                );
            }
            other => panic!("expected a company-binding refusal, got {other:?}"),
        }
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
