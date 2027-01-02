//! The organizer controls' tests: actions, focus, drafts and inspectors.

use super::super::aid_cards;
use super::super::draft::OrganizerDraft;
use super::super::editor::NoteEditor;
use crate::market::Current;
use crate::navigation::support;
use crate::observer_ui::ObserverUiState;
use crate::visit_history::{NavigationAction, NavigationButton};
use babylon_persistence::runtime_session::OrganizerAllocation;
use std::collections::BTreeSet;

use super::super::OrganizerCommand;
use super::super::OrganizerPreview;
use super::{
    self as ui, amount_editor, board, presentation, report_view, workspace, ActionButton,
    AmountField, ArchiveEvidenceClass, ButtonState, ComparisonCard, DatedLink, Destination,
    DetailControls, DispatchDestination, FocusCause, InputFocus, Key, KeyboardInput, Navigate,
    NavigationSnapshot, NotesField, ObserverFocusPolicy, ObserverFocusTarget, ObserverFontRole,
    ObserverKeyboardActivate, ObserverSession, ObserverSet, OrganizerAction,
    OrganizerArchiveRequested, OrganizerArchiveTarget, OrganizerChoice, OrganizerClient,
    OrganizerInspector, OrganizerInspectorRoot, OrganizerRoot, OrganizerSceneMode,
    OrganizerSubject, Overlay, Place, RelationBody, RelationEdge, RelationStage, RelationSubject,
    RenderedScene, RequestKind, SceneContent, SceneDetail, ScrollHint, TextPart, UiSystems,
    Workspace,
};
use crate::atlas::CountyAtlas;
use crate::class_graph::read;
use crate::observer::ObservationContext;
use crate::observer::SessionPhase;
use crate::observer_focus::ObserverFocusKind;
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_ui::ObserverCommand;
use crate::observer_ui::ObserverFrame;
use crate::selection;
use crate::selection::Selection;
use crate::ui::{Block, Interaction, Stand};
use crate::visit_history::position::ReadingRegion;
use crate::wiki::card::CardRequest;
use babylon_interface::kit::card_motion::{CardMotion, Pose};
use babylon_interface::theme::Rise;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverEconomySnapshot;
use babylon_persistence::runtime_session::OrganizerGiftConsent;
use babylon_persistence::runtime_session::OrganizerInquiry;
use babylon_persistence::runtime_session::OrganizerPauseReason;
use babylon_persistence::runtime_session::OrganizerSnapshot;
use babylon_persistence::runtime_session::{
    OrganizerAidKind, OrganizerStandingWork, OrganizerView,
};
use babylon_persistence::runtime_session::{RuntimeSessionRequest, RuntimeSessionResponse};
use bevy::prelude::*;
use bevy::text::TextLayoutInfo;
use bevy::time::TimeUpdateStrategy;
use std::sync::mpsc::Sender;
use uuid::Uuid;

/// The Reinforce card's heading: its verb and cell over the act.
const REINFORCE_HEADING: &str = "Reinforce workplace contact";

#[derive(Resource, Default)]
struct ObservedCommands(Vec<ObserverCommand>);

fn observe_commands(
    mut events: MessageReader<ObserverCommand>,
    mut seen: ResMut<ObservedCommands>,
) {
    seen.0.extend(events.read().copied());
}

pub(in crate::organizer) fn admitted_scene_fixture() -> (App, Option<OrganizerDraft>) {
    admitted_scene_with(|_, _| {})
}

fn admitted_scene_with(
    prepare: impl FnOnce(&mut ObserverSession, &mut OrganizerSnapshot),
) -> (App, Option<OrganizerDraft>) {
    use babylon_persistence::runtime_session::{
        OrganizerBodySource, OrganizerObservation, OrganizerReport,
    };
    let (_, _, _, mut snapshot) = super::super::tests::status_fixture();
    let (mut client, mut session) = super::super::tests::ready();
    session.content_hash = Some(crate::dossier::hex_bytes([4; 32]));
    session.world_hash = Some(crate::dossier::hex_bytes([5; 32]));
    snapshot.body_scope.source = Some(OrganizerBodySource::Committed {
        tick_content_hash: [4; 32],
        world_hash: [5; 32],
    });
    snapshot.view.reports_maintenance = true;
    for period in [2, 3] {
        snapshot.view.observations.push(OrganizerObservation {
            observation_id: [u8::try_from(period).expect("fixture period fits"); 32],
            actor_id: 90,
            subject_id: 91,
            source_actor_id: 92,
            observed_period: period - 1,
            acquired_period: period,
            receipt_id: Some([7; 32]),
            report: OrganizerReport::Work {
                performed_labor_hours: 2,
                output_kg: 777,
                previous_labor_hours: None,
                previous_output_kg: None,
            },
        });
    }
    prepare(&mut session, &mut snapshot);
    client.queue(&mut session, RequestKind::Status, None);
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } =
        client.outbox.take().expect("status request")
    else {
        panic!("status request")
    };
    client
        .status(request_id, snapshot, &mut session)
        .expect("admitted status");
    let draft = client.draft.clone();
    let (mut app, _, _) = organizer_navigation();
    app.insert_resource(client).insert_resource(session);
    app.init_resource::<ObservedCommands>()
        .add_systems(Update, observe_commands.after(ObserverSet::Input));
    app.update();
    app.update();
    (app, draft)
}

fn with_closing_act(
    session: &mut ObserverSession,
    snapshot: &mut OrganizerSnapshot,
    choice: OrganizerChoice,
    outcome: babylon_practice_contract::OrganizerOutcome,
) {
    use crate::navigation::Perspective;
    use babylon_practice_contract::{OrganizerPartnerResponse, OrganizerReceipt};

    session.set_perspective(Perspective::PlayerKnowledge);
    session.foundation_digest = Some("03".repeat(32));
    assert!(session.installed(&session.context()));
    let view = &mut snapshot.view;
    let commitment = [6; 32];
    let receipt = OrganizerReceipt {
        receipt_id: babylon_practice_contract::organizer_receipt_id(
            *session.campaign.canonical_bytes(),
            view.actor_id,
            view.period,
            commitment,
        )
        .expect("receipt identity"),
        commitment_id: Some(commitment),
        actor_id: view.actor_id,
        period: view.period,
        choice,
        outcome,
        hours_spent: 0,
        standing_work: false,
        partner_actor_id: None,
        partner_response: OrganizerPartnerResponse::NotRequested,
        observation_ids: Vec::new(),
        contact_product_id: None,
        time_use: Vec::new(),
    };
    babylon_practice_contract::validate_organizer_receipt(&receipt).expect("resolved act");
    view.receipts.push(receipt);
    view.total_receipt_count = 1;
}

#[test]
fn a_committed_dispatch_reaches_the_board_receipts_and_only_the_matching_archive_grant() {
    use babylon_practice_contract::OrganizerOutcome;

    check_dispatch(
        OrganizerChoice::WithdrawStrike,
        OrganizerOutcome::StrikeWithdrawn,
        "Stoppage call withdrawn\nOrganizers withdrew the stoppage call.",
        "Stoppage receipt and history",
        "PERIOD 3 · Withdraw the call",
    );
    check_dispatch(
        OrganizerChoice::EndRentStrike { landlord: 17 },
        OrganizerOutcome::RentStrikeEnded,
        "Rent strike ended\nOrganizers ended a rent strike.",
        "Rent strike receipt and history",
        "PERIOD 3 · End the rent strike",
    );
}

fn dispatch_scene(
    choice: OrganizerChoice,
    outcome: babylon_practice_contract::OrganizerOutcome,
) -> (App, CardRequest, String, String) {
    use crate::dispatch::{self, Dispatch};
    use crate::wiki::nav::WikiPageTarget;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchiveSubjectKind;

    let (mut app, _) =
        admitted_scene_with(|session, view| with_closing_act(session, view, choice, outcome));
    let session = app.world().resource::<ObserverSession>();
    let client = app.world().resource::<OrganizerClient>();
    let view = client.story_view(session).expect("committed known status");
    let id = crate::dossier::hex_bytes(view.receipts[0].receipt_id);
    let grant = format!("practice-{id}");
    let target = WikiPageTarget::new(
        ArchiveSubjectKind::Organization,
        view.actor_id.to_string(),
        None,
    )
    .expect("our organization");
    let snapshot = ObserverEconomySnapshot {
        campaign_id: session.campaign.as_uuid().to_string(),
        resolve_tick: session.viewed_tick,
        foundation_digest: "03".repeat(32),
        nominal_world_hash: None,
        tick_content_hash: session.content_hash.clone(),
        envelope_digest: None,
        visibility: ObserverVisibility::KnownPreview,
        counties: Vec::new(),
        production: None,
    };
    let page = crate::wiki::page::page_request(&target, session.campaign, session, &snapshot)
        .expect("committed page");
    app.insert_resource(ObserverFrame(Some(snapshot), None))
        .init_resource::<Dispatch>()
        .add_systems(
            Update,
            dispatch::refresh
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint),
        );
    app.update();
    (app, page, grant, id)
}

#[cfg(feature = "local-narration")]
#[test]
#[ignore = "requires the verified local LFM3, Vulkan and a dedicated BABYLON_NARRATOR_DATA_HOME"]
fn published_copy_reaches_the_board_and_reopens_from_the_saved_edition() {
    use crate::dispatch::Dispatch;
    use crate::test_support::EnvVarGuard;
    use babylon_practice_contract::OrganizerOutcome;
    use std::time::{Duration, Instant};

    assert!(crate::dispatch::enabled());
    assert!(std::env::var_os("BABYLON_NARRATOR_DATA_HOME").is_some());
    let data = EnvVarGuard::lock("XDG_DATA_HOME");
    let root = std::env::temp_dir().join(format!("babylon-edition-{}", Uuid::new_v4()));
    data.set(root.to_str().expect("scratch path"));
    let mut edition = None;
    for attempt in 0..2 {
        let (mut app, page, grant, id) = dispatch_scene(
            OrganizerChoice::WithdrawStrike,
            OrganizerOutcome::StrikeWithdrawn,
        );
        let deadline = Instant::now() + Duration::from_secs(180);
        let text = loop {
            app.update();
            let text = app
                .world()
                .resource::<Dispatch>()
                .for_article(&page, &grant)
                .expect("matching article");
            if text.ends_with('?') && panel_has_visible_text(&mut app, false, &text) {
                break text;
            }
            assert!(Instant::now() < deadline, "no visible GPU dispatch");
            std::thread::sleep(Duration::from_millis(25));
        };
        assert_eq!(text.lines().count(), 3);
        assert_archived_edition(&app, &page, &id, &text);
        press_named(&mut app, "Stoppage receipt and history");
        app.update();
        let body = painted_text(&mut app, true);
        assert!(body.starts_with(&format!("{text}\nPeriod 3 · Organizer receipt {id}\n")));
        assert!(body.contains("PERIOD 3 · Withdraw the call"));
        let dir = root.join("babylon/dispatches");
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("published before display")
            .collect();
        assert_eq!(entries.len(), 1);
        let file = entries[0].as_ref().expect("one file").path();
        let written = std::fs::metadata(file)
            .expect("retained")
            .modified()
            .expect("time");
        if let Some(previous) = &edition {
            assert_eq!(
                previous,
                &(text.clone(), written),
                "the cache hit must not rewrite the edition"
            );
        }
        println!("Edition {attempt} · {grant} · {text}");
        edition = Some((text, written));
    }
}

#[cfg(feature = "local-narration")]
fn assert_archived_edition(app: &App, page: &CardRequest, id: &str, original: &str) {
    use crate::dispatch::{Reprint, Source};
    use crate::turn_on_screen::TurnOnScreen;
    use babylon_persistence::{ArchiveCitation, OrganizerStoppage, OrganizerStoppageEvidence};
    use std::time::{Duration, Instant};

    let session = app.world().resource::<ObserverSession>();
    let frame = app.world().resource::<ObserverFrame>();
    let client = app.world().resource::<OrganizerClient>();
    let view = client.story_view(session).expect("authorized status");
    let actor = view.actor_id;
    let mut turn = TurnOnScreen::of(session, frame).expect("verified close");
    turn.context.generation += 1;
    let event = OrganizerStoppageEvidence {
        action: OrganizerStoppage::Withdrawn,
        observed_period: 3,
        acquired_period: 3,
        published_period: 3,
        grant_key: format!("practice-{id}"),
        citation: ArchiveCitation::try_new(
            "committed-organizer-report-v1".into(),
            format!("source-actor/{actor}/observed-period/3/acquired-period/3/receipt/{id}"),
        )
        .expect("receipt citation"),
    };
    let source = Source::from_archive(turn, page, actor, view.authority_id, &event)
        .expect("the original authorized receipt");
    let mut reader = Reprint::default();
    assert!(reader.select(Some(source.clone())).is_none());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !reader.collect() {
        assert!(Instant::now() < deadline, "no archived edition");
        std::thread::yield_now();
    }
    let report = reader.select(Some(source));
    let article = crate::wiki::page::stoppage_history(page, &[event], report)
        .expect("article")
        .into_iter()
        .flatten()
        .map(|segment| segment.text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(article.contains(original));
    assert!(article.contains("Period 3 · Organizers withdrew the stoppage call."));
    assert!(article.contains(id));
    println!("{article}");
}

fn check_dispatch(
    choice: OrganizerChoice,
    outcome: babylon_practice_contract::OrganizerOutcome,
    story: &str,
    button: &str,
    row: &str,
) {
    use crate::dispatch::Dispatch;
    use crate::test_support::EnvVarGuard;

    let models = EnvVarGuard::lock("BABYLON_NO_MODELS");
    models.set("1");
    let (mut app, mut page, grant, id) = dispatch_scene(choice, outcome);
    assert!(panel_has_visible_text(&mut app, false, "Period 3 dispatch"));
    assert!(panel_has_visible_text(&mut app, false, story));
    let report = app.world().resource::<Dispatch>();
    assert_eq!(report.for_article(&page, &grant).as_deref(), Some(story));
    let other = format!("practice-{}", "aa".repeat(32));
    assert!(report.for_article(&page, &other).is_none());
    page.tick_hash = Some([8; 32]);
    assert!(report.for_article(&page, &grant).is_none());

    press_named(&mut app, button);
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Receipts
    );
    let body = painted_text(&mut app, true);
    assert!(body.starts_with(&format!("{story}\nPeriod 3 · Organizer receipt {id}\n")));
    assert!(body.contains(row));

    // A frame change alone must repaint the inspector and keep the ordinary receipt.
    let old = app.world_mut().resource_mut::<ObserverFrame>().0.take();
    app.update();
    let body = painted_text(&mut app, true);
    assert!(!body.contains(story));
    assert!(body.contains(row));

    // Returning to the same close requires the new observation's status.
    inspect_period(&mut app, 3);
    app.world_mut().resource_mut::<ObserverFrame>().0 = old;
    app.update();
    assert!(!painted_text(&mut app, true).contains(story));
}

#[test]
fn captured_workplace_targets_are_named_after_selecting_neighborhood() {
    let (mut app, _) = admitted_scene_fixture();
    let neighborhood = OrganizerSubject::NeighborhoodGroup(93);
    app.world_mut()
        .write_message(OrganizerAction::SelectSubject(neighborhood));
    app.update();

    for (choice, label) in [
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
            "Ask about work and output",
        ),
        (
            OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
            "Ask about maintenance",
        ),
        (OrganizerChoice::Reinforce, REINFORCE_HEADING),
    ] {
        let card = {
            let world = app.world_mut();
            world
                .query::<(&TextPart, &Text)>()
                .iter(world)
                .find_map(|(part, text)| {
                    matches!(part, TextPart::Approach(value) if *value == choice)
                        .then(|| text.0.clone())
                })
                .expect("approach card")
        };
        assert!(
            card.contains("At: Fixture workplace · With: Fixture workplace contacts"),
            "{card}"
        );
        press_named(&mut app, label);
        review_selected(&mut app);
        app.update();
        let review = painted_text(&mut app, false);
        let target = review
            .find("At Fixture workplace · with Fixture workplace contacts")
            .expect("captured target visible");
        let cost = review.find("Cost:").expect("finite cost visible");
        let displaced = review
            .find("Our neighborhood work waits this once")
            .expect("displaced work visible");
        let partner = review
            .find("They decide for themselves whether to take part")
            .expect("independent response visible");
        let resolves = review
            .find("It happens in period 4")
            .expect("resolution period visible");
        assert!(
            target < cost && cost < displaced && displaced < partner && partner < resolves,
            "{review}"
        );
        assert_eq!(
            app.world().resource::<OrganizerClient>().selected_subject,
            Some(neighborhood)
        );
    }
}

#[test]
fn reinforce_review_distinguishes_contact_purpose_from_contributor_concern() {
    use babylon_persistence::runtime_session::OrganizerPosition;
    let (mut app, _) = admitted_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("view");
        view.public_workplace_contact = true;
        view.positions.push(OrganizerPosition {
            contributor_id: 90,
            label: "Fixture contributor".into(),
            promised_hours: 2,
            concern: "Households need food".into(),
            objection: String::new(),
            review_condition: String::new(),
        });
    }
    app.update();
    let context = {
        let world = app.world_mut();
        world
            .query::<(&TextPart, &Text)>()
            .iter(world)
            .find_map(|(part, text)| matches!(part, TextPart::Context).then(|| text.0.clone()))
            .expect("context")
    };
    assert!(context.starts_with("Each period we visit "), "{context}");
    press_named(&mut app, REINFORCE_HEADING);
    review_selected(&mut app);
    app.update();
    let review = painted_text(&mut app, false);
    let reviewed_draft = app.world().resource::<OrganizerClient>().draft.clone();
    assert!(
        review.contains("At Fixture workplace · with Fixture workplace contacts"),
        "{review}"
    );
    assert!(
        review.contains("meet the people at the workplace")
            && review.contains("share reports with us"),
        "{review}"
    );
    assert!(review.contains("gives households nothing"), "{review}");
    assert!(
        review.contains("If we meet them")
            && review.contains("can renew")
            && review.contains("meeting itself brings no report"),
        "{review}"
    );
    assert!(
        review.contains("Cost: 8 of our 16 promised organizer-hours")
            && review.contains("Our neighborhood work waits this once"),
        "{review}"
    );
    assert!(
        review.contains("They decide for themselves whether to take part")
            && review.contains("Confirm alone"),
        "{review}"
    );
    app.world_mut()
        .write_message(OrganizerAction::SelectSubject(
            OrganizerSubject::NeighborhoodGroup(93),
        ));
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        Some(OrganizerSubject::NeighborhoodGroup(93))
    );
    assert_eq!(painted_text(&mut app, false), review);
    assert_eq!(
        app.world().resource::<OrganizerClient>().draft,
        reviewed_draft
    );
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.commitment = Some(super::super::OrganizerCommitment {
            command: client.reviewed_command.clone().expect("reviewed command"),
            resolves_period: 4,
            commitment_id: [4; 32],
        });
    }
    app.update();
    let accepted = painted_text(&mut app, false);
    assert!(
        accepted.contains("SET FOR PERIOD") && accepted.contains("Fixture workplace contacts"),
        "{accepted}"
    );
    assert!(
        accepted.contains("meet the people at the workplace")
            && accepted.contains("gives households nothing"),
        "{accepted}"
    );
    assert!(
        accepted.contains("If we meet them") && accepted.contains("can renew"),
        "{accepted}"
    );
    assert!(accepted.contains("The plan is set. Advance"), "{accepted}");
}

#[test]
fn accepted_workplace_ruling_keeps_its_target_after_selection_changes() {
    let (mut app, _) = admitted_scene_fixture();
    press_named(&mut app, REINFORCE_HEADING);
    review_selected(&mut app);
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.commitment = Some(super::super::OrganizerCommitment {
            command: client.reviewed_command.clone().expect("reviewed command"),
            resolves_period: 4,
            commitment_id: [4; 32],
        });
    }
    app.world_mut()
        .write_message(OrganizerAction::SelectSubject(
            OrganizerSubject::NeighborhoodGroup(93),
        ));
    app.update();
    let accepted = painted_text(&mut app, false);
    assert!(
        accepted.contains("At Fixture workplace · with Fixture workplace contacts"),
        "{accepted}"
    );
    assert!(accepted.contains("The plan is set. Advance"), "{accepted}");
    assert!(
        !accepted.contains("not confirmed"),
        "a set plan is confirmed: {accepted}"
    );
}

#[test]
fn scene_navigation_preserves_draft_and_action_target() {
    let (mut app, draft) = admitted_scene_fixture();
    let committee = OrganizerSubject::WorkplaceCommittee(92);
    let entity = {
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &ActionButton)>();
        query
            .iter(world)
            .find_map(|(entity, action)| {
                matches!(action.0, OrganizerAction::SelectSubject(subject) if subject == committee)
                    .then_some(entity)
            })
            .expect("committee target")
    };
    *app.world_mut()
        .get_mut::<Interaction>(entity)
        .expect("interaction") = Interaction::Hovered;
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        None
    );
    app.world_mut()
        .write_message(OrganizerAction::SelectSubject(committee));
    app.world_mut().write_message(OrganizerAction::SetSceneMode(
        OrganizerSceneMode::Relationships,
    ));
    app.update();
    press_named(&mut app, "Read what we know of them");
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Evidence
    );
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .selected_evidence_id(3),
        Some([3; 32])
    );
    press_named(&mut app, "Next report");
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .selected_evidence_id(3),
        Some([2; 32])
    );
    press_named(&mut app, "Cited workplace Archive");
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Workplace]
    );
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        Some(committee)
    );
    press_named(&mut app, "Read what we know of them");
    press_named(&mut app, "Back");
    app.world_mut()
        .write_message(OrganizerAction::SelectSubject(
            OrganizerSubject::NeighborhoodGroup(93),
        ));
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        client.selected_subject,
        Some(OrganizerSubject::NeighborhoodGroup(93))
    );
    assert_eq!(client.draft, draft);
    let view = client.view.as_ref().expect("view");
    assert_eq!(
        (view.actor_id, view.workplace_id, view.workplace_partner_id),
        (90, 91, 92)
    );
    assert!(client.outbox.is_none());
    assert!(!app.world().resource::<ObserverSession>().advance_pending());
    press_named(&mut app, "Look over the plan");
    assert!(matches!(
        app.world().resource::<OrganizerClient>().outbox,
        Some(RuntimeSessionRequest::PreviewOrganizer { .. })
    ));
    assert!(!app.world().resource::<ObserverSession>().advance_pending());
    assert!(!app
        .world()
        .resource::<ObservedCommands>()
        .0
        .contains(&ObserverCommand::Step));
    inspect_period(&mut app, 0);
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(!ui::enabled(OrganizerAction::Confirm, client, session));
    assert!(client.lawful_evidence([2; 32], 0).is_none());
    assert_eq!(client.draft, draft);
}

fn partial_scene_fixture() -> App {
    use babylon_persistence::runtime_session::{
        OrganizerBodyDisclosure, OrganizerBodyPart, OrganizerBodySource, OrganizerPosition,
    };
    let (_, _, _, mut snapshot) = super::super::tests::status_fixture();
    let (mut client, mut session) = super::super::tests::ready();
    session.content_hash = Some(crate::dossier::hex_bytes([4; 32]));
    session.world_hash = Some(crate::dossier::hex_bytes([5; 32]));
    snapshot.body_scope.source = Some(OrganizerBodySource::Committed {
        tick_content_hash: [4; 32],
        world_hash: [5; 32],
    });
    snapshot.view.positions.push(OrganizerPosition {
        contributor_id: 90,
        label: "Disclosed contributor".into(),
        promised_hours: 2,
        concern: String::new(),
        objection: String::new(),
        review_condition: String::new(),
    });
    snapshot.body = OrganizerBodyDisclosure::Partial(OrganizerBodyPart {
        runtime_hyperedge_id: 7,
        scenario: "economy/national-world".into(),
        local_name: "organizer-participant-body-90".into(),
        contributors: vec![90],
        evidence_class: ArchiveEvidenceClass::Designed,
    });
    client.queue(&mut session, RequestKind::Status, None);
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } =
        client.outbox.take().expect("status fixture")
    else {
        panic!("status fixture")
    };
    assert!(client.status(request_id, snapshot, &mut session).is_ok());
    let (mut app, _, _) = organizer_navigation();
    app.insert_resource(client).insert_resource(session);
    app.update();
    app.update();
    app
}

#[test]
fn scene_selection_and_privacy() {
    use babylon_persistence::runtime_session::OrganizerBodyDisclosure;
    let mut app = partial_scene_fixture();
    let subject = OrganizerSubject::WorkplaceCommittee(92);
    let entity = {
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &ActionButton)>();
        query
            .iter(world)
            .find_map(|(entity, action)| {
                matches!(action.0, OrganizerAction::SelectSubject(value) if value == subject)
                    .then_some(entity)
            })
            .expect("admitted subject button")
    };
    *app.world_mut()
        .get_mut::<Interaction>(entity)
        .expect("pressable") = Interaction::Hovered;
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        None
    );
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity,
        context: Some(context),
    });
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        Some(subject)
    );
    assert_eq!(
        app.world().resource::<Selection>().county(),
        Some(read::wayne())
    );
    app.world_mut().write_message(OrganizerAction::SetSceneMode(
        OrganizerSceneMode::Relationships,
    ));
    app.update();
    app.update();
    assert_relationship_geometry(&mut app);
    let before = relationship_targets(&mut app);
    // Synthetic bypass of producer admission: the actual projector removes hidden
    // incidence. This tests that even a perturbed disclosure cannot move targets.
    if let Some(OrganizerBodyDisclosure::Partial(part)) =
        &mut app.world_mut().resource_mut::<OrganizerClient>().body
    {
        part.runtime_hyperedge_id = 999;
        part.contributors.push(999);
    } else {
        panic!("partial body fixture");
    }
    app.update();
    assert_eq!(relationship_targets(&mut app), before);
    inspect_period(&mut app, 2);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        Some(subject)
    );
    let world = app.world_mut();
    let mut details = world.query_filtered::<&Text, With<SceneDetail>>();
    assert!(details
        .iter(world)
        .all(|text| text.0.contains("no picture of where we stood")));
    let mut actions = world.query::<&ActionButton>();
    assert!(!actions
        .iter(world)
        .any(|action| matches!(action.0, OrganizerAction::SelectSubject(_))));
    // Returning live invalidates this admitted context until a fresh status.
    // A subsequent held period must still get its own history controls.
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .inspect_tick(3);
    app.update();
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .inspect_tick(2);
    app.update();
    let world = app.world_mut();
    let mut text = world.query::<&Text>();
    assert!(text.iter(world).any(|value| value.0 == "Reports we have"));
}

fn assert_relationship_geometry(app: &mut App) {
    {
        let world = app.world_mut();
        let mut bodies = world.query_filtered::<(Entity, &Node), With<RelationBody>>();
        let (body, outline) = bodies.single(world).expect("partial body boundary");
        assert_eq!(outline.border_radius, BorderRadius::all(px(45)));
        let mut nodes = world.query::<(&RelationSubject, &ChildOf)>();
        let inside = nodes
            .iter(world)
            .filter(|(_, parent)| parent.parent() == body)
            .map(|(subject, _)| subject.0)
            .collect::<Vec<_>>();
        assert_eq!(
            inside,
            vec![
                OrganizerSubject::Collective(90),
                OrganizerSubject::Contributor(90)
            ]
        );
    }
    let (stage, endpoints, edge) = {
        let world = app.world_mut();
        let mut stages = world.query_filtered::<Entity, With<RelationStage>>();
        let stage = stages.single(world).expect("relationship stage");
        let mut nodes = world.query::<(Entity, &RelationSubject)>();
        let endpoints = nodes
            .iter(world)
            .map(|(entity, subject)| (entity, subject.0))
            .collect::<Vec<_>>();
        let mut edges = world.query::<(Entity, &RelationEdge)>();
        let (edge, relation) = edges
            .iter(world)
            .next()
            .expect("disclosed relationship line");
        (stage, (endpoints, relation.from, relation.to), edge)
    };
    app.world_mut().entity_mut(stage).insert((
        ComputedNode {
            size: Vec2::new(600.0, 400.0),
            inverse_scale_factor: 1.0,
            ..default()
        },
        UiGlobalTransform::default(),
    ));
    for (entity, subject) in endpoints.0 {
        let position = if subject == endpoints.1 {
            Vec2::new(-150.0, 0.0)
        } else if subject == endpoints.2 {
            Vec2::new(150.0, 0.0)
        } else {
            Vec2::ZERO
        };
        app.world_mut().entity_mut(entity).insert((
            UiGlobalTransform::from_translation(position),
            ComputedNode {
                size: Vec2::new(100.0, 50.0),
                inverse_scale_factor: 1.0,
                ..default()
            },
        ));
    }
    app.update();
    assert_eq!(
        app.world().get::<Node>(edge).expect("line geometry").width,
        px(200),
        "the connector must stop at each subject boundary"
    );
    let initial_top = app.world().get::<Node>(edge).expect("line geometry").top;
    let Val::Px(initial_top) = initial_top else {
        panic!("projected endpoint top")
    };
    app.world_mut()
        .get_mut::<ComputedNode>(stage)
        .expect("stage geometry")
        .scroll_position = Vec2::new(0.0, 40.0);
    app.update();
    assert_eq!(
        app.world().get::<Node>(edge).expect("line geometry").top,
        px(initial_top + 40.0),
        "the connector stays attached when its stage scrolls"
    );
}

fn relationship_targets(app: &mut App) -> Vec<(OrganizerSubject, Node, [f32; 6])> {
    let world = app.world_mut();
    let mut targets = world.query::<(&RelationSubject, &Node, &UiGlobalTransform)>();
    let mut result = targets
        .iter(world)
        .map(|(subject, node, transform)| {
            (subject.0, node.clone(), transform.affine().to_cols_array())
        })
        .collect::<Vec<_>>();
    result.sort_by_key(|(subject, _, _)| *subject);
    result
}

fn in_scene_content(world: &World, entity: Entity) -> bool {
    let mut current = entity;
    while let Some(parent) = world.get::<ChildOf>(current) {
        current = parent.parent();
        if world.get::<SceneContent>(current).is_some() {
            return true;
        }
    }
    false
}

#[test]
fn scene_review_history_fallback_activates_by_pointer_and_keyboard() {
    for initial in [
        OrganizerInspector::Relationships,
        OrganizerInspector::Direction,
    ] {
        for (label, target) in [
            ("Reports we have", OrganizerInspector::Evidence),
            ("What we've done", OrganizerInspector::Receipts),
            ("Personal notes", OrganizerInspector::Notes),
        ] {
            for keyboard in [false, true] {
                let (mut app, original_focus, draft) = organizer_navigation();
                {
                    let mut session = app.world_mut().resource_mut::<ObserverSession>();
                    session.connected_fixture();
                    session.ready(3, None);
                    let context = session.context();
                    assert!(session.installed(&context));
                }
                {
                    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
                    client.view.as_mut().expect("view").period = 3;
                    client.return_focus = Some(original_focus);
                    client.selected_subject = Some(OrganizerSubject::Collective(90));
                    client.scene_mode = OrganizerSceneMode::Relationships;
                }
                support::show(&mut app, Place::Organizer(initial));
                app.init_resource::<ObserverFocusPolicy>();
                crate::observer_ui::install_shell_focus_policy(&mut app);
                app.update();
                assert!(app
                    .world()
                    .resource::<ObserverFocusPolicy>()
                    .modal
                    .is_some());
                inspect_period(&mut app, 2);
                app.update();
                app.update();
                assert_eq!(
                    support::position(&app).inspector(),
                    OrganizerInspector::Closed
                );
                assert!(app
                    .world()
                    .resource::<ObserverFocusPolicy>()
                    .modal
                    .is_none());
                assert_eq!(
                    app.world().resource::<InputFocus>().get(),
                    Some(original_focus)
                );
                let entity = {
                    let world = app.world_mut();
                    let mut buttons = world.query::<(Entity, &ActionButton, &Children)>();
                    buttons
                        .iter(world)
                        .find_map(|(entity, _, children)| {
                            (in_scene_content(world, entity)
                                && children.iter().any(|child| {
                                    world.get::<Text>(child).is_some_and(|text| text.0 == label)
                                }))
                            .then_some(entity)
                        })
                        .expect("visible historical control")
                };
                assert!(
                    app.world()
                        .get::<ObserverFocusTarget>(entity)
                        .expect("focus target")
                        .available,
                    "{initial:?}, {target:?}, keyboard={keyboard}"
                );
                app.world_mut()
                    .resource_mut::<InputFocus>()
                    .set(entity, FocusCause::Navigated);
                if keyboard {
                    let context = app.world().resource::<ObserverSession>().context();
                    app.world_mut().trigger(ObserverKeyboardActivate {
                        entity,
                        context: Some(context),
                    });
                } else {
                    *app.world_mut()
                        .get_mut::<Interaction>(entity)
                        .expect("pointer target") = Interaction::Pressed;
                }
                app.update();
                let client = app.world().resource::<OrganizerClient>();
                assert_eq!(support::position(&app).inspector(), target);
                assert_eq!(client.draft.as_ref(), Some(&draft));
                assert_eq!(
                    client.selected_subject,
                    Some(OrganizerSubject::Collective(90))
                );
                assert_eq!(client.scene_mode, OrganizerSceneMode::Relationships);
                assert_eq!(client.return_focus, Some(entity));
                assert!(client.outbox.is_none());
                assert!(!confirmation_enabled(&app));
            }
        }
    }
}

pub(super) fn scene_text(app: &mut App) -> String {
    let world = app.world_mut();
    let mut texts = world.query::<(Entity, &Text)>();
    texts
        .iter(world)
        .filter(|(entity, _)| in_scene_content(world, *entity))
        .map(|(_, text)| text.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn scene_repaints_pending_refusal_history_and_authenticated_bodies() {
    let (mut client, mut session, request, _snapshot) = super::super::tests::status_fixture();
    client.scene_mode = OrganizerSceneMode::Relationships;
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status fixture")
    };
    let (mut app, _, _) = organizer_navigation();
    app.insert_resource(client).insert_resource(session);
    app.update();
    assert!(scene_text(&mut app).contains("Reading where we stand"));
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            assert!(client.refused(Some(request_id), "Status refused".into(), &mut session));
        });
    app.update();
    assert!(scene_text(&mut app).contains("Status refused"));
    let (new_client, new_session, request, snapshot) = super::super::tests::status_fixture();
    client = new_client;
    client.scene_mode = OrganizerSceneMode::Relationships;
    session = new_session;
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status fixture")
    };
    assert!(client.status(request_id, snapshot, &mut session).is_ok());
    app.insert_resource(client).insert_resource(session);
    app.update();
    assert!(scene_text(&mut app).contains("We don't know who makes up our collective"));
    inspect_period(&mut app, 2);
    app.update();
    assert!(scene_text(&mut app).contains("We have no picture of where we stood"));
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.durable_tick = 4;
        session.viewed_tick = 4;
    }
    app.world_mut().resource_mut::<OrganizerClient>().status_due = true;
    app.update();
    assert!(scene_text(&mut app).contains("Reading where we stand"));
    let mut partial = partial_scene_fixture();
    partial
        .world_mut()
        .write_message(OrganizerAction::SetSceneMode(
            OrganizerSceneMode::Relationships,
        ));
    partial.update();
    let client = partial
        .world_mut()
        .remove_resource::<OrganizerClient>()
        .expect("partial client");
    let session = partial
        .world_mut()
        .remove_resource::<ObserverSession>()
        .expect("partial session");
    app.insert_resource(client).insert_resource(session);
    app.update();
    let visible = scene_text(&mut app);
    assert!(visible.contains("The ties we know of. There may be more."));
    assert!(!visible.contains("Body key"), "{visible}");
    assert!(
        !visible.contains("organizer-participant-body-90"),
        "{visible}"
    );
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Relationships));
    app.update();
    let details = painted_text(&mut app, true);
    assert!(details.contains("There may be more."), "{details}");
    assert!(
        !details.contains("organizer-participant-body-90"),
        "{details}"
    );
}

#[test]
fn relationship_map_summarizes_recent_contacts_without_losing_receipts() {
    use babylon_persistence::runtime_session::{
        OrganizerOutcome, OrganizerPartnerResponse, OrganizerReceipt,
    };
    let mut app = partial_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("view");
        view.period = 3;
        for period in 1..=3 {
            view.receipts.push(OrganizerReceipt {
                receipt_id: [u8::try_from(period).expect("fixture period fits"); 32],
                commitment_id: Some([4; 32]),
                actor_id: 90,
                period,
                choice: OrganizerChoice::Reinforce,
                standing_work: false,
                outcome: OrganizerOutcome::ContactCompleted,
                hours_spent: 2,
                partner_actor_id: Some(92),
                partner_response: OrganizerPartnerResponse::Participated,
                observation_ids: vec![],
                contact_product_id: Some([5; 32]),
                time_use: vec![],
            });
        }
        view.total_receipt_count = 3;
    }
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.durable_tick = 3;
        session.viewed_tick = 3;
    }
    app.world_mut().write_message(OrganizerAction::SetSceneMode(
        OrganizerSceneMode::Relationships,
    ));
    app.update();
    let visible = scene_text(&mut app);
    assert!(
        visible.contains("They met with us 3 times lately"),
        "{visible}"
    );
    assert!(!visible.contains("Earned contact · period 1"), "{visible}");
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Receipts));
    app.update();
    let history = painted_text(&mut app, true);
    for period in 1..=3 {
        assert!(history.contains(&format!("PERIOD {period}")), "{history}");
    }
}

#[test]
fn historical_status_refusal_is_scoped_and_cleared_on_recovery() {
    let (mut client, mut session, request, snapshot) = super::super::tests::status_fixture();
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status fixture")
    };
    client
        .status(request_id, snapshot.clone(), &mut session)
        .expect("live status");
    let (mut app, _, _) = organizer_navigation();
    app.insert_resource(client).insert_resource(session);
    inspect_period(&mut app, 2);
    app.world_mut().resource_mut::<OrganizerClient>().message = "Draft saved".into();
    app.update();
    assert!(scene_text(&mut app).contains("We have no picture of where we stood"));
    assert!(!scene_text(&mut app).contains("Draft saved"));
    let queue_status = |app: &mut App| {
        app.world_mut()
            .resource_scope(|world, mut client: Mut<OrganizerClient>| {
                let mut session = world.resource_mut::<ObserverSession>();
                client.queue(&mut session, RequestKind::Status, None);
                client.pending.as_ref().expect("status pending").id
            })
    };
    let pending = queue_status(&mut app);
    app.update();
    assert!(scene_text(&mut app).contains("Reading where we stand"));
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            assert!(client.refused(
                Some(pending),
                "Historical status refused".into(),
                &mut session
            ));
        });
    app.update();
    assert!(scene_text(&mut app).contains("Historical status refused"));
    assert!(!scene_text(&mut app).contains("We have no picture of where we stood"));
    assert!(!app.world().resource::<OrganizerClient>().status_due);
    assert!(app.world().resource::<OrganizerClient>().pending.is_none());
    inspect_period(&mut app, 1);
    app.update();
    assert!(scene_text(&mut app).contains("We have no picture of where we stood"));
    assert!(!scene_text(&mut app).contains("Historical status refused"));
    inspect_period(&mut app, 2);
    let pending = queue_status(&mut app);
    app.update();
    assert!(scene_text(&mut app).contains("Reading where we stand"));
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            client
                .status(pending, snapshot, &mut session)
                .expect("recovered status");
        });
    app.update();
    assert!(scene_text(&mut app).contains("We have no picture of where we stood"));
    assert!(!scene_text(&mut app).contains("Historical status refused"));
    inspect_period(&mut app, 3);
    app.world_mut().resource_mut::<OrganizerClient>().message = "Draft saved".into();
    app.update();
    assert!(scene_text(&mut app).contains("We have no picture of where we stand"));
    assert!(!scene_text(&mut app).contains("Draft saved"));
}

#[test]
fn refresh_marks_the_retained_scene_without_replacing_focused_subject() {
    let mut app = partial_scene_fixture();
    let subject = {
        let world = app.world_mut();
        let mut buttons = world.query::<(Entity, &ActionButton)>();
        buttons
            .iter(world)
            .find_map(|(entity, action)| {
                matches!(action.0, OrganizerAction::SelectSubject(_)).then_some(entity)
            })
            .expect("scene subject")
    };
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(subject, FocusCause::Navigated);
    app.world_mut().resource_mut::<OrganizerClient>().status_due = true;
    app.update();
    let detail = |app: &mut App| {
        let world = app.world_mut();
        let mut details = world.query_filtered::<&Text, With<SceneDetail>>();
        details.single(world).expect("scene detail").0.clone()
    };
    assert!(detail(&mut app).contains("This is how things stood"));
    assert!(app.world().get_entity(subject).is_ok());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(subject));
    app.world_mut().resource_mut::<OrganizerClient>().status_due = false;
    app.update();
    assert!(!detail(&mut app).contains("This is how things stood"));
    assert!(app.world().get_entity(subject).is_ok());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(subject));
}

#[test]
fn retained_scene_shows_refused_refresh_and_recovers_without_losing_focus() {
    let mut app = partial_scene_fixture();
    let (subject, snapshot) = {
        let world = app.world_mut();
        let mut buttons = world.query::<(Entity, &ActionButton)>();
        let subject = buttons
            .iter(world)
            .find_map(|(entity, action)| {
                matches!(action.0, OrganizerAction::SelectSubject(_)).then_some(entity)
            })
            .expect("scene subject");
        let client = world.resource::<OrganizerClient>();
        let (_, _, _, mut snapshot) = super::super::tests::status_fixture();
        snapshot.view = client.view.clone().expect("admitted view");
        snapshot.body = client.body.clone().expect("admitted body");
        snapshot.body_scope = client.body_scope.clone().expect("admitted scope");
        (subject, snapshot)
    };
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(subject, FocusCause::Navigated);
    let queue_status = |app: &mut App| {
        app.world_mut()
            .resource_scope(|world, mut client: Mut<OrganizerClient>| {
                let mut session = world.resource_mut::<ObserverSession>();
                client.queue(&mut session, RequestKind::Status, None);
                client.pending.as_ref().expect("status pending").id
            })
    };
    let detail = |app: &mut App| {
        let world = app.world_mut();
        let mut details = world.query_filtered::<&Text, With<SceneDetail>>();
        details.single(world).expect("scene detail").0.clone()
    };
    let pending = queue_status(&mut app);
    app.update();
    assert!(detail(&mut app).contains("This is how things stood"));
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            assert!(client.refused(Some(pending), "Refresh refused".into(), &mut session));
        });
    app.update();
    assert!(detail(&mut app).contains("Refresh refused"));
    assert!(app.world().get_entity(subject).is_ok());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(subject));
    let pending = queue_status(&mut app);
    app.update();
    assert!(detail(&mut app).contains("This is how things stood"));
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            client
                .status(pending, snapshot, &mut session)
                .expect("recovered status");
        });
    app.update();
    assert!(!detail(&mut app).contains("Refresh refused"));
    assert!(!detail(&mut app).contains("This is how things stood"));
    assert!(app.world().get_entity(subject).is_ok());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(subject));
}

#[test]
fn historical_inspectors_hide_current_totals_pending_and_later_reports() {
    use babylon_persistence::runtime_session::{
        OrganizerAidKind, OrganizerAidPending, OrganizerOutcome, OrganizerPartnerResponse,
        OrganizerReceipt,
    };
    let (mut app, _) = reference_fixture();
    press_named(&mut app, "Keep it in my notes");
    press_named(&mut app, "Back");
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.pending_aid.push(OrganizerAidPending {
            allocation: babylon_persistence::runtime_session::OrganizerAllocation::Aid {
                food_quantity: 4,
                cash_micros: 18,
            },
            dispatch_support: crate::organizer::tests::aid_dispatch_fixture(),
            response: None,
            lost_quantity: 0,

            kind: OrganizerAidKind::Remote,
            original_commitment_id: [11; 32],
            material_commitment_id: [12; 32],
            mandate_id: [13; 32],
            admitted_period: 1,
            dispatch_period: 3,
            good_id: [14; 32],
            unit_id: [15; 32],
        });
        let view = client.view.as_mut().expect("view");
        view.total_observation_count = 901;
        view.total_receipt_count = 902;
        view.receipts.push(OrganizerReceipt {
            receipt_id: [1; 32],
            commitment_id: None,
            actor_id: view.actor_id,
            period: 3,
            choice: OrganizerChoice::Hold,
            standing_work: true,
            outcome: OrganizerOutcome::EvidenceWithheld,
            hours_spent: 99,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        });
    }
    inspect_period(&mut app, 1);
    app.update();
    press_named(&mut app, "Reports we have");
    let reports = painted_text(&mut app, true);
    assert!(!reports.contains("901"));
    assert!(!reports.contains("777 kg"));
    assert!(
        reports.contains("The Archive has each group's and workplace's reports up to this period")
    );
    press_named(&mut app, "Back");
    press_named(&mut app, "Personal notes");
    press_named(&mut app, "Open saved references");
    let saved = painted_text(&mut app, true);
    assert!(saved.contains("your notebook as it is today"));
    assert!(!saved.contains("777 kg"));
    press_named(&mut app, "Back");
    press_named(&mut app, "What we've done");
    let receipts = painted_text(&mut app, true);
    assert!(!receipts.contains("902"));
    assert!(!receipts.contains("99 organizer-hours"));
    assert!(!receipts.contains("Pending remote solidarity"));
    assert!(!receipts.contains("We hadn't finished anything"));
    assert!(receipts.contains("Our Archive has the rest up to this period"));
    press_named(&mut app, "Back");
    inspect_period(&mut app, 2);
    app.update();
    press_named(&mut app, "Reports we have");
    let earlier_report = painted_text(&mut app, true);
    assert!(earlier_report.contains("777 kg"));
    assert!(earlier_report.contains("It isn't in your notes today."));
}

#[test]
fn ordinary_and_relationship_controls_show_non_color_state_without_activation() {
    let mut app = partial_scene_fixture();
    app.world_mut().write_message(OrganizerAction::SetSceneMode(
        OrganizerSceneMode::Relationships,
    ));
    app.update();
    app.update();
    let (relation, disabled, choice) = {
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &ActionButton, Option<&RelationSubject>)>();
        let relation = query
            .iter(world)
            .find_map(|(entity, _, relation)| relation.map(|_| entity))
            .expect("relation");
        let disabled = query
            .iter(world)
            .find_map(|(entity, button, _)| {
                matches!(button.0, OrganizerAction::Confirm).then_some(entity)
            })
            .expect("confirm");
        let choice = query
            .iter(world)
            .find_map(|(entity, button, _)| {
                matches!(
                    button.0,
                    OrganizerAction::Choose(OrganizerChoice::Reinforce)
                )
                .then_some(entity)
            })
            .expect("choice");
        (relation, disabled, choice)
    };
    // The rise of a block says its state, so no state is told by colour alone.
    let rise = |app: &App, entity| {
        let interaction = *app.world().get::<Interaction>(entity).expect("interaction");
        let block = *app.world().get::<Block>(entity).expect("block");
        block.drawing(interaction).rise
    };
    assert_eq!(rise(&app, disabled), Rise::Down);
    assert_eq!(rise(&app, relation), Rise::Rest);
    let before = app.world().resource::<OrganizerClient>().selected_subject;
    *app.world_mut()
        .get_mut::<Interaction>(relation)
        .expect("interaction") = Interaction::Hovered;
    app.update();
    assert_eq!(rise(&app, relation), Rise::Lifted);
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        before
    );
    let chosen = app.world().resource::<OrganizerClient>().choice();
    *app.world_mut()
        .get_mut::<Interaction>(choice)
        .expect("choice interaction") = Interaction::Hovered;
    app.update();
    let pose = app
        .world()
        .get::<CardMotion>(choice)
        .expect("a practice is a card")
        .destination();
    assert_ne!(pose, Pose::FLAT, "a ticket lifts under the pointer");
    assert_eq!(app.world().resource::<OrganizerClient>().choice(), chosen);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(relation, FocusCause::Navigated);
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        before
    );
    *app.world_mut()
        .get_mut::<Interaction>(disabled)
        .expect("interaction") = Interaction::Pressed;
    app.update();
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity: disabled,
        context: Some(context),
    });
    app.update();
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    assert!(app
        .world()
        .resource::<OrganizerClient>()
        .commitment
        .is_none());
}

#[test]
fn scene_review_mode_selection_has_persistent_text_cue() {
    let (mut client, mut session, request, snapshot) = super::super::tests::status_fixture();
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status fixture")
    };
    assert!(client.status(request_id, snapshot, &mut session).is_ok());
    let (mut app, _, _) = organizer_navigation();
    app.insert_resource(client).insert_resource(session);
    app.update();
    app.update();
    let (places, relationships) = {
        let world = app.world_mut();
        let mut buttons = world.query::<(Entity, &ActionButton)>();
        let ids = buttons
            .iter(world)
            .filter_map(|(entity, button)| match button.0 {
                OrganizerAction::SetSceneMode(mode) => Some((mode, entity)),
                _ => None,
            })
            .collect::<Vec<_>>();
        (
            ids.iter()
                .find(|(mode, _)| *mode == OrganizerSceneMode::Places)
                .expect("places")
                .1,
            ids.iter()
                .find(|(mode, _)| *mode == OrganizerSceneMode::Relationships)
                .expect("relationships")
                .1,
        )
    };
    // The block of the mode that is on stays down.
    let latched = |app: &App, entity| {
        let interaction = *app.world().get::<Interaction>(entity).expect("interaction");
        let block = *app.world().get::<Block>(entity).expect("block");
        block.drawing(interaction).rise == Rise::Latched
    };
    assert!(latched(&app, places));
    assert!(!latched(&app, relationships));
    *app.world_mut()
        .get_mut::<Interaction>(relationships)
        .expect("hover") = Interaction::Hovered;
    app.update();
    assert!(latched(&app, places));
    assert!(!latched(&app, relationships));
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().trigger(ObserverKeyboardActivate {
        entity: relationships,
        context: Some(context),
    });
    app.update();
    assert_eq!(
        app.world().resource::<OrganizerClient>().scene_mode,
        OrganizerSceneMode::Relationships
    );
    assert!(!latched(&app, places));
    assert!(latched(&app, relationships));
}

#[test]
fn organizer_text_is_measured_at_readable_width_with_the_real_font() {
    let size = crate::test_support::measure_ui_text(ui::text(
        "The organization has time to investigate workplace conditions.",
        16.0,
        Color::WHITE,
    ));
    assert!(
        size.x > 100.0 && size.y < 100.0,
        "actual text layout: {size:?}"
    );
}

#[derive(Resource, Default)]
struct ArchiveRequests(Vec<OrganizerArchiveTarget>);

pub(crate) fn measured_board(viewport: UVec2, scale: f32, larger: bool, long: bool) -> App {
    let (mut app, body_font) = crate::test_support::ui_text_app();
    let display = Font::from_bytes(
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/fonts/BarlowCondensed-SemiBold.ttf"
        ))
        .to_vec(),
    );
    let display_font = app.world_mut().resource_mut::<Assets<Font>>().add(display);
    let (mut client, mut session, request, snapshot) = super::super::tests::status_fixture();
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status fixture");
    };
    client
        .status(request_id, snapshot, &mut session)
        .expect("admitted scene");
    if let Some(view) = client.view.as_mut() {
        let national: OrganizerSnapshot = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../babylon-persistence/tests/fixtures/national_organizer_opening_v20.json"
        )))
        .expect("captured national opening");
        if viewport.x > 1400 {
            view.contact_hours = national.view.contact_hours;
            view.available_hours = national.view.available_hours;
        }
        view.agreements = national.view.agreements.clone();
        for agreement in &mut view.agreements {
            agreement.actor_id = view.actor_id;
            agreement.partner_actor_id =
                if agreement.partner_actor_id == national.view.workplace_partner_id {
                    view.workplace_partner_id
                } else {
                    view.neighborhood_partner_id
                };
        }
        view.organization_label = national.view.organization_label;
        view.neighborhood_partner_label = national.view.neighborhood_partner_label;
        view.workplace_label = national.view.workplace_label;
        view.workplace_partner_label = national.view.workplace_partner_label;
        view.positions = national.view.positions;
        if long {
            view.workplace_label = "Wayne County repair and maintenance workplace committee serving the eastern industrial district".into();
        }
    }
    {
        let world = app.world_mut();
        let mut cameras = world.query::<&mut Camera>();
        let mut camera = cameras.single_mut(world).expect("UI camera");
        camera
            .computed
            .target_info
            .as_mut()
            .expect("target")
            .physical_size = viewport;
        camera.viewport.as_mut().expect("viewport").physical_size = viewport;
    }
    app.insert_resource(UiScale(scale))
        .insert_resource(client)
        .insert_resource(session)
        .insert_resource(ObserverUiState {
            larger_interface: larger,
            ..default()
        })
        .add_message::<Navigate>()
        .init_resource::<InputFocus>()
        .add_systems(Startup, ui::spawn)
        .init_resource::<RenderedScene>()
        .add_systems(PreUpdate, ui::sync_targets)
        .add_systems(
            Update,
            (ui::paint, ui::render_scene).in_set(ObserverSet::Paint),
        )
        .add_systems(PostUpdate, ui::paint_scroll_hints.after(UiSystems::Layout));
    board::install(&mut app);
    amount_editor::install(&mut app);
    report_view::install(&mut app);
    app.add_plugins(crate::navigation::NavigationPlugin);
    app.finish();
    app.cleanup();
    support::place_at(&mut app, NavigationSnapshot::in_game_at(Place::ORGANIZER));
    app.update();
    {
        let world = app.world_mut();
        let mut fonts = world.query::<(&ObserverFontRole, &mut TextFont)>();
        for (role, mut font) in fonts.iter_mut(world) {
            font.font = if matches!(role, ObserverFontRole::Display) {
                display_font.clone()
            } else {
                body_font.clone()
            }
            .into();
        }
    }
    for _ in 0..4 {
        app.update();
    }
    app
}

pub(super) fn workspace_rect(app: &App, entity: Entity) -> Rect {
    let world = app.world();
    Rect::from_center_size(
        world
            .get::<UiGlobalTransform>(entity)
            .expect("transform")
            .translation,
        world.get::<ComputedNode>(entity).expect("layout").size(),
    )
}

fn install_relationship_art(app: &mut App) {
    use bevy::asset::{AssetApp, RenderAssetUsages};
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    use bevy::ui::widget;
    app.init_asset::<Image>()
        .init_asset::<TextureAtlasLayout>()
        .add_systems(
            PostUpdate,
            (
                widget::update_image_content_size_system.before(bevy::ui::ui_layout_system),
                widget::text_system.after(bevy::ui::ui_layout_system),
            ),
        );
    let illustrations: [&[u8]; 3] = [
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/visual/group-wayne-collective.webp"
        )),
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/visual/group-workplace-committee.webp"
        )),
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/visual/group-neighborhood-contact.webp"
        )),
    ];
    let images = illustrations.map(|bytes| {
        let image = Image::from_buffer(
            bytes,
            ImageType::Extension("webp"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::linear(),
            RenderAssetUsages::default(),
        )
        .expect("the shipped group illustration decodes");
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    });
    let portraits = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ChildOf)>()
            .iter(world)
            .filter_map(|(entity, parent)| {
                world.get::<ImageNode>(entity)?;
                let subject = world.get::<RelationSubject>(parent.parent())?;
                let index = match subject.0 {
                    OrganizerSubject::Collective(_) => 0,
                    OrganizerSubject::WorkplaceCommittee(_) => 1,
                    OrganizerSubject::NeighborhoodGroup(_) => 2,
                    OrganizerSubject::AidPartner(_)
                    | OrganizerSubject::Contributor(_)
                    | OrganizerSubject::Workplace(_) => return None,
                };
                Some((entity, images[index].clone()))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        portraits.len(),
        3,
        "all admitted group illustrations participate in layout"
    );
    for (entity, image) in portraits {
        app.world_mut()
            .entity_mut(entity)
            .insert(ImageNode::new(image));
    }
}

fn measured_relationship_board(viewport: UVec2, scale: f32) -> App {
    let mut app = measured_board(viewport, scale, false, false);
    let body_font = {
        let world = app.world_mut();
        world
            .query::<(&TextPart, &TextFont)>()
            .iter(world)
            .find_map(|(part, font)| {
                matches!(part, TextPart::Situation).then_some(font.font.clone())
            })
            .expect("the workspace has an embedded reading face")
    };
    app.world_mut().resource_mut::<OrganizerClient>().scene_mode =
        OrganizerSceneMode::Relationships;
    app.update();
    app.update();
    install_relationship_art(&mut app);
    {
        let world = app.world_mut();
        for (role, mut font) in world
            .query::<(&ObserverFontRole, &mut TextFont)>()
            .iter_mut(world)
        {
            if matches!(role, ObserverFontRole::Body) {
                font.font = body_font.clone();
            }
        }
    }
    for _ in 0..6 {
        app.update();
    }
    app
}

pub(super) fn glyph_rects(app: &App, entity: Entity) -> Vec<Rect> {
    let world = app.world();
    let node = world
        .get::<ComputedNode>(entity)
        .expect("measured text node");
    let transform = world
        .get::<UiGlobalTransform>(entity)
        .expect("text transform")
        .affine();
    let text = world
        .get::<TextLayoutInfo>(entity)
        .expect("resolved native glyphs");
    text.glyphs
        .iter()
        .filter(|glyph| glyph.atlas_info.rect.size().min_element() > 0.0)
        .map(|glyph| {
            let local = node.content_box().min + glyph.position;
            let half = glyph.atlas_info.rect.size() * 0.5;
            Rect::from_corners(
                transform.transform_point2(local - half),
                transform.transform_point2(local + half),
            )
        })
        .collect()
}

/// Whether the control stands on the page of all practices.
pub(super) fn listed(world: &World, control: Entity) -> bool {
    std::iter::successors(world.get::<ChildOf>(control), |above| {
        world.get::<ChildOf>(above.parent())
    })
    .any(|above| {
        world
            .get::<DetailControls>(above.parent())
            .is_some_and(|section| section.0 == OrganizerInspector::Practices)
    })
}

/// Whether `label` is written on the control, or on a part of it.
fn says(world: &World, control: Entity, label: &str) -> bool {
    world
        .get::<Text>(control)
        .is_some_and(|text| text.0 == label)
        || world
            .get::<Children>(control)
            .is_some_and(|parts| parts.iter().any(|part| says(world, part, label)))
}

/// The lines written on a card from the top down, without the picture beside them.
pub(super) fn written(world: &World, card: &Children) -> Vec<Entity> {
    card.iter()
        .flat_map(|part| match world.get::<Children>(part) {
            _ if world.get::<Text>(part).is_some() => vec![part],
            Some(parts) => written(world, parts),
            None => Vec::new(),
        })
        .collect()
}

pub(super) fn assert_glyphs_in(app: &App, entity: Entity, bounds: Rect) {
    let glyphs = glyph_rects(app, entity);
    assert!(
        !glyphs.is_empty(),
        "projected text has no rendered glyphs: {:?}",
        app.world().get::<Text>(entity)
    );
    let outside = glyphs.iter().find(|glyph| {
        (glyph.intersect(bounds).size() - glyph.size())
            .abs()
            .max_element()
            > 1.1
    });
    assert!(outside.is_none(), "actual glyph must fit its clipping boundary: {:?}; node {:?}; bounds {bounds:?}; outside {outside:?}",
            app.world().get::<Text>(entity), workspace_rect(app, entity));
}

fn relationship_readings(app: &mut App) -> (Entity, Vec<Entity>) {
    let scene = app
        .world()
        .resource::<OrganizerClient>()
        .scene_for(app.world().resource::<ObserverSession>())
        .expect("actual admitted scene projection");
    let (stage, texts, captions) = {
        let world = app.world_mut();
        let stage = world
            .query_filtered::<Entity, With<RelationStage>>()
            .single(world)
            .expect("one relationship reading region");
        let captions = world
            .query::<(Entity, &RelationSubject, &Children)>()
            .iter(world)
            .map(|(entity, subject, children)| {
                (entity, subject.0, children.iter().collect::<Vec<_>>())
            })
            .collect::<Vec<_>>();
        let texts = world
            .query::<(Entity, &Text)>()
            .iter(world)
            .filter_map(|(entity, text)| {
                let mut ancestor = entity;
                while let Some(parent) = world.get::<ChildOf>(ancestor) {
                    ancestor = parent.parent();
                    if ancestor == stage {
                        return (!text.0.is_empty()).then_some(entity);
                    }
                }
                None
            })
            .collect::<Vec<_>>();
        (stage, texts, captions)
    };
    assert!(
        !texts.is_empty(),
        "admitted relationship captions and typed facts exist"
    );
    assert_eq!(
        captions.len(),
        scene.nodes.len(),
        "every admitted subject stays represented"
    );
    for (card, subject, children) in captions {
        let expected = scene
            .nodes
            .iter()
            .find(|node| node.subject == subject)
            .expect("typed disclosed subject")
            .caption();
        let caption = children
            .into_iter()
            .find(|child| {
                app.world()
                    .get::<Text>(*child)
                    .is_some_and(|text| text.0 == expected)
            })
            .expect("later painting must preserve the actual admitted caption");
        assert_glyphs_in(app, caption, workspace_rect(app, caption));
        assert_glyphs_in(app, caption, workspace_rect(app, card));
    }
    (stage, texts)
}

fn assert_relationship_reading_scrolls(app: &mut App, stage: Entity, texts: Vec<Entity>) {
    for entity in texts {
        let rect = workspace_rect(app, entity);
        let bounds = workspace_rect(app, stage);
        let computed = app
            .world()
            .get::<ComputedNode>(stage)
            .expect("reading layout");
        let maximum =
            crate::observer_focus::scroll_max(computed).expect("scrollable relationships");
        let position = computed.scroll_position.y * computed.inverse_scale_factor;
        let next = (position + (rect.min.y - bounds.min.y) * computed.inverse_scale_factor)
            .clamp(0.0, maximum.y);
        app.world_mut()
            .get_mut::<ScrollPosition>(stage)
            .expect("existing reading position")
            .y = next;
        app.update();
        app.update();
        assert_glyphs_in(app, entity, workspace_rect(app, stage));
    }
}

#[test]
fn native_relationship_captions_and_disclosed_facts_have_visible_glyphs() {
    for (viewport, scale) in [
        (UVec2::new(1366, 768), 1.0),
        (UVec2::new(1920, 1080), 1.0),
        (UVec2::new(1920, 1080), 1.25),
    ] {
        let mut app = measured_relationship_board(viewport, scale);
        let (stage, texts) = relationship_readings(&mut app);
        assert_relationship_reading_scrolls(&mut app, stage, texts);
    }
}

fn assert_in_view(app: &App, entity: Entity, limit: Rect) {
    let rect = workspace_rect(app, entity);
    assert!(
        rect.size().min_element() > 0.0,
        "{entity:?}: empty {rect:?}, text {:?}, node {:?}",
        app.world().get::<Text>(entity),
        app.world().get::<Node>(entity)
    );
    let clipped = limit.intersect(rect);
    assert!(
        (clipped.size() - rect.size()).abs().max_element() <= 1.1,
        "{entity:?}: {rect:?} clipped to {clipped:?} by {limit:?}"
    );
}

#[test]
fn native_workspace_roster_labels_stay_inside_their_panel() {
    for (viewport, scale) in [
        (UVec2::new(1366, 768), 1.0),
        (UVec2::new(1920, 1080), 1.0),
        (UVec2::new(1920, 1080), 1.25),
    ] {
        let mut app = measured_board(viewport, scale, false, false);
        let subjects = {
            let world = app.world_mut();
            world
                .query::<(Entity, &ActionButton, &Children, &ChildOf)>()
                .iter(world)
                .filter(|(_, action, _, _)| matches!(action.0, OrganizerAction::SelectSubject(_)))
                .map(|(entity, _, children, parent)| {
                    (entity, children.iter().collect::<Vec<_>>(), parent.parent())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(subjects.len(), 5, "all disclosed subjects remain reachable");
        for (button, children, list) in subjects {
            let panel = app
                .world()
                .get::<ChildOf>(list)
                .expect("roster panel")
                .parent();
            let panel_bounds = workspace_rect(&app, panel);
            assert_in_view(&app, button, panel_bounds);
            for child in children {
                if app
                    .world()
                    .get::<Text>(child)
                    .is_some_and(|text| !text.0.is_empty())
                {
                    assert_in_view(&app, child, workspace_rect(&app, button));
                }
            }
        }
    }
}

#[test]
fn native_workspace_dossier_attributes_each_agreement_to_its_partner() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    let world = app.world_mut();
    let detail = world
        .query_filtered::<&Text, With<SceneDetail>>()
        .single(world)
        .expect("selected collective dossier");
    for partner in [
        "Wayne Workplace Committee",
        "Wayne Neighborhood Contact Group",
    ] {
        assert!(
            detail.0.lines().any(|line| line.contains(partner)
                && line.contains("our agreement ran out after period 1")),
            "each agreement must retain its disclosed partner: {}",
            detail.0
        );
    }
    assert_eq!(
        detail
            .0
            .lines()
            .filter(|line| line.contains("agreement"))
            .count(),
        2,
        "independent agreements must remain distinguishable: {}",
        detail.0
    );
}

#[test]
fn native_workspace_dossier_exposes_scrolling_and_reaches_its_last_links() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    let (reading, hint) = {
        let world = app.world_mut();
        // The period dispatch also scrolls now that the county entry buttons share its panel.
        let dossier = world
            .query::<(&TextPart, &ChildOf)>()
            .iter(world)
            .find_map(|(part, parent)| {
                matches!(part, TextPart::Situation).then_some(parent.parent())
            })
            .expect("the dossier reading region");
        let mut hints = world.query::<(Entity, &ScrollHint, &Text)>();
        hints
            .iter(world)
            .find_map(|(entity, hint, text)| {
                (hint.0 == dossier && text.0.contains("More below")).then_some((hint.0, entity))
            })
            .expect("the clipped dossier must show a persistent scroll cue")
    };
    let reading_bounds = workspace_rect(&app, reading);
    assert_in_view(
        &app,
        hint,
        Rect::from_corners(Vec2::ZERO, Vec2::new(1366.0, 768.0)),
    );
    assert!(
        workspace_rect(&app, hint).min.y >= reading_bounds.max.y,
        "the scroll cue must remain outside the scrolling content"
    );
    let focused_readings = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ObserverFocusTarget, &TextPart)>()
            .iter(world)
            .filter(|(_, target, part)| {
                target.available
                    && target.kind == ObserverFocusKind::Reading
                    && matches!(part, TextPart::Situation)
            })
            .map(|(entity, _, _)| entity)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        focused_readings.len(),
        1,
        "the dossier has one reading target"
    );
    let maximum = crate::observer_focus::scroll_max(
        app.world()
            .get::<ComputedNode>(reading)
            .expect("reading layout"),
    )
    .expect("dossier scroll extent");
    app.world_mut()
        .get_mut::<ScrollPosition>(reading)
        .expect("dossier scroll position")
        .y = maximum.y;
    app.update();
    app.update();
    let links = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Children)>()
            .iter(world)
            .filter_map(|(entity, children)| {
                children
                    .iter()
                    .any(|child| {
                        world.get::<Text>(child).is_some_and(|text| {
                            matches!(text.0.as_str(), "Personal notes" | "Trends")
                        })
                    })
                    .then_some(entity)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        links.len(),
        2,
        "both final navigation controls remain present"
    );
    for link in links {
        assert_in_view(&app, link, workspace_rect(&app, reading));
    }
    assert!(
        app.world()
            .get::<Text>(hint)
            .expect("scroll cue")
            .0
            .contains("More above"),
        "cue after scrolling: {:?}; computed {:?}; requested {:?}",
        app.world().get::<Text>(hint),
        app.world().get::<ComputedNode>(reading),
        app.world().get::<ScrollPosition>(reading)
    );
}

#[test]
fn a_paper_action_lies_flat_while_it_is_shut() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    let review = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ActionButton)>()
            .iter(world)
            .find_map(|(entity, button)| (button.0 == OrganizerAction::Review).then_some(entity))
            .expect("paper Review action")
    };
    for (available, interaction, rise) in [
        (true, Interaction::None, Rise::Rest),
        (true, Interaction::Hovered, Rise::Lifted),
        (true, Interaction::Pressed, Rise::Down),
        (false, Interaction::None, Rise::Down),
    ] {
        if !available {
            app.world_mut().resource_mut::<ObserverSession>().phase = SessionPhase::Advancing;
        }
        *app.world_mut()
            .get_mut::<Interaction>(review)
            .expect("paper action interaction") = interaction;
        app.update();
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert_eq!(
            ui::enabled(OrganizerAction::Review, client, session),
            available
        );
        let block = *app.world().get::<Block>(review).expect("a block");
        assert_eq!(block.stand == Stand::Shut, !available);
        assert_eq!(block.drawing(interaction).rise, rise);
    }
}

/// Every board of the dispatch panel stands in its scrolling reading, so a full panel scrolls to each of them; one
/// outside it is pushed past the panel's foot, where no wheel or pointer reaches.
#[test]
fn every_board_of_the_dispatch_panel_scrolls_into_reach() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    app.update();
    let boards = [
        OrganizerInspector::Doctrine,
        OrganizerInspector::Hearing,
        OrganizerInspector::Meeting,
        OrganizerInspector::StrikeFund,
        OrganizerInspector::StrikeOver,
        OrganizerInspector::CountyVote,
        OrganizerInspector::StrikeSites,
        OrganizerInspector::OrganizeSites,
        OrganizerInspector::Contact,
        OrganizerInspector::Detention,
        OrganizerInspector::Campaign,
        OrganizerInspector::Government,
        OrganizerInspector::Election,
        OrganizerInspector::Abroad,
        OrganizerInspector::Prisons,
        OrganizerInspector::Land,
        OrganizerInspector::Contradictions,
        OrganizerInspector::Nations,
        OrganizerInspector::CountyLedger,
        OrganizerInspector::CountyRoster,
        OrganizerInspector::CountySession,
        OrganizerInspector::FoodRun,
    ];
    let world = app.world_mut();
    let reading = world
        .query::<(Entity, &ReadingRegion)>()
        .iter(world)
        .find_map(|(entity, region)| {
            (*region == ReadingRegion::OrganizerDispatch).then_some(entity)
        })
        .expect("the dispatch reading");
    let buttons: Vec<_> = world
        .query::<(Entity, &ActionButton)>()
        .iter(world)
        .map(|(entity, button)| (entity, button.0))
        .collect();
    let mut ancestors = world.query::<&ChildOf>();
    for board in boards {
        assert!(
            buttons.iter().any(|(button, action)| {
                *action == OrganizerAction::Inspect(board)
                    && ancestors
                        .query(world)
                        .iter_ancestors(*button)
                        .any(|parent| parent == reading)
            }),
            "{board:?} is outside the dispatch reading"
        );
    }
    let overflow = world
        .get::<Node>(reading)
        .expect("the reading's node")
        .overflow;
    assert_eq!(overflow, Overflow::scroll_y());
}

#[test]
fn the_news_of_another_period_opens_at_its_first_line() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    app.update();
    let world = app.world_mut();
    let reading = world
        .query::<(Entity, &ReadingRegion)>()
        .iter(world)
        .find_map(|(entity, region)| {
            (*region == ReadingRegion::OrganizerDispatch).then_some(entity)
        })
        .expect("the dispatch reading");
    let left_at = ScrollPosition(Vec2::new(0.0, 40.0));
    let offset = |app: &App| app.world().get::<ScrollPosition>(reading).map(|at| at.0.y);
    *app.world_mut()
        .get_mut::<ScrollPosition>(reading)
        .expect("a scroll position") = left_at;
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .set_changed();
    app.update();
    assert_eq!(offset(&app), Some(40.0), "the same period keeps its place");
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.viewed_tick += 1;
        session.durable_tick = session.viewed_tick;
    }
    app.update();
    assert_eq!(offset(&app), Some(0.0));
}

#[test]
fn a_shelf_of_boards_shows_its_heading_only_with_a_board_to_open() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    app.update();
    let world = app.world_mut();
    let headings: Vec<_> = world
        .query::<(&Text, &ComputedNode, &ChildOf)>()
        .iter(world)
        .filter(|(text, _, _)| ["Our people", "The State"].contains(&text.0.as_str()))
        .map(|(text, node, shelf)| (text.0.clone(), node.size().x > 0.0, shelf.parent()))
        .collect();
    assert!(headings.len() >= 2, "{headings:?}");
    for (heading, shown, shelf) in headings {
        let open = world
            .get::<Children>(shelf)
            .expect("a shelf holds its boards")
            .iter()
            .filter(|part| world.get::<ActionButton>(*part).is_some())
            .any(|part| world.get::<Node>(part).expect("a button").display != Display::None);
        let put_away = world.get::<Node>(shelf).expect("a shelf").display == Display::None;
        assert_eq!(put_away, !open, "{heading}");
        assert!(!(shown && put_away), "{heading}");
    }
}

#[test]
fn native_workspace_opening_dispatch_uses_its_content_height() {
    let mut app = measured_board(UVec2::new(1366, 768), 1.0, false, false);
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.viewed_tick = 0;
        session.durable_tick = 0;
    }
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("admitted opening")
        .period = 0;
    app.update();
    app.update();
    let (copy, reading) = {
        let world = app.world_mut();
        world
            .query::<(Entity, &TextPart, &Text, &ChildOf)>()
            .iter(world)
            .find_map(|(entity, part, text, parent)| {
                matches!(part, TextPart::Aftermath).then_some((
                    entity,
                    parent.parent(),
                    text.0.clone(),
                ))
            })
            .map(|(entity, parent, text)| {
                assert!(
                    text.contains("The game has just begun"),
                    "actual opening copy: {text}"
                );
                (entity, parent)
            })
            .expect("opening dispatch")
    };
    let panel = app
        .world()
        .get::<ChildOf>(reading)
        .expect("dispatch panel")
        .parent();
    assert!(
        // The boards are blocks, a little higher than a line of text, and stand on four shelves of a row or more.
        workspace_rect(&app, panel).height() < 270.0,
        "opening copy should not reserve a full decision-sized panel: {:?}",
        workspace_rect(&app, panel)
    );
    assert_in_view(&app, copy, workspace_rect(&app, panel));
    let overlay = app.world().get::<Overlay>(panel);
    assert!(
        overlay.is_some(),
        "compact dispatch keeps its actual overlay input boundary"
    );
}

/// The way to the share market stands on the shelf of the wider world from the first period that has share prices. The
/// opening panel has none, so it stays as low as its copy; a later one scrolls to it and ends inside the window.
#[test]
fn the_way_to_the_share_market_opens_with_the_first_share_price() {
    let viewport = UVec2::new(1366, 768);
    let mut app = measured_board(viewport, 1.0, false, false);
    let shown = |app: &mut App| {
        let world = app.world_mut();
        world
            .query::<(Entity, &Text, &ComputedNode)>()
            .iter(world)
            .filter(|(_, text, node)| text.0 == crate::market::OPEN_LABEL && node.size().x > 0.0)
            .map(|(entity, _, _)| entity)
            .collect::<Vec<_>>()
    };
    assert!(shown(&mut app).is_empty(), "no price yet");
    app.insert_resource(Current::already_read(crate::market::support::market()));
    app.update();
    app.update();
    let [words] = shown(&mut app)[..] else {
        panic!("one way in shows on the home");
    };
    let world = app.world_mut();
    let mut ancestors = world.query::<&ChildOf>();
    let over: Vec<Entity> = ancestors.query(world).iter_ancestors(words).collect();
    let reading = over
        .iter()
        .copied()
        .find(|entity| {
            world.get::<ReadingRegion>(*entity) == Some(&ReadingRegion::OrganizerDispatch)
        })
        .expect("the button scrolls with the boards");
    let panel = world.get::<ChildOf>(reading).expect("the panel").parent();
    #[expect(clippy::cast_precision_loss, reason = "a window's height is small")]
    let foot = viewport.y as f32;
    assert!(workspace_rect(&app, panel).max.y <= foot);
    assert!(workspace_rect(&app, reading).height() >= 60.0);
}

enum ReceiptOrder {
    Original,
    Reversed,
}

fn measured_pending_support_dispatch(
    viewport: UVec2,
    scale: f32,
    receipt_order: ReceiptOrder,
) -> (App, Entity) {
    use babylon_persistence::runtime_session::{
        OrganizerOutcome, OrganizerPartnerResponse, OrganizerReceipt,
    };
    let mut app = measured_board(viewport, scale, false, false);
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.viewed_tick = 1;
        session.durable_tick = 1;
    }
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("admitted P1 organizer view");
        view.period = 1;
        // The native P1 dispatch has two stages of one original command,
        // zero organizer hours, and no requested partner practice.
        view.receipts = [
            OrganizerOutcome::AidAwaitingSupport,
            OrganizerOutcome::AidScheduled,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, outcome)| OrganizerReceipt {
            receipt_id: [if index == 0 { 1 } else { 3 }; 32],
            commitment_id: Some([2; 32]),
            actor_id: view.actor_id,
            period: 1,
            choice: OrganizerChoice::RemoteAid,
            standing_work: false,
            outcome,
            hours_spent: 0,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: Vec::new(),
            contact_product_id: None,
            time_use: Vec::new(),
        })
        .collect();
        let mut actual = view.receipts[0].clone();
        actual.receipt_id = [4; 32];
        actual.outcome = OrganizerOutcome::AidPracticeCompleted;
        actual.hours_spent = 2;
        actual.partner_actor_id = Some(view.neighborhood_partner_id);
        actual.partner_response = OrganizerPartnerResponse::Participated;
        view.receipts.push(actual.clone());
        actual.receipt_id = [5; 32];
        actual.commitment_id = Some([6; 32]);
        view.receipts.push(actual);
        if matches!(receipt_order, ReceiptOrder::Reversed) {
            view.receipts.reverse();
        }
        view.total_receipt_count = 4;
    }
    app.update();
    app.update();
    let aftermath = {
        let world = app.world_mut();
        world
            .query::<(Entity, &TextPart)>()
            .iter(world)
            .find_map(|(entity, part)| matches!(part, TextPart::Aftermath).then_some(entity))
            .expect("the dispatch retains its admitted reading target")
    };
    let font = app
        .world()
        .get::<TextFont>(aftermath)
        .expect("embedded body font")
        .font
        .clone();
    {
        let world = app.world_mut();
        for (role, mut text) in world
            .query::<(&ObserverFontRole, &mut TextFont)>()
            .iter_mut(world)
        {
            if matches!(role, ObserverFontRole::Body) {
                text.font = font.clone();
            }
        }
    }
    for _ in 0..4 {
        app.update();
    }
    (app, aftermath)
}

fn assert_current_aid_stages(app: &App, aftermath: Entity, viewport: UVec2, scale: f32) {
    let (reversed, reverse_aftermath) =
        measured_pending_support_dispatch(viewport, scale, ReceiptOrder::Reversed);
    assert_eq!(
        app.world().get::<Text>(aftermath),
        reversed.world().get::<Text>(reverse_aftermath),
        "commitment stages must not depend on input order"
    );
    let world = app.world();
    let body = world.get::<Text>(aftermath).expect("typed P1 dispatch");
    assert!(
        body.0
            .contains("We decided to help, and it hasn't left yet")
            && body.0.contains("Our help is still on the road"),
        "both actual stages remain distinct: {}",
        body.0
    );
    assert_eq!(
        body.0.matches("Period 1 · our plan").count(),
        2,
        "one heading per actual commitment; independent same-choice commitment stays distinct: {}",
        body.0
    );
    assert_eq!(
        body.0.matches("Organize remote solidarity").count(),
        2,
        "one action heading per commitment: {}",
        body.0
    );
    assert!(
        body.0.contains("Their answer") && body.0.contains("It took 2 organizer-hours."),
        "actual response and hours lead the stages: {}",
        body.0
    );
    assert!(
        body.0.find("Their answer") < body.0.find("it hasn't left yet"),
        "current result precedes original provisional stage: {}",
        body.0
    );
}

#[test]
fn native_workspace_dispatch_exposes_its_two_stage_receipt_continuation() {
    for (viewport, scale) in [
        (UVec2::new(1366, 768), 1.0),
        (UVec2::new(1920, 1080), 1.0),
        (UVec2::new(1920, 1080), 1.25),
    ] {
        let (mut app, aftermath) =
            measured_pending_support_dispatch(viewport, scale, ReceiptOrder::Original);
        assert_current_aid_stages(&app, aftermath, viewport, scale);
        let world = app.world();
        let target = world
            .get::<ObserverFocusTarget>(aftermath)
            .expect("existing reading target");
        assert!(
            target.available && target.kind == ObserverFocusKind::Reading,
            "the existing contextual reading remains eligible"
        );
        let reading = world
            .get::<ChildOf>(aftermath)
            .expect("dispatch reading")
            .parent();
        let panel = world
            .get::<ChildOf>(reading)
            .expect("dispatch overlay")
            .parent();
        assert!(
            world.get::<Overlay>(panel).is_some(),
            "actual overlay bounds still own map input"
        );
        let maximum = crate::observer_focus::scroll_max(
            world
                .get::<ComputedNode>(reading)
                .expect("real-font reading layout"),
        )
        .expect("scrolling dispatch");
        assert!(
            maximum.y > 1.0,
            "actual typed P1 content overflows: {maximum:?}"
        );
        let hint = {
            let world = app.world_mut();
            world
                .query::<(Entity, &ScrollHint, &Text)>()
                .iter(world)
                .find_map(|(entity, hint, text)| {
                    (hint.0 == reading && text.0.contains("More below")).then_some(entity)
                })
                .expect("clipped receipt continuation must have a visible scroll cue")
        };
        assert_in_view(&app, hint, workspace_rect(&app, panel));
        assert!(
            workspace_rect(&app, hint).min.y >= workspace_rect(&app, reading).max.y,
            "the cue stays visible outside the scrolling content"
        );
        let continuation = {
            let world = app.world_mut();
            world.query::<(Entity, &ActionButton)>().iter(world).find_map(|(entity, action)| {
                    matches!(action.0, OrganizerAction::Follow(link)
                        if matches!(link.destination, Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Receipts))))
                        .then_some(entity)
                }).expect("dated practice receipt continuation")
        };
        app.world_mut()
            .get_mut::<ScrollPosition>(reading)
            .expect("existing dispatch scroll position")
            .y = maximum.y;
        app.update();
        app.update();
        assert_in_view(&app, continuation, workspace_rect(&app, reading));
        for child in app
            .world()
            .get::<Children>(continuation)
            .expect("receipt continuation labels")
            .iter()
        {
            if app
                .world()
                .get::<Text>(child)
                .is_some_and(|text| !text.0.is_empty())
            {
                assert_in_view(&app, child, workspace_rect(&app, reading));
            }
        }
        assert!(
            app.world()
                .get::<Text>(hint)
                .expect("persistent cue")
                .0
                .contains("More above"),
            "scrolling to the continuation exposes the return reading direction"
        );
    }
}

fn assert_comparison_review_geometry(app: &mut App, bounds: Rect) {
    app.world_mut().resource_mut::<OrganizerClient>().scene_mode =
        OrganizerSceneMode::Relationships;
    app.update();
    app.update();
    let world = app.world_mut();
    assert!(
        world
            .query_filtered::<Entity, With<RelationStage>>()
            .single(world)
            .is_ok(),
        "measured Relationships stage"
    );
    support::show(app, Place::Organizer(OrganizerInspector::Review));
    app.update();
    let confirm = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ActionButton)>()
            .iter(world)
            .find_map(|(entity, button)| (button.0 == OrganizerAction::Confirm).then_some(entity))
            .expect("confirmation")
    };
    assert_in_view(app, confirm, bounds);
}

#[test]
fn native_comparison_measures_projected_costs_and_terms_inside_the_visible_cards() {
    for (viewport, scale) in [
        (UVec2::new(1366, 768), 1.0),
        (UVec2::new(1920, 1080), 1.0),
        (UVec2::new(1920, 1080), 1.25),
    ] {
        let mut app = measured_board(viewport, scale, false, false);
        let bounds = Rect::from_corners(Vec2::ZERO, viewport.as_vec2());
        let cards = {
            let world = app.world_mut();
            world
                .query_filtered::<(Entity, &Children, &ChildOf), With<ComparisonCard>>()
                .iter(world)
                .map(|(entity, kids, pair)| (entity, written(world, kids), pair.parent()))
                .collect::<Vec<_>>()
        };
        assert_eq!(cards.len(), 2);
        assert!(
            workspace_rect(&app, cards[0].0)
                .intersect(workspace_rect(&app, cards[1].0))
                .width()
                <= 1.0
        );
        for (entity, children, pair) in cards {
            assert_in_view(&app, entity, bounds);
            let area = workspace_rect(&app, entity).intersect(workspace_rect(&app, pair));
            let mut copy = String::new();
            for child in children {
                assert_in_view(&app, child, area);
                copy.push_str(&app.world().get::<Text>(child).expect("printed card line").0);
                if let Some(spans) = app.world().get::<Children>(child) {
                    for span in spans {
                        if let Some(text) = app.world().get::<TextSpan>(*span) {
                            copy.push_str(&text.0);
                        }
                    }
                }
            }
            let cost = if viewport.x > 1400 {
                "2 of our 2 promised"
            } else {
                "8 of our 16 promised"
            };
            assert!(
                copy.contains(cost) && copy.contains("When period 4 closes"),
                "{copy}"
            );
            let concepts = copy.to_lowercase();
            assert!(
                concepts.contains("work") && concepts.contains("contact"),
                "{copy}"
            );
        }
        let fixed = {
            let world = app.world_mut();
            world
                .query::<(Entity, &ActionButton)>()
                .iter(world)
                .filter_map(|(entity, action)| {
                    matches!(
                        action.0,
                        OrganizerAction::Review
                            | OrganizerAction::Advance
                            | OrganizerAction::Inspect(OrganizerInspector::Practices)
                    )
                    .then_some(entity)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            fixed.len(),
            4,
            "Review, Advance, Everything we can do and Details stay visible"
        );
        for entity in fixed {
            assert_in_view(&app, entity, bounds);
        }
        assert_comparison_review_geometry(&mut app, bounds);
    }
}

#[test]
fn pending_historical_and_unknown_terms_keep_the_native_deck_readable() {
    for (viewport, scale) in [(UVec2::new(1366, 768), 1.0), (UVec2::new(1920, 1080), 1.25)] {
        for state in ["pending", "historical", "unknown"] {
            let mut app = measured_board(viewport, scale, false, false);
            match state {
                "pending" => {
                    app.world_mut()
                        .resource_mut::<ObserverSession>()
                        .begin_advance()
                        .expect("admitted live session can advance");
                }
                "historical" => {
                    let mut session = app.world_mut().resource_mut::<ObserverSession>();
                    session.inspect_tick(2);
                    let context = session.context();
                    assert!(session.installed(&context));
                }
                "unknown" => app.world_mut().resource_mut::<OrganizerClient>().view = None,
                _ => unreachable!("authored frame states"),
            }
            app.update();
            app.update();
            let bounds = Rect::from_corners(Vec2::ZERO, viewport.as_vec2());
            let cards = {
                let world = app.world_mut();
                world
                    .query_filtered::<(Entity, &Children, &ChildOf), With<ComparisonCard>>()
                    .iter(world)
                    .map(|(entity, children, pair)| {
                        (entity, written(world, children), pair.parent())
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(cards.len(), 2, "{state} comparison");
            for (entity, children, pair) in cards {
                assert_in_view(&app, entity, bounds);
                let area = workspace_rect(&app, entity).intersect(workspace_rect(&app, pair));
                for child in children {
                    if !app
                        .world()
                        .get::<Text>(child)
                        .expect("card line")
                        .0
                        .is_empty()
                    {
                        assert_in_view(&app, child, area);
                    }
                }
            }
            if state == "pending" {
                let world = app.world_mut();
                let message = world
                    .query::<(Entity, &TextPart, &Text, &ComputedNode)>()
                    .iter(world)
                    .find_map(|(entity, part, text, computed)| {
                        (matches!(part, TextPart::Message)
                            && text.0.contains("Period 4 is playing out")
                            && computed.size().min_element() > 0.0)
                            .then_some(entity)
                    })
                    .expect("visible pending advance message");
                assert_in_view(&app, message, bounds);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum InterfaceSize {
    Standard,
    Larger,
}

fn measured_pending_aid(viewport: UVec2, interface: InterfaceSize) -> App {
    use bevy::asset::AssetApp as _;
    let larger = matches!(interface, InterfaceSize::Larger);
    let fitted = if viewport.x > 1400 { 1.25 } else { 1.0 };
    let scale = fitted * if larger { 1.15 } else { 1.0 };
    let mut app = measured_board(viewport, scale, larger, false);
    app.init_asset::<Image>()
        .init_asset::<TextureAtlasLayout>()
        .add_systems(
            PostUpdate,
            bevy::ui::widget::text_system.after(bevy::ui::ui_layout_system),
        );
    let font = {
        let world = app.world_mut();
        world
            .query::<(&TextPart, &TextFont)>()
            .iter(world)
            .find_map(|(part, font)| {
                matches!(part, TextPart::Situation).then_some(font.font.clone())
            })
            .expect("embedded reading face")
    };
    let snapshot: OrganizerSnapshot = serde_json::from_str(include_str!(
        "../../../babylon-persistence/tests/fixtures/national_organizer_pending_v20.json"
    ))
    .expect("actual national pending remote aid");
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.ready(1, None);
        let context = session.context();
        assert!(session.installed(&context));
    }
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.draft_writable = true;
        client.draft_dirty = false;
        client.view = Some(snapshot.view);
        client.aid = snapshot.aid;
        client.pending_aid = snapshot.pending_aid;
        let draft = client.draft.as_mut().expect("saved personal draft");
        draft.choice = OrganizerChoice::RemoteAid;
        draft.aid_allocation = babylon_persistence::runtime_session::OrganizerAllocation::Aid {
            food_quantity: 2,
            cash_micros: 280_000_000,
        };
    }
    for _ in 0..6 {
        app.update();
    }
    {
        let world = app.world_mut();
        for (role, mut text) in world
            .query::<(&ObserverFontRole, &mut TextFont)>()
            .iter_mut(world)
        {
            if matches!(role, ObserverFontRole::Body) {
                text.font = font.clone();
            }
        }
    }
    for _ in 0..4 {
        app.update();
    }
    app
}

#[test]
fn pending_aid_keeps_reason_and_routine_navigation_in_the_initial_native_view() {
    for (viewport, interface) in [
        (UVec2::new(1366, 768), InterfaceSize::Standard),
        (UVec2::new(1366, 768), InterfaceSize::Larger),
        (UVec2::new(1920, 1080), InterfaceSize::Standard),
        (UVec2::new(1920, 1080), InterfaceSize::Larger),
    ] {
        let mut app = measured_pending_aid(viewport, interface);
        let bounds = Rect::from_corners(Vec2::ZERO, viewport.as_vec2());
        let (direction, reason) = {
            let world = app.world_mut();
            let direction = world
                .query::<(Entity, &ActionButton)>()
                .iter(world)
                .find_map(|(entity, action)| {
                    (action.0 == OrganizerAction::Inspect(OrganizerInspector::Direction))
                        .then_some(entity)
                })
                .expect("existing Direction action");
            let reason = world
                .query::<(Entity, &Text)>()
                .iter(world)
                .find_map(|(entity, text)| {
                    (text.0.contains("We cannot send more yet") && text.0.contains("not confirmed"))
                        .then_some(entity)
                })
                .expect("specific route reason beside disabled Review");
            (direction, reason)
        };
        assert_in_view(&app, direction, bounds);
        assert_in_view(&app, reason, bounds);
        assert_glyphs_in(&app, reason, bounds);
        assert!(
            app.world()
                .get::<ObserverFocusTarget>(direction)
                .is_some_and(|target| target.available),
            "fixed Direction remains focusable at {viewport:?}, {interface:?}"
        );
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert!(!ui::enabled(OrganizerAction::Review, client, session));
        assert!(workspace::reviewable(
            client,
            session,
            OrganizerChoice::LocalAid
        ));
        assert_eq!(client.choice(), OrganizerChoice::RemoteAid);
        assert_eq!(
            client.draft.as_ref().expect("saved draft").aid_allocation,
            babylon_persistence::runtime_session::OrganizerAllocation::Aid {
                food_quantity: 2,
                cash_micros: 280_000_000
            }
        );
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .draft_dirty = true;
        app.update();
        let pending_save = &app.world().get::<Text>(reason).expect("same reason").0;
        assert!(
            pending_save.contains("Saving your plan") && !pending_save.contains("is saved"),
            "editing a blocked draft must not invent disk persistence: {pending_save}"
        );
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .draft_writable = false;
        app.update();
        let refused_save = &app.world().get::<Text>(reason).expect("same reason").0;
        assert!(
            refused_save.contains("cannot be saved now"),
            "saving failure remains visible near the blocked action: {refused_save}"
        );
    }
}

#[test]
fn scroll_cues_follow_resolved_geometry_without_layout_change_notifications() {
    for scale in [1.0, 1.25] {
        let mut app = App::new();
        app.add_systems(Update, ui::paint_scroll_hints);
        let reading = app
            .world_mut()
            .spawn(ComputedNode {
                size: Vec2::new(400.0, 100.0) * scale,
                content_size: Vec2::new(400.0, 300.0) * scale,
                inverse_scale_factor: scale.recip(),
                ..default()
            })
            .id();
        let hint = app
            .world_mut()
            .spawn((ScrollHint(reading), Text::default()))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .get::<Text>(hint)
                .expect("the fixture world holds the addressed component")
                .0,
            "More below · scroll this panel"
        );
        // Bevy resolves physical scroll offsets without marking this
        // component changed. The hint must still update at larger UI scales.
        app.world_mut()
            .get_mut::<ComputedNode>(reading)
            .expect("the fixture world holds the addressed component")
            .bypass_change_detection()
            .scroll_position
            .y = 190.0 * scale;
        app.update();
        assert_eq!(
            app.world()
                .get::<Text>(hint)
                .expect("the fixture world holds the addressed component")
                .0,
            "More above and below · scroll this panel"
        );
        app.world_mut()
            .get_mut::<ComputedNode>(reading)
            .expect("the fixture world holds the addressed component")
            .bypass_change_detection()
            .scroll_position
            .y = 200.0 * scale;
        app.update();
        assert_eq!(
            app.world()
                .get::<Text>(hint)
                .expect("the fixture world holds the addressed component")
                .0,
            "More above · scroll this panel"
        );
        app.world_mut()
            .get_mut::<ComputedNode>(reading)
            .expect("the fixture world holds the addressed component")
            .bypass_change_detection()
            .content_size = Vec2::new(400.0, 100.0) * scale;
        app.update();
        assert_eq!(
            app.world()
                .get::<Text>(hint)
                .expect("the fixture world holds the addressed component")
                .0
                .len(),
            0
        );
    }
}

pub(crate) fn dossier_navigation_fixture() -> (App, Entity, String) {
    let (app, focus, draft) = organizer_navigation();
    (app, focus, format!("{draft:?}"))
}

pub(crate) fn draft_debug(app: &App) -> String {
    format!(
        "{:?}",
        app.world()
            .resource::<OrganizerClient>()
            .draft
            .as_ref()
            .expect("fixture draft")
    )
}

fn record_archive_request(
    event: On<OrganizerArchiveRequested>,
    mut requests: ResMut<ArchiveRequests>,
) {
    requests.0.push(event.target);
}

fn navigation_draft() -> OrganizerDraft {
    OrganizerDraft {
        meeting_full_time: BTreeSet::new(),
        meeting_back_to_work: BTreeSet::new(),
        meeting_members_give: None,
        aid_allocation: OrganizerAllocation::None,
        collection_allocation: OrganizerAllocation::None,
        workplace_id: 91,
        choice: OrganizerChoice::Reinforce,
        notes: NoteEditor::from_text("Keep this draft while reading evidence.".into())
            .expect("the authored input admits the derived value"),
        references: Vec::new(),
        selected_reference: None,
        meeting_struggle: BTreeSet::new(),
        meeting_support: BTreeSet::new(),
        meeting_train: None,
    }
}

fn navigation_view() -> OrganizerView {
    OrganizerView {
        cadre_jobs: vec![],
        doctrine: None,
        meeting: None,
        agitation: None,
        agitation_readiness: Vec::new(),
        state_nodes_used: Vec::new(),
        period: 0,
        actor_id: 90,
        authority_id: [1; 16],
        organization_label: "Fixture collective".into(),
        workplace_id: 91,
        workplace_label: "Fixture workplace".into(),
        workplace_partner_id: 92,
        workplace_partner_label: "Fixture workplace contacts".into(),
        neighborhood_partner_id: 93,
        neighborhood_partner_label: "Fixture neighborhood contacts".into(),
        available_hours: 16,
        inquiry_hours: 12,
        contact_hours: 8,
        public_workplace_contact: false,
        reports_maintenance: false,
        content_digest: [2; 32],
        resource_digest: [3; 32],
        standing: OrganizerStandingWork {
            partner_actor_id: 93,
            authorized: true,
            paused_reason: None,
        },
        agreements: Vec::new(),
        total_observation_count: 0,
        observations: Vec::new(),
        total_receipt_count: 0,
        receipts: Vec::new(),
        positions: Vec::new(),
        aid_partners: vec![],
        hearing: None,
        hearing_receipt: None,
        hearing_review: None,
        strike: None,
        aid_options: Vec::new(),
        other_strike_workplaces: Vec::new(),
        strike_spread: Vec::new(),
        strike_help: None,
        members_hours: None,
        strike_forecast: Vec::new(),
        county_workplaces: Vec::new(),
        county_landlords: Vec::new(),
        faction: None,
        county_lender: None,
        county_doors: None,
        landlords: Vec::new(),
        street: None,
        lender: None,
        without_homes: None,
        investigated_workplaces: Vec::new(),
        organizing_demands: Vec::new(),
        county_forecast: Vec::new(),
        won_contracts: Vec::new(),
        common_land: None,
        care: None,
        pay_cuts: None,
        prison_work: None,
    }
}

pub(super) fn organizer_navigation() -> (App, Entity, OrganizerDraft) {
    let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(927)));
    session.phase = SessionPhase::Ready;
    session.organizer_enabled = true;
    let draft = navigation_draft();
    let client = OrganizerClient {
        draft: Some(draft.clone()),
        view: Some(navigation_view()),
        ..default()
    };
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        crate::test_support::HeadlessVisibilityPlugin,
    ))
    .configure_sets(
        Update,
        (
            ObserverSet::Input,
            ObserverSet::Receive,
            ObserverSet::Install,
            ObserverSet::Paint,
        )
            .chain(),
    )
    .insert_resource(session)
    .insert_resource(client)
    .init_resource::<ObserverUiState>()
    .insert_resource(
        CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("the authored literal parses as the declared type"),
    )
    .insert_resource(Selection::of_county(Some(selection::support::county(
        "01001",
    ))))
    .init_resource::<InputFocus>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ObserverKeyboardClaim>()
    .init_resource::<ArchiveRequests>()
    .add_message::<ObserverCommand>()
    .add_message::<Navigate>()
    .add_systems(
        Update,
        crate::observer_ui::keyboard.before(ObserverSet::Input),
    )
    .add_observer(record_archive_request);
    ui::install(&mut app);
    app.init_resource::<ObserverFocusPolicy>()
        .add_plugins(crate::visit_history::VisitHistoryPlugin);
    crate::observer_ui::install_shell_focus_policy(&mut app);
    support::place_at(&mut app, NavigationSnapshot::in_game_at(Place::ORGANIZER));
    let focus = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(focus, FocusCause::Navigated);
    app.update();
    (app, focus, draft)
}

fn return_to_organizer(app: &mut App, focus: Entity, draft: &OrganizerDraft) {
    let archive_focus = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(archive_focus, FocusCause::Navigated);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    assert_eq!(
        support::position(app).workspace(),
        Some(Workspace::Organizer)
    );
    assert!(!support::position(app).shows_dossier());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(focus));
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.draft.as_ref(), Some(draft));
    assert!(
        client.outbox.is_none(),
        "inspecting evidence cannot submit the draft"
    );
}

fn reviewed_period_three() -> (App, OrganizerDraft) {
    let (mut app, _, draft) = organizer_navigation();
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.connected_fixture();
        session.ready(3, None);
        let context = session.context();
        assert!(session.installed(&context));
    }
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .period = 3;
    app.add_systems(Update, super::super::transport.before(ObserverSet::Paint));
    review_selected(&mut app);
    assert!(confirmation_enabled(&app));
    (app, draft)
}

fn review_selected(app: &mut App) {
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            let command = client
                .make_command(&session, client.choice())
                .expect("the fixture command builds");
            client.queue(&mut session, RequestKind::Preview, Some(command.clone()));
            let request = client
                .pending
                .as_ref()
                .expect("the fixture set the optional field before this read")
                .id;
            let _ = client.outbox.take();
            client
                .previewed(request, preview_for(&command), &mut session)
                .expect("the fixture call `previewed` succeeds for the authored inputs");
        });
}

pub(super) fn preview_for(command: &OrganizerCommand) -> OrganizerPreview {
    OrganizerPreview {
        review: None,
        allocation: command.allocation,
        choice: command.choice,
        current_period: command.expected_period,
        resolves_period: command.expected_period + 1,
        available_hours: 16,
        required_hours: 8,
        replaces_standing_work: true,
        refusal: None,
        observations: Vec::new(),
    }
}

fn confirmation_enabled(app: &App) -> bool {
    ui::enabled(
        OrganizerAction::Confirm,
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
}

pub(super) fn inspect_period(app: &mut App, period: u64) {
    let mut session = app.world_mut().resource_mut::<ObserverSession>();
    session.inspect_tick(period);
    let context = session.context();
    assert!(session.installed(&context));
}

pub(super) fn press_named(app: &mut App, label: &str) {
    if label == "Back" {
        let entity = {
            let world = app.world_mut();
            let mut buttons = world.query::<(Entity, &NavigationButton)>();
            buttons
                .iter(world)
                .find_map(|(entity, button)| {
                    if button.0 != NavigationAction::Back {
                        return None;
                    }
                    let mut cursor = Some(entity);
                    while let Some(current) = cursor {
                        if world
                            .get::<Node>(current)
                            .is_some_and(|node| node.display == Display::None)
                        {
                            return None;
                        }
                        cursor = world.get::<ChildOf>(current).map(ChildOf::parent);
                    }
                    Some(entity)
                })
                .expect("visible native Back control")
        };
        app.world_mut().trigger(crate::ui::primary_click(entity));
        app.update();
        assert!(
            app.world().get_entity(entity).is_ok(),
            "native Back survives the panel closure"
        );
        app.update();
        return;
    }
    let position = crate::navigation::support::position(app);
    let world = app.world_mut();
    let action = world
        .query::<(Entity, &ActionButton)>()
        .iter(world)
        .find_map(|(entity, action)| says(world, entity, label).then_some(action.0))
        .unwrap_or_else(|| panic!("native button missing: {label}"));
    if matches!(action, OrganizerAction::Choose(_))
        && !ui::visible(
            action,
            world.resource::<OrganizerClient>(),
            world.resource::<ObserverSession>(),
            position,
            support::workspace_in(world),
        )
        && support::inspector_in(world) == OrganizerInspector::Closed
        && world.resource::<ObserverSession>().viewed_tick
            == world.resource::<ObserverSession>().durable_tick
    {
        world.write_message(OrganizerAction::Inspect(OrganizerInspector::Practices));
        app.update();
    }
    let _ = app.world_mut().write_message(action);
    app.update();
}

pub(super) fn painted_text(app: &mut App, inspector: bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(part, text)| {
            ((inspector && matches!(part, TextPart::InspectorBody))
                || (!inspector && matches!(part, TextPart::Review)))
            .then(|| text.0.clone())
        })
        .expect("the fixture yields the searched value")
}

fn reference_fixture() -> (App, OrganizerDraft) {
    use babylon_persistence::runtime_session::{OrganizerObservation, OrganizerReport};
    let (mut app, _, draft) = organizer_navigation();
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.connected_fixture();
        session.ready(3, None);
        let context = session.context();
        assert!(session.installed(&context));
    }
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.campaign = Some(Uuid::from_u128(927));
        client.draft_writable = true;
        let view = client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        view.period = 3;
        for period in [2, 3] {
            view.observations.push(OrganizerObservation {
                observation_id: [u8::try_from(period)
                    .expect("the fixture value fits the target range");
                    32],
                actor_id: view.actor_id,
                subject_id: view.workplace_id,
                source_actor_id: view.workplace_partner_id,
                observed_period: period - 1,
                acquired_period: period,
                receipt_id: Some([7; 32]),
                report: OrganizerReport::Work {
                    performed_labor_hours: 12,
                    output_kg: 777,
                    previous_labor_hours: None,
                    previous_output_kg: None,
                },
            });
        }
    }
    press_named(&mut app, "Reports we have");
    (app, draft)
}

fn panel_has_visible_text(app: &mut App, inspector: bool, expected: &str) -> bool {
    let world = app.world_mut();
    world
        .query::<(Entity, &Text)>()
        .iter(world)
        .any(|(entity, text)| {
            if !text.0.contains(expected) {
                return false;
            }
            let mut ancestor = Some(entity);
            while let Some(entity) = ancestor {
                if world
                    .get::<Node>(entity)
                    .is_some_and(|node| node.display == Display::None)
                {
                    return false;
                }
                if (inspector && world.get::<OrganizerInspectorRoot>(entity).is_some())
                    || (!inspector && world.get::<OrganizerRoot>(entity).is_some())
                {
                    return true;
                }
                ancestor = world.get::<ChildOf>(entity).map(ChildOf::parent);
            }
            false
        })
}

#[test]
fn unwritable_draft_status_survives_selection_and_inspection() {
    let (mut app, _) = reference_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .draft_writable = false;
    press_named(&mut app, "Back");
    press_named(&mut app, REINFORCE_HEADING);
    assert!(panel_has_visible_text(
        &mut app,
        false,
        "cannot be saved now"
    ));
    press_named(&mut app, "Our routine");
    assert!(panel_has_visible_text(
        &mut app,
        true,
        "cannot be saved now"
    ));
    assert!(!app.world().resource::<OrganizerClient>().draft_writable);
}

#[test]
fn personal_notes_show_save_recovery_without_erasing_command_errors() {
    let (mut app, _, draft) = organizer_navigation();
    press_named(&mut app, "Personal notes");
    let failure = "Cannot save the personal draft; notes remain in this window.";
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.draft_dirty = true;
        client.draft_writable = true;
        client.draft_saved(Err(failure.into()));
    }
    app.update();
    assert!(
        panel_has_visible_text(&mut app, true, failure),
        "the Notes view must expose save failures, not a hidden sibling or covered decision footer"
    );
    let client = app.world().resource::<OrganizerClient>();
    assert!(client.draft_dirty);
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert!(client.outbox.is_none());

    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .draft_saved(Ok(()));
    app.update();
    assert!(
        !panel_has_visible_text(&mut app, true, failure),
        "a successful retry must remove the old save failure"
    );
    assert!(panel_has_visible_text(&mut app, true, "Your plan is saved"));

    let command_error = "Another game was opened. Look over the plan again.";
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.draft_dirty = true;
        client.draft_saved(Err(failure.into()));
        client.message = command_error.into();
        client.draft_saved(Ok(()));
    }
    app.update();
    assert!(
        panel_has_visible_text(&mut app, true, command_error),
        "saving notes cannot dismiss an unrelated command error"
    );
    let client = app.world().resource::<OrganizerClient>();
    assert!(!client.draft_dirty);
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert!(client.outbox.is_none());
}

#[test]
fn personal_notes_open_separately_without_replacing_the_decision_or_submitting_it() {
    let (mut app, focus, draft) = organizer_navigation();
    let notes = app
        .world_mut()
        .query_filtered::<Entity, With<NotesField>>()
        .single(app.world())
        .expect("the fixture holds exactly one matching row");
    app.update();
    assert!(
        !app.world()
            .get::<ObserverFocusTarget>(notes)
            .expect("the fixture world holds the addressed component")
            .available,
        "notes must not capture decision-screen typing before they are opened"
    );
    press_named(&mut app, "Personal notes");
    app.update();
    assert!(
        app.world()
            .get::<ObserverFocusTarget>(notes)
            .expect("the fixture world holds the addressed component")
            .available
    );
    assert_eq!(
        app.world().resource::<OrganizerClient>().draft.as_ref(),
        Some(&draft)
    );
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    press_named(&mut app, "Back");
    app.update();
    assert!(
        !app.world()
            .get::<ObserverFocusTarget>(notes)
            .expect("the fixture world holds the addressed component")
            .available
    );
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(focus));
    assert_eq!(
        app.world().resource::<OrganizerClient>().draft.as_ref(),
        Some(&draft)
    );
}

#[test]
fn escape_closes_only_inspector_before_shell_shortcuts() {
    use bevy::ecs::system::RunSystemOnce;

    let (mut app, focus, draft) = organizer_navigation();
    press_named(&mut app, "Personal notes");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    // Exercise a shell consumer that runs after the inspector closes in this frame.
    app.world_mut()
        .run_system_once(crate::observer_ui::keyboard)
        .expect("the Bevy system completes one run");
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed
    );
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert!(client.outbox.is_none());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(focus));
    assert!(
        app.world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty(),
        "the Escape that closes Notes cannot also open the campaign menu"
    );
}

#[test]
fn decision_footer_advances_through_the_existing_transport_and_refuses_held_history() {
    let (mut app, _) = reviewed_period_three();
    press_named(&mut app, "Advance one period");
    let commands: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<ObserverCommand>>()
        .drain()
        .collect();
    assert_eq!(commands, [ObserverCommand::Step]);
    assert!(
        app.world().resource::<OrganizerClient>().outbox.is_none(),
        "Advance cannot submit the selected draft as a ruling"
    );
    inspect_period(&mut app, 2);
    press_named(&mut app, "Advance one period");
    assert!(app
        .world()
        .resource::<Messages<ObserverCommand>>()
        .is_empty());
    assert!(app
        .world()
        .resource::<OrganizerClient>()
        .message
        .contains("Return Live"));
}

#[test]
fn draft_reference_controls_preserve_selection_history_and_nonexecuting_notes() {
    let (mut app, before) = reference_fixture();
    press_named(&mut app, "Keep it in my notes");
    let saved = app
        .world()
        .resource::<OrganizerClient>()
        .draft
        .clone()
        .expect("the fixture value clones");
    assert_ne!(saved, before);
    assert_eq!(saved.choice, before.choice);
    assert_eq!(saved.notes, before.notes);
    assert!(painted_text(&mut app, true).contains("\nIt's in your notes."));
    assert!(app
        .world()
        .resource::<OrganizerClient>()
        .message
        .contains("reference added"));
    let world = app.world_mut();
    assert!(world
        .query::<&Text>()
        .iter(world)
        .any(|text| text.0.contains("Saving your plan")));
    press_named(&mut app, "Back");
    inspect_period(&mut app, 2);
    press_named(&mut app, "Personal notes");
    press_named(&mut app, "Open saved references");
    let held = painted_text(&mut app, true);
    assert!(held.contains("You can't read this saved report from the period you're looking at"));
    assert!(!held.contains("777 kg"));
    assert_eq!(
        app.world().resource::<OrganizerClient>().draft.as_ref(),
        Some(&saved)
    );
    inspect_period(&mut app, 3);
    app.update();
    assert!(painted_text(&mut app, true).contains("777 kg"));
    press_named(&mut app, "Take it out of my notes");
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.draft.as_ref(), Some(&before));
    assert!(client.pending.is_none());
    assert!(client.outbox.is_none());
    assert!(client.commitment.is_none());
}

#[test]
fn evicted_draft_reference_stays_saved_and_routes_to_earned_archive() {
    let (mut app, _) = reference_fixture();
    press_named(&mut app, "Keep it in my notes");
    press_named(&mut app, "Back");
    let retained = app.world().resource::<OrganizerClient>().draft.clone();
    let period = app.world().resource::<ObserverSession>().viewed_tick;
    let subject = Some(OrganizerSubject::NeighborhoodGroup(93));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .selected_subject = subject;
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        view.total_observation_count = 325;
        view.observations.pop();
    }
    press_named(&mut app, "Personal notes");
    press_named(&mut app, "Open saved references");
    assert!(painted_text(&mut app, true).contains("Pick another, or open the Archive"));
    assert!(!painted_text(&mut app, true).contains("777 kg"));
    assert_eq!(app.world().resource::<OrganizerClient>().draft, retained);
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    press_named(&mut app, "Report Archive");
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Browse]
    );
    assert!(support::position(&app).shows_dossier());
    assert_eq!(app.world().resource::<OrganizerClient>().draft, retained);
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    app.world_mut().write_message(OrganizerAction::Open);
    app.update();
    assert_eq!(
        app.world().resource::<ObserverSession>().viewed_tick,
        period
    );
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.selected_subject, subject);
    assert_eq!(client.draft, retained);
}

#[test]
fn draft_references_cannot_reopen_hidden_foreign_or_missing_observations() {
    for fault in 0..4 {
        let (mut app, _) = reference_fixture();
        press_named(&mut app, "Keep it in my notes");
        press_named(&mut app, "Back");
        {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            let observations = &mut client
                .view
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .observations;
            let selected = observations
                .last_mut()
                .expect("the fixture sequence is non-empty");
            match fault {
                0 => selected.acquired_period = 4,
                1 => selected.actor_id = 999,
                2 => selected.subject_id = 999,
                _ => {
                    observations.pop();
                }
            }
        }
        press_named(&mut app, "Personal notes");
        press_named(&mut app, "Open saved references");
        let text = painted_text(&mut app, true);
        assert!(text.contains("You can't read this saved report from the period you're looking at"));
        assert!(!text.contains("777 kg"));
        let retained = app.world().resource::<OrganizerClient>().draft.clone();
        press_named(&mut app, "Keep it in my notes");
        assert_eq!(app.world().resource::<OrganizerClient>().draft, retained);
        assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
        press_named(&mut app, "Take it out of my notes");
    }
}

#[test]
fn resolving_ruling_has_distinct_native_wording_without_credited_outcome() {
    let (mut app, _) = reviewed_period_three();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.commitment = Some(super::super::OrganizerCommitment {
            command: client
                .reviewed_command
                .clone()
                .expect("the fixture value clones"),
            resolves_period: 4,
            commitment_id: [4; 32],
        });
    }
    app.update();
    assert!(painted_text(&mut app, false).contains("SET FOR PERIOD"));
    app.world_mut().resource_mut::<ObserverSession>().phase = SessionPhase::Advancing;
    app.update();
    let text = painted_text(&mut app, false);
    assert!(text.contains("PLAYING OUT · period 4"));
    assert!(!text.contains("Advance to receive"));
    assert!(text.contains("We learn what came of it"));
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .view
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .receipts
            .len(),
        0
    );
}

#[test]
fn resolving_ruling_without_commitment_respects_paused_routine() {
    let (mut app, _) = reviewed_period_three();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.commitment = None;
        let standing = &mut client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .standing;
        standing.authorized = false;
        standing.paused_reason = Some(OrganizerPauseReason::Explicit);
    }
    app.world_mut().resource_mut::<ObserverSession>().phase = SessionPhase::Advancing;
    app.update();
    let text = painted_text(&mut app, false);
    assert!(text.contains("PLAYING OUT · period 4"));
    assert!(text.contains("We have no routine this period."));
    assert!(!text.contains("The authorized standing practice is being resolved."));
    assert!(app
        .world()
        .resource::<OrganizerClient>()
        .commitment
        .is_none());
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .view
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .receipts
            .len(),
        0
    );
}

#[test]
fn history_roundtrip_requires_new_review_and_preserves_draft_and_accepted_status() {
    let (mut app, draft) = reviewed_period_three();
    inspect_period(&mut app, 2);
    assert!(!confirmation_enabled(&app));
    inspect_period(&mut app, 3);
    assert!(app
        .world()
        .resource::<OrganizerClient>()
        .available(app.world().resource::<ObserverSession>()));
    assert!(
        !confirmation_enabled(&app),
        "returning live requires a fresh review"
    );
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert!(client.preview.is_none());
    assert!(client.reviewed_command.is_none());

    review_selected(&mut app);
    assert!(confirmation_enabled(&app));
    let accepted = app
        .world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            let command = client
                .reviewed_command
                .clone()
                .expect("the fixture value clones");
            client.queue(&mut session, RequestKind::Submit, Some(command.clone()));
            let request = client
                .pending
                .as_ref()
                .expect("the fixture set the optional field before this read")
                .id;
            let _ = client.outbox.take();
            let accepted = super::super::OrganizerCommitment {
                command,
                resolves_period: 4,
                commitment_id: [4; 32],
            };
            client
                .accepted(request, accepted.clone(), &mut session)
                .expect("the fixture call `accepted` succeeds for the authored inputs");
            accepted
        });
    inspect_period(&mut app, 2);
    app.update();
    inspect_period(&mut app, 3);
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert_eq!(client.commitment, Some(accepted));
    assert!(presentation::review(client, false, false, false).contains("SET FOR PERIOD 4"));
    assert!(client.pending.is_none());
    assert!(client.outbox.is_none());
    assert!(!confirmation_enabled(&app));
}

#[test]
fn preview_reply_from_before_history_cannot_restore_confirmation() {
    let (mut app, draft) = reviewed_period_three();
    app.world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            let mut session = world.resource_mut::<ObserverSession>();
            let command = client
                .make_command(&session, client.choice())
                .expect("the fixture command builds");
            client.queue(&mut session, RequestKind::Preview, Some(command.clone()));
            let request = client
                .pending
                .as_ref()
                .expect("the fixture set the optional field before this read")
                .id;
            let _ = client.outbox.take();
            session.inspect_tick(2);
            let context = session.context();
            assert!(session.installed(&context));
            session.return_live();
            let context = session.context();
            assert!(session.installed(&context));
            client
                .previewed(request, preview_for(&command), &mut session)
                .expect("the fixture call `previewed` succeeds for the authored inputs");
        });
    assert!(!confirmation_enabled(&app));
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert!(client.preview.is_none());
    assert!(client.pending.is_none());
    assert!(!app
        .world()
        .resource::<ObserverSession>()
        .organizer_control_pending());
}

#[test]
fn organizer_archive_shortcut_opens_workplace_and_returns_to_unchanged_draft() {
    let (mut app, focus, draft) = organizer_navigation();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyI);
    app.update();
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Map),
        "the Archive must become the visible primary surface"
    );
    assert!(support::position(&app).shows_dossier());
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Workplace],
        "the shortcut must request the lawful workplace dossier"
    );
    assert_eq!(
        app.world().resource::<Selection>().county(),
        Some(read::wayne())
    );
    assert!(
        app.world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty(),
        "the organizer shortcut cannot also toggle the generic Archive"
    );
    assert_eq!(
        app.world().resource::<OrganizerClient>().return_focus,
        Some(focus)
    );
    return_to_organizer(&mut app, focus, &draft);
}

#[test]
fn pending_advance_paints_request_and_keeps_committed_navigation_and_notes_live() {
    use babylon_persistence::runtime_session::RuntimeSessionRequest;
    use std::time::Duration;

    let (mut app, window, notes, draft) = focused_organizer(true);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    let (requests, replies) = crate::observer_io::tests::install_pending_command_fixture(&mut app);
    let (status, reading, measures) =
        crate::observer_ui::tests::install_pending_paint_fixture(&mut app);
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(read::wayne()));
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .foundation_digest = Some("foundation".into());
    {
        let mut state = app.world_mut().resource_mut::<ObserverSession>();
        state.ready(3, Some("3".repeat(64)));
        let installed_context = state.context();
        assert!(state.installed(&installed_context));
    }
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .period = 3;
    let mut committed = crate::observer_io::tests::snapshot_with_event(
        app.world().resource::<ObserverSession>(),
        "freight arrival",
        3,
    );
    committed.production = Some(crate::production_freight::tests::fixture());
    app.world_mut().resource_mut::<ObserverFrame>().0 = Some(committed.clone());
    app.update();
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut().write_message(ObserverCommand::Step);
    app.update();
    let request = requests
        .try_recv()
        .expect("the producer sends before this receive");
    assert!(matches!(
        request,
        RuntimeSessionRequest::Advance { request_id: 1, .. }
    ));
    assert_eq!(
        app.world()
            .get::<Text>(status)
            .expect("the fixture world holds the addressed component")
            .0,
        "Period 4 begins · 0s elapsed · This view still shows period 3"
    );
    assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 3);
    assert_pending_frame(&app, &context, &committed);

    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(7)));
    app.update();
    assert_eq!(
        app.world()
            .get::<Text>(status)
            .expect("the fixture world holds the addressed component")
            .0,
        "Period 4 begins · 7s elapsed · This view still shows period 3"
    );
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    exercise_actual_advance_progress(&mut app, &replies, status, &context, &committed);
    typing_key(&mut app, window, KeyCode::KeyX, "x");
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(notes));
    assert_ne!(
        app.world()
            .resource::<OrganizerClient>()
            .draft
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .notes
            .text,
        draft.notes.text
    );
    assert!(panel_has_visible_text(&mut app, true, "Personal notes"));
    exercise_pending_committed_panels(&mut app, reading, measures);
    assert_pending_frame(&app, &context, &committed);
    assert!(app.world().resource::<ObserverSession>().advance_pending());
    assert!(app.world().resource::<OrganizerClient>().outbox.is_none());
    assert!(
        requests.try_recv().is_err(),
        "local reads and note edits cannot submit another period or organizer action"
    );
}

fn exercise_actual_advance_progress(
    app: &mut App,
    replies: &Sender<Result<RuntimeSessionResponse, String>>,
    status: Entity,
    context: &ObservationContext,
    committed: &ObserverEconomySnapshot,
) {
    let scope = app
        .world()
        .resource::<ObserverSession>()
        .runtime_scope()
        .expect("the fixture runtime scope exists")
        .clone();
    for (index, (stage, caption)) in [
        ("preparing_commitments", "Everyone sets their plans"),
        ("resolving_economy", "The economy moves"),
        ("preparing_storage", "Writing the period down"),
        ("saving_period", "Saving the period"),
    ]
    .into_iter()
    .enumerate()
    {
        // Literal wire evidence is independent of the future enum/API.
        let response = serde_json::from_value(serde_json::json!({
            "type": "advance_progress", "request_id": 1, "scope": scope,
            "resolve_tick": 4, "stage": stage
        }))
        .expect("current protocol must admit real advance phase messages");
        replies
            .send(Ok(response))
            .expect("the receiver stays alive for the send");
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs(1),
        ));
        app.update();
        assert_eq!(
            app.world()
                .get::<Text>(status)
                .expect("the fixture world holds the addressed component")
                .0,
            format!(
                "Period 4 · {caption} · {}s elapsed · This view still shows period 3",
                index + 8
            )
        );
        assert_pending_frame(app, context, committed);
    }
    app.insert_resource(TimeUpdateStrategy::ManualDuration(
        std::time::Duration::ZERO,
    ));
}

fn assert_pending_frame(
    app: &App,
    context: &ObservationContext,
    committed: &ObserverEconomySnapshot,
) {
    let state = app.world().resource::<ObserverSession>();
    assert_eq!(&state.context(), context);
    assert_eq!(state.durable_tick, 3);
    assert_eq!(
        state.content_hash.as_deref(),
        Some("3".repeat(64)).as_deref()
    );
    assert_eq!(
        app.world().resource::<ObserverFrame>().for_session(state),
        Some(committed)
    );
}

fn exercise_pending_committed_panels(app: &mut App, reading: Entity, measures: Entity) {
    use crate::observer_ui::{NetworkSector, RoadLayer};
    use crate::trade_family::TradeFamily;
    for inspector in [
        OrganizerInspector::Relationships,
        OrganizerInspector::Receipts,
    ] {
        // Inspector navigation starts from the actual modal close control.
        // Notes and the preceding inspector intentionally hide menu actions.
        app.world_mut()
            .write_message(OrganizerAction::CloseInspector);
        app.update();
        assert_eq!(
            support::position(app).inspector(),
            OrganizerInspector::Closed
        );
        app.world_mut()
            .write_message(OrganizerAction::Inspect(inspector));
        app.update();
        assert_eq!(support::position(app).inspector(), inspector);
        let expected = if inspector == OrganizerInspector::Relationships {
            "WHO WE HAVE AN AGREEMENT WITH"
        } else {
            "WHAT WE'VE DONE"
        };
        assert!(panel_has_visible_text(app, true, expected));
    }
    app.world_mut()
        .write_message(OrganizerAction::ArchiveWorkplace);
    app.update();
    assert_eq!(support::position(app).workspace(), Some(Workspace::Map));
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Workplace]
    );
    assert_eq!(
        app.world()
            .get::<Text>(reading)
            .expect("the fixture world holds the addressed component")
            .0,
        "Choose a cohort to follow its commodities, freight and workers in Circuit."
    );
    for command in [
        ObserverCommand::EconomicDetails,
        ObserverCommand::Relationships,
        ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork),
        ObserverCommand::NetworkSector(NetworkSector::Family(TradeFamily::Factories)),
    ] {
        app.world_mut().write_message(command);
        app.update();
        assert!(app
            .world()
            .resource::<crate::observer_ui::ObserverFeedback>()
            .message
            .is_none());
    }
    assert_eq!(
        app.world()
            .get::<Text>(measures)
            .expect("the fixture world holds the addressed component")
            .0,
        "Choose an economic lens to inspect exact county readings."
    );
}

pub(crate) fn focused_notes_navigation() -> (App, Entity, Entity) {
    let (app, window, focus, _) = focused_organizer(true);
    (app, window, focus)
}

fn focused_organizer(notes: bool) -> (App, Entity, Entity, OrganizerDraft) {
    use crate::observer_focus::ObserverFocusPlugin;
    use bevy::input::InputPlugin;
    use bevy::window::PrimaryWindow;

    let (mut app, _, draft) = organizer_navigation();
    app.add_plugins((InputPlugin, ObserverFocusPlugin));
    // Use the shell's actual campaign and modal admission, including Notes.
    crate::observer_ui::install_shell_focus_policy(&mut app);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    if notes {
        app.world_mut()
            .write_message(OrganizerAction::Inspect(OrganizerInspector::Notes));
        app.update();
        // The next PreUpdate admits the new modal and chooses its initial
        // focus before a later pointer/Tab gesture enters the notes field.
        app.update();
    }
    let focus = if notes {
        app.world_mut()
            .query_filtered::<Entity, With<NotesField>>()
            .single(app.world())
            .expect("the fixture holds exactly one matching row")
    } else {
        app.world_mut()
            .query_filtered::<(Entity, &ActionButton), With<ComparisonCard>>()
            .iter(app.world())
            .find_map(|(entity, button)| {
                matches!(
                    button.0,
                    OrganizerAction::Choose(OrganizerChoice::Reinforce)
                )
                .then_some(entity)
            })
            .expect("the fixture yields the searched value")
    };
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(focus, FocusCause::Navigated);
    app.update();
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(focus));
    assert!(app
        .world()
        .resource::<ObserverKeyboardClaim>()
        .blocks_world_shortcuts());
    (app, window, focus, draft)
}

fn typing_key(app: &mut App, window: Entity, key_code: KeyCode, text: &str) {
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key: Key::Character(text.into()),
        state: ButtonState::Pressed,
        text: Some(text.into()),
        repeat: false,
        window,
    });
    app.update();
}

#[test]
fn the_reports_open_over_a_card_in_focus_and_give_it_back_its_focus() {
    let (mut app, _, focus, draft) = focused_organizer(false);
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Evidence));
    app.update();
    assert!(!app.world().resource::<ObserverSession>().playing);
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Evidence
    );
    assert_eq!(client.return_focus, Some(focus));
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert!(
        client
            .view
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .observations
            .is_empty(),
        "opening the inspector cannot fabricate earned evidence"
    );
    assert!(
        client.outbox.is_none(),
        "navigation cannot request hidden material state"
    );
    app.world_mut()
        .write_message(OrganizerAction::CloseInspector);
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed
    );
    assert_eq!(client.draft.as_ref(), Some(&draft));
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(focus));
}

#[test]
fn focused_organizer_archive_shortcut_keeps_selection_and_return_focus() {
    let (mut app, window, focus, draft) = focused_organizer(false);
    typing_key(&mut app, window, KeyCode::KeyI, "i");
    assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
    assert!(support::position(&app).shows_dossier());
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Workplace]
    );
    assert_eq!(
        app.world().resource::<OrganizerClient>().return_focus,
        Some(focus)
    );
    assert!(app
        .world()
        .resource::<Messages<ObserverCommand>>()
        .is_empty());
    return_to_organizer(&mut app, focus, &draft);
}

#[test]
fn dated_report_navigation_keeps_its_observed_and_acquired_period_and_rejects_old_generation() {
    let (mut app, draft) = admitted_scene_fixture();
    let subject = OrganizerSubject::NeighborhoodGroup(93);
    app.world_mut()
        .write_message(OrganizerAction::SelectSubject(subject));
    app.update();
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    let (button, original) = {
        let world = app.world_mut();
        world
            .query::<(Entity, &ActionButton)>()
            .iter(world)
            .find_map(|(entity, button)| match button.0 {
                OrganizerAction::Follow(link)
                    if link.destination
                        == Destination::Detail(DispatchDestination::Report([3; 32])) =>
                {
                    Some((entity, link))
                }
                _ => None,
            })
            .expect("dated report in the actual period dispatch")
    };
    let dispatch = {
        let world = app.world_mut();
        world
            .query::<(&TextPart, &Text)>()
            .iter(world)
            .find_map(|(part, text)| matches!(part, TextPart::Aftermath).then(|| text.0.clone()))
            .expect("period dispatch")
    };
    assert!(
        dispatch.contains("2 labor-hours of work made 777 kg. (Period 2)"),
        "{dispatch}"
    );
    assert!(!dispatch.contains("(Period 1)"), "{dispatch}");
    *app.world_mut()
        .get_mut::<Interaction>(button)
        .expect("dispatch target") = Interaction::Pressed;
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Evidence
    );
    assert!(!app.world().resource::<ObserverSession>().playing);
    assert_eq!(client.selected_evidence_id(3), Some([3; 32]));
    assert_eq!(client.draft, draft);
    press_named(&mut app, "Back");
    assert_eq!(
        app.world().resource::<OrganizerClient>().selected_subject,
        Some(subject)
    );
    inspect_period(&mut app, 2);
    app.update();
    inspect_period(&mut app, 3);
    app.update();
    app.world_mut()
        .write_message(OrganizerAction::Follow(original));
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed
    );
    assert_eq!(client.draft, draft);
    assert!(client.outbox.is_none());
    assert!(
        app.world().resource::<ObserverSession>().playing,
        "stale links cannot pause"
    );
}

#[test]
fn native_review_opens_the_authenticated_terms_before_confirm_can_submit() {
    let (mut app, _) = admitted_scene_fixture();
    let control = |app: &mut App, action: OrganizerAction| {
        let world = app.world_mut();
        world
            .query::<(Entity, &ActionButton)>()
            .iter(world)
            .find_map(|(entity, button)| (button.0 == action).then_some(entity))
            .expect("native action")
    };
    app.world_mut().resource_mut::<ObserverSession>().playing = true;
    let review = control(&mut app, OrganizerAction::Review);
    let confirm = control(&mut app, OrganizerAction::Confirm);
    *app.world_mut()
        .get_mut::<Interaction>(review)
        .expect("Review button") = Interaction::Pressed;
    app.update();
    let command = app
        .world_mut()
        .resource_scope(|world, mut client: Mut<OrganizerClient>| {
            assert_eq!(support::inspector_in(world), OrganizerInspector::Review);
            let Some(RuntimeSessionRequest::PreviewOrganizer {
                request_id,
                command,
                ..
            }) = client.outbox.take()
            else {
                panic!("review produced preview request");
            };
            let mut session = world.resource_mut::<ObserverSession>();
            assert!(!ui::enabled(OrganizerAction::Confirm, &client, &session));
            client
                .previewed(request_id, preview_for(&command), &mut session)
                .expect("matching authenticated preview");
            assert!(
                !session.playing,
                "Review keeps the authenticated terms readable"
            );
            command
        });
    app.update();
    assert!(panel_has_visible_text(
        &mut app,
        true,
        "Cost: 8 of our 16 promised organizer-hours"
    ));
    *app.world_mut()
        .get_mut::<Interaction>(confirm)
        .expect("Confirm button") = Interaction::Pressed;
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    assert!(
        matches!(&client.outbox, Some(RuntimeSessionRequest::SubmitOrganizer { command: submitted, .. }) if *submitted == command)
    );
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed
    );
    assert!(!app.world().resource::<ObserverSession>().advance_pending());
}

/// Everything we can do lists the boards first, and each opens from there as it does from the dispatch.
#[test]
fn a_board_opens_from_all_practices() {
    let (mut app, _) = admitted_scene_fixture();
    for board in [
        OrganizerInspector::Doctrine,
        OrganizerInspector::CountyLedger,
    ] {
        app.world_mut()
            .write_message(OrganizerAction::Inspect(OrganizerInspector::Practices));
        app.update();
        assert_eq!(
            support::position(&app).inspector(),
            OrganizerInspector::Practices
        );
        app.world_mut()
            .write_message(OrganizerAction::Inspect(board));
        app.update();
        assert_eq!(support::position(&app).inspector(), board);
        app.world_mut()
            .write_message(OrganizerAction::CloseInspector);
        app.update();
    }
}

/// In the national game nobody may answer the question (its partners report work alone), and the card took the
/// hours for nothing.
#[test]
fn a_question_that_nobody_may_answer_is_not_on_the_list() {
    let maintenance = OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived);
    let (mut app, _) = admitted_scene_fixture();
    press_named(&mut app, "Everything we can do");
    for answered in [true, false] {
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("the fixture opens a scene")
            .reports_maintenance = answered;
        app.update();
        let world = app.world_mut();
        let cards: Vec<_> = world
            .query::<(Entity, &ActionButton)>()
            .iter(world)
            .filter_map(|(entity, button)| match button.0 {
                OrganizerAction::Choose(choice) => Some((entity, choice)),
                _ => None,
            })
            .collect();
        let shown: Vec<_> = cards
            .into_iter()
            .filter_map(|(entity, choice)| {
                let drawn = world.get::<Node>(entity).map(|node| node.display);
                (listed(world, entity) && drawn == Some(Display::Flex)).then_some(choice)
            })
            .collect();
        let expected: Vec<_> = workspace::ALL_PRACTICES
            .into_iter()
            .filter(|choice| answered || *choice != maintenance)
            .collect();
        assert_eq!(shown, expected, "answered: {answered}");
    }
}

#[test]
fn all_practices_exposes_nine_choices_without_selecting_or_reviewing_one() {
    let (mut app, draft) = admitted_scene_fixture();
    let inquiry = OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost);
    app.world_mut()
        .write_message(OrganizerAction::Choose(inquiry));
    app.update();
    assert_eq!(app.world().resource::<OrganizerClient>().draft, draft);
    press_named(&mut app, "Everything we can do");
    let world = app.world_mut();
    assert_eq!(support::inspector_in(world), OrganizerInspector::Practices);
    let mut shown = Vec::new();
    for (entity, button) in world.query::<(Entity, &ActionButton)>().iter(world) {
        if let OrganizerAction::Choose(choice) = button.0 {
            if listed(world, entity) {
                shown.push(choice);
            }
        }
    }
    assert_eq!(shown, workspace::ALL_PRACTICES);
    assert!(world.resource::<OrganizerClient>().outbox.is_none());
    for label in ["Organize local aid", "Organize remote solidarity"] {
        press_named(&mut app, label);
        let client = app.world().resource::<OrganizerClient>();
        assert_eq!(
            support::position(&app).inspector(),
            OrganizerInspector::Practices,
            "missing material terms keep {label} unavailable"
        );
        assert_eq!(
            client.draft, draft,
            "{label} cannot select an unauthenticated draft"
        );
        assert!(
            client.outbox.is_none(),
            "{label} cannot queue an engine request"
        );
    }
    press_named(&mut app, "Ask about work and output");
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.choice(), inquiry);
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Closed,
        "selection returns to the decision and its amount controls"
    );
    assert!(client.outbox.is_none());
}

#[test]
fn disclosed_visit_is_period_filtered_and_uses_existing_archive_navigation() {
    let (mut app, focus, draft) = organizer_navigation();
    {
        let client = app.world().resource::<OrganizerClient>();
        assert_eq!(
            presentation::encounter_history(client, client.view.as_ref().expect("fixture view"), 3),
            ""
        );
    }
    let (mut client, session, request, snapshot) = crate::organizer::tests::status_fixture();
    client.draft = Some(draft.clone());
    app.insert_resource(client).insert_resource(session);
    let replies = crate::observer_io::tests::install_status_receiver(&mut app);
    let RuntimeSessionRequest::OrganizerStatus {
        scope, request_id, ..
    } = request
    else {
        panic!("expected status request");
    };
    replies
        .send(Ok(RuntimeSessionResponse::OrganizerStatus {
            scope,
            request_id,
            snapshot: Box::new(snapshot),
        }))
        .expect("response receiver remains open");
    app.update();
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .city_pd_encounters
            .len(),
        1
    );
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.inspect_tick(1);
        let context = session.context();
        assert!(session.installed(&context));
    }
    app.update();
    let aftermath = |app: &mut App| {
        let world = app.world_mut();
        world
            .query::<(&TextPart, &Text)>()
            .iter(world)
            .find_map(|(part, text)| matches!(part, TextPart::Aftermath).then(|| text.0.clone()))
            .expect("aftermath exists")
    };
    assert!(!aftermath(&mut app).contains("CITY PD VISIT"));
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.return_live();
        let context = session.context();
        assert!(session.installed(&context));
    }
    app.update();
    let text = aftermath(&mut app);
    assert!(
        !text.contains("CITY PD VISIT"),
        "old encounter in the current dispatch: {text}"
    );
    press_named(&mut app, "What we've done");
    let history = painted_text(&mut app, true);
    assert!(history.contains("CITY PD VISIT · PERIOD 2"), "{history}");
    assert!(history.contains("Cited workplace Archive"), "{history}");
    press_named(&mut app, "Cited workplace Archive");
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Workplace]
    );
    return_to_organizer(&mut app, focus, &draft);
}

#[test]
fn organizer_notes_keep_circuit_and_archive_letters_as_text() {
    let (mut app, window, _, draft) = focused_organizer(true);
    typing_key(&mut app, window, KeyCode::KeyP, "p");
    typing_key(&mut app, window, KeyCode::KeyI, "i");
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Notes
    );
    assert_eq!(
        support::position(&app).workspace(),
        Some(Workspace::Organizer)
    );
    assert_eq!(app.world().resource::<ArchiveRequests>().0.len(), 0);
    assert!(!support::position(&app).shows_dossier());
    let edited = client
        .draft
        .as_ref()
        .expect("the fixture set the optional field before this read");
    assert_eq!(edited.notes.text, format!("{}pi", draft.notes.text));
    assert_eq!(edited.workplace_id, draft.workplace_id);
    assert_eq!(edited.choice, draft.choice);
    assert!(client.outbox.is_none());
}

#[test]
fn inspector_archive_retains_the_focus_saved_before_inspection() {
    let (mut app, focus, draft) = organizer_navigation();
    app.world_mut()
        .write_message(OrganizerAction::Inspect(OrganizerInspector::Evidence));
    app.update();
    let inspector_focus = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(inspector_focus, FocusCause::Navigated);
    app.world_mut()
        .write_message(OrganizerAction::ArchiveWorkplace);
    app.update();
    assert_eq!(
        app.world().resource::<ArchiveRequests>().0,
        [OrganizerArchiveTarget::Workplace]
    );
    assert_eq!(
        app.world().resource::<OrganizerClient>().return_focus,
        Some(focus)
    );
    return_to_organizer(&mut app, focus, &draft);
}
include!("aid_review_tests.rs");
include!("allocation_input_tests.rs");
