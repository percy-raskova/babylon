//! Behavior contract for the member roster of the player's organization (PER-401).

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_kernel::content_digest;
use babylon_practice_contract::{
    MemberRole, MemberSlice, OrganizationMember, OrganizationMemberId, OrganizationRoster,
    OrganizationRosterError, OrganizerConfig, OrganizerContribution, OrganizerError,
    OrganizerHouseholdBinding, OrganizerParticipant, OrganizerPartner, OrganizerPartnerPolicy,
    OrganizerTimeBindingMode, ORGANIZATION_MEMBER_DOMAIN, ORGANIZATION_SLICE_DOMAIN,
    ORGANIZER_SCHEMA_VERSION,
};
use serde_json::Value;

const ORGANIZATION: u64 = 101;
const CAP: u64 = 16;

fn household(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn member(byte: u8, role: MemberRole, hours: u64) -> OrganizationMember {
    OrganizationMember::new(ORGANIZATION, household(byte), 0, role, hours)
}

fn members(rows: &[OrganizationMember]) -> BTreeMap<OrganizationMemberId, OrganizationMember> {
    rows.iter().map(|row| (row.id, row.clone())).collect()
}

fn roster() -> OrganizationRoster {
    OrganizationRoster::new(
        ORGANIZATION,
        CAP,
        members(&[
            member(1, MemberRole::Organizer, 8),
            member(2, MemberRole::Cadre, 4),
            member(3, MemberRole::Supporter, 2),
        ]),
    )
    .expect("one organizer, distinct households and hours under the cap form a roster")
}

#[test]
fn member_id_is_the_domain_framed_digest_of_organization_and_household() {
    assert_eq!(ORGANIZATION_MEMBER_DOMAIN, b"babylon.org-member.v1");
    let mut layout = b"babylon.org-member.v1".to_vec();
    layout.push(0);
    layout.extend_from_slice(&ORGANIZATION.to_be_bytes());
    layout.extend_from_slice(&household(7));
    assert_eq!(
        layout.len(),
        21 + 1 + 8 + 32,
        "domain, separator, actor, household"
    );
    assert_eq!(
        OrganizationMemberId::derive(ORGANIZATION, household(7)).to_bytes(),
        content_digest::sha256_of(&layout),
        "the id is SHA-256 over domain || 0 || organization (big-endian) || household"
    );
}

#[test]
fn member_id_separates_domain_organization_and_household() {
    let id = OrganizationMemberId::derive(ORGANIZATION, household(7));
    let mut undomained = ORGANIZATION.to_be_bytes().to_vec();
    undomained.extend_from_slice(&household(7));
    assert_ne!(id.to_bytes(), content_digest::sha256_of(&undomained));
    let mut other_domain = b"babylon.organizer-contributor.v1".to_vec();
    other_domain.push(0);
    other_domain.extend_from_slice(&undomained);
    assert_ne!(id.to_bytes(), content_digest::sha256_of(&other_domain));
    assert_ne!(
        id,
        OrganizationMemberId::derive(ORGANIZATION + 1, household(7))
    );
    assert_ne!(id, OrganizationMemberId::derive(ORGANIZATION, household(8)));
    assert_eq!(
        OrganizationMemberId::from_bytes(id.to_bytes()),
        id,
        "the bytes round-trip"
    );
}

#[test]
fn constructor_accepts_a_valid_roster_and_iterates_by_member_id() {
    let roster = roster();
    assert_eq!(roster.organization(), ORGANIZATION);
    assert_eq!(roster.hours_cap(), CAP);
    assert_eq!(roster.len(), 3);
    assert!(!roster.is_empty());
    let ids: Vec<_> = roster.members().map(|row| row.id).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted, "iteration follows member id order");
    assert_eq!(
        roster.organizer().household,
        household(1),
        "the one organizer is reachable"
    );
}

#[test]
fn constructor_refuses_each_broken_invariant() {
    let organizer = member(1, MemberRole::Organizer, 8);
    let cases: Vec<(&str, u64, u64, BTreeMap<_, _>, OrganizationRosterError)> = vec![
        (
            "zero organization",
            0,
            CAP,
            BTreeMap::new(),
            OrganizationRosterError::ZeroOrganization,
        ),
        (
            "zero hours cap",
            ORGANIZATION,
            0,
            members(std::slice::from_ref(&organizer)),
            OrganizationRosterError::ZeroHoursCap,
        ),
        (
            "no organizer",
            ORGANIZATION,
            CAP,
            members(&[member(2, MemberRole::Cadre, 1)]),
            OrganizationRosterError::MissingOrganizer,
        ),
        (
            "empty roster",
            ORGANIZATION,
            CAP,
            BTreeMap::new(),
            OrganizationRosterError::MissingOrganizer,
        ),
        (
            "two organizers",
            ORGANIZATION,
            CAP,
            members(&[organizer.clone(), member(2, MemberRole::Organizer, 1)]),
            OrganizationRosterError::SecondOrganizer,
        ),
        (
            "hours over the cap",
            ORGANIZATION,
            CAP,
            members(&[member(1, MemberRole::Organizer, CAP + 1)]),
            OrganizationRosterError::HoursOverCap,
        ),
        (
            "zero household",
            ORGANIZATION,
            CAP,
            members(&[
                organizer.clone(),
                OrganizationMember::new(ORGANIZATION, [0; 32], 0, MemberRole::Cadre, 1),
            ]),
            OrganizationRosterError::ZeroHousehold,
        ),
        (
            "member of another organization",
            ORGANIZATION,
            CAP,
            members(&[
                organizer.clone(),
                OrganizationMember::new(ORGANIZATION + 1, household(2), 0, MemberRole::Cadre, 1),
            ]),
            OrganizationRosterError::MemberIdMismatch,
        ),
        (
            "map key differs from member id",
            ORGANIZATION,
            CAP,
            BTreeMap::from([(OrganizationMemberId::from_bytes([9; 32]), organizer.clone())]),
            OrganizationRosterError::MemberIdMismatch,
        ),
    ];
    for (label, organization, cap, rows, expected) in cases {
        assert_eq!(
            OrganizationRoster::new(organization, cap, rows),
            Err(expected),
            "the constructor refuses: {label}"
        );
    }
}

#[test]
fn constructor_refuses_two_members_in_one_household() {
    // Two rows that claim the same household must carry the same digest, so one of them is keyed
    // under a forged id that sorts after the organizer's; the household check names the fault
    // before the id check.
    let organizer = member(1, MemberRole::Organizer, 8);
    let mut twin = member(1, MemberRole::Cadre, 1);
    twin.id = OrganizationMemberId::from_bytes([0xff; 32]);
    assert!(organizer.id < twin.id, "the forged id is read second");
    let rows = BTreeMap::from([(organizer.id, organizer), (twin.id, twin)]);
    assert_eq!(
        OrganizationRoster::new(ORGANIZATION, CAP, rows),
        Err(OrganizationRosterError::DuplicateHousehold)
    );
}

#[test]
fn with_member_adds_without_changing_the_original() {
    let before = roster();
    let added = member(4, MemberRole::Supporter, 3);
    let after = before
        .with_member(added.clone())
        .expect("a new household under the cap joins");
    assert_eq!(before, roster(), "the original roster is unchanged");
    assert_eq!(after.len(), 4);
    assert_eq!(after.member(added.id), Some(&added));
    assert_eq!(
        before.with_member(added.clone()),
        Ok(after.clone()),
        "the same addition gives the same roster"
    );
    assert_eq!(
        before.with_member(member(2, MemberRole::Supporter, 1)),
        Err(OrganizationRosterError::DuplicateHousehold),
        "a household already on the roster cannot join twice"
    );
    assert_eq!(
        before.with_member(member(5, MemberRole::Organizer, 1)),
        Err(OrganizationRosterError::SecondOrganizer)
    );
    assert_eq!(
        before.with_member(member(5, MemberRole::Cadre, CAP + 1)),
        Err(OrganizationRosterError::HoursOverCap)
    );
}

#[test]
fn without_member_removes_without_changing_the_original() {
    let before = roster();
    let leaving = OrganizationMemberId::derive(ORGANIZATION, household(3));
    let after = before
        .without_member(leaving)
        .expect("a supporter can leave");
    assert_eq!(before, roster(), "the original roster is unchanged");
    assert_eq!(after.member(leaving), None);
    assert_eq!(after.len(), 2);
    assert_eq!(before.without_member(leaving), Ok(after.clone()));
    assert_eq!(
        after.without_member(leaving),
        Err(OrganizationRosterError::UnknownMember)
    );
    assert_eq!(
        before.without_member(OrganizationMemberId::derive(ORGANIZATION, household(1))),
        Err(OrganizationRosterError::MissingOrganizer),
        "the organization keeps its organizer"
    );
}

#[test]
fn name_records_a_record_digest_without_changing_the_original() {
    let before = roster();
    let cadre = OrganizationMemberId::derive(ORGANIZATION, household(2));
    let once = before
        .name(cadre, [0xaa; 32])
        .expect("a receipt can name a member");
    let twice = once
        .name(cadre, [0x11; 32])
        .expect("a commitment can name a member");
    assert_eq!(before, roster(), "the original roster is unchanged");
    assert!(once
        .member(cadre)
        .expect("the cadre stays")
        .named_by
        .contains(&[0xaa; 32]));
    assert_eq!(
        twice.member(cadre).expect("the cadre stays").named_by,
        BTreeSet::from([[0x11; 32], [0xaa; 32]]),
        "records are held in digest order"
    );
    assert_eq!(
        once.name(cadre, [0xaa; 32]),
        Ok(once.clone()),
        "naming the same record again changes nothing"
    );
    assert_eq!(
        before
            .name(cadre, [0xaa; 32])
            .and_then(|r| r.name(cadre, [0x11; 32])),
        before
            .name(cadre, [0x11; 32])
            .and_then(|r| r.name(cadre, [0xaa; 32])),
        "the order of naming does not change the roster"
    );
    assert_eq!(
        before.name(OrganizationMemberId::from_bytes([9; 32]), [0xaa; 32]),
        Err(OrganizationRosterError::UnknownMember)
    );
    assert_eq!(
        before.name(cadre, [0; 32]),
        Err(OrganizationRosterError::ZeroRecord)
    );
}

fn slice(households: u64, invited_period: u64) -> MemberSlice {
    MemberSlice {
        site_id: [0x51; 32],
        unit_id: [0x52; 32],
        households,
        invited_period,
        apart: None,
    }
}

fn slice_member(byte: u8, slice: MemberSlice) -> OrganizationMember {
    OrganizationMember::slice_of(ORGANIZATION, household(byte), slice, 0)
}

#[test]
fn a_slice_id_is_the_framed_digest_of_its_group_workplace_and_invitation_period() {
    assert_eq!(ORGANIZATION_SLICE_DOMAIN, b"babylon.org-member-slice.v1");
    let mut layout = b"babylon.org-member-slice.v1".to_vec();
    layout.push(0);
    layout.extend_from_slice(&ORGANIZATION.to_be_bytes());
    layout.extend_from_slice(&household(7));
    layout.extend_from_slice(&[0x51; 32]);
    layout.extend_from_slice(&[0x52; 32]);
    layout.extend_from_slice(&3_u64.to_be_bytes());
    let id = OrganizationMemberId::derive_slice(ORGANIZATION, household(7), &slice(2, 3));
    assert_eq!(id.to_bytes(), content_digest::sha256_of(&layout));
    assert_eq!(
        id,
        OrganizationMemberId::derive_slice(ORGANIZATION, household(7), &slice(5, 3)),
        "the slice's households are not part of its identity"
    );
    assert_ne!(
        id,
        OrganizationMemberId::derive_slice(ORGANIZATION, household(7), &slice(2, 4))
    );
    assert_ne!(id, OrganizationMemberId::derive(ORGANIZATION, household(7)));
    assert_eq!(
        OrganizationMemberId::of(ORGANIZATION, household(7), Some(&slice(2, 3))),
        id
    );
    assert_eq!(
        OrganizationMemberId::of(ORGANIZATION, household(7), None),
        OrganizationMemberId::derive(ORGANIZATION, household(7))
    );
}

#[test]
fn a_group_joins_in_several_slices_that_the_roster_counts_by_workplace() {
    let rows = [
        member(1, MemberRole::Organizer, 8),
        slice_member(7, slice(2, 3)),
        slice_member(7, slice(1, 5)),
        slice_member(8, slice(4, 5)),
    ];
    let roster = OrganizationRoster::new(ORGANIZATION, CAP, members(&rows))
        .expect("a group's slices of different periods sit side by side");
    let joined = slice_member(7, slice(2, 3));
    assert_eq!(joined.role, MemberRole::Supporter);
    assert_eq!(joined.available_hours, 0, "a slice gives no practice hours");
    assert_eq!(joined.slice_households(), Some(2));
    assert_eq!(member(2, MemberRole::Cadre, 1).slice_households(), None);
    let workplace = ([0x51; 32], [0x52; 32]);
    assert_eq!(
        roster.shares(),
        Some(BTreeMap::from([
            ((household(7), workplace.0, workplace.1), 3),
            ((household(8), workplace.0, workplace.1), 4),
        ]))
    );
    let of_seven: Vec<_> = roster
        .slices_of(household(7), workplace.0, workplace.1)
        .map(|(_, slice)| (slice.households, slice.invited_period))
        .collect();
    let mut expected = vec![(2, 3), (1, 5)];
    expected.sort_by_key(|(households, period)| {
        OrganizationMemberId::derive_slice(ORGANIZATION, household(7), &slice(*households, *period))
    });
    assert_eq!(
        of_seven, expected,
        "a group's slices come in member id order"
    );
}

#[test]
fn constructor_refuses_a_malformed_slice_or_a_group_that_is_both_whole_and_sliced() {
    let organizer = member(1, MemberRole::Organizer, 8);
    let with = |row: OrganizationMember| members(&[organizer.clone(), row]);
    let mut cadre = slice_member(7, slice(2, 3));
    cadre.role = MemberRole::Cadre;
    let mut with_hours = slice_member(7, slice(2, 3));
    with_hours.available_hours = 1;
    let mut whole_id = slice_member(7, slice(2, 3));
    whole_id.id = OrganizationMemberId::derive(ORGANIZATION, household(7));
    let cases = [
        (
            "a slice of no household",
            with(slice_member(7, slice(0, 3))),
            OrganizationRosterError::MalformedSlice,
        ),
        (
            "a slice of no workplace",
            with(slice_member(
                7,
                MemberSlice {
                    site_id: [0; 32],
                    ..slice(2, 3)
                },
            )),
            OrganizationRosterError::MalformedSlice,
        ),
        (
            "a slice of no unit",
            with(slice_member(
                7,
                MemberSlice {
                    unit_id: [0; 32],
                    ..slice(2, 3)
                },
            )),
            OrganizationRosterError::MalformedSlice,
        ),
        (
            "a slice that is cadre",
            with(cadre),
            OrganizationRosterError::MalformedSlice,
        ),
        (
            "a slice that offers practice hours",
            with(with_hours),
            OrganizationRosterError::MalformedSlice,
        ),
        (
            "a slice under its group's whole identity",
            BTreeMap::from([(organizer.id, organizer.clone()), (whole_id.id, whole_id)]),
            OrganizationRosterError::MemberIdMismatch,
        ),
        (
            "a group that is a member whole and through a slice",
            members(&[
                organizer.clone(),
                member(7, MemberRole::Supporter, 1),
                slice_member(7, slice(2, 3)),
            ]),
            OrganizationRosterError::DuplicateHousehold,
        ),
    ];
    for (label, rows, expected) in cases {
        assert_eq!(
            OrganizationRoster::new(ORGANIZATION, CAP, rows),
            Err(expected),
            "the constructor refuses {label}"
        );
    }
}

#[test]
fn a_whole_member_is_written_as_before_slices_and_a_slice_round_trips() {
    let whole = serde_json::to_value(member(2, MemberRole::Cadre, 4)).expect("a member encodes");
    assert!(
        whole.get("slice").is_none(),
        "a whole group's record keeps the bytes it had before slices"
    );
    let row = slice_member(7, slice(2, 3));
    let bytes = serde_json::to_vec(&row).expect("a slice encodes");
    let decoded: OrganizationMember = serde_json::from_slice(&bytes).expect("a slice decodes");
    assert_eq!(decoded, row);
    let mut extra: Value = serde_json::from_slice(&bytes).expect("the bytes are JSON");
    extra["slice"]["workers"] = serde_json::json!(2);
    assert!(
        serde_json::from_value::<OrganizationMember>(extra).is_err(),
        "a slice refuses unknown fields"
    );
}

#[test]
fn roster_round_trips_through_serde_and_refuses_an_invalid_wire_form() {
    let named = roster()
        .name(
            OrganizationMemberId::derive(ORGANIZATION, household(2)),
            [0xaa; 32],
        )
        .expect("the cadre is on the roster");
    let bytes = serde_json::to_vec(&named).expect("a roster encodes");
    let decoded: OrganizationRoster = serde_json::from_slice(&bytes).expect("a roster decodes");
    assert_eq!(decoded, named);

    let mut wire: Value = serde_json::from_slice(&bytes).expect("the bytes are JSON");
    wire["hours_cap"] = serde_json::json!(1);
    assert!(
        serde_json::from_value::<OrganizationRoster>(wire).is_err(),
        "decoding validates the roster"
    );
    let mut extra: Value = serde_json::from_slice(&bytes).expect("the bytes are JSON");
    extra["members"][0]["rank"] = serde_json::json!(1);
    assert!(
        serde_json::from_value::<OrganizationRoster>(extra).is_err(),
        "a member refuses unknown fields"
    );
}

fn partner(actor_id: u64, authority: u8, label: &str) -> OrganizerPartner {
    OrganizerPartner {
        actor_id,
        authority_id: [authority; 16],
        label: label.into(),
        policy: OrganizerPartnerPolicy::Participate,
        permits_work_report: actor_id == 102,
        permits_maintenance_report: actor_id == 102,
    }
}

fn participant(contributor_id: u64, actor_id: u64, hours: u64) -> OrganizerParticipant {
    OrganizerParticipant {
        contributor_id,
        label: format!("Participant {contributor_id}"),
        available_hours: hours,
        commitments: vec![OrganizerContribution { actor_id, hours }],
        concern: "Understand reduced work".into(),
        objection: "Do not promise hours we do not have".into(),
        review_condition: "Review after resolution".into(),
    }
}

/// The Wayne organizer fixture: the organizer's household commits hours to the organization, the
/// workplace committee and neighborhood group bodies commit to their own actors.
fn wayne_config() -> OrganizerConfig {
    let participants = vec![
        participant(201, ORGANIZATION, 8),
        participant(202, 102, 8),
        participant(203, 103, 8),
    ];
    let bindings = participants
        .iter()
        .map(|row| OrganizerHouseholdBinding {
            contributor_id: row.contributor_id,
            principal_id: [u8::try_from(row.contributor_id - 150).expect("small id"); 32],
        })
        .collect();
    OrganizerConfig {
        prisons: None,
        doctrine: None,
        election: None,
        agitation: None,
        dues: None,
        organization: None,
        strike: None,
        hearing: None,
        review: None,
        schema_version: ORGANIZER_SCHEMA_VERSION,
        collection: None,
        time_binding: OrganizerTimeBindingMode::Household { bindings },
        aid_bindings: vec![],
        campaign_id: [1; 16],
        controlled_actor_id: ORGANIZATION,
        input_authority_id: [2; 16],
        organization_label: "Wayne Organizing Collective".into(),
        workplace_id: 104,
        workplace_process_id: [8; 32],
        workplace_label: "Wayne metal-parts workplace".into(),
        workplace_partner: partner(102, 3, "Workplace committee"),
        neighborhood_partner: partner(103, 4, "Neighborhood contact group"),
        participants,
        county_workplaces: Vec::new(),
        county_landlords: Vec::new(),
        faction: None,
        county_lender: None,
        county_doors: None,
        inquiry_hours: 2,
        contact_hours: 2,
        partner_response_hours: 2,
        initial_agreement_through_period: 3,
        contact_renewal_periods: 2,
        content_digest: [5; 32],
        initial_observations: vec![],
    }
}

#[test]
fn opening_roster_is_the_organizer_alone() {
    let config = wayne_config();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the fixture config opens");
    let roster = babylon_practice_contract::opening_organization_roster(&config, &opening, 8)
        .expect("the opening has one organizer");
    assert_eq!(roster.organization(), ORGANIZATION);
    assert_eq!(
        roster.len(),
        1,
        "partner bodies and contacts are not members"
    );
    let organizer = roster.organizer();
    assert_eq!(organizer.household, [51; 32]);
    assert_eq!(
        organizer.id,
        OrganizationMemberId::derive(ORGANIZATION, [51; 32])
    );
    assert_eq!(organizer.role, MemberRole::Organizer);
    assert_eq!(organizer.joined_period, 0);
    assert_eq!(organizer.available_hours, 8);
    assert!(
        organizer.named_by.is_empty(),
        "no record names anyone at the opening"
    );
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&config, &opening, 8),
        Ok(roster),
        "the opening roster is deterministic"
    );
}

#[test]
fn opening_roster_refuses_what_it_cannot_read() {
    let config = wayne_config();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the fixture config opens");
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&config, &opening, 7),
        Err(OrganizationRosterError::HoursOverCap),
        "the organizer's hours must fit the Designed cap"
    );

    let mut fixed = config.clone();
    fixed.time_binding = OrganizerTimeBindingMode::FixedTimeControl;
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&fixed, &opening, 8),
        Err(OrganizationRosterError::NoHouseholdIdentity),
        "fixed time control names no household"
    );

    let mut later = opening.clone();
    later.period = 1;
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&config, &later, 8),
        Err(OrganizationRosterError::NotOpening)
    );

    let mut nobody = config.clone();
    nobody.participants[0].commitments[0].actor_id = 102;
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&nobody, &opening, 8),
        Err(OrganizationRosterError::MissingOrganizer),
        "no participant gives the organization its hours"
    );

    let mut two = config.clone();
    two.participants[1].commitments[0].actor_id = ORGANIZATION;
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&two, &opening, 8),
        Err(OrganizationRosterError::AmbiguousOpeningOrganizer),
        "the opening names one organizer's standing time"
    );

    let mut broken = config;
    broken.schema_version = 0;
    assert_eq!(
        babylon_practice_contract::opening_organization_roster(&broken, &opening, 8),
        Err(OrganizationRosterError::Organizer(
            OrganizerError::UnsupportedSchema
        ))
    );
}
