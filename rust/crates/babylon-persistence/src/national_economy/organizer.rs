//! One source-derived national organizer producer; no fixed-time fallback.
use crate::economic_catalog::{
    EconomicCatalogError, EconomicCatalogInput, EconomicOpening, EconomicSiteSeed,
    SourceArtifactKind,
};
use crate::national_economy::AidChildCapture;
use crate::national_economy::NationalSupportClaimant;
use crate::national_economy::{NationalAidCapture, NationalGamePolicy, NATIONAL_SCENARIO_ID};
use babylon_kernel::clock::CampaignDuration;
use babylon_material_circuit::AidMandate;
use babylon_material_circuit::{EmploymentTerms, PayFightWeighings, WorkplaceRow};
use babylon_practice_contract::CountyReviewConfig;
use babylon_practice_contract::OrganizerAgitationTerms;
use babylon_practice_contract::OrganizerCareTerms;
use babylon_practice_contract::OrganizerCountyWorkplace;
use babylon_practice_contract::OrganizerDoctrineTerms;
use babylon_practice_contract::OrganizerDuesTerms;
use babylon_practice_contract::OrganizerElectionTerms;
use babylon_practice_contract::OrganizerFactionTerms;
use babylon_practice_contract::OrganizerHearingConfig;
use babylon_practice_contract::OrganizerObservation;
use babylon_practice_contract::OrganizerOrganizationTerms;
use babylon_practice_contract::OrganizerReportSharing;
use babylon_practice_contract::OrganizerStrikeTerms;

use super::city_pd;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::content_digest;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::AidReceiving;
use babylon_practice_contract::OrganizerCollectionMandate;
use babylon_practice_contract::OrganizerGiftConsent;
use babylon_practice_contract::{
    OrganizerAidBinding, OrganizerAidKind, OrganizerConfig, OrganizerContribution,
    OrganizerHouseholdBinding, OrganizerParticipant, OrganizerPartner, OrganizerPrisonTerms,
    OrganizerTimeBindingMode, ORGANIZER_SCHEMA_VERSION,
};
use babylon_tick::roster_graph;
use std::collections::BTreeSet;
use std::result::Result as StdResult;
type Result<T> = StdResult<T, EconomicCatalogError>;
/// Digest of the exact current source frame with organizer field explicitly absent.
/// The final catalog digest additionally authenticates the complete organizer config.
#[derive(Clone, Copy)]
pub(crate) struct NationalOrganizerSourceBasis(pub(crate) [u8; 32]);
pub(crate) const CLAIMANTS_ASSEMBLY: &str = "wayne-relief-claimants-assembly";
fn key(name: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: NATIONAL_SCENARIO_ID.into(),
        local_name: name.into(),
    }
}
fn authority(campaign: [u8; 16], actor: u64) -> [u8; 16] {
    let mut bytes = b"babylon.organizer-input-authority.v1\0".to_vec();
    bytes.extend_from_slice(&campaign);
    bytes.extend_from_slice(&actor.to_be_bytes());
    let mut result = [0; 16];
    result.copy_from_slice(&content_digest::sha256_of(&bytes)[..16]);
    result
}
/// The donor's one employing site, which must run exactly one process, and the donor's term there. A seeker's
/// term (PER-371) is the term of a member with no person, so it employs nobody and is not counted.
fn donor_workplace<'a>(
    opening: &'a EconomicOpening,
    donor: &AidChildCapture,
) -> Result<(&'a EconomicSiteSeed, &'a EmploymentTerms)> {
    let unstaffed: BTreeSet<_> = opening
        .staffing
        .iter()
        .flat_map(|pool| &pool.members)
        .filter(|member| {
            member.member.household_id() == donor.principal && member.member.labor_force() == 0
        })
        .map(|member| member.member.member_id())
        .collect();
    let employed = opening
        .employment
        .iter()
        .filter(|e| e.payee == donor.principal && !unstaffed.contains(&e.member_id))
        .collect::<Vec<_>>();
    if employed.len() != 1 {
        return Err(EconomicCatalogError::Identity);
    }
    let site = opening
        .sites
        .iter()
        .find(|s| s.site_id == employed[0].site_id)
        .ok_or(EconomicCatalogError::Identity)?;
    if site.processes.len() != 1 {
        return Err(EconomicCatalogError::Identity);
    }
    Ok((site, employed[0]))
}

/// Where the organization can call a stoppage (ADR323 PF10): the workplace and unit of its member's own
/// term, and only in a world that weighs the pay fight; an organization calls nowhere it has no members.
fn strike_terms(
    policy: &NationalGamePolicy,
    term: &EmploymentTerms,
) -> Option<OrganizerStrikeTerms> {
    (policy.pay_fight_weighings == PayFightWeighings::On).then(|| OrganizerStrikeTerms {
        site_id: term.site_id.as_bytes(),
        unit_id: term.unit_id.as_bytes(),
    })
}

/// The workplaces of the organization's county an organize-at may name (ADR360 R2 as ADR363 R3 amends it, the
/// Director's ruling of 2026-12-15): each site in the county of the organization's own workplace, and each unit of
/// hours there, where a row of employment pays a wage ([`babylon_material_circuit::wage_paying_workplaces`]), with
/// people employed at the opening or not; other than the organization's own workplace; in site and unit order;
/// each labelled as the source labels its site. A business its owner works is listed where it has a wage row for
/// the helpers it hires; in play the circuit's one test ([`babylon_material_circuit::organizable_workplace`])
/// still decides, on each period's rolls, whether anyone there can be reached or called out. A campaign that
/// offers no call captures none. Where the workplaces are does not change, so the list is captured once, at
/// founding.
fn county_workplaces(
    opening: &EconomicOpening,
    own: &EconomicSiteSeed,
    strike: Option<OrganizerStrikeTerms>,
) -> Vec<OrganizerCountyWorkplace> {
    let Some(strike) = strike else {
        return Vec::new();
    };
    // The list reads what each row pays; who is on its rolls is read each period, not here.
    let rows = opening.employment.iter().map(|term| {
        let row = WorkplaceRow {
            compensation: term.compensation,
            on_the_rolls: 0,
        };
        ((term.site_id, term.unit_id), row)
    });
    babylon_material_circuit::wage_paying_workplaces(rows)
        .into_iter()
        .filter_map(|(site_id, unit_id)| {
            let workplace = OrganizerStrikeTerms {
                site_id: site_id.as_bytes(),
                unit_id: unit_id.as_bytes(),
            };
            let site = opening.sites.iter().find(|site| site.site_id == site_id)?;
            (site.location == own.location && workplace != strike).then(|| {
                OrganizerCountyWorkplace {
                    workplace,
                    label: site.label.clone(),
                }
            })
        })
        .collect()
}

/// The care program: the day's care and schooling that households buy, at the hours its paid providers take for it. None
/// where the game says no hours for one.
fn care_terms(
    policy: &NationalGamePolicy,
    opening: &EconomicOpening,
) -> Option<OrganizerCareTerms> {
    let recipe = policy.recipes.get(&EconomicFunction::HouseholdServices)?;
    let care = opening
        .commodity_labels
        .iter()
        .find(|row| row.key == recipe.output)?;
    (policy.member_hours.care > 0).then(|| OrganizerCareTerms {
        good_id: care.good_id.as_bytes(),
        unit_id: care.unit_id.as_bytes(),
        hours_per_household: policy.member_hours.care,
        units: recipe.output_units_per_batch,
        units_take_hours: recipe.labor_hours_per_batch,
    })
}

/// The organization's own terms as its defines write them, or none in a world that writes none.
fn organization_terms(
    policy: &NationalGamePolicy,
    opening: &EconomicOpening,
) -> Option<OrganizerOrganizationTerms> {
    let d = &policy.organizer;
    d.organization
        .as_ref()
        .map(|terms| OrganizerOrganizationTerms {
            member_hours_cap: d.contributor_hours_cap,
            member_assignment_hours: terms.member_assignment_hours,
            struggle_hours_per_item: terms.struggle_hours_per_item,
            split_threshold: terms.split_threshold,
            member_contact_hours: terms.member_contact_hours,
            member_contact_cost_hours: terms.member_contact_cost_hours,
            member_hours_most: policy.member_hours.most,
            common_land_hours: policy
                .land
                .as_ref()
                .map_or(0, |land| land.hand_hours_per_household.into()),
            care: care_terms(policy, opening),
        })
}

/// The dues the organization's member households pay it (ADR323 PF3): the Designed share of their pay, and only
/// in a world whose members pay dues.
fn dues_terms(policy: &NationalGamePolicy) -> Option<OrganizerDuesTerms> {
    policy
        .member_dues_bps
        .map(|share_bps| OrganizerDuesTerms { share_bps })
}

/// The jails and prisons the members' hours may go to (ADR452): as many as the policy holds, or none.
fn prison_terms(policy: &NationalGamePolicy) -> Option<OrganizerPrisonTerms> {
    policy.prisons.as_ref().map(|prisons| OrganizerPrisonTerms {
        names: prisons.places.iter().map(|row| row.name.clone()).collect(),
    })
}

/// Where the organization agitates and what one act costs (PER-56): the Designed terms as written, or
/// none in a world whose policy writes none.
fn agitation_terms(policy: &NationalGamePolicy) -> Result<Option<OrganizerAgitationTerms>> {
    policy
        .organizer
        .agitation
        .as_ref()
        .map(|terms| {
            let (workplace_cell, neighbourhood_cell) =
                terms.cells().ok_or(EconomicCatalogError::Identity)?;
            Ok(OrganizerAgitationTerms {
                workplace_cell,
                neighbourhood_cell,
                agitation_hours: terms.agitation_hours,
            })
        })
        .transpose()
}

/// The county's election terms the organizer campaigns under (ADR364 R8; elections and government
/// design, F.3 steps 3 and 12), derived from the captured policy and never written apart from it: the
/// Commission's terms the session holds beside its register
/// ([`super::county_review::county_government_terms`]), the district and the hex of the
/// organization's neighbourhood (`[organizer.agitation]`), and every election whose count falls by
/// the game's last period. None in a campaign without the county's review, a `[county_government]`
/// table, the neighbourhood's district or a last period: a continuous world dates no election in
/// it, so its organizer does not campaign.
/// # Errors
/// Refuses a policy the capture cannot read, a table for another county than the review's, or a
/// calendar or district the county's terms refuse.
pub(crate) fn election_terms(
    input: &EconomicCatalogInput,
    county: &CountyReviewConfig,
) -> Result<Option<OrganizerElectionTerms>> {
    let CampaignDuration::Finite { final_period } = input.duration else {
        return Ok(None);
    };
    let source = input
        .sources
        .iter()
        .find(|s| s.kind() == SourceArtifactKind::NationalGamePolicy)
        .ok_or(EconomicCatalogError::Source(
            SourceArtifactKind::NationalGamePolicy,
        ))?;
    let policy = NationalGamePolicy::from_captured_bytes(source.bytes())
        .map_err(|_| EconomicCatalogError::Source(SourceArtifactKind::NationalGamePolicy))?;
    let Some(agitation) = policy.organizer.agitation.as_ref() else {
        return Ok(None);
    };
    let (Some(home_seat), Some(government)) = (
        agitation.neighbourhood_district,
        super::county_review::county_government_terms(&policy, county.county)?,
    ) else {
        return Ok(None);
    };
    let (_, canvass_cell) = agitation.cells().ok_or(EconomicCatalogError::Identity)?;
    OrganizerElectionTerms::of_county(
        &government,
        home_seat,
        canvass_cell,
        government.filing_fee_micros,
        final_period,
    )
    .map(Some)
    .map_err(|_| EconomicCatalogError::Identity)
}

pub(crate) fn assemble(
    campaign: [u8; 16],
    source_basis: NationalOrganizerSourceBasis,
    opening: &EconomicOpening,
    aid: &NationalAidCapture,
    claimant: Option<&NationalSupportClaimant>,
    input: &EconomicCatalogInput,
) -> Result<OrganizerConfig> {
    if campaign == [0; 16] || aid.children.len() != 3 || aid.mandates.len() != 2 {
        return Err(EconomicCatalogError::Identity);
    }
    let source = input
        .sources
        .iter()
        .find(|s| s.kind() == SourceArtifactKind::NationalGamePolicy)
        .ok_or(EconomicCatalogError::Source(
            SourceArtifactKind::NationalGamePolicy,
        ))?;
    if source.digest() != aid.source_hash {
        return Err(EconomicCatalogError::Digest);
    }
    let policy = NationalGamePolicy::from_captured_bytes(source.bytes())
        .map_err(|_| EconomicCatalogError::Source(SourceArtifactKind::NationalGamePolicy))?;
    let donor = &aid.children[0];
    let (site, term) = donor_workplace(opening, donor)?;
    let workplace_actor = city_pd::actor_id_of(&key(roster_graph::WORKPLACE_COMMITTEE))?;
    let neighborhood_actor = city_pd::actor_id_of(&key(roster_graph::NEIGHBORHOOD))?;
    let d = &policy.organizer;
    let ordinary_partner = |actor_id, label: String, partner_policy| OrganizerPartner {
        actor_id,
        authority_id: authority(campaign, actor_id),
        label,
        policy: partner_policy,
        permits_work_report: true,
        permits_maintenance_report: false,
    };
    let label = d.workplace_partner_label.clone();
    let workplace_partner = ordinary_partner(workplace_actor, label, d.workplace_policy);
    let label = d.neighborhood_partner_label.clone();
    let neighborhood_partner = ordinary_partner(neighborhood_actor, label, d.neighborhood_policy);
    let mut participants = participants(aid, &policy, workplace_actor, neighborhood_actor);
    let mut bindings = aid
        .children
        .iter()
        .map(|child| OrganizerHouseholdBinding {
            contributor_id: child.contributor,
            principal_id: child.principal.as_bytes(),
        })
        .collect::<Vec<_>>();
    let hearing = hearing(
        campaign,
        &policy,
        claimant,
        &aid.children[1],
        &mut participants,
        &mut bindings,
    )?;
    participants.sort_unstable_by_key(|p| p.contributor_id);
    bindings.sort_unstable_by_key(|b| b.contributor_id);
    let aid_bindings = aid_bindings(campaign, aid, &policy)?;
    let collection = collection_mandate(campaign, source.digest(), aid, &policy)?;
    let strike = strike_terms(&policy, term);
    let mut config = OrganizerConfig {
        prisons: prison_terms(&policy),
        doctrine: d
            .doctrine
            .as_ref()
            .map(|_| OrganizerDoctrineTerms::default()),
        election: None,
        agitation: agitation_terms(&policy)?,
        dues: dues_terms(&policy),
        organization: organization_terms(&policy, opening),
        strike,
        schema_version: ORGANIZER_SCHEMA_VERSION,
        campaign_id: campaign,
        controlled_actor_id: donor.actor,
        input_authority_id: authority(campaign, donor.actor),
        organization_label: d.organization_label.clone(),
        hearing,
        review: None,
        workplace_id: city_pd::actor_id_of(&site.subject)?,
        workplace_process_id: site.processes[0].process_id.as_bytes(),
        workplace_label: site.label.clone(),
        workplace_partner,
        neighborhood_partner,
        participants,
        time_binding: OrganizerTimeBindingMode::Household { bindings },
        aid_bindings,
        collection: Some(collection),
        county_workplaces: county_workplaces(opening, site, strike),
        county_landlords: super::homes::county_landlords(policy.homes.as_ref()),
        faction: faction_terms(&policy),
        county_lender: super::homes::county_lender(policy.homes.as_ref()),
        county_doors: super::homes::county_doors(policy.homes.as_ref()),
        inquiry_hours: d.inquiry_hours,
        contact_hours: d.contact_hours,
        partner_response_hours: d.partner_response_hours,
        initial_agreement_through_period: d.initial_agreement_through_period,
        contact_renewal_periods: d.contact_renewal_periods,
        content_digest: source_basis.0,
        initial_observations: vec![],
    };
    config.initial_observations = opening_reports(&config, opening)?;
    babylon_practice_contract::initial_organizer_state(&config)
        .map_err(|_| EconomicCatalogError::Identity)?;
    Ok(config)
}

/// The militia that acts for the settler program (ADR481), where the county's nations are counted and it can form.
fn faction_terms(policy: &NationalGamePolicy) -> Option<OrganizerFactionTerms> {
    policy.nations.as_ref().and_then(|nations| nations.militia)
}

fn hearing(
    campaign: [u8; 16],
    policy: &NationalGamePolicy,
    claimant: Option<&NationalSupportClaimant>,
    local_partner: &AidChildCapture,
    participants: &mut Vec<OrganizerParticipant>,
    bindings: &mut Vec<OrganizerHouseholdBinding>,
) -> Result<Option<OrganizerHearingConfig>> {
    let Some(terms) = &policy.organizer.hearing else {
        return Ok(None);
    };
    let claimant = claimant.ok_or(EconomicCatalogError::Identity)?;
    if !matches!(claimant.location, babylon_kernel::economic_location::EconomicLocation::County(county) if county.geoid().as_str() == terms.county_geoid)
        || local_partner.location != claimant.location
        || terms.claimant_delegation.authorizing_households > claimant.margins.households
        || terms.partner_delegation.authorizing_households > local_partner.households
    {
        return Err(EconomicCatalogError::Identity);
    }
    let claimant_actor_id = city_pd::actor_id_of(&key(CLAIMANTS_ASSEMBLY))?;
    let contributor_id = city_pd::actor_id_of(&claimant.subject)?;
    let participant = OrganizerParticipant {
        contributor_id,
        label: format!("{} members", terms.claimant_label),
        available_hours: policy.organizer.contributor_hours_cap,
        commitments: vec![OrganizerContribution {
            actor_id: claimant_actor_id,
            hours: terms.attendance_hours,
        }],
        concern: terms.claimant_claim.clone(),
        objection: "Only the members can extend a delegate's mandate.".into(),
        review_condition: format!(
            "Read the hearing minutes before review in period {}.",
            terms.review_period
        ),
    };
    participants.push(participant);
    bindings.push(OrganizerHouseholdBinding {
        contributor_id,
        principal_id: claimant.principal.as_bytes(),
    });
    Ok(Some(OrganizerHearingConfig {
        county_geoid: terms.county_geoid.clone(),
        period: terms.period,
        review_period: terms.review_period,
        claimant_actor_id,
        claimant_authority_id: authority(campaign, claimant_actor_id),
        claimant_label: terms.claimant_label.clone(),
        claimant_claim: terms.claimant_claim.clone(),
        partner_claim: terms.partner_claim.clone(),
        attendance_hours: terms.attendance_hours,
        claimant_mandate: terms.claimant_mandate,
        partner_mandate: terms.partner_mandate,
        claimant_delegation: terms.claimant_delegation.clone(),
        partner_delegation: terms.partner_delegation.clone(),
    }))
}
fn collection_mandate(
    campaign: [u8; 16],
    source_hash: [u8; 32],
    aid: &NationalAidCapture,
    policy: &NationalGamePolicy,
) -> Result<OrganizerCollectionMandate> {
    let donor = &aid.children[0];
    let d = &policy.organizer;
    let first = aid.mandates.first().ok_or(EconomicCatalogError::Identity)?;
    let babylon_material_circuit::AccountId::Organization(account) = first.payer else {
        return Err(EconomicCatalogError::Identity);
    };
    if aid.mandates.iter().any(|m| {
        m.payer != first.payer
            || m.labor_unit_id != first.labor_unit_id
            || m.donor_actor != donor.actor
            || m.donor != donor.principal
    }) {
        return Err(EconomicCatalogError::Identity);
    }
    let mut collection_identity = b"babylon.organizer-collection-mandate.v1\0".to_vec();
    collection_identity.extend_from_slice(&campaign);
    collection_identity.extend_from_slice(&source_hash);
    collection_identity.extend_from_slice(&donor.actor.to_be_bytes());
    collection_identity.extend_from_slice(&donor.principal.as_bytes());
    collection_identity.extend_from_slice(&account.as_bytes());
    Ok(OrganizerCollectionMandate {
        mandate_id: content_digest::sha256_of(&collection_identity),
        source_hash,
        actor_id: donor.actor,
        contributor_id: donor.contributor,
        household_principal_id: donor.principal.as_bytes(),
        organization_account_id: account.as_bytes(),
        social_class_target: content_digest::sha256_of(
            &donor
                .class_subject
                .canonical_bytes()
                .map_err(|_| EconomicCatalogError::Identity)?,
        ),
        labor_unit_id: first.labor_unit_id.as_bytes(),
        cash_consent: d.collection_cash_consent,
        initial_cash_micros: d.collection_initial_cash_micros,
        maximum_cash_micros: d.collection_maximum_cash_micros,
        protected_cash_floor_micros: d.collection_protected_cash_floor_micros,
        collection_hours: d.collection_hours,
    })
}
fn aid_bindings(
    campaign: [u8; 16],
    aid: &NationalAidCapture,
    policy: &NationalGamePolicy,
) -> Result<Vec<OrganizerAidBinding>> {
    let donor = &aid.children[0];
    let d = &policy.organizer;
    let ordinary_partner = |actor_id, label: String, partner_policy| OrganizerPartner {
        actor_id,
        authority_id: authority(campaign, actor_id),
        label,
        policy: partner_policy,
        permits_work_report: true,
        permits_maintenance_report: false,
    };
    aid.mandates
        .iter()
        .enumerate()
        .map(|(i, mandate)| {
            let child = &aid.children[i + 1];
            if mandate.donor != donor.principal
                || mandate.recipient != child.principal
                || mandate.recipient_actor != child.actor
            {
                return Err(EconomicCatalogError::Identity);
            }
            let local = i == 0;
            Ok(OrganizerAidBinding {
                report_sharing: report_sharing(policy, mandate, local)?,
                kind: if local {
                    OrganizerAidKind::Local
                } else {
                    OrganizerAidKind::Remote
                },
                mandate_id: mandate.id,
                source_hash: mandate.source_hash,
                donor_contributor_id: donor.contributor,
                recipient_contributor_id: child.contributor,
                donor_principal_id: donor.principal.as_bytes(),
                recipient_principal_id: child.principal.as_bytes(),
                social_class_target: content_digest::sha256_of(
                    &child
                        .class_subject
                        .canonical_bytes()
                        .map_err(|_| EconomicCatalogError::Identity)?,
                ),
                receiving_consent: if local {
                    d.local_receiving_consent
                } else {
                    d.remote_receiving_consent
                },
                cash_receiving_consent: match mandate.cash_receiving {
                    AidReceiving::Accept => OrganizerGiftConsent::Accept,
                    AidReceiving::Refuse => OrganizerGiftConsent::Refuse,
                },
                maximum_food_quantity: mandate.maximum_quantity,
                maximum_cash_micros: mandate.maximum_cash.micro_units(),
                initial_food_quantity: mandate.initial_quantity,
                initial_cash_micros: mandate.initial_cash.micro_units(),
                partner: ordinary_partner(
                    child.actor,
                    if local {
                        d.local_partner_label.clone()
                    } else {
                        d.remote_partner_label.clone()
                    },
                    if local {
                        d.local_policy
                    } else {
                        d.remote_policy
                    },
                ),
                coordination_hours: d.aid_coordination_hours,
            })
        })
        .collect::<Result<Vec<_>>>()
}

fn participants(
    aid: &NationalAidCapture,
    policy: &NationalGamePolicy,
    workplace: u64,
    neighborhood: u64,
) -> Vec<OrganizerParticipant> {
    let d = &policy.organizer;
    let mut rows=aid.children.iter().enumerate().map(|(i,child)|{
        let mut actors=vec![child.actor];
        if i==0{actors.push(workplace)}else if i==1{actors.push(neighborhood)}
        actors.sort_unstable();
        OrganizerParticipant{contributor_id:child.contributor,label:format!("Members of {}",match i{0=>&d.organization_label,1=>&d.local_partner_label,_=>&d.remote_partner_label}),available_hours:d.contributor_hours_cap,commitments:actors.into_iter().map(|actor_id|OrganizerContribution{actor_id,hours:d.contact_hours}).collect(),concern:"To keep their own homes fed and paid for before they help anyone else's.".into(),objection:"Help comes free: nobody has to join us, or answer us, because of it.".into(),review_condition:"When a period closes, by what arrived, what was eaten, and who chose to work with us.".into()}
    }).collect::<Vec<_>>();
    rows.sort_unstable_by_key(|r| r.contributor_id);
    rows
}

fn opening_reports(
    config: &OrganizerConfig,
    opening: &EconomicOpening,
) -> Result<Vec<OrganizerObservation>> {
    use babylon_material_circuit::{HouseholdCohort, HouseholdNeed};
    let mut reports = Vec::new();
    for binding in &config.aid_bindings {
        let household = opening
            .households
            .iter()
            .find(|h| h.principal_id.as_bytes() == binding.recipient_principal_id)
            .ok_or(EconomicCatalogError::Identity)?;
        let template = opening
            .household_templates
            .iter()
            .find(|t| t.id == household.template)
            .ok_or(EconomicCatalogError::Identity)?;
        for commodity in binding
            .report_sharing
            .food
            .iter()
            .chain(&binding.report_sharing.essential_services)
        {
            let coefficient = template
                .needs
                .iter()
                .find(|n| {
                    n.good_id.as_bytes() == commodity.good_id
                        && n.unit_id.as_bytes() == commodity.unit_id
                })
                .ok_or(EconomicCatalogError::Identity)?;
            if !binding.report_sharing.food.contains(commodity) {
                continue;
            }
            let cohort = HouseholdCohort {
                kind: household.kind,
                principal_id: household.principal_id,
                persons: household.persons,
                households: household.households,
            };
            let need = HouseholdNeed {
                principal_id: household.principal_id,
                good_id: coefficient.good_id,
                unit_id: coefficient.unit_id,
                basis: coefficient.basis,
                units_per_basis: coefficient.units_per_basis,
            };
            let required = need
                .required_quantity(&cohort)
                .map_err(|_| EconomicCatalogError::Identity)?;
            let opening_stock = household
                .opening_stock
                .iter()
                .filter(|s| {
                    s.amount.good_id == coefficient.good_id
                        && s.amount.unit_id == coefficient.unit_id
                })
                .try_fold(0u64, |n, s| n.checked_add(s.amount.quantity))
                .ok_or(EconomicCatalogError::Identity)?;
            reports.push(
                babylon_practice_contract::partner_observation(
                    config,
                    binding.partner.actor_id,
                    0,
                    0,
                    babylon_practice_contract::OrganizerPartnerFacts::OpeningAssessment {
                        commodity: commodity.clone(),
                        required,
                        opening_stock,
                    },
                )
                .map_err(|_| EconomicCatalogError::Identity)?,
            );
        }
    }
    Ok(reports)
}

fn report_sharing(
    policy: &NationalGamePolicy,
    mandate: &AidMandate,
    local: bool,
) -> Result<OrganizerReportSharing> {
    let authored = if local {
        &policy.organizer.local_report_sharing
    } else {
        &policy.organizer.remote_report_sharing
    };
    let commodity = |key: &String| -> Result<_> {
        let c = policy
            .commodities
            .get(key)
            .ok_or(EconomicCatalogError::Identity)?;
        if !policy.household_needs.iter().any(|n| &n.key == key) {
            return Err(EconomicCatalogError::Identity);
        }
        Ok(babylon_practice_contract::OrganizerReportCommodity {
            good_id: c.good_id.as_bytes(),
            unit_id: c.unit_id.as_bytes(),
            label: c.label.clone(),
            unit_label: c.unit_label.clone(),
        })
    };
    let food = authored
        .food
        .iter()
        .map(commodity)
        .collect::<Result<Vec<_>>>()?;
    if food
        .iter()
        .any(|f| f.good_id != mandate.good_id.as_bytes() || f.unit_id != mandate.unit_id.as_bytes())
    {
        return Err(EconomicCatalogError::Identity);
    }
    let mut essential_services = authored
        .essential_services
        .iter()
        .map(|key| {
            if !policy.commodities.get(key).is_some_and(|c| {
                matches!(
                    c.kind,
                    babylon_material_circuit::CommodityKind::PeriodService { .. }
                )
            }) {
                return Err(EconomicCatalogError::Identity);
            }
            commodity(key)
        })
        .collect::<Result<Vec<_>>>()?;
    essential_services.sort_by_key(|s| s.good_id);
    Ok(OrganizerReportSharing {
        evidence_class: authored.evidence_class,
        food,
        essential_services,
        participation_time: authored
            .participation_time
            .then_some(mandate.labor_unit_id.as_bytes())
            .into_iter()
            .collect(),
    })
}
