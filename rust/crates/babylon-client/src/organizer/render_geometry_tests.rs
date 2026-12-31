//! Native regressions measured with shipped fonts and the production viewport fit.

use super::super::board::DecisionDeck;
use super::super::next_move::{self, Step};
use super::super::scene::OrganizerSubject;
use super::SceneDetail;
use super::TextPart;
use crate::navigation::support;
use crate::navigation::Place;
use bevy::prelude::*;

use super::super::board::{ChoicePair, ComparisonCard};
use super::super::OrganizerClient;
use super::{tests, ActionButton, DetailControls, OrganizerAction, SceneRoot};
use crate::navigation::Workspace;
use crate::observer_ui::{ObserverFontRole, ObserverViewport};
use babylon_interface::theme::PrintedGlyph;
use babylon_practice_contract::{
    DoctrineLines, OrganizerAgitationNotice, OrganizerCountyLandlord, OrganizerDoctrineNotice,
    OrganizerLandlord, OrganizerStrikeNotice,
};

const FITS: [(UVec2, bool, f32); 4] = [
    (UVec2::new(1366, 768), false, 1.0),
    (UVec2::new(1366, 768), true, 1.15),
    (UVec2::new(1920, 1080), false, 1.25),
    (UVec2::new(1920, 1080), true, 1.4375),
];

fn measured(viewport: UVec2, larger: bool, long: bool) -> (App, Entity) {
    use bevy::asset::AssetApp as _;
    let mut app = tests::measured_board(viewport, 1.0, larger, long);
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("admitted organizer");
        view.available_hours = 16;
        view.contact_hours = 8;
        // Current Michigan fixture labels (organizer_content.rs).
        view.workplace_label = if long {
            "Wayne County repair and maintenance workplace committee serving the eastern industrial district"
        } else {
            "Wayne metal-parts workplace"
        }.into();
        view.workplace_partner_label = if long {
            "Workplace Committee serving the eastern industrial district and its neighboring repair workplaces"
        } else {
            "Wayne Metal-Parts Workplace Committee"
        }.into();
        view.neighborhood_partner_label = "Wayne Neighborhood Contact Group".into();
    }
    app.init_asset::<Image>()
        .init_asset::<TextureAtlasLayout>()
        .add_systems(
            PostUpdate,
            bevy::ui::widget::text_system.after(bevy::ui::ui_layout_system),
        );
    let (body, display) = {
        let world = app.world_mut();
        let fonts = world
            .query::<(&ObserverFontRole, &TextFont)>()
            .iter(world)
            .collect::<Vec<_>>();
        (
            fonts
                .iter()
                .find(|(role, _)| matches!(role, ObserverFontRole::Body))
                .expect("body")
                .1
                .font
                .clone(),
            fonts
                .iter()
                .find(|(role, _)| matches!(role, ObserverFontRole::Display))
                .expect("display")
                .1
                .font
                .clone(),
        )
    };
    let means = crate::observer_ui::tests::install_resource_header_fixture(&mut app, viewport);
    {
        let world = app.world_mut();
        for (role, mut font) in world
            .query::<(&ObserverFontRole, &mut TextFont)>()
            .iter_mut(world)
        {
            if matches!(role, ObserverFontRole::Display) {
                font.weight = FontWeight::SEMIBOLD;
            }
            font.font = match role {
                ObserverFontRole::Display => display.clone(),
                ObserverFontRole::Exact => Handle::default().into(),
                _ => body.clone(),
            };
        }
    }
    for _ in 0..8 {
        app.update();
    }
    (app, means)
}

/// The picture printed on `card`.
fn picture_of(app: &mut App, card: Entity) -> Entity {
    let world = app.world_mut();
    let mut pictures = world.query_filtered::<Entity, With<PrintedGlyph>>();
    let pictures: Vec<_> = pictures.iter(world).collect();
    pictures
        .into_iter()
        .find(|picture| {
            std::iter::successors(Some(*picture), |at| {
                world.get::<ChildOf>(*at).map(ChildOf::parent)
            })
            .any(|at| at == card)
        })
        .expect("a card has a picture")
}

#[test]
fn rendered_choices_expose_both_actual_terms_at_all_native_fits() {
    for (viewport, larger, scale) in FITS {
        for long in [false, true] {
            let (mut app, _) = measured(viewport, larger, long);
            assert_eq!(app.world().resource::<UiScale>().0, scale);
            let (pair, cards) = {
                let world = app.world_mut();
                let pair = world
                    .query_filtered::<Entity, With<ChoicePair>>()
                    .single(world)
                    .expect("one reading");
                let cards = world
                    .query_filtered::<(Entity, &Children), With<ComparisonCard>>()
                    .iter(world)
                    .map(|(entity, children)| (entity, tests::written(world, children)))
                    .collect::<Vec<_>>();
                (pair, cards)
            };
            assert_eq!(cards.len(), 2);
            let deck = app
                .world()
                .get::<ChildOf>(pair)
                .expect("comparison paper")
                .parent();
            let deck_bounds = tests::workspace_rect(&app, deck)
                .intersect(Rect::from_corners(Vec2::ZERO, viewport.as_vec2()));
            let mut descendants = vec![deck];
            while let Some(entity) = descendants.pop() {
                if let Some(children) = app.world().get::<Children>(entity) {
                    descendants.extend(children.iter());
                }
                if app
                    .world()
                    .get::<Text>(entity)
                    .is_some_and(|text| !text.0.is_empty())
                {
                    tests::assert_glyphs_in(&app, entity, deck_bounds);
                }
            }
            let bounds = tests::workspace_rect(&app, pair)
                .intersect(Rect::from_corners(Vec2::ZERO, viewport.as_vec2()));
            let scene = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<SceneRoot>>()
                    .single(world)
                    .expect("actual scene region")
            };
            let scene = tests::workspace_rect(&app, scene);
            assert!(
                scene.height() > 0.0 && scene.max.y < bounds.min.y,
                "map leaves room for the full decision"
            );
            assert_eq!(
                app.world().resource::<ObserverViewport>().0,
                Some(scene),
                "camera fits the actual scene region"
            );
            for (card, lines) in cards {
                let visible = bounds.intersect(tests::workspace_rect(&app, card));
                assert_eq!(
                    lines.len(),
                    4,
                    "status, actual heading, bold cost and remaining factual terms"
                );
                let picture = picture_of(&mut app, card);
                let picture = tests::workspace_rect(&app, picture);
                for line in lines {
                    tests::assert_glyphs_in(&app, line, visible);
                    assert!(
                        tests::glyph_rects(&app, line)
                            .iter()
                            .all(|glyph| glyph.intersect(picture).is_empty()),
                        "no line of a card runs under its picture"
                    );
                }
            }
            crate::observer_map3d::assert_paper_blocks_navigation(&mut app, bounds.center());
        }
    }
}

#[test]
fn rendered_focused_period_stays_clear_of_resources_at_all_native_fits() {
    for (viewport, larger, scale) in FITS {
        let (mut app, means) = measured(viewport, larger, false);
        support::show(&mut app, Place::entering(Workspace::Map));
        let clock = crate::observer_ui::tests::focus_clock(&mut app);
        for _ in 0..4 {
            app.update();
        }
        let outline = app
            .world()
            .get::<Outline>(clock)
            .expect("actual focus border");
        let (Val::Px(width), Val::Px(offset)) = (outline.width, outline.offset) else {
            panic!("pixel focus border");
        };
        let clock_bounds = tests::workspace_rect(&app, clock).inflate((width + offset) * scale);
        tests::assert_glyphs_in(&app, clock, tests::workspace_rect(&app, clock));
        let resources: Vec<_> = super::resource_header_tests::chip_entities(&app, means)
            .into_iter()
            .flat_map(|chip| tests::glyph_rects(&app, chip))
            .collect();
        assert_ne!(resources, []);
        assert!(
            resources
                .iter()
                .all(|glyph| glyph.min.y >= clock_bounds.max.y),
            "focused period {clock_bounds:?} crosses resource glyph {:?}",
            resources
                .iter()
                .find(|glyph| glyph.min.y < clock_bounds.max.y)
        );
        let world = app
            .world()
            .resource::<ObserverViewport>()
            .0
            .expect("fitted world");
        assert!(resources.iter().all(|glyph| glyph.max.y < world.min.y));
    }
}

#[test]
fn national_allocation_fields_and_choices_leave_the_subject_visible_at_all_four_fits() {
    use super::super::amount_editor::AmountField;
    use babylon_persistence::runtime_session::OrganizerChoice;
    for (viewport, larger, scale) in FITS {
        let (mut app, _) = measured(viewport, larger, true);
        tests::install_national_opening(&mut app);
        for choice in [
            OrganizerChoice::Collect,
            OrganizerChoice::LocalAid,
            OrganizerChoice::RemoteAid,
        ] {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            client.draft.as_mut().expect("draft").choice = choice;
            client.selected_subject = client
                .view
                .as_ref()
                .and_then(|v| v.aid_partners.last())
                .map(|p| OrganizerSubject::AidPartner(p.actor_id));
            for _ in 0..8 {
                app.update();
            }
            assert_eq!(app.world().resource::<UiScale>().0, scale);
            let world = app.world_mut();
            let viewport_bounds = Rect::from_corners(Vec2::ZERO, viewport.as_vec2());
            let fields = world
                .query::<(Entity, &AmountField, &Children, &Node)>()
                .iter(world)
                .filter(|(_, _, _, n)| n.display != Display::None)
                .map(|(e, f, c, _)| (e, *f, c[0]))
                .collect::<Vec<_>>();
            assert_eq!(
                fields.len(),
                if choice == OrganizerChoice::Collect {
                    1
                } else {
                    2
                }
            );
            let deck = world
                .query_filtered::<Entity, With<DecisionDeck>>()
                .single(world)
                .expect("deck");
            let scene = world
                .query_filtered::<Entity, With<SceneRoot>>()
                .single(world)
                .expect("map");
            let cards = world
                .query_filtered::<(Entity, &Children), With<ComparisonCard>>()
                .iter(world)
                .map(|(e, c)| (e, tests::written(world, c)))
                .collect::<Vec<_>>();
            let means = world
                .query::<(Entity, &TextPart)>()
                .iter(world)
                .find_map(|(e, p)| matches!(p, TextPart::Means).then_some(e))
                .expect("organization means");
            let subject = world
                .query_filtered::<Entity, With<SceneDetail>>()
                .iter(world)
                .find(|e| {
                    world
                        .get::<Text>(*e)
                        .is_some_and(|t| t.contains("Cook Independent"))
                })
                .expect("selected national group");
            let deck_bounds = tests::workspace_rect(&app, deck).intersect(viewport_bounds);
            tests::assert_glyphs_in(&app, subject, viewport_bounds);
            if let Some(clip) = app.world().get::<CalculatedClip>(subject) {
                assert!(
                    tests::glyph_rects(&app, subject)
                        .iter()
                        .all(|g| clip.contains_point(g.center())),
                    "selected group must remain visible in its scrolling dossier"
                );
            }
            super::resource_header_tests::assert_chip_glyphs_in(&app, means, viewport_bounds);
            assert!(
                super::resource_header_tests::resource_text(&app, means).contains("$1.00"),
                "treasury remains exact"
            );
            for (e, field, text) in fields {
                let bounds = tests::workspace_rect(&app, e).intersect(deck_bounds);
                assert!(field.applies(choice));
                tests::assert_glyphs_in(&app, text, bounds);
                crate::observer_map3d::assert_paper_blocks_navigation(&mut app, bounds.center());
            }
            for (e, lines) in cards {
                let bounds = tests::workspace_rect(&app, e).intersect(deck_bounds);
                for line in lines {
                    tests::assert_glyphs_in(&app, line, bounds);
                }
            }
            let region = tests::workspace_rect(&app, scene);
            assert!(
                region.height() > 0.0 && region.max.y < deck_bounds.min.y,
                "{viewport:?}, larger {larger}, {choice:?}: the scene stands at {region:?} over {deck_bounds:?}"
            );
            assert_eq!(app.world().resource::<ObserverViewport>().0, Some(region));
        }
    }
}

/// The four county entry buttons share a wrapping row under "Wayne hearing"; the period dispatch
/// below them must keep room to be read at the standard fit.
#[test]
fn the_county_entry_buttons_leave_the_period_dispatch_sixty_pixels_at_the_standard_fit() {
    let (mut app, _) = measured(UVec2::new(1366, 768), false, false);
    let world = app.world_mut();
    let aftermath = world
        .query::<(Entity, &TextPart)>()
        .iter(world)
        .find_map(|(entity, part)| matches!(part, TextPart::Aftermath).then_some(entity))
        .expect("the period dispatch text");
    let region = world
        .get::<ChildOf>(aftermath)
        .expect("the dispatch scrolls inside a reading region")
        .parent();
    let computed = world.get::<ComputedNode>(region).expect("laid out");
    let height = computed.size().y * computed.inverse_scale_factor;
    let labels = [
        "County ledger",
        "Household roster",
        "County session",
        "Food run",
    ];
    let shown = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter(|(text, _)| labels.contains(&text.0.as_str()))
        .count();
    assert_eq!(
        shown,
        2 * labels.len(),
        "the dispatch and Everything we can do each hold all four entry buttons"
    );
    assert!(
        height >= 60.0,
        "the period dispatch keeps {height} px; it needs at least 60"
    );
}

/// A newcomer follows the next move, so at each fit the home panel shows its words and its button before anything is
/// scrolled, and whose tenants to meet with theirs: the picture and the stakes come after them.
#[test]
fn the_next_moves_button_stands_in_view_before_the_panel_is_scrolled() {
    for (viewport, larger, _) in FITS {
        let mut app = tests::measured_board(viewport, 1.0, larger, false);
        next_move::install(&mut app);
        {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            let view = client.view.as_mut().expect("admitted organizer");
            view.doctrine = Some(OrganizerDoctrineNotice {
                held: Vec::new(),
                upkeep_hours: 0,
                hours_available: 8,
                organization_account_id: None,
                studying: Vec::new(),
                lines: DoctrineLines::default(),
            });
            view.agitation = Some(OrganizerAgitationNotice {
                workplace_cell: 11,
                neighbourhood_cell: 12,
                agitation_hours: 6,
                workplace_readiness: 0,
                workplace_readiness_after_fade: 0,
                neighbourhood_readiness: 0,
            });
            view.strike = Some(OrganizerStrikeNotice {
                call: None,
                pay: None,
                fund: None,
            });
            view.county_landlords = vec![OrganizerCountyLandlord {
                landlord: 7,
                label: "Linwood Avenue Apartments".into(),
                many: false,
            }];
            view.landlords = vec![OrganizerLandlord {
                landlord: 7,
                homes: 48,
                let_homes: 47,
                behind: 2,
                filed: 0,
                ordered: 0,
                evicted: 0,
                stopped: 0,
                closed_to_a_record: 23,
                organized: 12,
                striking: 0,
                strike_periods: 0,
                strike_end: None,
                sitting_rent_micros: 780_000_000,
                asking_rent_micros: 780_000_000,
                mortgage_due_micros: 36 * 780_000_000,
                homes_to_win: Some(22),
                withheld_micros: 0,
                receiver: false,
            }];
        }
        for _ in 0..4 {
            app.update();
        }
        for wanted in [Step::Line, Step::Tenants] {
            let world = app.world_mut();
            let button = world
                .query::<(Entity, &Step, &Node)>()
                .iter(world)
                .find_map(|(entity, step, node)| {
                    (*step == wanted && node.display == Display::Flex).then_some(entity)
                })
                .expect("a first turn is told to choose a line, and whose tenants to meet");
            let region = world
                .get::<ChildOf>(button)
                .expect("the panel scrolls")
                .parent();
            let button = tests::workspace_rect(&app, button);
            let region = tests::workspace_rect(&app, region);
            assert!(
                button.height() > 20.0
                    && button.min.y >= region.min.y
                    && button.max.y <= region.max.y,
                "{viewport:?}, larger {larger}: {wanted:?} stands at {button:?} in a panel at {region:?}"
            );
        }
    }
}

/// Our file holds every act of the past year. However long it is, the places of the hand and the buttons that seal it
/// stay inside the board, at each fit.
#[test]
fn a_long_file_leaves_the_hand_and_the_seal_in_view() {
    use super::super::contact::{self, ContactControl};
    use super::super::{contact_table, table_room, OrganizerInspector};
    use babylon_interface::theme::InterfaceThemePlugin;
    use babylon_practice_contract::EngagementFileCase;
    for (viewport, larger, _) in FITS {
        let mut app = tests::measured_board(viewport, 1.0, larger, false);
        // The board has been laid out once, so the theme is built onto it by hand.
        app.init_asset::<Image>();
        InterfaceThemePlugin::headless().build(&mut app);
        table_room::install(&mut app);
        contact_table::install(&mut app);
        {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            let view = client.view.as_mut().expect("admitted organizer");
            view.agitation = Some(OrganizerAgitationNotice {
                workplace_cell: 11,
                neighbourhood_cell: 12,
                agitation_hours: 1,
                workplace_readiness: 8,
                workplace_readiness_after_fade: 6,
                neighbourhood_readiness: 0,
            });
            let mut offer = contact::dealt(view.period + 1, 11);
            offer.state.cases = (1..=13)
                .map(|id| EngagementFileCase {
                    case_id: [id; 32],
                    observed_receipt: true,
                    brings_officers: id % 3 == 0,
                    open: false,
                    observed_period: u64::from(id),
                })
                .collect();
            client.contact.follow(Some(&mut offer));
            client.engagement = Some(offer);
        }
        support::show(&mut app, Place::Organizer(OrganizerInspector::Contact));
        for _ in 0..6 {
            app.update();
        }
        let world = app.world_mut();
        let seal = world
            .query::<(Entity, &ActionButton)>()
            .iter(world)
            .find_map(|(entity, button)| {
                (button.0 == OrganizerAction::Contact(ContactControl::Seal)).then_some(entity)
            })
            .expect("the button that seals the hand");
        let board = {
            let mut at = seal;
            while world.get::<DetailControls>(at).is_none() {
                at = world
                    .get::<ChildOf>(at)
                    .expect("the table has its board")
                    .parent();
            }
            world.get::<ChildOf>(at).expect("the board").parent()
        };
        let hand = world
            .query::<(Entity, &Node)>()
            .iter(world)
            .filter(|(_, node)| {
                node.height == px(babylon_interface::kit::card_face::CARD_HEIGHT)
                    && node.column_gap == px(12.0)
            })
            .map(|(entity, _)| entity)
            .next()
            .expect("the places of the hand");
        let board = tests::workspace_rect(&app, board);
        for (name, entity) in [("the seal", seal), ("the hand", hand)] {
            let stands = tests::workspace_rect(&app, entity);
            assert!(
                stands.height() > 20.0
                    && stands.min.y >= board.min.y
                    && stands.max.y <= board.max.y,
                "{viewport:?}, larger {larger}: {name} stands at {stands:?} on a board at {board:?}"
            );
        }
    }
}
