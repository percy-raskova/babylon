//! The nodes that have no work in play yet (ADR411 N1): they cannot be declared, and a campaign saved
//! by a build that let them be declared keeps them, opens, and stops paying for them.

use super::doctrine_study::{Campaign, HOUSEHOLD_HOURS};
use super::{aid, doctrine, doctrine_study, support};
use babylon_practice_contract::{
    DoctrineLines, OrganizerDoctrineTerms, OrganizerOutcome, OrganizerRefusal, BINDING_MEETINGS,
    CLOSED_CELLS, CRITICISM_AND_SELF_CRITICISM, DOCTRINE_NOT_OPEN, FROM_THE_MASSES_TO_THE_MASSES,
    SOCIAL_INVESTIGATION, THIRTY_FOR_FORTY, WAGE_DEMANDS, WORKPLACE_COMMITTEES,
};

/// The campaign as today's build reads it: its saved terms name no lines, so it plays the default.
fn reopened(mut campaign: Campaign) -> Campaign {
    let saved = serde_json::json!({});
    let terms: OrganizerDoctrineTerms =
        serde_json::from_value(saved.clone()).expect("terms saved without lines still read");
    assert_eq!(terms.lines, DoctrineLines::WithWork);
    assert_eq!(
        serde_json::to_value(terms).expect("the terms write"),
        saved,
        "the terms of a saved campaign keep their bytes"
    );
    campaign.config.doctrine = Some(terms);
    babylon_practice_contract::validate_organizer_config(&campaign.config)
        .expect("the saved config is valid");
    babylon_practice_contract::validate_organizer_journal(
        &campaign.config,
        &campaign.state,
        &campaign.journal,
    )
    .expect("the saved journal is still the state's evidence");
    campaign
}

fn upkeep(campaign: &Campaign) -> u64 {
    babylon_practice_contract::organizer_view(
        &campaign.config,
        &campaign.state,
        &campaign.journal,
        campaign.config.controlled_actor_id,
    )
    .expect("the view projects")
    .doctrine
    .expect("the campaign plays the tree")
    .upkeep_hours
}

#[test]
fn a_node_with_no_work_cannot_be_declared_and_the_others_can() {
    let campaign = reopened(Campaign::open());
    for slug in DOCTRINE_NOT_OPEN {
        assert_eq!(
            campaign.refusal(doctrine::declare(slug)),
            Some(OrganizerRefusal::DoctrineNotOpen),
            "{slug}"
        );
    }
    for slug in [SOCIAL_INVESTIGATION, WORKPLACE_COMMITTEES] {
        assert_eq!(campaign.refusal(doctrine::declare(slug)), None, "{slug}");
    }
    for slug in [
        FROM_THE_MASSES_TO_THE_MASSES,
        WAGE_DEMANDS,
        THIRTY_FOR_FORTY,
    ] {
        assert_eq!(
            campaign.refusal(doctrine::declare(slug)),
            Some(OrganizerRefusal::DoctrineRequirementMissing),
            "{slug}"
        );
    }
}

#[test]
fn a_saved_campaign_keeps_an_idle_node_and_stops_paying_for_it() {
    let mut saved = Campaign::open();
    saved.play(doctrine::declare(BINDING_MEETINGS));
    let last = saved.play(doctrine::declare(SOCIAL_INVESTIGATION));
    assert_eq!(
        last.doctrine.as_ref().map(|row| row.upkeep_hours),
        Some(1),
        "the earlier build took an hour for binding meetings"
    );
    assert_eq!(upkeep(&saved), 2);

    let mut campaign = reopened(saved);
    assert_eq!(
        upkeep(&campaign),
        1,
        "only social investigation is paid for"
    );
    let next = campaign.play_with(None, HOUSEHOLD_HOURS, 0);
    let receipt = next.doctrine.expect("social investigation is paid");
    assert_eq!((receipt.upkeep_hours, receipt.lapsed), (1, vec![]));
    assert_eq!(
        doctrine::held(&campaign.state),
        vec![(BINDING_MEETINGS, 1), (SOCIAL_INVESTIGATION, 2)]
    );
    assert_eq!(
        campaign.refusal(doctrine::declare(BINDING_MEETINGS)),
        Some(OrganizerRefusal::DoctrineAlreadyHeld)
    );
}

#[test]
fn a_campaign_that_holds_only_idle_nodes_pays_nothing_and_writes_no_upkeep() {
    let mut saved = Campaign::open();
    saved.play(doctrine::declare(BINDING_MEETINGS));
    let mut campaign = reopened(saved);
    assert_eq!(upkeep(&campaign), 0);
    // Not one hour in the household: a paid node would lapse here.
    let next = campaign.play_with(None, 0, 0);
    assert_eq!(next.doctrine, None);
    assert_eq!(doctrine::held(&campaign.state), vec![(BINDING_MEETINGS, 1)]);
}

#[test]
fn a_saved_study_of_an_idle_node_keeps_its_hours() {
    let mut saved = Campaign::open();
    saved.play(doctrine::declare(BINDING_MEETINGS));
    saved.play(doctrine::declare(CRITICISM_AND_SELF_CRITICISM));
    assert_eq!(
        doctrine::studying(&saved.state),
        vec![(CRITICISM_AND_SELF_CRITICISM, 7)]
    );
    let mut campaign = reopened(saved);
    assert_eq!(
        campaign.refusal(doctrine::declare(CRITICISM_AND_SELF_CRITICISM)),
        Some(OrganizerRefusal::DoctrineNotOpen)
    );
    campaign.play(doctrine::declare(SOCIAL_INVESTIGATION));
    assert_eq!(
        doctrine::studying(&campaign.state),
        vec![(CRITICISM_AND_SELF_CRITICISM, 7)]
    );
}

#[test]
fn an_order_saved_for_an_idle_node_spends_nothing() {
    let saved = Campaign::open();
    let accepted = babylon_practice_contract::admit_organizer(
        &saved.config,
        &saved.state,
        &support::command(
            &saved.config,
            &saved.state,
            doctrine::declare(BINDING_MEETINGS),
        ),
    )
    .expect("the earlier build admits it");

    let campaign = reopened(saved);
    let period = campaign.state.period + 1;
    let mut time = aid::time(&campaign.config, 201, HOUSEHOLD_HOURS);
    time.period = period;
    let resolved = babylon_practice_contract::resolve_organizer_period_with_time(
        &campaign.config,
        &campaign.state,
        &support::facts(period, 160),
        Some(&accepted),
        &time,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the saved order resolves");
    babylon_practice_contract::validate_organizer_period_entries(
        &campaign.config,
        &resolved.journal,
    )
    .expect("the period's evidence is valid");
    assert_eq!(
        doctrine_study::paid(&resolved.journal),
        (OrganizerOutcome::DoctrineNotDeclared, 0)
    );
    assert_eq!(doctrine::held(&resolved.state), vec![]);
}

#[test]
fn no_open_node_stands_on_an_idle_one_and_idle_nodes_keep_their_price() {
    let whole = DoctrineLines::Whole.catalog();
    assert_eq!(whole, babylon_practice_contract::doctrine_tree_catalog());
    let played = DoctrineLines::WithWork.catalog();
    for node in played.nodes() {
        let authored = whole.get(&node.id).expect("the same nodes");
        assert_eq!(node.cost, authored.cost, "{:?}", node.id);
        if DoctrineLines::WithWork.opens(&node.id) {
            assert_eq!(node, authored);
            assert!(node
                .requires
                .iter()
                .all(|required| DoctrineLines::WithWork.opens(required)));
        } else {
            assert_eq!(node.upkeep, babylon_practice_contract::EventCost::default());
        }
    }
    assert!(!DoctrineLines::WithWork.opens(&doctrine::id(CLOSED_CELLS)));
    assert_eq!(
        played
            .nodes()
            .filter(|node| !DoctrineLines::WithWork.opens(&node.id))
            .count(),
        DOCTRINE_NOT_OPEN.len()
    );
}
