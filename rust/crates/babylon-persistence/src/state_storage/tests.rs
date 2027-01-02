use super::layout;
use super::lookup::{IdentityEntry, IdentityKind, TypedLookup};
use super::register::{
    expand, restore_section, Block, OpeningRegister, StorageError, StoredSection, DOMAIN, MAX_BYTES,
};
use super::schema::{Cursor, Section};
use super::{debt, market, offers, register, schema};
use crate::economic_catalog::NationalOpponent;
use crate::material_storage::MaterialProvenance;
use crate::michigan_content::MichiganContentPreset;
use babylon_kernel::content_digest;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_practice_contract::OrganizerPeriodJournal;
use babylon_tick::material_world::{MaterialWorldRegister, PayFightRegister};

use crate::production_projection::recurring_fixture as recurring_control;

fn opening(preset: MichiganContentPreset) -> MaterialRuntimeFoundation {
    preset
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation")
}
fn admit_delta(lookup: &TypedLookup, delta: &[IdentityEntry]) -> TypedLookup {
    let mut entries = lookup.entries().to_vec();
    entries.extend_from_slice(delta);
    TypedLookup::from_entries(entries).expect("the authored entries admit the value")
}
#[test]
fn current_tick_reconstructs_exact_canonical_register_without_current_input() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let base = foundation.initial_register().canonical_bytes().to_vec();
    let catalog = foundation.material_catalog().clone();
    let authority = OpeningRegister::from_canonical(&catalog, &base, None)
        .expect("the canonical bytes admit the value");
    let lookup = authority.lookup().clone();
    let session = foundation
        .into_session()
        .expect("the fixture opens a session");
    let actions =
        OrderedPracticeActionBatch::empty(session.graph_session().session_identity().clone(), 1)
            .expect("the empty authored batch constructs");
    let candidate = session
        .prepare_advance(&actions)
        .expect("the session prepares the authored advance");
    let current = candidate.material().register().canonical_bytes();
    let admitted_current = MaterialWorldRegister::decode_external(&catalog, current.to_vec())
        .expect("the committed canonical bytes decode");
    let encoded = register::encode_register_with_opening(&authority, &admitted_current, &lookup)
        .expect("the register encodes with its opening");
    let updated = admit_delta(&lookup, &encoded.lookup_delta);
    assert_eq!(
        register::decode_admitted(
            &catalog,
            &authority,
            &encoded.package,
            &updated,
            [0; 32],
            None
        )
        .expect("the admitted canonical bytes decode")
        .canonical_bytes(),
        current
    );
    assert_eq!(
        encoded.package,
        register::encode_register_with_opening(&authority, &admitted_current, &lookup)
            .expect("the register encodes with its opening")
            .package
    );
    // Later receipt ownership must not change an earlier state prefix binding.
    let mut later = updated;
    later
        .intern(IdentityKind::Contribution, [231; 32])
        .expect("the fixture interner admits the symbol");
    assert_eq!(
        register::decode_admitted(
            &catalog,
            &authority,
            &encoded.package,
            &later,
            [0; 32],
            None
        )
        .expect("the admitted canonical bytes decode")
        .canonical_bytes(),
        current
    );
}
#[test]
fn current_organizer_bytes_are_retained_instead_of_assuming_empty_trailer() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let defines = MichiganDefines::parse(include_str!(
        "../../../../../content/scenarios/michigan/defines.toml"
    ))
    .expect("the authored literal parses as the declared type");
    let register = foundation.initial_register().clone();
    let config = crate::organizer_content::config(
        CampaignId::from_uuid(Uuid::from_u128(719)),
        &defines.organizer,
        foundation.material_catalog().process_outputs[0]
            .process_id
            .as_bytes(),
    )
    .expect("the fixture call `config` succeeds for the authored inputs");
    let organizer = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let register = register
        .with_organizer(
            foundation.material_catalog(),
            config,
            organizer,
            OrganizerPeriodJournal::empty(),
        )
        .expect("the fixture builder accepts the authored options");
    let base = register.canonical_bytes();
    assert!(register.organizer_config().is_some());
    let authority = OpeningRegister::from_canonical(foundation.material_catalog(), base, None)
        .expect("the canonical bytes admit the value");
    let lookup = authority.lookup().clone();
    let admitted_current =
        MaterialWorldRegister::decode_external(foundation.material_catalog(), base.to_vec())
            .expect("the committed canonical bytes decode");
    let encoded = register::encode_register_with_opening(&authority, &admitted_current, &lookup)
        .expect("the register encodes with its opening");
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &encoded.package,
            &lookup,
            [0; 32],
            None
        )
        .expect("the admitted canonical bytes decode")
        .canonical_bytes(),
        base
    );
    let trailer = schema::sections(base)
        .expect("the fixture call `sections` succeeds for the authored inputs")
        .pop()
        .expect("the fixture map holds the entry being removed");
    assert!(trailer.end - trailer.start > 1);
}
#[test]
fn wrong_base_damaged_package_and_trailing_bytes_refuse() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let base = foundation.initial_register().canonical_bytes();
    let authority = OpeningRegister::from_canonical(foundation.material_catalog(), base, None)
        .expect("the canonical bytes admit the value");
    let lookup = authority.lookup().clone();
    let admitted_current =
        MaterialWorldRegister::decode_external(foundation.material_catalog(), base.to_vec())
            .expect("the committed canonical bytes decode");
    let encoded = register::encode_register_with_opening(&authority, &admitted_current, &lookup)
        .expect("the register encodes with its opening");
    let mut damaged = encoded.package.clone();
    damaged[DOMAIN.len()] ^= 1;
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &damaged,
            &lookup,
            [0; 32],
            None
        ),
        Err(StorageError::ParentMismatch)
    );
    let mut trailing = encoded.package.clone();
    trailing.push(0);
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &trailing,
            &lookup,
            [0; 32],
            None
        ),
        Err(StorageError::Trailing)
    );
    let mut future = encoded.package;
    future[0] ^= 1;
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &future,
            &lookup,
            [0; 32],
            None
        ),
        Err(StorageError::Version)
    );
}
#[test]
fn typed_lookup_does_not_alias_equal_bytes_across_identity_domains() {
    let mut lookup = TypedLookup::default();
    let bytes = [0; 32];
    let site = lookup
        .intern(IdentityKind::Site, bytes)
        .expect("the fixture interner admits the symbol");
    let good = lookup
        .intern(IdentityKind::Good, bytes)
        .expect("the fixture interner admits the symbol");
    assert_ne!(site, good);
    assert_eq!(
        lookup
            .intern(IdentityKind::Site, bytes)
            .expect("the fixture interner admits the symbol"),
        site
    );
    assert_eq!(
        lookup.resolve(site, IdentityKind::Good),
        Err(StorageError::IdentityKind)
    );
    assert_eq!(
        lookup.resolve(u32::MAX, IdentityKind::Site),
        Err(StorageError::LookupIndex)
    );
    let packed = register::encode_lookup(lookup.entries())
        .expect("the fixture value encodes to its canonical bytes");
    assert_eq!(packed.len(), 70);
    assert_eq!(&packed[..4], &2_u32.to_be_bytes());
    assert_eq!(packed[4], IdentityKind::Site as u8);
    assert_eq!(&packed[5..37], bytes);
    assert_eq!(packed[37], IdentityKind::Good as u8);
    assert_eq!(&packed[38..70], bytes);
}
#[test]
fn typed_lookup_refuses_unknown_tags_and_duplicates() {
    let entry = IdentityEntry {
        kind: IdentityKind::Site,
        bytes: [7; 32],
    };
    assert!(matches!(
        TypedLookup::from_entries(vec![entry, entry]),
        Err(StorageError::DuplicateIdentity)
    ));
    assert_eq!(IdentityKind::from_tag(255), Err(StorageError::IdentityKind));
}
#[test]
fn account_and_equipment_variants_use_their_own_typed_domain() {
    for (tag, expected) in [
        (1, IdentityKind::Site),
        (2, IdentityKind::FinalDemandPrincipal),
        (3, IdentityKind::OrganizationAccount),
        (4, IdentityKind::PublicAccount),
    ] {
        let mut raw = 1_u32.to_be_bytes().to_vec();
        raw.push(tag);
        raw.extend_from_slice(&[19; 32]);
        raw.extend_from_slice(&(-43_i128).to_be_bytes());
        let shape = super::layout(24).expect("the fixture layout builds");
        let mut lookup = TypedLookup::default();
        let normalized = register::normalize(&raw, shape, &mut lookup, true)
            .expect("the fixture content normalizes");
        assert_eq!(lookup.entries()[0].kind, expected);
        assert_eq!(
            expand(&normalized.bytes, 1, shape, &lookup, lookup.entries().len())
                .expect("the fixture call `expand` succeeds for the authored inputs"),
            raw
        );
    }
    let field = super::layout(43).expect("the fixture layout builds").fields[0];
    assert_eq!(
        layout::kind(field, &[0])
            .expect("the fixture call `kind` succeeds for the authored inputs"),
        IdentityKind::Installation
    );
    assert_eq!(
        layout::kind(field, &[1])
            .expect("the fixture call `kind` succeeds for the authored inputs"),
        IdentityKind::EquipmentCohort
    );
    assert_eq!(layout::kind(field, &[2]), Err(StorageError::IdentityKind));
}
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "`xor_restores_exact_numeric_bytes_but_refuses_changed_identity_rows` keeps one authored boundary's fixture and assertions together"
)]
fn xor_restores_exact_numeric_bytes_but_refuses_changed_identity_rows() {
    let shape = super::layout(10).expect("the fixture layout builds");
    let mut old = 1_u32.to_be_bytes().to_vec();
    old.extend_from_slice(&[7; 32]);
    old.extend_from_slice(&[9; 32]);
    old.extend_from_slice(&[11; 32]);
    old.extend_from_slice(&42_u64.to_be_bytes());
    let mut current = old.clone();
    current[107] = 43;
    let mut lookup = TypedLookup::default();
    let prior = register::normalize(&old, shape, &mut lookup, true)
        .expect("the fixture content normalizes");
    let next = register::normalize(&current, shape, &mut lookup, true)
        .expect("the fixture content normalizes");
    let xor = next
        .bytes
        .iter()
        .zip(&prior.bytes)
        .map(|(a, b)| a ^ b)
        .collect::<Vec<_>>();
    let block = register::compressed(
        3,
        register::columns(
            &xor,
            1,
            register::normalized_width(shape)
                .expect("the fixture call `normalized_width` succeeds for the authored inputs"),
        )
        .expect("the fixture call `columns` succeeds for the authored inputs"),
    )
    .expect("the fixture call `compressed` succeeds for the authored inputs");
    let stored = StoredSection {
        id: 10,
        mode: 3,
        count: Some(1),
        raw_length: current.len(),
        raw_digest: register::digest(&current),
        body_length: block.body_length,
        body_digest: block.body_digest,
        encoded: block.encoded,
    };
    let section = Section {
        id: 10,
        start: 0,
        end: old.len(),
        count: Some(1),
    };
    assert_eq!(
        restore_section(
            &stored,
            Some((&section, &old)),
            &lookup,
            lookup.entries().len()
        )
        .expect("the fixture call `restore_section` succeeds for the authored inputs"),
        current
    );
    let mut changed_key = current.clone();
    changed_key[4] = 8;
    let changed = register::normalize(&changed_key, shape, &mut lookup, true)
        .expect("the fixture content normalizes");
    let xor = changed
        .bytes
        .iter()
        .zip(&prior.bytes)
        .map(|(a, b)| a ^ b)
        .collect::<Vec<_>>();
    let block = register::compressed(
        3,
        register::columns(
            &xor,
            1,
            register::normalized_width(shape)
                .expect("the fixture call `normalized_width` succeeds for the authored inputs"),
        )
        .expect("the fixture call `columns` succeeds for the authored inputs"),
    )
    .expect("the fixture call `compressed` succeeds for the authored inputs");
    let changed_stored = StoredSection {
        id: 10,
        mode: 3,
        count: Some(1),
        raw_length: changed_key.len(),
        raw_digest: register::digest(&changed_key),
        body_length: block.body_length,
        body_digest: block.body_digest,
        encoded: block.encoded,
    };
    assert_eq!(
        restore_section(
            &changed_stored,
            Some((&section, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
    let mut malformed = stored;
    malformed.body_length += 1;
    assert_eq!(
        restore_section(
            &malformed,
            Some((&section, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
}
#[test]
fn compiled_layouts_include_all_empty_family_identity_fields() {
    for (id, width) in [(41, 81), (71, 282)] {
        assert_eq!(
            super::layout(id).expect("the fixture layout builds").width,
            width
        );
    }
    let mut lookup = TypedLookup::default();
    let mandate = lookup
        .intern(IdentityKind::AidMandate, [17; 32])
        .expect("the fixture interner admits the symbol");
    let order = lookup
        .intern(IdentityKind::Order, [17; 32])
        .expect("the fixture interner admits the symbol");
    assert_ne!(mandate, order);
    assert_eq!(
        IdentityKind::from_tag(20).expect("the authored tag names a known variant"),
        IdentityKind::AidMandate
    );
    assert_eq!(
        lookup
            .resolve(mandate, IdentityKind::AidMandate)
            .expect("the fixture call `resolve` succeeds for the authored inputs"),
        [17; 32]
    );
    assert_eq!(
        lookup.resolve(mandate, IdentityKind::Order),
        Err(StorageError::IdentityKind)
    );
    let encoded = register::encode_lookup(lookup.entries())
        .expect("the fixture value encodes to its canonical bytes");
    assert_eq!(encoded.len(), 70);
    assert_eq!(&encoded[..4], &2_u32.to_be_bytes());
    assert_eq!(encoded[4], 20);
    assert_eq!(&encoded[5..37], [17; 32]);
    assert_eq!(encoded[37], IdentityKind::Order as u8);
    assert_eq!(&encoded[38..70], [17; 32]);
    assert!(
        super::layout(72).is_none(),
        "retired Aid reserve has no current layout"
    );
    for id in [21, 26, 41, 50, 54, 61, 65, 67, 71] {
        let shape = super::layout(id).expect("the fixture layout builds");
        assert!(!shape.fields.is_empty());
        assert!(shape
            .fields
            .iter()
            .all(|field| field.offset + 32 <= shape.width));
    }
}

#[test]
fn raw_byte_admission_refuses_malformed_opening_and_current_before_typed_encoding() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let bytes = foundation.initial_register().canonical_bytes();
    assert!(OpeningRegister::from_canonical(
        foundation.material_catalog(),
        &bytes[..bytes.len() - 1],
        None,
    )
    .is_err());
    assert!(MaterialWorldRegister::decode_external(
        foundation.material_catalog(),
        bytes[..bytes.len() - 1].to_vec()
    )
    .is_err());
    let raw_opening = OpeningRegister::from_canonical(foundation.material_catalog(), bytes, None)
        .expect("the canonical bytes admit the value");
    let typed_opening = OpeningRegister::from_opening(foundation.initial_register())
        .expect("the opening register admits its sections");
    assert_eq!(
        raw_opening.lookup().entries(),
        typed_opening.lookup().entries()
    );
    let current =
        MaterialWorldRegister::decode_external(foundation.material_catalog(), bytes.to_vec())
            .expect("the committed canonical bytes decode");
    let raw_encoded =
        register::encode_register_with_opening(&raw_opening, &current, raw_opening.lookup())
            .expect("the register encodes with its opening");
    let typed_encoded = register::encode_register_with_opening(
        &typed_opening,
        foundation.initial_register(),
        typed_opening.lookup(),
    )
    .expect("the register encodes with its opening");
    assert_eq!(raw_encoded.package, typed_encoded.package);
}

use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::michigan_defines::MichiganDefines;
use crate::organizer_aid_fixture;
use crate::storage_compression;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::OrderId;
use babylon_practice_contract::OrganizerAidSupport;
use babylon_practice_contract::OrganizerCommitment;
use organizer_aid_fixture::Candidate;
use uuid::Uuid;

fn assert_aid_period_package(
    catalog: &MaterialCatalog,
    opening: &[u8],
    candidate: &Candidate,
    previous_chain: [u8; 32],
) -> [u8; 32] {
    use crate::material_storage::{self, LookupAnchor};
    let current = candidate.material().register();
    let receipts = candidate.material().receipt_bytes();
    let authority = OpeningRegister::from_canonical(catalog, opening, None)
        .expect("the canonical bytes admit the value");
    let encoded = material_storage::encode(current, receipts, &authority, previous_chain)
        .expect("the fixture value encodes canonically");
    // Independent inverse owns only the canonical immutable opening and stored packets.
    let inverse = OpeningRegister::from_canonical(catalog, opening, None)
        .expect("the canonical bytes admit the value");
    let tick = current.completed_tick();
    let lookup = material_storage::read_period_lookup(
        &inverse,
        tick,
        &encoded.lookup_delta_bytes,
        LookupAnchor::Previous(previous_chain),
    )
    .expect("the committed lookup table reads");
    assert_eq!(lookup.chain, encoded.lookup_chain);
    assert_eq!(lookup.previous_chain, previous_chain);
    let restored = material_storage::decode(
        MaterialProvenance {
            catalog,
            opening: &inverse,
            resolver: None,
        },
        tick,
        &encoded.register_storage_bytes,
        &encoded.receipt_storage_bytes,
        &lookup.lookup,
        lookup.chain,
        None,
    )
    .expect("the committed canonical bytes decode");
    assert_eq!(restored.0, current.canonical_bytes());
    assert_eq!(restored.1, receipts);
    assert_eq!(
        MaterialWorldRegister::decode_external(catalog, restored.0.clone())
            .expect("the committed canonical bytes decode"),
        *current
    );
    assert_eq!(
        babylon_tick::material_world::decode_material_receipts(&restored.1)
            .expect("the canonical bytes decode into the declared type"),
        babylon_tick::material_world::decode_material_receipts(receipts)
            .expect("the canonical bytes decode into the declared type")
    );
    let current_sections = schema::sections(&restored.0)
        .expect("the fixture call `sections` succeeds for the authored inputs");
    assert!(current_sections.iter().all(|section| section.id != 70));
    let organizer = current_sections
        .iter()
        .find(|section| section.id == 69)
        .expect("the fixture holds the searched element");
    assert!(organizer.raw(&restored.0).len() > 1);
    let saved = MaterialWorldRegister::decode_external(catalog, restored.0.clone())
        .expect("the committed canonical bytes decode");
    assert_eq!(saved.organizer_state(), current.organizer_state());
    // A valid packet cannot be transplanted to another predecessor attestation.
    assert!(matches!(
        material_storage::read_period_lookup(
            &inverse,
            tick,
            &encoded.lookup_delta_bytes,
            LookupAnchor::Previous([251; 32])
        ),
        Err(material_storage::Error::LookupChain)
    ));
    let mut damaged = encoded.register_storage_bytes.clone();
    damaged.push(0);
    assert!(material_storage::decode(
        MaterialProvenance {
            catalog,
            opening: &inverse,
            resolver: None
        },
        tick,
        &damaged,
        &encoded.receipt_storage_bytes,
        &lookup.lookup,
        lookup.chain,
        None,
    )
    .is_err());
    let mut damaged_lookup = encoded.lookup_delta_bytes.clone();
    damaged_lookup.push(0);
    assert!(matches!(
        material_storage::read_period_lookup(
            &inverse,
            tick,
            &damaged_lookup,
            LookupAnchor::Previous(previous_chain)
        ),
        Err(material_storage::Error::Trailing)
    ));
    assert_eq!(
        inverse.digest(),
        babylon_kernel::content_digest::sha256_of(opening)
    );
    encoded.lookup_chain
}
#[test]
fn local_grant_canonical_state_and_complete_receipt_package_inverse() {
    use babylon_practice_contract::OrganizerChoice;
    use organizer_aid_fixture as f;
    let mut cfg = f::config();
    cfg.aid_bindings[0].coordination_hours = 1;
    let mut session = f::authored_session(
        crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
        cfg,
        false,
        false,
    );
    let opening = session.material().canonical_bytes().to_vec();
    let authority = OpeningRegister::from_canonical(
        session.catalog(),
        &opening,
        Some(session.graph_session().stable_resolver()),
    )
    .expect("the canonical bytes admit the value");
    let chain = crate::material_storage::initial_lookup_chain(&authority)
        .expect("the opening register builds its first lookup chain");
    let accepted = f::commitment(&session, OrganizerChoice::LocalAid);
    let candidate = f::prepare(&session, Some(&accepted));
    assert_aid_period_package(session.catalog(), &opening, &candidate, chain);
    assert_retained_aid_postings(
        &candidate
            .material()
            .register()
            .organizer_journal()
            .and_then(|journal| journal.latest())
            .expect("the fixture register carries organizer journal entries")
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .support,
        2,
        4,
        6,
        0,
    );
    let receipts = babylon_tick::material_world::decode_material_receipts(
        candidate.material().receipt_bytes(),
    )
    .expect("the canonical bytes decode into the declared type");
    assert!(receipts.aid.iter().any(|row| row.outcome
        == babylon_material_circuit::AidOutcome::Granted
        && row.quantity == 2));
    assert_eq!(
        candidate
            .material()
            .register()
            .organizer_state()
            .expect("the fixture register carries organizer state")
            .pending_aid
            .len(),
        0
    );
    let mut sink = CollectingSink::default();
    f::commit(&mut session, &mut sink, candidate);
    assert_eq!(
        session
            .material()
            .organizer_journal()
            .and_then(|journal| journal.latest())
            .expect("the fixture register carries organizer journal entries")
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .authorization
            .gift
            .commitment,
        accepted
    );
}

fn assert_aid_dispatch(candidate: &Candidate, accepted: &OrganizerCommitment) -> OrderId {
    use babylon_material_circuit::AidOutcome;
    let first_state = candidate.material().register();
    let first_sections = schema::sections(first_state.canonical_bytes())
        .expect("the fixture call `sections` succeeds for the authored inputs");
    {
        let id = 71;
        assert_eq!(
            first_sections
                .iter()
                .find(|section| section.id == id)
                .expect("the fixture holds the searched element")
                .count,
            Some(1)
        );
    }
    assert_retained_aid_postings(
        &first_state
            .organizer_journal()
            .and_then(|journal| journal.latest())
            .expect("the fixture register carries organizer journal entries")
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .support,
        2,
        4,
        6,
        0,
    );
    let pending = &first_state
        .organizer_state()
        .expect("the fixture register carries organizer state")
        .pending_aid;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].gift.commitment, *accepted);
    let first_receipts = babylon_tick::material_world::decode_material_receipts(
        candidate.material().receipt_bytes(),
    )
    .expect("the canonical bytes decode into the declared type");
    assert!(first_receipts
        .aid
        .iter()
        .any(|r| r.outcome == AidOutcome::Dispatched && r.quantity == 2));
    first_receipts
        .aid
        .iter()
        .find(|r| r.outcome == AidOutcome::Dispatched)
        .expect("the fixture holds the searched element")
        .commitment_id
}

#[allow(
    clippy::too_many_lines,
    reason = "`assert_aid_arrival` keeps one authored boundary's fixture and assertions together"
)]
fn assert_aid_arrival(
    candidate: &Candidate,
    accepted: &OrganizerCommitment,
    commitment_id: OrderId,
    arrived: u64,
) -> usize {
    use babylon_material_circuit::{
        AccountId, AidOutcome, CircuitAccounting, MoneyTransferPurpose, OrganizationAccountId,
    };
    let receipts = babylon_tick::material_world::decode_material_receipts(
        candidate.material().receipt_bytes(),
    )
    .expect("the canonical bytes decode into the declared type");
    let granted = receipts
        .aid
        .iter()
        .filter(|r| r.outcome == AidOutcome::Granted)
        .map(|r| r.quantity)
        .sum::<u64>();
    let lost = receipts
        .aid
        .iter()
        .filter(|r| r.outcome == AidOutcome::Lost)
        .map(|r| r.quantity)
        .sum::<u64>();
    assert_eq!(granted, arrived);
    assert_eq!(lost, 2 - arrived);
    assert!(receipts
        .aid
        .iter()
        .all(|r| r.commitment_id == commitment_id && r.dispatch_period == 1));
    let payer = AccountId::Organization(OrganizationAccountId::from_bytes([96; 32]));
    assert!(receipts.money_transfers.iter().all(|r| r.purpose
        != MoneyTransferPurpose::Cash(babylon_material_circuit::CashTransferPurpose::MutualAid)));
    let CircuitAccounting::Monetary(economy) = &candidate.material().register().state().accounting
    else {
        panic!("actual monetary gift")
    };
    assert_eq!(
        economy
            .book
            .cash(payer)
            .expect("the fixture book holds the payer account")
            .micro_units(),
        0
    );
    assert_eq!(economy.aid.freight.len(), 0);
    assert_eq!(
        economy
            .book
            .cash(AccountId::Household(organizer_aid_fixture::recipient()))
            .expect("recipient account")
            .micro_units(),
        6
    );
    let closed_sections = schema::sections(candidate.material().register().canonical_bytes())
        .expect("the fixture call `sections` succeeds for the authored inputs");
    {
        let id = 71;
        assert_eq!(
            closed_sections
                .iter()
                .find(|section| section.id == id)
                .expect("the fixture holds the searched element")
                .count,
            Some(0)
        );
    }
    let completed = candidate
        .material()
        .register()
        .organizer_state()
        .expect("the fixture register carries organizer state");
    let completed_entries = candidate
        .material()
        .register()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the fixture register carries organizer journal entries");
    assert_eq!(completed.pending_aid.len(), 0);
    assert_eq!(
        completed_entries
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .authorization
            .gift
            .commitment,
        *accepted
    );
    assert_eq!(
        completed_entries
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .authorization
            .dispatch_period,
        1
    );
    assert_eq!(
        completed_entries
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .period,
        2
    );
    assert_retained_aid_postings(
        &completed_entries
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .support,
        0,
        0,
        0,
        2 - arrived,
    );
    candidate
        .material()
        .register()
        .organizer_journal()
        .expect("the fixture register carries organizer journal")
        .periods
        .iter()
        .map(|entries| entries.aid_receipts.len())
        .sum::<usize>()
}

fn routed_aid_package_sequence(loss_ppm: u32, arrived: u64) {
    use babylon_practice_contract::{OrganizerAidKind, OrganizerChoice};
    use organizer_aid_fixture as f;
    let mut cfg = f::config();
    cfg.aid_bindings[0].kind = OrganizerAidKind::Remote;
    cfg.aid_bindings[0].coordination_hours = 1;
    let mut session = f::authored_session_with_loss(
        crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
        cfg,
        false,
        true,
        loss_ppm,
    );
    let opening = session.material().canonical_bytes().to_vec();
    let immutable = opening.clone();
    let authority = OpeningRegister::from_canonical(
        session.catalog(),
        &opening,
        Some(session.graph_session().stable_resolver()),
    )
    .expect("the canonical bytes admit the value");
    let chain = crate::material_storage::initial_lookup_chain(&authority)
        .expect("the opening register builds its first lookup chain");
    let accepted = f::commitment(&session, OrganizerChoice::RemoteAid);
    let first = f::prepare(&session, Some(&accepted));
    let chain = assert_aid_period_package(session.catalog(), &opening, &first, chain);
    let commitment_id = assert_aid_dispatch(&first, &accepted);
    let mut sink = CollectingSink::default();
    f::commit(&mut session, &mut sink, first);
    let second = f::prepare(&session, None);
    let chain = assert_aid_period_package(session.catalog(), &opening, &second, chain);
    let terminal_count = assert_aid_arrival(&second, &accepted, commitment_id, arrived);
    f::commit(&mut session, &mut sink, second);
    let third = f::prepare(&session, None);
    assert_aid_period_package(session.catalog(), &opening, &third, chain);
    let receipts =
        babylon_tick::material_world::decode_material_receipts(third.material().receipt_bytes())
            .expect("the canonical bytes decode into the declared type");
    assert_eq!(receipts.aid.len(), 0);
    assert_eq!(
        third
            .material()
            .register()
            .organizer_state()
            .expect("the fixture register carries organizer state")
            .pending_aid
            .len(),
        0
    );
    assert_eq!(
        third
            .material()
            .register()
            .organizer_journal()
            .expect("the fixture register carries organizer journal")
            .periods
            .iter()
            .map(|entries| entries.aid_receipts.len())
            .sum::<usize>(),
        terminal_count
    );
    assert_eq!(opening, immutable);
}
#[test]
fn routed_dispatch_and_arrival_package_preserve_original_authorization_once() {
    routed_aid_package_sequence(0, 2);
}
#[test]
fn partial_freight_loss_package_preserves_exact_food_loss_and_settled_cash() {
    routed_aid_package_sequence(500_000, 1);
}
#[test]
fn total_freight_loss_package_keeps_cash_without_repeating_authorization() {
    routed_aid_package_sequence(1_000_000, 0);
}

fn assert_retained_aid_postings(
    support: &OrganizerAidSupport,
    dispatched: u64,
    hours: u64,
    granted: i128,
    lost: u64,
) {
    assert_eq!(
        serde_json::to_value(support).expect("the value serializes to JSON")["material_postings"],
        serde_json::json!({
            "dispatched_quantity": dispatched, "fulfillment_hours": hours,
            "payer_cash_granted_micros": granted.to_string(),
            "lost_quantity": lost
        })
    );
}

// These fixtures author complete inventory rows independently of the codec.
fn prefix_inventory(count: u32) -> Vec<u8> {
    let mut raw = count.to_be_bytes().to_vec();
    for row in 0..count {
        let mut site = [0; 32];
        site[28..].copy_from_slice(&row.to_be_bytes());
        raw.extend_from_slice(&site);
        raw.extend_from_slice(&[9; 32]);
        raw.extend_from_slice(&[11; 32]);
        raw.extend_from_slice(&register::digest(&row.to_le_bytes())[..8]);
    }
    raw
}
fn prefix_section(id: u16, raw: &[u8], count: usize) -> Section {
    Section {
        id,
        start: 0,
        end: raw.len(),
        count: Some(count),
    }
}
fn prefix_selected(old: &[u8], current: &[u8]) -> (Block, StoredSection, TypedLookup) {
    let old_count = u32::from_be_bytes(
        old[..4]
            .try_into()
            .expect("the fixture slice has the target length"),
    ) as usize;
    let count = u32::from_be_bytes(
        current[..4]
            .try_into()
            .expect("the fixture slice has the target length"),
    ) as usize;
    let old_section = prefix_section(10, old, old_count);
    let section = prefix_section(10, current, count);
    let mut lookup = TypedLookup::default();
    register::normalize(
        old,
        super::layout(10).expect("the fixture layout builds"),
        &mut lookup,
        true,
    )
    .expect("the fixture content normalizes");
    let selected = register::block(current, &section, Some((&old_section, old)), &mut lookup)
        .expect("the fixture call `block` succeeds for the authored inputs");
    let mut wire = Vec::new();
    register::append_block(&mut wire, current, &section, &selected)
        .expect("the fixture call `append_block` succeeds for the authored inputs");
    let stored = register::stored_section(&mut Cursor::new(&wire))
        .expect("the fixture call `stored_section` succeeds for the authored inputs");
    (selected, stored, lookup)
}
fn prefix_manual(old: &[u8], current: &[u8]) -> (StoredSection, TypedLookup) {
    let shape = super::layout(10).expect("the fixture layout builds");
    let count = u32::from_be_bytes(
        current[..4]
            .try_into()
            .expect("the fixture slice has the target length"),
    ) as usize;
    let mut lookup = TypedLookup::default();
    let previous =
        register::normalize(old, shape, &mut lookup, true).expect("the fixture content normalizes");
    let next = register::normalize(current, shape, &mut lookup, true)
        .expect("the fixture content normalizes");
    let delta = next
        .bytes
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ previous.bytes.get(index).copied().unwrap_or(0))
        .collect::<Vec<_>>();
    let body = register::columns(
        &delta,
        count,
        register::normalized_width(shape)
            .expect("the fixture call `normalized_width` succeeds for the authored inputs"),
    )
    .expect("the fixture call `columns` succeeds for the authored inputs");
    let body_length = body.len();
    let body_digest = register::digest(&body);
    let encoded = register::compressed(4, body)
        .expect("the fixture call `compressed` succeeds for the authored inputs")
        .encoded;
    (
        StoredSection {
            id: 10,
            mode: 4,
            count: Some(count),
            raw_length: current.len(),
            raw_digest: register::digest(current),
            body_length,
            body_digest,
            encoded,
        },
        lookup,
    )
}
#[test]
fn opening_prefix_producer_selects_smaller_frame_for_added_removed_and_rekeyed_rows() {
    let old = prefix_inventory(256);
    let added = prefix_inventory(257);
    let removed = prefix_inventory(255);
    let mut rekeyed = old.clone();
    let last = 4 + 255 * 104;
    rekeyed[last..last + 32].copy_from_slice(&[244; 32]);
    for current in [added, removed, rekeyed] {
        let (selected, stored, mut lookup) = prefix_selected(&old, &current);
        let count = stored
            .count
            .expect("the fixture section records its row count");
        let full_rows = register::normalize(
            &current,
            super::layout(10).expect("the fixture layout builds"),
            &mut lookup,
            false,
        )
        .expect("the fixture content normalizes");
        let full = register::compressed(
            2,
            register::columns(&full_rows.bytes, count, 20)
                .expect("the fixture call `columns` succeeds for the authored inputs"),
        )
        .expect("the fixture call `compressed` succeeds for the authored inputs");
        assert_eq!(
            selected.mode, 4,
            "current full-row fallback loses the retained opening prefix"
        );
        assert!(selected.encoded.len() < full.encoded.len());
        let base = prefix_section(10, &old, 256);
        assert_eq!(
            restore_section(
                &stored,
                Some((&base, &old)),
                &lookup,
                lookup.entries().len()
            )
            .expect("the fixture call `restore_section` succeeds for the authored inputs"),
            current
        );
    }
}
#[test]
fn opening_prefix_keeps_full_frame_when_smaller_and_preserves_empty_and_missing_base() {
    let old = prefix_inventory(256);
    let mut current = prefix_inventory(32);
    for row in current[4..].as_chunks_mut::<104>().0 {
        row[96..].fill(0);
    }
    let (selected, stored, lookup) = prefix_selected(&old, &current);
    assert_eq!(selected.mode, 2);
    let base = prefix_section(10, &old, 256);
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        )
        .expect("the fixture call `restore_section` succeeds for the authored inputs"),
        current
    );
    for (old, current) in [
        (prefix_inventory(0), prefix_inventory(1)),
        (prefix_inventory(1), prefix_inventory(0)),
    ] {
        assert_eq!(prefix_selected(&old, &current).0.mode, 2);
    }
    let section = prefix_section(10, &current, 32);
    let mut lookup = TypedLookup::default();
    assert_eq!(
        register::block(&current, &section, None, &mut lookup)
            .expect("the fixture call `block` succeeds for the authored inputs")
            .mode,
        2
    );
    assert_eq!(prefix_selected(&old, &old).0.mode, 0);
}
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "`opening_prefix_inverse_checks_base_layout_counts_extents_and_typed_prefix` keeps one authored boundary's fixture and assertions together"
)]
fn opening_prefix_inverse_checks_base_layout_counts_extents_and_typed_prefix() {
    let old = prefix_inventory(256);
    let current = prefix_inventory(257);
    let (mut stored, lookup) = prefix_manual(&old, &current);
    let mut base = prefix_section(10, &old, 256);
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        )
        .expect("the fixture call `restore_section` succeeds for the authored inputs"),
        current
    );
    assert_eq!(
        restore_section(&stored, None, &lookup, lookup.entries().len()),
        Err(StorageError::ParentMismatch)
    );
    base.id = 11;
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
    base.id = 10;
    base.count = Some(255);
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
    base.count = Some(256);
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old[..old.len() - 1])),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len() - 1
        ),
        Err(StorageError::LookupIndex)
    );
    let mut wrong = lookup.entries().to_vec();
    wrong[0].kind = IdentityKind::Contribution;
    let wrong = TypedLookup::from_entries(wrong).expect("the authored entries admit the value");
    assert_eq!(
        restore_section(&stored, Some((&base, &old)), &wrong, wrong.entries().len()),
        Err(StorageError::LookupIndex)
    );
    stored.body_length += 1;
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
    stored.body_length -= 1;
    stored.count = Some(
        super::layout(10)
            .expect("the fixture layout builds")
            .maximum
            + 1,
    );
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Count)
    );
    stored.id = 69;
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Layout)
    );
}
#[test]
fn opening_prefix_single_frame_and_digest_cannot_hide_truncation_or_extra_bytes() {
    let old = prefix_inventory(8);
    let current = prefix_inventory(9);
    let (mut stored, lookup) = prefix_manual(&old, &current);
    let base = prefix_section(10, &old, 8);
    let encoded = stored.encoded.clone();
    stored.encoded.pop();
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Compression)
    );
    stored.encoded = encoded.clone();
    stored.encoded.extend(
        storage_compression::compress_exact(&[], MAX_BYTES)
            .expect("the body fits the exact compressed bound"),
    );
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Compression)
    );
    stored.encoded = encoded;
    stored.body_digest[0] ^= 1;
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Compression)
    );
}
// Author a complete physical package with one explicit prefix block. This does
// not call typed encoding on invalid registers: decoder admission is the subject.
fn prefix_package(opening: &OpeningRegister, current: &[u8], id: u16) -> (Vec<u8>, TypedLookup) {
    let parsed = schema::sections(current)
        .expect("the fixture call `sections` succeeds for the authored inputs");
    let mut lookup = opening.lookup().clone();
    let mut blocks = Vec::new();
    for section in &parsed {
        let old = opening
            .sections
            .iter()
            .find(|old| old.id == section.id)
            .expect("the fixture holds the searched element");
        let old_raw = old.raw(opening.canonical_bytes());
        if section.id == id {
            let shape = super::layout(id).expect("the fixture layout builds");
            let prior = register::normalize(old_raw, shape, &mut lookup, false)
                .expect("the fixture content normalizes");
            let next = register::normalize(section.raw(current), shape, &mut lookup, true)
                .expect("the fixture content normalizes");
            let delta = next
                .bytes
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ prior.bytes.get(index).copied().unwrap_or(0))
                .collect::<Vec<_>>();
            blocks.push(
                register::compressed(
                    4,
                    register::columns(
                        &delta,
                        section
                            .count
                            .expect("the fixture section records its row count"),
                        register::normalized_width(shape).expect(
                            "the fixture call `normalized_width` succeeds for the authored inputs",
                        ),
                    )
                    .expect("the fixture call `columns` succeeds for the authored inputs"),
                )
                .expect("the fixture call `compressed` succeeds for the authored inputs"),
            );
        } else {
            blocks.push(
                register::block(current, section, Some((old, old_raw)), &mut lookup)
                    .expect("the fixture call `block` succeeds for the authored inputs"),
            );
        }
    }
    let mut package = DOMAIN.to_vec();
    package.extend_from_slice(&opening.digest());
    package.extend_from_slice(&register::digest(current));
    package.extend_from_slice(&[0; 32]);
    package.extend_from_slice(
        &u64::try_from(current.len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    package.extend_from_slice(
        &u32::try_from(lookup.entries().len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    package.extend_from_slice(
        &lookup
            .prefix_digest(lookup.entries().len())
            .expect("the fixture call `prefix_digest` succeeds for the authored inputs"),
    );
    package.extend_from_slice(
        &u16::try_from(parsed.len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    for (section, block) in parsed.iter().zip(blocks) {
        register::append_block(&mut package, current, section, &block)
            .expect("the fixture call `append_block` succeeds for the authored inputs");
    }
    (package, lookup)
}
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one malformed-package witness asserts every framing refusal in sequence"
)]
fn opening_prefix_full_admission_rejects_rehashed_duplicate_and_out_of_order_rows() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let authority = OpeningRegister::from_opening(foundation.initial_register())
        .expect("the opening register admits its sections");
    let canonical = authority.canonical_bytes();
    let section = authority
        .sections
        .iter()
        .find(|section| {
            section.count.is_some_and(|count| count >= 2) && layout::layout(section.id).is_some()
        })
        .expect("the fixture holds a multi-row state section");
    let width = layout::layout(section.id)
        .expect("the searched section is a fixed-width row section")
        .width;
    let section_id = section.id;
    let (package, lookup) = prefix_package(&authority, canonical, section_id);
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &package,
            &lookup,
            [0; 32],
            None
        )
        .expect("the admitted canonical bytes decode")
        .canonical_bytes(),
        canonical
    );
    register::decode_against_admitted(
        &authority,
        &package,
        &lookup,
        [0; 32],
        foundation.initial_register(),
    )
    .expect("the canonical bytes decode into the declared type");
    for duplicate in [true, false] {
        let mut invalid = canonical.to_vec();
        let first = section.start + 4;
        let second = first + width;
        let row = invalid[first..second].to_vec();
        if duplicate {
            invalid[second..second + width].copy_from_slice(&row);
        } else {
            invalid.copy_within(second..second + width, first);
            invalid[second..second + width].copy_from_slice(&row);
        }
        assert!(MaterialWorldRegister::decode_external(
            foundation.material_catalog(),
            invalid.clone()
        )
        .is_err());
        let (rehashed, lookup) = prefix_package(&authority, &invalid, section_id);
        assert_eq!(
            register::decode_admitted(
                foundation.material_catalog(),
                &authority,
                &rehashed,
                &lookup,
                [0; 32],
                None
            ),
            Err(StorageError::Canonical)
        );
        assert_eq!(
            register::decode_against_admitted(
                &authority,
                &rehashed,
                &lookup,
                [0; 32],
                foundation.initial_register()
            ),
            Err(StorageError::Canonical)
        );
    }
    let mut wrong_opening = package.clone();
    wrong_opening[DOMAIN.len()] ^= 1;
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &wrong_opening,
            &lookup,
            [0; 32],
            None
        ),
        Err(StorageError::ParentMismatch)
    );
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &package,
            &lookup,
            [1; 32],
            None
        ),
        Err(StorageError::DigestMismatch)
    );
    let mut trailing = package;
    trailing.push(0);
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &trailing,
            &lookup,
            [0; 32],
            None
        ),
        Err(StorageError::Trailing)
    );
}
#[test]
fn previous_state_storage_domain_is_explicitly_unsupported() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let authority = OpeningRegister::from_opening(foundation.initial_register())
        .expect("the opening register admits its sections");
    let encoded = register::encode_register_with_opening(
        &authority,
        foundation.initial_register(),
        authority.lookup(),
    )
    .expect("the register encodes with its opening");
    let mut old = encoded.package;
    old[..DOMAIN.len()].copy_from_slice(b"babylon.state-storage.v3\0");
    assert_eq!(
        register::decode_admitted(
            foundation.material_catalog(),
            &authority,
            &old,
            authority.lookup(),
            [0; 32],
            None
        ),
        Err(StorageError::Version)
    );
}
#[test]
fn opening_prefix_rehashed_references_still_refuse_future_and_wrong_identity_kind() {
    let old = prefix_inventory(8);
    let current = prefix_inventory(9);
    let base = prefix_section(10, &old, 8);
    for (index, expected) in [
        (u32::MAX, StorageError::LookupIndex),
        (1, StorageError::IdentityKind),
    ] {
        let (mut stored, lookup) = prefix_manual(&old, &current);
        let mut body = storage_compression::decompress_exact(
            &stored.encoded,
            stored.body_length,
            stored.body_digest,
            MAX_BYTES,
        )
        .expect("the compressed body decodes");
        // The added row has no opening bytes: its site reference is literal.
        for (column, byte) in index.to_be_bytes().iter().enumerate() {
            body[column * 9 + 8] = *byte;
        }
        stored.body_digest = register::digest(&body);
        stored.encoded = storage_compression::compress_exact(&body, MAX_BYTES)
            .expect("the body fits the exact compressed bound");
        assert_eq!(
            restore_section(
                &stored,
                Some((&base, &old)),
                &lookup,
                lookup.entries().len()
            ),
            Err(expected)
        );
    }
    let (stored, lookup) = prefix_manual(&old, &prefix_inventory(0));
    assert_eq!(
        restore_section(
            &stored,
            Some((&base, &old)),
            &lookup,
            lookup.entries().len()
        ),
        Err(StorageError::Count)
    );
    assert!(matches!(
        register::stored_section(&mut Cursor::new(&[0, 10, 5])),
        Err(StorageError::Framing)
    ));
}
#[test]
fn opening_prefix_equal_frame_keeps_full_columns() {
    let mut old = 1_u32.to_be_bytes().to_vec();
    old.extend_from_slice(&[7; 32]);
    old.extend_from_slice(&[0; 16]);
    let mut current = 2_u32.to_be_bytes().to_vec();
    current.extend_from_slice(&old[4..]);
    current.extend_from_slice(&[8; 32]);
    current.extend_from_slice(&[0; 16]);
    let shape = super::layout(14).expect("the fixture layout builds");
    let mut lookup = TypedLookup::default();
    let previous = register::normalize(&old, shape, &mut lookup, true)
        .expect("the fixture content normalizes");
    assert!(previous.bytes.iter().all(|byte| *byte == 0));
    let next = register::normalize(&current, shape, &mut lookup, true)
        .expect("the fixture content normalizes");
    let delta = next
        .bytes
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ previous.bytes.get(index).copied().unwrap_or(0))
        .collect::<Vec<_>>();
    assert_eq!(delta, next.bytes);
    let selected = register::block(
        &current,
        &prefix_section(14, &current, 2),
        Some((&prefix_section(14, &old, 1), &old)),
        &mut lookup,
    )
    .expect("the fixture call `block` succeeds for the authored inputs");
    assert_eq!(selected.mode, 2);
}

fn offer_lookup() -> TypedLookup {
    TypedLookup::from_entries(
        [
            (IdentityKind::Site, 7),
            (IdentityKind::Good, 9),
            (IdentityKind::Unit, 11),
        ]
        .map(|(kind, byte)| IdentityEntry {
            kind,
            bytes: [byte; 32],
        })
        .to_vec(),
    )
    .expect("the authored entries admit the value")
}
fn offer_rows() -> Vec<u8> {
    let mut raw = 6_u32.to_be_bytes().to_vec();
    for (ordinal, tag) in [3_u8, 1, 2, 2, 1, 3].into_iter().enumerate() {
        for byte in [7, 9, 11] {
            raw.extend_from_slice(&[byte; 32]);
        }
        raw.extend_from_slice(
            &(i128::try_from(ordinal).expect("the fixture value fits the target range") - 3)
                .to_be_bytes(),
        );
        raw.push(tag);
        for byte in 0..match tag {
            2 => 56,
            3 => 48,
            _ => 0,
        } {
            raw.push(
                byte + u8::try_from(ordinal).expect("the fixture value fits the target range"),
            );
        }
    }
    raw
}
#[test]
fn offer_storage_retains_all_variants_and_original_order() {
    let raw = offer_rows();
    let lookup = offer_lookup();
    let body = offers::encode(&raw, 6, &lookup).expect("the fixture value encodes canonically");
    assert_eq!(lookup.entries().len(), 3);
    assert_eq!(
        offers::decode(&body, 6, raw.len(), &lookup, 3)
            .expect("the committed canonical bytes decode"),
        raw
    );
    let mut changed = raw.clone();
    changed[100] ^= 1;
    changed[120] ^= 1;
    let body = offers::encode(&changed, 6, &lookup).expect("the fixture value encodes canonically");
    assert_eq!(
        offers::decode(&body, 6, changed.len(), &lookup, 3)
            .expect("the committed canonical bytes decode"),
        changed
    );
    assert_eq!(
        offers::decode(&body, 6, changed.len(), &lookup, 0),
        Err(StorageError::LookupIndex)
    );
    let wrong = TypedLookup::from_entries(vec![
        IdentityEntry {
            kind: IdentityKind::Good,
            bytes: [7; 32],
        },
        lookup.entries()[1],
        lookup.entries()[2],
    ])
    .expect("the authored entries admit the value");
    assert_eq!(
        offers::decode(&body, 6, changed.len(), &wrong, 3),
        Err(StorageError::IdentityKind)
    );
    assert!(offers::decode(&body, 5, changed.len(), &lookup, 3).is_err());
    assert!(offers::decode(&body, 6, changed.len() + 1, &lookup, 3).is_err());
    let mut invalid = body.clone();
    invalid[4] = 4;
    assert!(offers::decode(&invalid, 6, changed.len(), &lookup, 3).is_err());
    let mut trailing = body.clone();
    trailing.push(0);
    assert!(offers::decode(&trailing, 6, changed.len(), &lookup, 3).is_err());
    assert!(offers::decode(&body[..body.len() - 1], 6, changed.len(), &lookup, 3).is_err());
    assert!(offers::encode(&raw, 5, &lookup).is_err());
    let mut lookup = lookup;
    let section = prefix_section(34, &raw, 6);
    let selected = register::block(&raw, &section, Some((&section, &raw)), &mut lookup)
        .expect("the fixture call `block` succeeds for the authored inputs");
    assert_eq!(selected.mode, 0);
}
#[test]
fn offer_mode_refuses_wrong_section_and_damaged_body_digest() {
    let raw = offer_rows();
    let lookup = offer_lookup();
    let body = offers::encode(&raw, 6, &lookup).expect("the fixture value encodes canonically");
    let encoded = register::compressed(5, body)
        .expect("the fixture call `compressed` succeeds for the authored inputs");
    let mut stored = StoredSection {
        id: 34,
        mode: 5,
        count: Some(6),
        raw_length: raw.len(),
        raw_digest: register::digest(&raw),
        body_length: encoded.body_length,
        body_digest: encoded.body_digest,
        encoded: encoded.encoded,
    };
    assert_eq!(
        restore_section(&stored, None, &lookup, 3)
            .expect("the fixture call `restore_section` succeeds for the authored inputs"),
        raw
    );
    stored.id = 33;
    assert_eq!(
        restore_section(&stored, None, &lookup, 3),
        Err(StorageError::Layout)
    );
    stored.id = 34;
    stored.body_digest[0] ^= 1;
    assert_eq!(
        restore_section(&stored, None, &lookup, 3),
        Err(StorageError::Compression)
    );
}

#[test]
fn offer_selection_uses_frame_size_without_changing_existing_references() {
    let mut raw = 1_u32.to_be_bytes().to_vec();
    raw.extend_from_slice(&[0; 112]);
    raw.push(1);
    let entries = [IdentityKind::Site, IdentityKind::Good, IdentityKind::Unit]
        .map(|kind| IdentityEntry {
            kind,
            bytes: [0; 32],
        })
        .to_vec();
    let mut lookup =
        TypedLookup::from_entries(entries.clone()).expect("the authored entries admit the value");
    let normalized =
        offers::encode(&raw, 1, &lookup).expect("the fixture value encodes canonically");
    let normalized_size = storage_compression::compress_exact(&normalized, MAX_BYTES)
        .expect("the body fits the exact compressed bound")
        .len();
    let literal_size = storage_compression::compress_exact(&raw, MAX_BYTES)
        .expect("the body fits the exact compressed bound")
        .len();
    let selected = register::block(&raw, &prefix_section(34, &raw, 1), None, &mut lookup)
        .expect("the fixture call `block` succeeds for the authored inputs");
    assert_eq!(
        selected.mode,
        if normalized_size < literal_size { 5 } else { 1 }
    );
    assert_eq!(lookup.entries(), entries);
    let empty = 0_u32.to_be_bytes();
    let selected = register::block(&empty, &prefix_section(34, &empty, 0), None, &mut lookup)
        .expect("the fixture call `block` succeeds for the authored inputs");
    assert_eq!(selected.mode, 1); // Equal frames retain the literal representation.
    assert_eq!(lookup.entries(), entries);
}

#[test]
fn offer_candidate_cannot_enlarge_lookup_to_shrink_only_its_frame() {
    let count = 512_u32;
    let mut raw = count.to_be_bytes().to_vec();
    for ordinal in 0..count {
        for kind in 0..3_u8 {
            let mut seed = ordinal.to_be_bytes().to_vec();
            seed.push(kind);
            raw.extend_from_slice(&register::digest(&seed));
        }
        raw.extend_from_slice(&1_i128.to_be_bytes());
        raw.push(1);
    }
    let mut lookup = TypedLookup::default();
    let selected = register::block(
        &raw,
        &prefix_section(34, &raw, count as usize),
        None,
        &mut lookup,
    )
    .expect("the fixture call `block` succeeds for the authored inputs");
    assert!(
        lookup.entries().is_empty(),
        "offer candidate grew the shared lookup"
    );
    assert_eq!(selected.mode, 1);
}

#[test]
fn offer_mode_preserves_complete_canonical_admission_and_parent_binding() {
    let (catalog, state) = recurring_control::materials();
    let register = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the authored fixture satisfies the constructor invariants");
    let authority =
        OpeningRegister::from_opening(&register).expect("the opening register admits its sections");
    let canonical = authority.canonical_bytes();
    let parsed = schema::sections(canonical)
        .expect("the fixture call `sections` succeeds for the authored inputs");
    let mut lookup = authority.lookup().clone();
    let mut blocks = Vec::new();
    for section in &parsed {
        let raw = section.raw(canonical);
        blocks.push(if section.id == 34 {
            register::compressed(
                5,
                offers::encode(
                    raw,
                    section
                        .count
                        .expect("the fixture section records its row count"),
                    &lookup,
                )
                .expect("the fixture value encodes canonically"),
            )
            .expect("the fixture call `compressed` succeeds for the authored inputs")
        } else {
            register::block(canonical, section, Some((section, raw)), &mut lookup)
                .expect("the fixture call `block` succeeds for the authored inputs")
        });
    }
    assert!(parsed.iter().any(|section| section.id == 34));
    let mut package = DOMAIN.to_vec();
    package.extend_from_slice(&authority.digest());
    package.extend_from_slice(&register::digest(canonical));
    package.extend_from_slice(&[0; 32]);
    package.extend_from_slice(
        &u64::try_from(canonical.len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    package.extend_from_slice(
        &u32::try_from(lookup.entries().len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    package.extend_from_slice(
        &lookup
            .prefix_digest(lookup.entries().len())
            .expect("the fixture call `prefix_digest` succeeds for the authored inputs"),
    );
    package.extend_from_slice(
        &u16::try_from(parsed.len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    for (section, block) in parsed.iter().zip(blocks) {
        register::append_block(&mut package, canonical, section, &block)
            .expect("the fixture call `append_block` succeeds for the authored inputs");
    }
    assert_eq!(
        register::decode_admitted(&catalog, &authority, &package, &lookup, [0; 32], None)
            .expect("the admitted canonical bytes decode")
            .canonical_bytes(),
        canonical
    );
    package[DOMAIN.len()] ^= 1;
    assert_eq!(
        register::decode_admitted(&catalog, &authority, &package, &lookup, [0; 32], None),
        Err(StorageError::ParentMismatch)
    );
}

#[test]
fn missing_offer_references_do_not_hide_malformed_later_bytes() {
    let raw = offer_rows();
    let lookup = TypedLookup::default();
    assert_eq!(
        offers::encode(&raw, 6, &lookup),
        Err(StorageError::LookupIndex)
    );
    let mut invalid_tag = raw.clone();
    invalid_tag[4 + 112] = 4;
    assert_eq!(
        offers::encode(&invalid_tag, 6, &lookup),
        Err(StorageError::Framing)
    );
    let mut truncated = raw.clone();
    truncated.pop();
    assert_eq!(
        offers::encode(&truncated, 6, &lookup),
        Err(StorageError::Framing)
    );
    let mut trailing = raw;
    trailing.push(0);
    assert_eq!(
        offers::encode(&trailing, 6, &lookup),
        Err(StorageError::Trailing)
    );
    assert_eq!(lookup.entries().len(), 0);
}

#[test]
fn previous_schema18_register_is_refused_by_current_storage_framing() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let mut previous = foundation.initial_register().canonical_bytes().to_vec();
    let version = schema::REGISTER_DOMAIN.len()
        + 4
        + 8
        + 8
        + babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len()
        + 1;
    assert_eq!(
        &previous[version..version + 2],
        &babylon_material_circuit::MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION.to_be_bytes()
    );
    previous[version..version + 2].copy_from_slice(&18_u16.to_be_bytes());
    assert!(matches!(
        schema::sections(&previous),
        Err(StorageError::Version)
    ));
}

/// The position of the last place `needle` stands in `haystack`.
fn last_at(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// A real version 9 register, whole: the county's frame ends it, the company frame may stand in
/// front of it, and the section the trailing frames belong to covers all of them.
#[test]
fn a_version_nine_register_is_walked_with_and_without_the_company_frame() {
    const COUNTY_DOMAIN: &[u8] = b"babylon.material-world-register.county-review.v1\0";
    const V9: &[u8] = b"babylon.material-world-register.v9\0";
    let session = crate::organizer_runtime::county_review_tests::session(
        "county-register-sections",
        NationalOpponent::CityPd,
    );
    let bytes = session.material().canonical_bytes().to_vec();
    assert!(
        bytes.starts_with(V9),
        "a campaign with a county is version 9"
    );
    let county_start = last_at(&bytes, COUNTY_DOMAIN).expect("the county frame") - 8;
    let company = babylon_material_circuit::COMPANY_PORTFOLIO_DOMAIN;
    let company_frame = last_at(&bytes[..county_start], company)
        .map(|at| at - 8)
        .filter(|start| {
            let size = u64::from_be_bytes(bytes[*start..*start + 8].try_into().expect("8 bytes"));
            usize::try_from(size).is_ok_and(|size| start + 8 + size == county_start)
        });
    let frame = |body: &[u8]| {
        [
            u64::try_from(body.len())
                .expect("a short frame")
                .to_be_bytes()
                .as_slice(),
            body,
        ]
        .concat()
    };
    let (with, without) = match company_frame {
        Some(start) => (
            bytes.clone(),
            [&bytes[..start], &bytes[county_start..]].concat(),
        ),
        None => (
            [
                &bytes[..county_start],
                &frame(&[company, b"decisions".as_slice()].concat()),
                &bytes[county_start..],
            ]
            .concat(),
            bytes.clone(),
        ),
    };
    for register in [&with, &without] {
        let parsed = schema::sections(register).expect("a version 9 register is accepted");
        let trailing = parsed.last().expect("the trailing section");
        assert_eq!(trailing.id, 73);
        assert_eq!(
            trailing.end,
            register.len(),
            "it runs to the register's end"
        );
        let county = last_at(register, COUNTY_DOMAIN).expect("the county frame") - 8;
        assert!(
            trailing.start < county,
            "the county frame lies inside the section"
        );
        assert_eq!(
            &trailing.raw(register)[county - trailing.start + 8..][..COUNTY_DOMAIN.len()],
            COUNTY_DOMAIN,
            "the section's last frame is the county's"
        );
    }
    // Neither the domain nor the version number alone makes a register version 9.
    let version = schema::REGISTER_DOMAIN.len();
    let mut old_number = with.clone();
    old_number[version..version + 4].copy_from_slice(&7_u32.to_be_bytes());
    assert!(matches!(
        schema::sections(&old_number),
        Err(StorageError::Version)
    ));
    let mut old_domain = with.clone();
    old_domain[..schema::REGISTER_DOMAIN.len()].copy_from_slice(schema::REGISTER_DOMAIN);
    assert!(matches!(
        schema::sections(&old_domain),
        Err(StorageError::Version)
    ));
    // A county register that lost its county frame is not accepted.
    let cut = &without[..last_at(&without, COUNTY_DOMAIN).expect("the county frame") - 8];
    assert!(schema::sections(cut).is_err());
}

/// The same register under the version that carries the public programs' tail, with `tail` put after
/// the financial contributions and the state's length restated.
fn with_tail(bytes: &[u8], tail: &[u8]) -> (Vec<u8>, u16, usize) {
    let parsed = schema::sections(bytes).expect("the opening register is walked");
    let state = parsed
        .iter()
        .find(|section| section.id == 1)
        .expect("the state's header")
        .start;
    let contributions = parsed
        .iter()
        .find(|section| section.id == 50)
        .expect("the financial contributions")
        .end;
    let version = state + babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    let old = u16::from_be_bytes(bytes[version..version + 2].try_into().expect("2 bytes"));
    let new: u16 = match old {
        22 => 25,
        24 => 26,
        other => panic!("the opening state is of version {other}"),
    };
    let length = u64::from_be_bytes(bytes[state - 8..state].try_into().expect("8 bytes"))
        + u64::try_from(tail.len()).expect("a short tail");
    let mut out = [&bytes[..contributions], tail, &bytes[contributions..]].concat();
    out[state - 8..state].copy_from_slice(&length.to_be_bytes());
    out[version..version + 2].copy_from_slice(&new.to_be_bytes());
    (out, new, version)
}

fn budget_count(bytes: &[u8]) -> u32 {
    let parsed = schema::sections(bytes).expect("the opening register is walked");
    let budgets = parsed
        .iter()
        .find(|section| section.id == 48)
        .and_then(|section| section.count)
        .expect("the public budgets");
    u32::try_from(budgets).expect("a short table")
}

#[test]
fn a_state_with_the_public_tail_is_walked_and_its_tail_stored_whole() {
    {
        let base = crate::organizer_runtime::county_review_tests::session(
            "state-tail-sections",
            NationalOpponent::CityPd,
        )
        .material()
        .canonical_bytes()
        .to_vec();
        let tail = super::tail::tests::tail(budget_count(&base));
        let (bytes, version, at) = with_tail(&base, &tail);
        assert!(matches!(version, 25 | 26));
        let parsed = schema::sections(&bytes).expect("a state with a tail is walked");
        let whole = parsed
            .iter()
            .flat_map(|section| section.raw(&bytes).iter().copied())
            .collect::<Vec<_>>();
        assert_eq!(whole, bytes, "the sections cover the register");
        let index = parsed
            .iter()
            .position(|section| section.id == 75)
            .expect("the tail's section");
        assert_eq!(
            parsed[index - 1].id,
            50,
            "the tail follows the contributions"
        );
        assert_eq!(parsed[index].raw(&bytes), tail);
        // Kept whole: no layout, so stored as it is and restored to the same bytes.
        assert!(layout::layout(75).is_none());
        let mut lookup = TypedLookup::default();
        let selected =
            register::block(&bytes, &parsed[index], None, &mut lookup).expect("the tail is stored");
        let mut wire = Vec::new();
        register::append_block(&mut wire, &bytes, &parsed[index], &selected)
            .expect("the stored tail is framed");
        let stored =
            register::stored_section(&mut Cursor::new(&wire)).expect("section 75 is read back");
        assert_eq!(stored.id, 75);
        assert!(
            lookup.entries().is_empty(),
            "nothing in the tail is interned"
        );
        assert_eq!(
            restore_section(&stored, None, &lookup, 0).expect("the tail is restored"),
            tail
        );
        // The version says whether a tail is there: neither a missing nor an extra one is walked.
        let mut missing = base.clone();
        missing[at..at + 2].copy_from_slice(&version.to_be_bytes());
        assert!(
            schema::sections(&missing).is_err(),
            "version {version} has a tail"
        );
        let mut extra = bytes.clone();
        extra[at..at + 2].copy_from_slice(&(version - 3).to_be_bytes());
        assert!(
            schema::sections(&extra).is_err(),
            "version {} has none",
            version - 3
        );
    }
}

#[test]
fn a_stored_section_past_the_tail_is_refused() {
    let mut wire = (layout::LAST_SECTION + 1).to_be_bytes().to_vec();
    wire.extend_from_slice(&[0; 128]);
    assert!(matches!(
        register::stored_section(&mut Cursor::new(&wire)),
        Err(StorageError::Layout)
    ));
}

/// The same register under the version that carries the processes' techniques, with `rows` put at the end of the
/// state and the state's length restated.
fn with_techniques(bytes: &[u8], rows: &[u8]) -> (Vec<u8>, u16, usize) {
    let parsed = schema::sections(bytes).expect("the opening register is walked");
    let state = parsed
        .iter()
        .find(|section| section.id == 1)
        .expect("the state's header")
        .start;
    let end = parsed
        .iter()
        .find(|section| section.id == 69)
        .expect("the frame after the state")
        .start;
    let version = state + babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    let old = u16::from_be_bytes(bytes[version..version + 2].try_into().expect("2 bytes"));
    let new: u16 = match old {
        22 => 29,
        24 => 30,
        25 => 31,
        26 => 32,
        27 => 33,
        28 => 34,
        other => panic!("the opening state is of version {other}"),
    };
    let length = u64::from_be_bytes(bytes[state - 8..state].try_into().expect("8 bytes"))
        + u64::try_from(rows.len()).expect("a short tail");
    let mut out = [&bytes[..end], rows, &bytes[end..]].concat();
    out[state - 8..state].copy_from_slice(&length.to_be_bytes());
    out[version..version + 2].copy_from_slice(&new.to_be_bytes());
    (out, new, version)
}

/// The techniques' rows of `rows` (process byte, step, pending, factor, pending factor), as the state writes them.
fn technique_rows(rows: &[(u8, u16, u8, u64, u64)]) -> Vec<u8> {
    let mut out = u32::try_from(rows.len())
        .expect("few rows")
        .to_be_bytes()
        .to_vec();
    for &(process, step, pending, factor, pending_factor) in rows {
        out.extend_from_slice(&[process; 32]);
        out.extend_from_slice(&step.to_be_bytes());
        out.push(pending);
        out.extend_from_slice(&factor.to_be_bytes());
        out.extend_from_slice(&pending_factor.to_be_bytes());
    }
    out
}

/// The frontiers' rows of `rows` (definition byte, open steps, built since open), as the state writes them.
fn frontier_rows(rows: &[(u8, u16, u64)]) -> Vec<u8> {
    let mut out = u32::try_from(rows.len())
        .expect("few rows")
        .to_be_bytes()
        .to_vec();
    for &(definition, open, built) in rows {
        out.extend_from_slice(&[definition; 32]);
        out.extend_from_slice(&open.to_be_bytes());
        out.extend_from_slice(&built.to_be_bytes());
    }
    out
}

/// The grounds' rows of `rows` (process byte, hours factor), as the state writes them after the frontiers' rows.
fn ground_rows(rows: &[(u8, u64)]) -> Vec<u8> {
    let mut out = u32::try_from(rows.len())
        .expect("few rows")
        .to_be_bytes()
        .to_vec();
    for &(process, factor) in rows {
        out.extend_from_slice(&[process; 32]);
        out.extend_from_slice(&factor.to_be_bytes());
    }
    out
}

#[test]
fn a_state_with_techniques_is_stored_and_restored() {
    let base = opening(MichiganContentPreset::FourWeekStandard)
        .initial_register()
        .canonical_bytes()
        .to_vec();
    // Two processes: one a step along its range at its own factor, one with a step pending; and their industry,
    // three steps open and five machines built toward the next.
    let rows = technique_rows(&[
        (41, 3, 0, 700_000_000, 0),
        (42, 0, 1, 1_000_000_000, 943_396_226),
    ]);
    let frontiers = frontier_rows(&[(43, 3, 5)]);
    // Two processes on worn ground, one of them the process a step along its range (ADR440).
    let grounds = ground_rows(&[(41, 1_050_000_000), (44, 1_200_000_000)]);
    let (bytes, version, at) =
        with_techniques(&base, &[rows.as_slice(), &frontiers, &grounds].concat());
    assert!(matches!(version, 29..=32));
    let parsed = schema::sections(&bytes).expect("a state with techniques is walked");
    let whole = parsed
        .iter()
        .flat_map(|section| section.raw(&bytes).iter().copied())
        .collect::<Vec<_>>();
    assert_eq!(whole, bytes, "the sections cover the register");
    let index = parsed
        .iter()
        .position(|section| section.id == layout::TECHNIQUES)
        .expect("the techniques' section");
    assert_eq!(parsed[index + 1].id, layout::FRONTIERS);
    assert_eq!(parsed[index + 2].id, layout::GROUNDS);
    assert_eq!(parsed[index + 3].id, 69, "the rows end the state");
    assert_eq!(parsed[index].raw(&bytes), rows);
    assert_eq!(parsed[index].count, Some(2));
    assert_eq!(parsed[index + 1].raw(&bytes), frontiers);
    assert_eq!(parsed[index + 1].count, Some(1));
    assert_eq!(parsed[index + 2].raw(&bytes), grounds);
    assert_eq!(parsed[index + 2].count, Some(2));
    let width = |id| layout::layout(id).expect("the layout").width;
    assert_eq!(
        [layout::TECHNIQUES, layout::FRONTIERS, layout::GROUNDS].map(width),
        [51, 42, 40]
    );
    let mut lookup = TypedLookup::default();
    for (at_section, raw, id) in [
        (index, &rows, layout::TECHNIQUES),
        (index + 1, &frontiers, layout::FRONTIERS),
        (index + 2, &grounds, layout::GROUNDS),
    ] {
        let selected = register::block(&bytes, &parsed[at_section], None, &mut lookup)
            .expect("the rows are stored");
        let mut wire = Vec::new();
        register::append_block(&mut wire, &bytes, &parsed[at_section], &selected)
            .expect("the stored rows are framed");
        let stored =
            register::stored_section(&mut Cursor::new(&wire)).expect("the section is read back");
        assert_eq!(stored.id, id);
        assert_eq!(
            &restore_section(&stored, None, &lookup, lookup.entries().len())
                .expect("the rows are restored"),
            raw
        );
    }
    let interned = |kind| {
        lookup
            .entries()
            .iter()
            .filter(|entry| entry.kind == kind)
            .count()
    };
    assert_eq!(
        interned(IdentityKind::Process),
        3,
        "each row's process is interned, and the one on two rows once"
    );
    assert_eq!(interned(IdentityKind::EquipmentDefinition), 1);
    // The version says whether rows are there: neither missing nor unnamed rows are walked.
    let mut missing = base.clone();
    missing[at..at + 2].copy_from_slice(&version.to_be_bytes());
    assert!(
        schema::sections(&missing).is_err(),
        "version {version} has rows"
    );
    let mut unnamed = bytes.clone();
    unnamed[at..at + 2].copy_from_slice(&base[at..at + 2]);
    assert!(
        schema::sections(&unnamed).is_err(),
        "today's version has none"
    );
    // The techniques' rows without the frontiers' or the grounds' are not a state.
    for rows in [rows.clone(), [rows.as_slice(), &frontiers].concat()] {
        let (short, _, _) = with_techniques(&base, &rows);
        assert!(schema::sections(&short).is_err());
    }
}

#[test]
fn a_state_with_bills_and_techniques_is_stored_with_the_rows_after_the_bills() {
    let base = crate::organizer_runtime::county_review_tests::session(
        "state-bills-techniques-sections",
        NationalOpponent::CityPd,
    )
    .material()
    .canonical_bytes()
    .to_vec();
    // One bill of a maker on its buyer, after the public programs' tail: creditor, debtor, due, overdue.
    let mut bills = 1_u32.to_be_bytes().to_vec();
    bills.extend_from_slice(&[51; 32]);
    bills.extend_from_slice(&[52; 32]);
    bills.extend_from_slice(&50_000_000_i128.to_be_bytes());
    bills.extend_from_slice(&0_i128.to_be_bytes());
    let tail = super::tail::tests::tail(budget_count(&base));
    let (billed, programs, at) = with_tail(&base, &[tail.as_slice(), &bills].concat());
    let billed_version: u16 = match programs {
        25 => 27,
        26 => 28,
        other => panic!("the tail's version is {other}"),
    };
    let mut billed = billed;
    billed[at..at + 2].copy_from_slice(&billed_version.to_be_bytes());
    let parsed = schema::sections(&billed).expect("a state with bills is walked");
    assert!(parsed
        .iter()
        .any(|section| section.id == layout::BILLS_SECTION));
    let rows = technique_rows(&[(41, 2, 1, 800_000_000, 750_000_000)]);
    let frontiers = frontier_rows(&[(43, 3, 0)]);
    let (bytes, version, at) = with_techniques(
        &billed,
        &[rows.as_slice(), &frontiers, &ground_rows(&[])].concat(),
    );
    assert!(matches!(version, 33 | 34));
    let parsed = schema::sections(&bytes).expect("a state with bills and techniques is walked");
    let whole = parsed
        .iter()
        .flat_map(|section| section.raw(&bytes).iter().copied())
        .collect::<Vec<_>>();
    assert_eq!(whole, bytes, "the sections cover the register");
    let position = |id: u16| {
        parsed
            .iter()
            .position(|section| section.id == id)
            .expect("the section is walked")
    };
    let (billed_at, techniques_at) = (
        position(layout::BILLS_SECTION),
        position(layout::TECHNIQUES),
    );
    assert_eq!(parsed[billed_at - 1].id, 75, "the bills follow the tail");
    assert!(billed_at < techniques_at, "the bills come before the rows");
    assert_eq!(parsed[techniques_at + 1].id, layout::FRONTIERS);
    assert_eq!(parsed[techniques_at + 2].id, layout::GROUNDS);
    assert_eq!(parsed[techniques_at + 3].id, 69, "the rows end the state");
    assert_eq!(parsed[billed_at].raw(&bytes), bills);
    assert_eq!(parsed[techniques_at].raw(&bytes), rows);
    assert_eq!(parsed[techniques_at + 1].raw(&bytes), frontiers);
    // Each section is stored and restored to its own bytes.
    let mut lookup = TypedLookup::default();
    for (index, raw) in [
        (billed_at, &bills),
        (techniques_at, &rows),
        (techniques_at + 1, &frontiers),
    ] {
        let selected = register::block(&bytes, &parsed[index], None, &mut lookup)
            .expect("the rows are stored");
        let mut wire = Vec::new();
        register::append_block(&mut wire, &bytes, &parsed[index], &selected)
            .expect("the stored rows are framed");
        let stored = register::stored_section(&mut Cursor::new(&wire)).expect("read back");
        assert_eq!(stored.id, parsed[index].id);
        assert_eq!(
            &restore_section(&stored, None, &lookup, lookup.entries().len())
                .expect("the rows are restored"),
            raw
        );
    }
    // The version names both: the billed version without rows, or the rows' version without bills, is refused.
    let mut unrowed = bytes.clone();
    unrowed[at..at + 2].copy_from_slice(&billed_version.to_be_bytes());
    assert!(schema::sections(&unrowed).is_err());
    let mut unbilled = bytes;
    unbilled[at..at + 2].copy_from_slice(&(version - 2).to_be_bytes());
    assert!(schema::sections(&unbilled).is_err());
}

/// A world with the class layer's ledger (PER-412) ends its register with the ledger's frame, which the store
/// walks as its own section after section 73 and stores by reference: its length and SHA-256 only, no body.
/// Given the frame, the close reads back to its own canonical bytes; without it, to its stored form, the
/// register without its ledger under the canonical digest.
#[test]
fn a_register_with_the_class_hours_ledger_stores_its_ledger_by_reference() {
    let (catalog, base, current) = crate::test_support::ledger_world();
    assert!(base
        .canonical_bytes()
        .starts_with(b"babylon.material-world-register.ch\0"));
    let parsed = schema::sections(base.canonical_bytes()).expect("version 11 is walked");
    let ids = parsed.iter().map(|section| section.id).collect::<Vec<_>>();
    assert_eq!(ids[ids.len() - 2..], [73, layout::CLASS_HOURS_SECTION]);
    let authority = OpeningRegister::from_canonical(&catalog, base.canonical_bytes(), None)
        .expect("the opening is admitted");
    let lookup = authority.lookup().clone();
    assert!(
        current.class_hours().is_some(),
        "the close keeps the ledger"
    );
    let frame = register::class_hours_frame(&current)
        .expect("the frame walks")
        .expect("the close has the ledger");
    let encoded = register::encode_register_with_opening(&authority, &current, &lookup)
        .expect("the close encodes with its opening");
    let sections = super::stored_sections(&encoded.package);
    let last = *sections.last().expect("sections");
    assert_eq!(
        last,
        (
            layout::CLASS_HOURS_SECTION,
            register::REFERENCE_MODE,
            frame.len(),
            content_digest::sha256_of(frame),
            0
        ),
        "the ledger is named, not stored"
    );
    assert!(sections[..sections.len() - 1]
        .iter()
        .all(|section| section.1 != register::REFERENCE_MODE));
    let updated = admit_delta(&lookup, &encoded.lookup_delta);
    let read = register::decode_admitted(
        &catalog,
        &authority,
        &encoded.package,
        &updated,
        [0; 32],
        Some(frame),
    )
    .expect("the close reads back with its frame");
    assert_eq!(read.canonical_bytes(), current.canonical_bytes());
    assert_eq!(read.class_hours(), current.class_hours());
    assert!(read.class_hours_kept());

    let stored = register::decode_admitted(
        &catalog,
        &authority,
        &encoded.package,
        &updated,
        [0; 32],
        None,
    )
    .expect("the close reads back without its frame");
    assert_eq!(stored.digest(), current.digest());
    assert_eq!(stored.state(), current.state());
    assert_eq!(stored.class_hours(), None);
    assert!(!stored.class_hours_kept());
    assert_eq!(
        stored.canonical_bytes(),
        current
            .stored_form()
            .expect("the close's stored form")
            .as_ref()
    );
    // Both forms compare with the package: the kept one whole, the other as its stored form.
    for witness in [&current, &stored] {
        register::decode_against_admitted(&authority, &encoded.package, &updated, [0; 32], witness)
            .expect("the package is the witness's");
    }
    // A register read without its ledger is not stored again.
    assert_eq!(
        register::encode_register_with_opening(&authority, &stored, &lookup).map(|_| ()),
        Err(StorageError::Canonical)
    );
}

/// A frame other than the one the package names is refused, as is a frame for a package that names none, and
/// a package whose ledger section is stored other than by reference.
#[test]
fn a_register_refuses_a_ledger_frame_it_does_not_name() {
    let (catalog, base, current) = crate::test_support::ledger_world();
    let authority = OpeningRegister::from_canonical(&catalog, base.canonical_bytes(), None)
        .expect("the opening is admitted");
    let lookup = authority.lookup().clone();
    let frame = register::class_hours_frame(&current)
        .expect("the frame walks")
        .expect("the close has the ledger")
        .to_vec();
    let encoded = register::encode_register_with_opening(&authority, &current, &lookup)
        .expect("the close encodes with its opening");
    let updated = admit_delta(&lookup, &encoded.lookup_delta);
    let read = |package: &[u8], frame: Option<&[u8]>| {
        register::decode_admitted(&catalog, &authority, package, &updated, [0; 32], frame)
            .map(|_| ())
    };
    let opening_frame = register::class_hours_frame(&base)
        .expect("the frame walks")
        .expect("the opening has the ledger");
    assert_eq!(
        read(&encoded.package, Some(opening_frame)),
        Err(StorageError::DigestMismatch)
    );
    let mut changed = frame.clone();
    let at = changed.len() - 1;
    changed[at] ^= 1;
    assert_eq!(
        read(&encoded.package, Some(&changed)),
        Err(StorageError::DigestMismatch)
    );
    // The package of a world without the ledger names no frame.
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let plain_catalog = foundation.material_catalog().clone();
    let plain_base = foundation.initial_register().clone();
    let plain = plain_base
        .prepare_next(&plain_catalog)
        .expect("the plain world closes")
        .register()
        .clone();
    let plain_authority =
        OpeningRegister::from_opening(&plain_base).expect("the plain opening is admitted");
    let plain_lookup = plain_authority.lookup().clone();
    let plain_encoded =
        register::encode_register_with_opening(&plain_authority, &plain, &plain_lookup)
            .expect("the plain close encodes");
    assert!(super::stored_sections(&plain_encoded.package)
        .iter()
        .all(|section| section.0 != layout::CLASS_HOURS_SECTION));
    let plain_updated = admit_delta(&plain_lookup, &plain_encoded.lookup_delta);
    assert_eq!(
        register::decode_admitted(
            &plain_catalog,
            &plain_authority,
            &plain_encoded.package,
            &plain_updated,
            [0; 32],
            Some(&frame)
        )
        .map(|_| ()),
        Err(StorageError::Layout)
    );
    // Only the ledger's section is stored by reference, and the ledger's section only so.
    let mode_at = |package: &[u8], id: u16| -> usize {
        let mut cursor = Cursor::new(package);
        cursor
            .take(DOMAIN.len() + 32 * 3 + 8 + 4 + 32)
            .expect("the header");
        let count = cursor.number(2).expect("the section count");
        for _ in 0..count {
            let start = cursor.pos;
            let stored = register::stored_section(&mut cursor).expect("a stored section");
            if stored.id == id {
                return start + 2;
            }
        }
        panic!("no section {id}");
    };
    let mut literal = encoded.package.clone();
    let at = mode_at(&literal, layout::CLASS_HOURS_SECTION);
    literal[at] = 1;
    assert!(read(&literal, Some(&frame)).is_err());
    let mut named = encoded.package.clone();
    let at = mode_at(&named, 73);
    named[at] = register::REFERENCE_MODE;
    assert!(read(&named, Some(&frame)).is_err());
}

/// A world that weighs the pay fight (ADR323) is stored whole: its opening and its close carry the pay fight's
/// frame last, the store walks both as version 10, and the close reads back to its own canonical bytes.
#[test]
fn a_register_with_the_pay_fight_section_is_stored_and_read_back() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let catalog = foundation.material_catalog().clone();
    let base = foundation
        .initial_register()
        .clone()
        .with_pay_fight(&catalog, PayFightRegister::opening(), None)
        .expect("the opening section fits");
    assert!(base
        .canonical_bytes()
        .starts_with(b"babylon.material-world-register.pf\0"));
    let parsed = schema::sections(base.canonical_bytes()).expect("version 10 is walked");
    assert_eq!(parsed.last().map(|section| section.id), Some(73));
    let authority = OpeningRegister::from_canonical(&catalog, base.canonical_bytes(), None)
        .expect("the opening is admitted");
    let lookup = authority.lookup().clone();
    let current = base
        .prepare_next(&catalog)
        .expect("the world closes")
        .register()
        .clone();
    assert!(current.pay_fight().is_some(), "the close keeps the section");
    let encoded = register::encode_register_with_opening(&authority, &current, &lookup)
        .expect("the close encodes with its opening");
    let updated = admit_delta(&lookup, &encoded.lookup_delta);
    let read = register::decode_admitted(
        &catalog,
        &authority,
        &encoded.package,
        &updated,
        [0; 32],
        None,
    )
    .expect("the close reads back");
    assert_eq!(read.canonical_bytes(), current.canonical_bytes());
    assert_eq!(read.pay_fight(), current.pay_fight());
}

/// The register `bytes` with fixed-width section `id` replaced by `count` authored rows. The first
/// identity field of each row is the row's own; every other identity repeats, as a process or a site
/// repeats across rows. An account or equipment asset field names a site or an installed cohort.
fn with_rows(bytes: &[u8], id: u16, count: usize) -> Vec<u8> {
    let parsed = schema::sections(bytes).expect("the opening register is walked");
    let state = parsed
        .iter()
        .find(|section| section.id == 1)
        .expect("the state's header")
        .start;
    let section = parsed
        .iter()
        .find(|section| section.id == id)
        .expect("the opening state holds the section");
    let shape = layout::layout(id).expect("a fixed-width section");
    let mut rows = u32::try_from(count)
        .expect("a row count fits its u32 header")
        .to_be_bytes()
        .to_vec();
    rows.reserve(count * shape.width);
    for row in 0..count {
        let start = rows.len();
        rows.resize(start + shape.width, 0x5a);
        let written = &mut rows[start..];
        for (index, field) in shape.fields.iter().enumerate() {
            let identity = &mut written[field.offset..field.offset + 32];
            identity.fill(u8::try_from(index + 1).expect("few fields"));
            if index == 0 {
                identity[24..].copy_from_slice(
                    &u64::try_from(row)
                        .expect("a row index fits u64")
                        .to_be_bytes(),
                );
            }
            if !matches!(field.kind, layout::FieldKind::Identity(_)) {
                written[field.offset - 1] = 1;
            }
        }
    }
    let length = u64::from_be_bytes(bytes[state - 8..state].try_into().expect("8 bytes"));
    let length = (length + u64::try_from(rows.len()).expect("the rows fit u64"))
        .checked_sub(u64::try_from(section.end - section.start).expect("the section fits u64"))
        .expect("the state holds the section");
    let mut out = [&bytes[..section.start], &rows, &bytes[section.end..]].concat();
    out[state - 8..state].copy_from_slice(&length.to_be_bytes());
    out
}

/// Store `current` against the opening, every section as the writer selects its frame, and read it back.
fn stored_and_restored(opening: &OpeningRegister, current: &[u8]) -> Vec<u8> {
    let (package, lookup) = prefix_package(opening, current, u16::MAX);
    register::restore_register(opening, &package, &lookup, [0; 32], None)
        .expect("the stored package restores")
        .bytes
}

#[test]
fn a_state_past_65536_installed_cohorts_is_stored_and_restored_up_to_the_circuits_bound() {
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let authority = OpeningRegister::from_opening(foundation.initial_register())
        .expect("the opening register admits its sections");
    let base = authority.canonical_bytes();
    let bound = babylon_material_circuit::MAX_INSTALLED_EQUIPMENT_COHORTS;
    // The national game held 65,680 cohorts entering period 16; a 260-period game holds about 420,000.
    for count in [65_537, 65_680, bound] {
        let current = with_rows(base, 60, count);
        let walked = schema::sections(&current).expect("the state is walked");
        let cohorts = walked
            .iter()
            .find(|section| section.id == 60)
            .expect("the cohorts' section");
        assert_eq!(cohorts.count, Some(count));
        assert_eq!(
            stored_and_restored(&authority, &current),
            current,
            "{count} cohorts restore byte for byte"
        );
    }
    assert_eq!(
        schema::sections(&with_rows(base, 60, bound + 1)).map(|_| ()),
        Err(StorageError::Count),
        "one cohort past the circuit's bound is refused"
    );
    assert_eq!(
        layout::layout(60).expect("the cohorts' layout").maximum,
        bound
    );
}

#[test]
fn every_section_raised_to_the_circuits_bound_is_stored_and_restored_at_that_bound() {
    use babylon_material_circuit::{
        MAX_EQUIPMENT_CARRYING_ROWS, MAX_FREIGHT_LOTS, MAX_MATERIAL_ORDER_PRINCIPALS,
        MAX_SERVICE_ORDERS,
    };
    // A monetary world, so the state holds the accounting sections.
    let (catalog, state) = recurring_control::materials();
    let register = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the authored fixture satisfies the constructor invariants");
    let authority =
        OpeningRegister::from_opening(&register).expect("the opening register admits its sections");
    let base = authority.canonical_bytes();
    // Freight, the purchase reserves, the freight and equipment carrying values and the service orders
    // were each stored under a smaller copied number than the circuit encodes.
    for (id, bound) in [
        (13, MAX_FREIGHT_LOTS),
        (25, MAX_MATERIAL_ORDER_PRINCIPALS),
        (41, MAX_FREIGHT_LOTS),
        (43, MAX_EQUIPMENT_CARRYING_ROWS),
        (67, MAX_SERVICE_ORDERS),
    ] {
        let current = with_rows(base, id, bound);
        assert_eq!(
            stored_and_restored(&authority, &current),
            current,
            "section {id} restores {bound} rows byte for byte"
        );
        assert_eq!(
            schema::sections(&with_rows(base, id, bound + 1)).map(|_| ()),
            Err(StorageError::Count),
            "section {id} refuses one row past the circuit's bound"
        );
        assert_eq!(
            layout::layout(id).expect("a fixed-width section").maximum,
            bound,
            "section {id}"
        );
    }
}

/// The circuit writes a state under one of its versions, and the store must walk every one of them: a version the
/// store does not know refuses the game at its creation, as versions 35 to 46 did (the public debt books of
/// ADR362). The circuit's own decoder says which versions it knows: it refuses an unknown one as `WireVersion`
/// before it reads anything else of the frame, and a known one of a frame cut there as `WireTruncated`.
#[test]
fn every_state_version_the_circuit_decodes_is_a_version_the_store_walks() {
    use babylon_material_circuit::{
        MaterialCircuitError, MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION,
        MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS, MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES,
        MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
    };
    let foundation = opening(MichiganContentPreset::FourWeekStandard);
    let catalog = foundation.material_catalog();
    let mut decoded = Vec::new();
    let mut unwalked = Vec::new();
    for version in 0..=u16::MAX {
        let frame = [
            MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES,
            &[0],
            &version.to_be_bytes(),
        ]
        .concat();
        let known = match babylon_material_circuit::decode_material_circuit_state(catalog, &frame) {
            Err(MaterialCircuitError::WireVersion) => false,
            Err(MaterialCircuitError::WireTruncated) => true,
            other => {
                panic!("a frame cut after version {version} is refused another way: {other:?}")
            }
        };
        let walked = schema::versions(usize::from(version)).is_ok();
        assert!(
            known || !walked,
            "the store walks version {version}, which the circuit does not decode"
        );
        if known {
            decoded.push(version);
            if !walked {
                unwalked.push(version);
            }
        }
    }
    // The probe reads the decoder's versions: the first of all, the first with debt books and the first with a
    // share market are there.
    for published in [
        MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
        MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION,
        MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION + MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS,
    ] {
        assert!(decoded.contains(&published), "version {published}");
    }
    assert_eq!(
        unwalked,
        Vec::<u16>::new(),
        "state versions the circuit decodes and the store refuses"
    );
}

/// The same register with `tail` put at the end of the state, the state's length restated and its version the one
/// that `renumbered` makes of it.
fn with_last_tail(
    bytes: &[u8],
    tail: &[u8],
    renumbered: impl Fn(u16) -> u16,
) -> (Vec<u8>, u16, usize) {
    let parsed = schema::sections(bytes).expect("the register is walked");
    let state = parsed
        .iter()
        .find(|section| section.id == 1)
        .expect("the state's header")
        .start;
    let end = parsed
        .iter()
        .find(|section| section.id == 69)
        .expect("the frame after the state")
        .start;
    let version = state + babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    let old = u16::from_be_bytes(bytes[version..version + 2].try_into().expect("2 bytes"));
    let new = renumbered(old);
    let length = u64::from_be_bytes(bytes[state - 8..state].try_into().expect("8 bytes"))
        + u64::try_from(tail.len()).expect("a short tail");
    let mut out = [&bytes[..end], tail, &bytes[end..]].concat();
    out[state - 8..state].copy_from_slice(&length.to_be_bytes());
    out[version..version + 2].copy_from_slice(&new.to_be_bytes());
    (out, new, version)
}

/// The same register under its version with public debt books, with `books` as the state's last tail. The circuit
/// numbers the versions with books in the order of the versions without.
fn with_books(bytes: &[u8], books: &[u8]) -> (Vec<u8>, u16, usize) {
    with_last_tail(bytes, books, |old| match old {
        22 => 35,
        24..=34 => old + 12,
        other => panic!("the state is of version {other}"),
    })
}

/// The same register under its version with a share market, with `market` as the state's last tail.
fn with_market(bytes: &[u8], market: &[u8]) -> (Vec<u8>, u16, usize) {
    with_last_tail(bytes, market, |old| old + 300)
}

/// A state with public debt books (ADR362) is walked under each of its versions, with the books as its last
/// section, kept whole. The national game's state is one: before the store knew these versions it refused the
/// game at its creation.
#[test]
fn a_state_with_debt_books_is_stored_with_the_books_last_and_whole() {
    let base = opening(MichiganContentPreset::FourWeekStandard)
        .initial_register()
        .canonical_bytes()
        .to_vec();
    let books = debt::tests::books();
    let (bytes, version, at) = with_books(&base, &books);
    assert!(matches!(version, 35..=40));
    let parsed = schema::sections(&bytes).expect("a state with debt books is walked");
    let whole = parsed
        .iter()
        .flat_map(|section| section.raw(&bytes).iter().copied())
        .collect::<Vec<_>>();
    assert_eq!(whole, bytes, "the sections cover the register");
    let index = parsed
        .iter()
        .position(|section| section.id == debt::SECTION)
        .expect("the books' section");
    assert_eq!(parsed[index + 1].id, 69, "the books end the state");
    assert_eq!(parsed[index].raw(&bytes), books);
    assert_eq!(parsed[index].count, None);
    // Kept whole: no layout, so stored as it is and restored to the same bytes. The class layer's ledger
    // frame (PER-412), the grounds of ADR440, the sizes of ADR463, the rooms and the years take higher numbers.
    assert!(layout::layout(debt::SECTION).is_none());
    assert_eq!(
        (debt::SECTION, layout::CLASS_HOURS_SECTION, layout::YEARS),
        (79, 80, 84)
    );
    let mut lookup = TypedLookup::default();
    let framed = |selected: &Block| {
        let mut wire = Vec::new();
        register::append_block(&mut wire, &bytes, &parsed[index], selected)
            .expect("the stored books are framed");
        register::stored_section(&mut Cursor::new(&wire)).expect("section 79 is read back")
    };
    let selected =
        register::block(&bytes, &parsed[index], None, &mut lookup).expect("the books are stored");
    assert_eq!(selected.mode, 1, "books the opening lacks are stored whole");
    let stored = framed(&selected);
    assert_eq!(stored.id, debt::SECTION);
    assert!(
        lookup.entries().is_empty(),
        "nothing in the books is interned"
    );
    assert_eq!(
        restore_section(&stored, None, &lookup, 0).expect("the books are restored"),
        books
    );
    // Books that are the opening's are not stored again, and books that changed since are stored whole.
    let opening_books = Some((&parsed[index], books.as_slice()));
    let unchanged = register::block(&bytes, &parsed[index], opening_books, &mut lookup)
        .expect("the opening's books are stored");
    assert_eq!(unchanged.mode, 0);
    assert_eq!(
        restore_section(&framed(&unchanged), opening_books, &lookup, 0)
            .expect("the opening's books are restored"),
        books
    );
    let mut earlier = books.clone();
    *earlier.last_mut().expect("the books have bytes") ^= 1;
    let since = Some((&parsed[index], earlier.as_slice()));
    let changed = register::block(&bytes, &parsed[index], since, &mut lookup)
        .expect("the changed books are stored");
    assert_eq!(changed.mode, 1);
    assert_eq!(
        restore_section(&framed(&changed), since, &lookup, 0)
            .expect("the changed books are restored"),
        books
    );
    // The version says whether books are there: neither missing nor unnamed books are walked.
    let mut missing = base.clone();
    missing[at..at + 2].copy_from_slice(&version.to_be_bytes());
    assert!(
        schema::sections(&missing).is_err(),
        "version {version} has books"
    );
    let mut unnamed = bytes.clone();
    unnamed[at..at + 2].copy_from_slice(&base[at..at + 2]);
    assert!(
        matches!(schema::sections(&unnamed), Err(StorageError::Trailing)),
        "the version without books has none"
    );
}

/// The books follow the rows of the techniques and the frontiers where the version names those too.
#[test]
fn debt_books_follow_the_techniques_and_the_grounds() {
    let base = opening(MichiganContentPreset::FourWeekStandard)
        .initial_register()
        .canonical_bytes()
        .to_vec();
    let books = debt::tests::books();
    let rows = technique_rows(&[(41, 3, 0, 700_000_000, 0)]);
    let frontiers = frontier_rows(&[(43, 3, 5)]);
    let (stepped, _, _) = with_techniques(
        &base,
        &[rows.as_slice(), &frontiers, &ground_rows(&[])].concat(),
    );
    let (bytes, version, _) = with_books(&stepped, &books);
    assert!(matches!(version, 41..=46));
    let parsed = schema::sections(&bytes).expect("a state with techniques and books is walked");
    let ids = parsed.iter().map(|section| section.id).collect::<Vec<_>>();
    let index = ids
        .iter()
        .position(|id| *id == layout::TECHNIQUES)
        .expect("the techniques' section");
    assert_eq!(
        ids[index..index + 5],
        [
            layout::TECHNIQUES,
            layout::FRONTIERS,
            layout::GROUNDS,
            debt::SECTION,
            69
        ]
    );
    assert_eq!(parsed[index + 3].raw(&bytes), books);
}

/// The rows of the machines two businesses mean to have, as the state writes them.
fn size_rows() -> Vec<u8> {
    let mut out = 2_u32.to_be_bytes().to_vec();
    for (process, units) in [(41, 1_010_u64), (42, 0)] {
        out.extend_from_slice(&[process; 32]);
        out.extend_from_slice(&units.to_be_bytes());
    }
    out
}

/// The same register under the version that carries the machines the businesses mean to have (ADR463), with `rows`
/// put at the end of the state and the state's length restated.
fn with_sizes(bytes: &[u8], rows: &[u8]) -> (Vec<u8>, u16) {
    with_last_rows(bytes, rows, 25)
}

/// The same register with `rows` put at the end of the state and `added` on its version.
fn with_last_rows(bytes: &[u8], rows: &[u8], added: u16) -> (Vec<u8>, u16) {
    let parsed = schema::sections(bytes).expect("the register is walked");
    let start = |id| {
        parsed
            .iter()
            .find(|section| section.id == id)
            .expect("the section")
            .start
    };
    let (state, end) = (start(1), start(69));
    let version = state + babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    let new = u16::from_be_bytes(bytes[version..version + 2].try_into().expect("2 bytes")) + added;
    let length = u64::from_be_bytes(bytes[state - 8..state].try_into().expect("8 bytes"))
        + u64::try_from(rows.len()).expect("a short tail");
    let mut out = [&bytes[..end], rows, &bytes[end..]].concat();
    out[state - 8..state].copy_from_slice(&length.to_be_bytes());
    out[version..version + 2].copy_from_slice(&new.to_be_bytes());
    (out, new)
}

#[test]
fn a_state_with_sizes_is_stored_with_their_rows_last_and_restored() {
    let base = opening(MichiganContentPreset::FourWeekStandard)
        .initial_register()
        .canonical_bytes()
        .to_vec();
    let rows = size_rows();
    let (booked, _, _) = with_books(&base, &debt::tests::books());
    for (before, versions, last) in [
        (&base, 47..=58, None),
        (&booked, 60..=71, Some(debt::SECTION)),
    ] {
        let (bytes, version) = with_sizes(before, &rows);
        assert!(versions.contains(&version), "{version}");
        let parsed = schema::sections(&bytes).expect("a state with sizes is walked");
        let index = parsed
            .iter()
            .position(|section| section.id == layout::SIZES)
            .expect("the sizes' section");
        assert_eq!(parsed[index + 1].id, 69, "the sizes end the state");
        if let Some(id) = last {
            assert_eq!(parsed[index - 1].id, id);
        }
        assert_eq!(parsed[index].raw(&bytes), rows);
        assert_eq!(parsed[index].count, Some(2));
        let mut lookup = TypedLookup::default();
        let selected = register::block(&bytes, &parsed[index], None, &mut lookup)
            .expect("the rows are stored");
        let mut wire = Vec::new();
        register::append_block(&mut wire, &bytes, &parsed[index], &selected)
            .expect("the stored rows are framed");
        let stored =
            register::stored_section(&mut Cursor::new(&wire)).expect("the section is read back");
        assert_eq!(stored.id, layout::SIZES);
        assert_eq!(
            restore_section(&stored, None, &lookup, lookup.entries().len())
                .expect("the rows are restored"),
            rows
        );
        assert_eq!(lookup.entries().len(), 2, "each row's process is interned");
    }
}

/// The rows of the last year's plans of two processes, as a state writes them.
fn year_rows() -> Vec<u8> {
    let mut out = 2_u32.to_be_bytes().to_vec();
    for process in [41, 42] {
        out.extend_from_slice(&[process; 32]);
        for turn in 0..13_u64 {
            out.extend_from_slice(&(u64::from(process) * 100 + turn).to_be_bytes());
        }
    }
    out
}

/// After the sizes a state writes the rooms of the processes that have begun a site, and after those the last year's
/// plans of the processes a machine is reckoned over a year for. Each is written with no rows where only a later one has
/// some.
#[test]
fn a_state_with_rooms_and_years_is_stored_with_their_rows_after_the_sizes_and_restored() {
    let base = opening(MichiganContentPreset::FourWeekStandard)
        .initial_register()
        .canonical_bytes()
        .to_vec();
    let none = || 0_u32.to_be_bytes().to_vec();
    for (tails, added, versions) in [
        (vec![none(), size_rows()], 50, 72..=83),
        (vec![size_rows(), size_rows()], 50, 72..=83),
        (vec![none(), none(), year_rows()], 75, 97..=108),
        (vec![size_rows(), size_rows(), year_rows()], 75, 97..=108),
    ] {
        let (bytes, version) = with_last_rows(&base, &tails.concat(), added);
        assert!(versions.contains(&version), "{version}");
        let parsed = schema::sections(&bytes).expect("a state with the tails is walked");
        let first = parsed
            .iter()
            .position(|section| section.id == layout::SIZES)
            .expect("the sizes' section");
        assert_eq!(parsed[first + tails.len()].id, 69, "they end the state");
        for ((section, rows), id) in
            parsed[first..]
                .iter()
                .zip(&tails)
                .zip([layout::SIZES, layout::ROOMS, layout::YEARS])
        {
            assert_eq!(section.id, id);
            assert_eq!(&section.raw(&bytes), rows);
            let mut lookup = TypedLookup::default();
            let selected =
                register::block(&bytes, section, None, &mut lookup).expect("the rows are stored");
            let mut wire = Vec::new();
            register::append_block(&mut wire, &bytes, section, &selected)
                .expect("the stored rows are framed");
            let stored = register::stored_section(&mut Cursor::new(&wire))
                .expect("the section is read back");
            assert_eq!(
                &restore_section(&stored, None, &lookup, lookup.entries().len())
                    .expect("the rows are restored"),
                rows
            );
        }
    }
}

/// The share market is the state's last section, kept whole, after the debt books and after the last year's
/// plans where the version names those too; and the version says whether it is there.
#[test]
fn a_state_with_a_share_market_is_stored_with_the_market_last_and_whole() {
    let base = opening(MichiganContentPreset::FourWeekStandard)
        .initial_register()
        .canonical_bytes()
        .to_vec();
    let lines = market::tests::market(&[1, 1, 2]);
    let (indebted, _, _) = with_books(&base, &debt::tests::books());
    let none = 0_u32.to_be_bytes();
    let (planned, _) = with_last_rows(&base, &[&none[..], &none, &year_rows()].concat(), 75);
    for (state, before) in [
        (&base, None),
        (&indebted, Some(debt::SECTION)),
        (&planned, Some(layout::YEARS)),
    ] {
        let (bytes, version, at) = with_market(state, &lines);
        assert!(matches!(version, 322..=421));
        let parsed = schema::sections(&bytes).expect("a state with a market is walked");
        let whole = parsed
            .iter()
            .flat_map(|section| section.raw(&bytes).iter().copied())
            .collect::<Vec<_>>();
        assert_eq!(whole, bytes, "the sections cover the register");
        let index = parsed
            .iter()
            .position(|section| section.id == market::SECTION)
            .expect("the market's section");
        assert_eq!(parsed[index + 1].id, 69, "the market ends the state");
        assert_eq!(parsed[index].raw(&bytes), lines);
        if let Some(before) = before {
            assert_eq!(parsed[index - 1].id, before);
        }
        let mut lookup = TypedLookup::default();
        let selected = register::block(&bytes, &parsed[index], None, &mut lookup)
            .expect("the market is stored");
        let mut wire = Vec::new();
        register::append_block(&mut wire, &bytes, &parsed[index], &selected)
            .expect("the stored market is framed");
        let stored = register::stored_section(&mut Cursor::new(&wire)).expect("it is read back");
        assert_eq!(
            restore_section(&stored, None, &lookup, 0).expect("the market is restored"),
            lines
        );
        let mut missing = state.clone();
        missing[at..at + 2].copy_from_slice(&version.to_be_bytes());
        assert!(
            schema::sections(&missing).is_err(),
            "version {version} has a market"
        );
        let mut unnamed = bytes.clone();
        unnamed[at..at + 2].copy_from_slice(&state[at..at + 2]);
        assert!(
            schema::sections(&unnamed).is_err(),
            "the version without a market has none"
        );
    }
}
