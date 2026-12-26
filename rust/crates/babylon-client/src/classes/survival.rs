//! The survival panel of a class: the two sides of the comparison its households make, where
//! its persons landed, and what moved since the period before (ADR366, the Director's ruling
//! that a class orients by whether it "rates its probability of survival with a revolutionary
//! movement as being higher than the probability of survival of acquiescence to fascism").
//!
//! The engine computes no probability. Each household compares exact money: going along keeps
//! its rent share, its social wage and the part of a won raise past its rent share; the movement
//! offers its strike pay, times the share of the movement that survives repression,
//! q = min(1, O ÷ R), beside the comforts the household keeps. The panel shows those quantities
//! as the class body sums them over the households whose persons stand in the class, each
//! household whole, and says so. It invents no figure the reading does not carry.
//!
//! The public reading withholds where persons survive (#1263), so in the known-only view the
//! panel says that its figures are withheld and shows none.

use babylon_persistence::observer_reader::{
    ClassBreakup, ClassNode, ClassOrientation, ClassRelation, ClassSurvival, MovementStanding,
    SurvivalWeighing,
};
use bevy::prelude::*;

use babylon_interface::kit::well;
use babylon_interface::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle};
use bevy::ecs::system::SystemParam;
use bevy::window::PrimaryWindow;

use super::labels::{ClassesOverlay, PinnedLabel};
use super::mapping;
use crate::class_graph::read::{ClassGraph, ClassGraphReading};
use crate::human_numbers;
use crate::observer_ui::ObserverViewport;

/// The widest the panel stands, in window pixels: its lines wrap inside it.
///
/// Designed, for display only.
const PANEL_WIDTH: f32 = 440.0;
/// The kit's look of the panel's words.
const PANEL_STYLE: TypeStyle = TypeStyle::Caption;

/// What the panel says in the known-only view, where the orientation is withheld.
pub(crate) const WITHHELD: &str =
    "No public count says whom people rely on to get by, so we don't \
     know where they stand. Press K for the full view, which shows it.";

/// What the panel says in the full view for a period kept before the orientation weighed on the
/// class bodies.
pub(crate) const NOT_WEIGHED: &str =
    "Not weighed: this period was kept before the orientation summed its figures on the class.";

/// The gap between the pinned label and the panel, in window pixels.
pub(crate) const PANEL_GAP: f32 = 8.0;

/// The class a pinned label names, from the id of its node; `None` for any other node.
pub(crate) fn pinned_class(node: &str) -> Option<ClassRelation> {
    ClassRelation::ALL
        .into_iter()
        .find(|relation| mapping::class_id(*relation) == node)
}

/// The top-left corner of the panel of `size` for the pinned label at `label`, in a scene of
/// `bounds` (all in the pixels of the overlay).
///
/// It hangs under the label with its left edge on the label's, or stands over the label where
/// the scene leaves no room under it, and is held inside the scene.
pub(crate) fn panel_corner(label: Rect, size: Vec2, bounds: Vec2) -> Vec2 {
    let under = label.max.y + PANEL_GAP;
    let top = if under + size.y <= bounds.y {
        under
    } else {
        label.min.y - PANEL_GAP - size.y
    };
    let room = (bounds - size).max(Vec2::ZERO);
    Vec2::new(label.min.x, top).clamp(Vec2::ZERO, room)
}

/// The panel's text for the class a pinned label names in `graph`; `None` for a label of any
/// other node, or a class the reading does not hold.
pub(crate) fn pinned_text(graph: &ClassGraph, node: &str) -> Option<String> {
    let relation = pinned_class(node)?;
    let class = graph
        .classes()
        .iter()
        .find(|class| class.relation == relation)?;
    Some(panel_text(class, matches!(graph, ClassGraph::Public(_))))
}

/// The one survival panel under the overlay: the kit's well, placed by its left and top.
#[derive(Component)]
pub(crate) struct SurvivalPanel;

/// The words of the survival panel, the one child of its well.
#[derive(Component)]
pub(crate) struct SurvivalPanelWords;

/// What the panel reads: the pinned label, the reading, and the kit's look.
#[derive(SystemParam)]
pub(crate) struct PanelSource<'w> {
    pinned: Res<'w, PinnedLabel>,
    reading: Res<'w, ClassGraphReading>,
    theme: Res<'w, Theme>,
    fonts: Res<'w, InterfaceFonts>,
}

/// Where the panel is placed: the scene's rectangle, the window's scale and the UI's.
#[derive(SystemParam)]
pub(crate) struct PanelPlace<'w, 's> {
    viewport: Res<'w, ObserverViewport>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    scale: Option<Res<'w, UiScale>>,
}

type Panels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Node,
        &'static ComputedNode,
        &'static mut Visibility,
    ),
    With<SurvivalPanel>,
>;

type PanelWords<'w, 's> = Query<'w, 's, &'static mut Text, With<SurvivalPanelWords>>;

/// Shows the survival panel of the class whose label the pointer pins, under that label, and
/// takes it away while no class label is pinned. The words come from [`pinned_text`] alone.
pub(crate) fn show(
    mut commands: Commands,
    source: PanelSource,
    place: PanelPlace,
    overlays: Query<Entity, With<ClassesOverlay>>,
    mut panels: Panels,
    mut texts: PanelWords,
) {
    let wanted = source.pinned.0.as_ref().and_then(|(node, rect)| {
        let graph = source.reading.graph()?;
        Some((pinned_text(graph, node)?, *rect))
    });
    let Some((words, label)) = wanted else {
        for (entity, ..) in &panels {
            commands.entity(entity).despawn();
        }
        return;
    };
    let Ok((_, mut node, computed, mut visibility)) = panels.single_mut() else {
        let Ok(root) = overlays.single() else {
            return;
        };
        let panel = well::well(&mut commands, &source.theme);
        commands.entity(panel).insert((
            SurvivalPanel,
            Visibility::Hidden,
            Pickable::IGNORE,
            ChildOf(root),
        ));
        commands.spawn((
            SurvivalPanelWords,
            text::text(
                &source.theme,
                &source.fonts,
                PANEL_STYLE,
                ColorToken::Ink,
                &words,
            ),
            Pickable::IGNORE,
            ChildOf(panel),
        ));
        return;
    };
    let displayed = text::displayed(PANEL_STYLE, &words);
    if let Ok(mut shown_text) = texts.single_mut() {
        if shown_text.0 != displayed {
            shown_text.0 = displayed;
        }
    }
    if node.position_type != PositionType::Absolute {
        node.position_type = PositionType::Absolute;
        node.max_width = px(PANEL_WIDTH);
    }
    let (Some(bounds), Ok(window)) = (place.viewport.0, place.windows.single()) else {
        return;
    };
    let size = computed.size() / window.scale_factor();
    if size.min_element() <= 0.0 {
        return;
    }
    let scale = place.scale.map_or(1.0, |scale| scale.0);
    let corner = panel_corner(label, size, bounds.size()) / scale;
    let (left, top) = (px(corner.x), px(corner.y));
    if node.left != left || node.top != top {
        node.left = left;
        node.top = top;
    }
    visibility.set_if_neq(Visibility::Inherited);
}

/// The last line of a weighed panel: what the sums are.
const SUMS: &str = "Sums over the households whose persons stand in the class, each household \
     whole: each household weighs its own figures, and a household with persons in two classes \
     counts in both. Persons who went without must also have what they went without covered.";

/// The panel's text for `class`; `withheld` in the known-only view.
pub(crate) fn panel_text(class: &ClassNode, withheld: bool) -> String {
    let mut lines = vec![format!(
        "{} · who survives how",
        mapping::class_name(class.relation)
    )];
    if withheld {
        lines.push(WITHHELD.to_owned());
        return lines.join("\n");
    }
    if let Some(survival) = &class.survival {
        lines.extend(sides(survival));
        lines.push(corners(&class.orientation));
        lines.push(moved(survival));
        lines.extend(survival.breakup.as_ref().and_then(breaking_up));
        lines.push(SUMS.to_owned());
    } else {
        lines.push(NOT_WEIGHED.to_owned());
        lines.push(corners(&class.orientation));
    }
    lines.join("\n")
}

fn dollars(micros: u64) -> String {
    human_numbers::currency_to_dollar(micros.into())
}

/// The won raise past the part the rent share already holds: what the order's side adds.
const fn won_past_rent(survival: &ClassSurvival) -> u64 {
    survival
        .now
        .won_raise_micros
        .saturating_sub(survival.won_raise_in_rent_micros)
}

/// The strike pay that survives repression: `pay × min(O, R) ÷ R`, rounded down, all of it
/// where `R` is 0.
fn after_repression(now: &SurvivalWeighing) -> u64 {
    if now.repression_hours == 0 {
        return now.strike_pay_micros;
    }
    let met = now.organization_hours.min(now.repression_hours);
    let kept =
        u128::from(now.strike_pay_micros) * u128::from(met) / u128::from(now.repression_hours);
    u64::try_from(kept).unwrap_or(u64::MAX)
}

/// The two sides, the won raise's payers, and whether the movement can be weighed at all.
fn sides(survival: &ClassSurvival) -> Vec<String> {
    let now = &survival.now;
    let won = won_past_rent(survival);
    let order =
        u128::from(now.rent_share_micros) + u128::from(now.social_wage_micros) + u128::from(won);
    let mut going_along = format!(
        "Going along keeps {}: rent share {} + social wage {}",
        human_numbers::currency_to_dollar(i128::try_from(order).unwrap_or(i128::MAX)),
        dollars(now.rent_share_micros),
        dollars(now.social_wage_micros)
    );
    if won > 0 {
        going_along.push_str(" + won raise past the rent share ");
        going_along.push_str(&dollars(won));
    }
    let mut lines = vec![going_along];
    if survival.movement != MovementStanding::NoOrganization {
        let repression = if now.repression_hours == 0 {
            "all of it after repression (no paid hour was spent against it)".to_owned()
        } else {
            format!(
                "{} after repression (its members gave {} h against the {} paid hours the \
                 forces spent against it)",
                dollars(after_repression(now)),
                human_numbers::grouped(now.organization_hours.into()),
                human_numbers::grouped(now.repression_hours.into())
            )
        };
        lines.push(format!(
            "With the movement: strike pay and shared food {}, {repression}, beside {} in comforts kept",
            dollars(now.strike_pay_micros),
            dollars(now.comforts_micros)
        ));
    }
    if now.won_raise_micros > 0 {
        lines.push(format!(
            "Won raise {}: {} out of imperial rent, {} out of the owners' profit",
            dollars(now.won_raise_micros),
            dollars(survival.won_raise_in_rent_micros),
            dollars(won)
        ));
    }
    lines.push(
        match survival.movement {
            MovementStanding::Proven => {
                "Only a household with a member on the roster can weigh the movement."
            }
            MovementStanding::Unproven => {
                "Its strike pay and shared food count for nothing yet: until the organization comes through a \
                 fight with the State, no household can turn revolutionary."
            }
            MovementStanding::NoOrganization => {
                "No organization: no household can turn revolutionary."
            }
        }
        .to_owned(),
    );
    lines
}

/// The class's persons by where their households landed.
fn corners(orientation: &ClassOrientation) -> String {
    let mut line = format!(
        "Persons: {} liberal · {} revolutionary · {} fascist · {} stranded",
        human_numbers::grouped(orientation.liberal.into()),
        human_numbers::grouped(orientation.revolutionary.into()),
        human_numbers::grouped(orientation.fascist.into()),
        human_numbers::grouped(orientation.stranded.into()),
    );
    if orientation.unread > 0 {
        line.push_str(" · ");
        line.push_str(&human_numbers::grouped(orientation.unread.into()));
        line.push_str(" not yet read");
    }
    line
}

/// A change in money, signed: "+$100", "-$100".
fn signed_dollars(before: u64, now: u64) -> String {
    let change = i128::from(now) - i128::from(before);
    let sign = if change > 0 { "+" } else { "" };
    format!("{sign}{}", human_numbers::currency_to_dollar(change))
}

/// A change in hours, signed: "+20 h", "-20 h".
fn signed_hours(before: u64, now: u64) -> String {
    let (sign, change) = if now >= before {
        ("+", now - before)
    } else {
        ("-", before - now)
    };
    format!("{sign}{} h", human_numbers::grouped(change.into()))
}

/// What moved since the period before, each figure that moved; or that none did, or that no
/// period before was weighed.
fn moved(survival: &ClassSurvival) -> String {
    let Some(before) = &survival.before else {
        return "No period before was weighed to set these against.".to_owned();
    };
    let now = &survival.now;
    let money = [
        (
            "rent share",
            before.rent_share_micros,
            now.rent_share_micros,
        ),
        (
            "social wage",
            before.social_wage_micros,
            now.social_wage_micros,
        ),
        ("won raise", before.won_raise_micros, now.won_raise_micros),
        ("comforts", before.comforts_micros, now.comforts_micros),
        (
            "strike pay and shared food",
            before.strike_pay_micros,
            now.strike_pay_micros,
        ),
    ]
    .into_iter()
    .filter(|(_, before, now)| before != now)
    .map(|(name, before, now)| format!("{name} {}", signed_dollars(before, now)));
    let hours = [
        (
            "hours its members gave",
            before.organization_hours,
            now.organization_hours,
        ),
        (
            "paid hours spent against it",
            before.repression_hours,
            now.repression_hours,
        ),
    ]
    .into_iter()
    .filter(|(_, before, now)| before != now)
    .map(|(name, before, now)| format!("{name} {}", signed_hours(before, now)));
    let parts: Vec<String> = money.chain(hours).collect();
    if parts.is_empty() {
        "Nothing it weighs moved since the period before.".to_owned()
    } else {
        format!("Since the period before: {}", parts.join(" · "))
    }
}

/// What the class lost since the period before, or nothing where it lost neither persons nor rent.
fn breaking_up(breakup: &ClassBreakup) -> Option<String> {
    let persons = human_numbers::grouped(breakup.fell_out.into());
    let hours = human_numbers::micro_hours_to_hour(breakup.imperial_rent_lost_micros.into());
    match (breakup.fell_out > 0, breakup.imperial_rent_lost_micros > 0) {
        (true, true) => Some(format!(
            "Breaking up: {persons} fewer persons than the period before, and {hours} fewer hours of \
             imperial rent."
        )),
        (true, false) => Some(format!(
            "Breaking up: {persons} fewer persons than the period before."
        )),
        (false, true) => Some(format!(
            "Its bribe is thinning: {hours} fewer hours of imperial rent than the period before, and \
             no fewer persons yet."
        )),
        (false, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use babylon_persistence::observer_reader::{
        ClassBreakup, ClassNode, ClassOrientation, ClassRelation, ClassSurvival, MovementStanding,
        SurvivalWeighing,
    };

    use bevy::prelude::*;

    use babylon_persistence::observer_reader::PublicClassGraph;

    use super::{
        panel_corner, panel_text, pinned_class, pinned_text, NOT_WEIGHED, PANEL_GAP, WITHHELD,
    };
    use crate::class_graph::read::ClassGraph;

    const DOLLAR: u64 = 1_000_000;

    fn weighing() -> SurvivalWeighing {
        SurvivalWeighing {
            rent_share_micros: 1_000 * DOLLAR,
            social_wage_micros: 2_000 * DOLLAR,
            won_raise_micros: 500 * DOLLAR,
            comforts_micros: 3_000 * DOLLAR,
            strike_pay_micros: 400 * DOLLAR,
            organization_hours: 30,
            repression_hours: 40,
        }
    }

    fn proletariat(survival: Option<ClassSurvival>) -> ClassNode {
        ClassNode {
            relation: ClassRelation::Proletariat,
            households: 4,
            persons: 1_225,
            hours: 0,
            income_micros: 0,
            hours_commanded_micros: 0,
            hours_unknown_micros: 0,
            units_unmeasured_micros: 0,
            imperial_rent_micros: None,
            survival,
            banded: None,
            orientation: ClassOrientation {
                unread: 0,
                liberal: 1_000,
                revolutionary: 0,
                fascist: 200,
                stranded: 25,
            },
        }
    }

    fn weighed(movement: MovementStanding, before: Option<SurvivalWeighing>) -> ClassNode {
        proletariat(Some(ClassSurvival {
            now: weighing(),
            before,
            won_raise_in_rent_micros: 125 * DOLLAR,
            breakup: None,
            movement,
        }))
    }

    #[test]
    fn the_panel_shows_both_sides_as_the_households_weigh_them() {
        let text = panel_text(&weighed(MovementStanding::Proven, None), false);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Proletariat · who survives how");
        // The won raise counts on the order's side past the part the rent share holds already.
        assert_eq!(
            lines[1],
            "Going along keeps $3,375: rent share $1,000 + social wage $2,000 + won raise past \
             the rent share $375"
        );
        // q = min(1, O ÷ R) = 30 ÷ 40 of the strike pay survives repression.
        assert_eq!(
            lines[2],
            "With the movement: strike pay and shared food $400, $300 after repression (its members gave 30 h \
             against the 40 paid hours the forces spent against it), beside $3,000 in comforts \
             kept"
        );
        assert_eq!(
            lines[3],
            "Won raise $500: $125 out of imperial rent, $375 out of the owners' profit"
        );
        assert_eq!(
            lines[4],
            "Only a household with a member on the roster can weigh the movement."
        );
        assert_eq!(
            lines[5],
            "Persons: 1,000 liberal · 0 revolutionary · 200 fascist · 25 stranded"
        );
        assert_eq!(
            lines[6],
            "No period before was weighed to set these against."
        );
        assert!(lines[7].starts_with("Sums over the households whose persons stand in the class"));
        assert_eq!(lines.len(), 8);
    }

    #[test]
    fn the_panel_says_what_moved_since_the_period_before() {
        let before = SurvivalWeighing {
            rent_share_micros: 900 * DOLLAR,
            social_wage_micros: 2_100 * DOLLAR,
            won_raise_micros: 500 * DOLLAR,
            comforts_micros: 3_000 * DOLLAR,
            strike_pay_micros: 0,
            organization_hours: 10,
            repression_hours: 40,
        };
        let text = panel_text(&weighed(MovementStanding::Proven, Some(before)), false);
        assert!(
            text.contains(
                "Since the period before: rent share +$100 · social wage -$100 · strike pay and shared food \
                 +$400 · hours its members gave +20 h"
            ),
            "{text}"
        );
        let still = panel_text(&weighed(MovementStanding::Proven, Some(weighing())), false);
        assert!(still.contains("Nothing it weighs moved since the period before."));
    }

    #[test]
    fn the_panel_says_what_the_class_lost_and_is_silent_where_it_lost_nothing() {
        let lost = |fell_out, hours: u64| {
            let mut class = weighed(MovementStanding::Proven, None);
            let survival = class.survival.as_mut().expect("the class was weighed");
            survival.breakup = Some(ClassBreakup {
                fell_out,
                imperial_rent_lost_micros: hours * 1_000_000,
            });
            panel_text(&class, false)
        };
        assert!(lost(8_860, 1_200).contains(
            "Breaking up: 8,860 fewer persons than the period before, and 1,200 fewer hours of \
             imperial rent."
        ));
        assert!(lost(8_860, 0).contains("Breaking up: 8,860 fewer persons than the period before."));
        assert!(lost(0, 1_200).contains(
            "Its bribe is thinning: 1,200 fewer hours of imperial rent than the period before, and \
             no fewer persons yet."
        ));
        let whole = lost(0, 0);
        assert!(!whole.contains("Breaking up") && !whole.contains("bribe is thinning"));
    }

    #[test]
    fn an_unproven_or_absent_movement_says_no_household_can_turn() {
        let unproven = panel_text(&weighed(MovementStanding::Unproven, None), false);
        assert!(unproven.contains(
            "Its strike pay and shared food count for nothing yet: until the organization comes through a fight \
             with the State, no household can turn revolutionary."
        ));
        let none = panel_text(&weighed(MovementStanding::NoOrganization, None), false);
        assert!(none.contains("No organization: no household can turn revolutionary."));
        assert!(!none.contains("With the movement"));
    }

    #[test]
    fn no_repression_leaves_the_whole_strike_pay() {
        let class = proletariat(Some(ClassSurvival {
            now: SurvivalWeighing {
                repression_hours: 0,
                won_raise_micros: 0,
                ..weighing()
            },
            before: None,
            won_raise_in_rent_micros: 0,
            breakup: None,
            movement: MovementStanding::Proven,
        }));
        let text = panel_text(&class, false);
        assert!(text.contains(
            "With the movement: strike pay and shared food $400, all of it after repression (no paid hour was \
             spent against it), beside $3,000 in comforts kept"
        ));
        assert!(text.contains("Going along keeps $3,000: rent share $1,000 + social wage $2,000"));
        assert!(!text.contains("Won raise"), "no raise, no line");
    }

    #[test]
    fn the_known_only_view_withholds_every_figure() {
        let text = panel_text(&weighed(MovementStanding::Proven, None), true);
        assert_eq!(text, format!("Proletariat · who survives how\n{WITHHELD}"));
    }

    #[test]
    fn a_period_kept_before_the_weighing_says_so_and_still_counts_its_persons() {
        let text = panel_text(&proletariat(None), false);
        assert_eq!(
            text,
            format!(
                "Proletariat · who survives how\n{NOT_WEIGHED}\nPersons: 1,000 liberal · 0 \
                 revolutionary · 200 fascist · 25 stranded"
            )
        );
    }

    #[test]
    fn the_panel_hangs_under_the_pinned_label_or_over_it_where_no_room_is_left() {
        let bounds = Vec2::new(1000.0, 600.0);
        let size = Vec2::new(300.0, 200.0);
        let label = Rect::new(680.0, 100.0, 980.0, 160.0);
        assert_eq!(
            panel_corner(label, size, bounds),
            Vec2::new(680.0, 160.0 + PANEL_GAP),
            "under the label, its left edge on the label's"
        );
        let low = Rect::new(680.0, 450.0, 980.0, 510.0);
        assert_eq!(
            panel_corner(low, size, bounds),
            Vec2::new(680.0, 450.0 - PANEL_GAP - 200.0),
            "over a label too low to hang under"
        );
        // Wider than the room right of the label: it moves left inside the scene.
        let wide = Vec2::new(500.0, 100.0);
        assert_eq!(panel_corner(label, wide, bounds).x, 500.0);
        // Taller than the scene either way: it keeps its top on the scene's.
        assert_eq!(panel_corner(low, Vec2::new(300.0, 700.0), bounds).y, 0.0);
    }

    #[test]
    fn only_a_class_node_has_a_panel() {
        assert_eq!(
            pinned_class("class:labour-aristocracy"),
            Some(ClassRelation::LabourAristocracy)
        );
        assert_eq!(pinned_class("owner:forge-motor"), None);
        assert_eq!(pinned_class("workforce:manufacturing:in-county"), None);
    }

    #[test]
    fn persons_not_yet_read_are_counted_apart() {
        let mut class = proletariat(None);
        class.orientation.unread = 7;
        assert!(panel_text(&class, false).ends_with(" · 7 not yet read"));
    }

    fn public(classes: Vec<ClassNode>) -> ClassGraph {
        ClassGraph::Public(PublicClassGraph {
            county: crate::class_graph::read::wayne(),
            households: 4,
            classes,
            withheld_classes: Vec::new(),
            workforces: Vec::new(),
            withheld_groups: 0,
            owners: None,
            withheld_owners: 0,
            links: Vec::new(),
        })
    }

    #[test]
    fn a_pinned_class_label_shows_its_panel_and_any_other_label_none() {
        let graph = public(vec![weighed(MovementStanding::Proven, None)]);
        let id = crate::classes::mapping::class_id(ClassRelation::Proletariat);
        // The public reading withholds the weighing whatever the node carries.
        assert_eq!(
            pinned_text(&graph, &id).as_deref(),
            Some(panel_text(&weighed(MovementStanding::Proven, None), true).as_str())
        );
        assert!(pinned_text(&graph, &id)
            .expect("the panel")
            .ends_with(WITHHELD));
        // A class the reading does not hold, and a node that is no class, show no panel.
        let absent = crate::classes::mapping::class_id(ClassRelation::Lumpen);
        assert_eq!(pinned_text(&graph, &absent), None);
        assert_eq!(pinned_text(&graph, "workforce-26163-x"), None);
    }
}
