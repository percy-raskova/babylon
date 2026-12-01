//! The control protocol's reply bytes, pinned at six positions of the tree.
//!
//! The strings were captured from the code that read the seven old mode fields, before the
//! reads moved to the navigation tree. They must not change when the reads move. The
//! reviewed fixtures under `tests/fixtures/national_qualification_v3` to `_v5` read these words.

use super::position_tests;
use super::Situation;
use crate::navigation::{Launch, NavigationSnapshot, TitleMenu};
use crate::organizer::qualification_input;
use bevy::ecs::system::RunSystemOnce;
use serde_json::Value;

/// The `opening_stage` word of a reply.
pub(super) fn stage_word(reply: &Value) -> &str {
    reply["state"]["opening_stage"]
        .as_str()
        .expect("a reply carries its opening stage")
}

/// The `menu_open` word of a reply.
pub(super) fn menu_word(reply: &Value) -> bool {
    reply["state"]["menu_open"]
        .as_bool()
        .expect("a reply carries its menu word")
}

fn reply_at(position: NavigationSnapshot) -> String {
    position_tests::ready_at(position)
        .world_mut()
        .run_system_once(|s: Situation| {
            String::from_utf8(qualification_input::response(
                Some(7),
                "applied",
                None,
                s.state(),
            ))
            .expect("a reply is UTF-8")
        })
        .expect("the reply system runs")
}

fn capture_at(position: NavigationSnapshot) -> String {
    position_tests::ready_at(position)
        .world_mut()
        .run_system_once(|s: Situation| {
            serde_json::to_string(&s.capture_state()).expect("a capture is JSON")
        })
        .expect("the capture system runs")
}

const REPLY_WARNING: &str = r#"{"event":"applied","reason":null,"sequence":7,"state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":true,"menu_page":"Home","network_sector":"All","opening_stage":"Warning","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":true,"tick_content_hash":null,"viewed_tick":3,"world_hash":null},"version":5}"#;

const REPLY_TITLE_HOME: &str = r#"{"event":"applied","reason":null,"sequence":7,"state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":true,"menu_page":"Home","network_sector":"All","opening_stage":"Title","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null},"version":5}"#;

const REPLY_COMPARISON: &str = r#"{"event":"applied","reason":null,"sequence":7,"state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":false,"menu_page":"SavedGames","network_sector":"All","opening_stage":"Title","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null},"version":5}"#;

const REPLY_LIVE_GAME: &str = r#"{"event":"applied","reason":null,"sequence":7,"state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":false,"menu_page":"InGame","network_sector":"All","opening_stage":"Game","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null},"version":5}"#;

const REPLY_PAUSE_MENU: &str = r#"{"event":"applied","reason":null,"sequence":7,"state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":true,"menu_page":"InGame","network_sector":"All","opening_stage":"Game","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null},"version":5}"#;

const REPLY_GAME_SETTINGS: &str = r#"{"event":"applied","reason":null,"sequence":7,"state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":true,"menu_page":"Settings","network_sector":"All","opening_stage":"Game","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null},"version":5}"#;

const CAPTURE_COMPARISON: &str = r#"{"archive_open":false,"city_pd_encounters":[],"comparison_open":true,"history_open":false,"organizer_status_refusal":null,"organizer_view":{"actor_id":90,"agreements":[],"aid_options":[],"aid_partners":[],"authority_id":[1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1],"available_hours":16,"contact_hours":8,"content_digest":[2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2],"inquiry_hours":12,"neighborhood_partner_id":93,"neighborhood_partner_label":"Fixture neighborhood contacts","observations":[],"organization_label":"Fixture collective","period":3,"positions":[],"public_workplace_contact":false,"receipts":[],"resource_digest":[3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3],"standing":{"authorized":true,"partner_actor_id":93,"paused_reason":null},"total_observation_count":0,"total_receipt_count":0,"workplace_id":91,"workplace_label":"Fixture workplace","workplace_partner_id":92,"workplace_partner_label":"Fixture workplace contacts"},"playing":false,"scene_mode":"Places","selected_subject":"None","state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":false,"menu_page":"SavedGames","network_sector":"All","opening_stage":"Title","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null}}"#;

const CAPTURE_LIVE_GAME: &str = r#"{"archive_open":false,"city_pd_encounters":[],"comparison_open":false,"history_open":false,"organizer_status_refusal":null,"organizer_view":{"actor_id":90,"agreements":[],"aid_options":[],"aid_partners":[],"authority_id":[1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1],"available_hours":16,"contact_hours":8,"content_digest":[2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2],"inquiry_hours":12,"neighborhood_partner_id":93,"neighborhood_partner_label":"Fixture neighborhood contacts","observations":[],"organization_label":"Fixture collective","period":3,"positions":[],"public_workplace_contact":false,"receipts":[],"resource_digest":[3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3],"standing":{"authorized":true,"partner_actor_id":93,"paused_reason":null},"total_observation_count":0,"total_receipt_count":0,"workplace_id":91,"workplace_label":"Fixture workplace","workplace_partner_id":92,"workplace_partner_label":"Fixture workplace contacts"},"playing":false,"scene_mode":"Places","selected_subject":"None","state":{"advance_pending":false,"advance_request_id":null,"aid_allocation":"none","allocation_error":null,"amount_text":null,"archive_verified_tick":0,"campaign_id":"00000000-0000-0000-0000-00000000039f","choice":"hold","collection_allocation":{"collection":{"target_cash_micros":"400000"}},"commitment":null,"durable_tick":3,"focused_amount":null,"foundation_sha256":null,"generation":1,"inspector":"Closed","installed_organizer":null,"larger_interface":false,"lifecycle_pending":false,"menu_open":false,"menu_page":"InGame","network_sector":"All","opening_stage":"Game","organizer_pending":false,"organizer_period":3,"organizer_status_due":false,"period_proof":null,"periods_per_second":1.0,"perspective":"FullObserver","phase":"Ready","play_interlock":null,"playing":false,"preview":null,"primary_view":"Organizer","production_details_open":false,"production_reading":null,"quit_requested":false,"reviewed_command":null,"road_layer":"EconomyNetwork","scope_epoch":1,"selected_county":null,"selected_report_acquired_period":null,"selected_report_id":null,"selected_report_observed_period":null,"selected_site":null,"selected_subject":null,"splash_visible":false,"tick_content_hash":null,"viewed_tick":3,"world_hash":null}}"#;

#[test]
fn the_reply_bytes_at_each_pinned_position_are_those_the_old_fields_gave() {
    for (name, position, golden) in [
        ("warning", NavigationSnapshot::warning(), REPLY_WARNING),
        (
            "title home",
            NavigationSnapshot::title_home(),
            REPLY_TITLE_HOME,
        ),
        (
            "comparison",
            NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
            REPLY_COMPARISON,
        ),
        ("live game", NavigationSnapshot::in_game(), REPLY_LIVE_GAME),
        (
            "pause menu",
            NavigationSnapshot::pause_menu(),
            REPLY_PAUSE_MENU,
        ),
        (
            "game settings",
            NavigationSnapshot::game_settings(),
            REPLY_GAME_SETTINGS,
        ),
    ] {
        assert_eq!(reply_at(position), format!("{golden}\n"), "reply at {name}");
    }
}

#[test]
fn the_capture_bytes_at_the_comparison_and_the_live_game_are_those_the_old_fields_gave() {
    assert_eq!(
        capture_at(NavigationSnapshot::title(
            TitleMenu::Comparison,
            Launch::Idle
        )),
        CAPTURE_COMPARISON
    );
    assert_eq!(capture_at(NavigationSnapshot::in_game()), CAPTURE_LIVE_GAME);
}
