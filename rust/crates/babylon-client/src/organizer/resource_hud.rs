//! Shared, dated resource chips over authenticated organizer disclosures.

use super::ui;
use super::workspace::{self, ResourceSummary};
use super::OrganizerClient;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{
    cut_images, ColorToken, CutFace, CutFrameSpec, Glyph, PrintedGlyph, CUT_SM, STROKE_FRAME,
};
use bevy::prelude::*;

/// Stable interface-tour anchor for the shared resource strip.
#[derive(Component)]
pub(crate) struct ResourceHud;

/// Labeled readings remain distinct from the costs of a draft action.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResourceChip {
    Cash,
    OrganizerHours,
    HouseholdTime,
}

#[derive(Component)]
struct Amount(ResourceChip);
#[derive(Component)]
struct Period(ResourceChip);

/// What a chip shows for a figure the world has not disclosed: never a zero.
const UNKNOWN: &str = "Not known yet";
const WHEN_A_PERIOD_CLOSES: &str = "we learn it when a period closes";

/// The time a balance is of.
fn as_of(period: u64) -> String {
    if period == 0 {
        "to begin with".into()
    } else {
        format!("when period {period} closed")
    }
}

impl ResourceChip {
    fn label(self) -> &'static str {
        match self {
            Self::Cash => "Cash",
            Self::OrganizerHours => "Organizer-hours",
            Self::HouseholdTime => "Household time",
        }
    }
    const fn ink(self) -> ColorToken {
        match self {
            Self::Cash => ColorToken::Gold,
            Self::OrganizerHours => ColorToken::EvDerived,
            Self::HouseholdTime => ColorToken::Violet,
        }
    }
    const fn color(self) -> Color {
        theme::play(self.ink())
    }
    const fn glyph(self) -> Glyph {
        match self {
            Self::Cash => Glyph::Coin,
            Self::OrganizerHours => Glyph::Clock,
            Self::HouseholdTime => Glyph::House,
        }
    }
    fn reading(self, means: Option<ResourceSummary>, viewed_period: u64) -> (String, String) {
        let Some(means) = means else {
            return (
                UNKNOWN.into(),
                if self == Self::HouseholdTime {
                    WHEN_A_PERIOD_CLOSES.into()
                } else {
                    format!("period {viewed_period} is not read yet")
                },
            );
        };
        match self {
            Self::Cash => (
                means
                    .cash_micros
                    .map_or_else(|| UNKNOWN.into(), crate::human_numbers::currency_to_cent),
                as_of(means.period),
            ),
            Self::OrganizerHours => (
                format!(
                    "{} h promised",
                    crate::observer_ui::grouped(means.organizer_hours)
                ),
                means.standing_hours.map_or_else(
                    || "each period, to our work outside".into(),
                    |hours| format!("of our {} a period", crate::observer_ui::grouped(hours)),
                ),
            ),
            Self::HouseholdTime => means.shared_time.map_or_else(
                || (UNKNOWN.into(), WHEN_A_PERIOD_CLOSES.into()),
                |(period, hours)| {
                    (
                        format!("{} h left", crate::observer_ui::grouped(hours)),
                        format!("when period {period} closed"),
                    )
                },
            ),
        }
    }
}

/// Spawn the same strip in the organizer, its inspectors and connected shell.
pub(crate) fn spawn(parent: &mut ChildSpawnerCommands) -> Entity {
    parent
        .spawn((
            ResourceHud,
            Name::new("wayne.resources"),
            Node {
                width: percent(100),
                height: px(60),
                column_gap: px(8),
                flex_shrink: 0.0,
                min_width: px(0),
                ..default()
            },
        ))
        .with_children(|row| {
            for chip in [
                ResourceChip::Cash,
                ResourceChip::OrganizerHours,
                ResourceChip::HouseholdTime,
            ] {
                let mut place = lay_out::filling(lay_out::rank(8.0));
                place.padding = UiRect::axes(px(9), px(2));
                row.spawn((
                    place,
                    cut_images::frame(CutFrameSpec::new(
                        CUT_SM,
                        STROKE_FRAME,
                        chip.ink(),
                        ColorToken::Chrome4,
                        CutFace::Fill(ColorToken::Field),
                    )),
                    DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                ))
                .with_children(|card| {
                    card.spawn((
                        lay_out::glyph_place(32.0),
                        PrintedGlyph {
                            glyph: chip.glyph(),
                            ink: chip.ink(),
                        },
                        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                        Pickable::IGNORE,
                    ));
                    card.spawn(ui::text(format!("{}  ", chip.label()), 12.0, chip.color()))
                        .insert((
                            chip,
                            lay_out::standing_full(lay_out::filling(lay_out::file(0.0))),
                        ))
                        .with_children(|text| {
                            text.spawn((
                                TextSpan::new(UNKNOWN),
                                Amount(chip),
                                TextFont {
                                    font_size: FontSize::Px(AMOUNT),
                                    weight: FontWeight::SEMIBOLD,
                                    ..default()
                                },
                                TextColor(theme::PAPER),
                                ObserverFontRole::Display,
                            ));
                            text.spawn((
                                TextSpan::new(""),
                                Period(chip),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(theme::GRAY),
                                ObserverFontRole::Body,
                            ));
                        });
                });
            }
        })
        .id()
}

/// How large an amount is set, and how large one too long for its chip is.
const AMOUNT: f32 = 18.0;
const MIDDLING_AMOUNT: f32 = 14.0;
const LONG_AMOUNT: f32 = 11.0;

/// The size of an amount: every digit is shown, so a long one is set smaller and never cut.
fn amount_size(value: &str) -> f32 {
    match value.chars().count() {
        0..=14 => AMOUNT,
        15..=30 => MIDDLING_AMOUNT,
        _ => LONG_AMOUNT,
    }
}

fn paint(
    client: Option<Res<OrganizerClient>>,
    session: Res<ObserverSession>,
    mut roots: Query<&mut Node, With<ResourceHud>>,
    mut amounts: Query<(&Amount, &mut TextSpan, &mut TextFont), Without<Period>>,
    mut periods: Query<(&Period, &mut TextSpan), Without<Amount>>,
    mut places: Query<(&ResourceChip, &mut Node), Without<ResourceHud>>,
) {
    for mut node in &mut roots {
        let display = if session.organizer_enabled {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let means = client
        .as_deref()
        .and_then(|client| workspace::resources(client, &session));
    for (amount, mut span, mut font) in &mut amounts {
        let (value, _) = amount.0.reading(means, session.viewed_tick);
        if span.0 != value {
            font.font_size = FontSize::Px(amount_size(&value));
            span.0 = value;
        }
    }
    for (chip, mut place) in &mut places {
        let (value, _) = chip.reading(means, session.viewed_tick);
        // An amount of a usual length stands midway; one that needs every line starts at the top.
        let drop = px(if amount_size(&value) > LONG_AMOUNT {
            9.0
        } else {
            0.0
        });
        if place.padding.top != drop {
            place.padding.top = drop;
        }
    }
    for (period, mut span) in &mut periods {
        let (_, caption) = period.0.reading(means, session.viewed_tick);
        let value = format!("\n{caption}");
        if span.0 != value {
            span.0 = value;
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, paint.in_set(ObserverSet::Paint));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_stale_resources_never_turn_into_zero_or_future_capacity() {
        let (client, mut session) = super::super::tests::ready();
        session.viewed_tick = 2;
        let means = workspace::resources(&client, &session);
        assert!(
            means.is_none(),
            "historical inspection cannot spend retained live resources"
        );
        for chip in [
            ResourceChip::Cash,
            ResourceChip::OrganizerHours,
            ResourceChip::HouseholdTime,
        ] {
            let (amount, caption) = chip.reading(means, session.viewed_tick);
            assert_eq!(amount, UNKNOWN, "missing {chip:?} is never zero");
            assert!(!caption.is_empty(), "{chip:?} says when it is known");
        }
        let (_, caption) = ResourceChip::HouseholdTime.reading(None, 2);
        assert!(
            caption.contains("when a period closes"),
            "household hours are a dated reading"
        );
    }

    #[test]
    fn exact_resource_extremes_remain_dated_and_separate_from_action_costs() {
        let means = ResourceSummary {
            period: 3,
            cash_micros: Some(i128::MIN),
            organizer_hours: u64::MAX,
            standing_hours: Some(8),
            standing_authorized: true,
            shared_time: Some((3, u64::MAX)),
        };
        let (cash, _) = ResourceChip::Cash.reading(Some(means), 3);
        assert_eq!(
            cash, "-$170,141,183,460,469,231,731,687,303,715,884.11",
            "the balance to the cent"
        );
        let (hours, _) = ResourceChip::OrganizerHours.reading(Some(means), 3);
        assert_eq!(
            hours, "18,446,744,073,709,551,615 h promised",
            "exact organizer pledge"
        );
        let (household, period) = ResourceChip::HouseholdTime.reading(Some(means), 3);
        assert!(
            household.ends_with("h left"),
            "what was left of it: {household}"
        );
        assert_eq!(
            period, "when period 3 closed",
            "reading is never a future allowance"
        );
    }
}
