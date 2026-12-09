//! The organizer workspace after a finite campaign's final period (ADR341 D3): the decision deck
//! shows the closing report in place of the choices.

use super::super::board::ComparisonCard;
use super::super::OrganizerClient;
use super::tests;
use super::TextPart;
use crate::observer::{ObserverSession, SessionPhase};
use babylon_kernel::clock::CampaignDuration;
use bevy::prelude::*;

fn deck_reading(app: &mut App) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(part, text)| {
            matches!(part, TextPart::ReviewAvailability).then(|| text.0.clone())
        })
        .expect("the decision deck has its reading")
}

fn card_displays(app: &mut App) -> Vec<Display> {
    let world = app.world_mut();
    world
        .query_filtered::<&Node, With<ComparisonCard>>()
        .iter(world)
        .map(|node| node.display)
        .collect()
}

#[test]
fn a_complete_campaign_shows_its_closing_report_in_place_of_choices() {
    let (mut app, _, _) = tests::organizer_navigation();
    app.update();
    let open = card_displays(&mut app);
    assert!(!open.is_empty(), "the deck offers its choices");
    assert!(open.iter().all(|display| *display != Display::None));
    assert!(!deck_reading(&mut app).contains("CAMPAIGN COMPLETE"));
    {
        let world = app.world_mut();
        world
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("the fixture's organization")
            .period = 260;
        let mut session = world.resource_mut::<ObserverSession>();
        session.ready(260, None);
        session.duration = Some(CampaignDuration::Finite { final_period: 260 });
        session.world_hash = Some("cd".repeat(32));
        session.complete();
    }
    app.update();
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        SessionPhase::Complete
    );
    let report = deck_reading(&mut app);
    assert!(
        report.starts_with("CAMPAIGN COMPLETE · ENDED AFTER PERIOD 260\n"),
        "{report}"
    );
    assert!(
        report.contains(&format!("World hash: {}", "cd".repeat(32))),
        "{report}"
    );
    assert!(
        report.contains("Fixture collective at period 260"),
        "{report}"
    );
    assert!(card_displays(&mut app)
        .iter()
        .all(|display| *display == Display::None));
}
