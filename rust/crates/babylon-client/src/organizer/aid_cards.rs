//! A gift under review as cards: one sentence that says what may go and to whom, then the food, the money, the people
//! who get it and what comes after. A figure the view does not carry is stated as not known (UI-07).

use super::action_style;
use super::presentation;
use super::sheets::{self, Sheet, FOUR_IN_A_ROW};
use super::ui::{self, DetailControls};
use super::{partner_copy, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use babylon_interface::theme::{Glyph, SheetLight};
use babylon_persistence::runtime_session::{
    OrganizerAidFoodPreview, OrganizerAidFunding, OrganizerAidRouteStage,
    OrganizerAidTransportPreview, OrganizerAllocation, OrganizerChoice, OrganizerGiftConsent,
    OrganizerMaterialAidPreview, OrganizerView,
};
use bevy::prelude::*;

/// A gift as the player set it: which practice, how much, and the period it plays out in.
#[derive(Clone, Copy)]
struct Gift {
    choice: OrganizerChoice,
    food: u64,
    cash_micros: i128,
    period: u64,
}

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    cards: Vec<Sheet>,
}

impl Shown {
    /// Every word of the board, a card to a line.
    #[cfg(test)]
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone()];
        words.extend(self.cards.iter().map(Sheet::words));
        words.join("\n")
    }
}

/// The food the givers can spare beyond their own need.
const fn spare(food: &OrganizerAidFoodPreview) -> u64 {
    food.donor_stock.saturating_sub(food.own_need)
}

/// What may go, in one sentence.
fn lead(gift: Gift, terms: &OrganizerMaterialAidPreview, to: &str) -> String {
    let spared = terms.food.as_ref().map_or(0, spare);
    let food = match gift.food.min(spared) {
        0 => None,
        most if most < gift.food => Some(format!(
            "{} of the {}",
            most,
            presentation::parcels(gift.food)
        )),
        most => Some(presentation::parcels(most)),
    };
    let cash = (gift.cash_micros > 0).then(|| human_numbers::money(gift.cash_micros));
    match (food, cash) {
        (Some(food), Some(cash)) => format!("Up to {food} and {cash} go to {to}."),
        (Some(food), None) => format!("Up to {food} go to {to}."),
        (None, Some(cash)) if gift.food > 0 => {
            format!("Up to {cash} goes to {to}, but no food: the people who give it have none to spare.")
        }
        (None, Some(cash)) => format!("Up to {cash} goes to {to}."),
        (None, None) if gift.food > 0 => {
            "Nothing would go now: the people who give the food have none to spare.".into()
        }
        (None, None) => "This plan sends nothing yet. Set the food or the money first.".into(),
    }
}

fn card(gift: Gift, name: String, lines: Vec<(Glyph, String)>) -> Sheet {
    Sheet {
        lines,
        ..Sheet::named(action_style::stock(gift.choice), name)
    }
}

/// The food: what the givers have, what they need themselves, and what sending it takes.
fn food(gift: Gift, terms: &OrganizerMaterialAidPreview) -> Sheet {
    let Some(food) = &terms.food else {
        return Sheet {
            light: SheetLight::Shaded,
            ..card(
                gift,
                "No food".into(),
                vec![(Glyph::Lens, "We can't send food.".into())],
            )
        };
    };
    let mut lines = vec![(
        Glyph::Bowl,
        format!(
            "The people who give it have {}, need {} and can spare {}.",
            crate::observer_ui::grouped(food.donor_stock),
            crate::observer_ui::grouped(food.own_need),
            crate::observer_ui::grouped(spare(food))
        ),
    )];
    lines.push((
        Glyph::Clock,
        food.time.as_ref().map_or_else(
            || {
                format!(
                    "Sending takes them {} for each. We don't know yet how many they have.",
                    presentation::hour_count(food.fulfillment_hours_per_unit)
                )
            },
            |time| {
                format!(
                    "Sending takes them {} for each. They had {} left in period {}.",
                    presentation::hour_count(food.fulfillment_hours_per_unit),
                    crate::observer_ui::grouped(time.remaining_hours),
                    time.period
                )
            },
        ),
    ));
    lines.push((
        Glyph::Crate,
        format!(
            "One gift is at most {}, of {} grams each.",
            crate::observer_ui::grouped(terms.maximum_quantity),
            crate::observer_ui::grouped(food.grams_per_unit)
        ),
    ));
    if let Some(offer) = &food.ordinary_offer {
        lines.push((
            Glyph::Coin,
            format!(
                "Food like it sells for {} a parcel. A gift has no price.",
                human_numbers::money(offer.unit_price)
            ),
        ));
    }
    card(gift, presentation::parcels(gift.food), lines)
}

/// The money: who pays, the most we may give, and when they can spend it.
fn money(gift: Gift, terms: &OrganizerMaterialAidPreview) -> Sheet {
    let most = human_numbers::money(terms.maximum_cash_micros);
    let pays = match terms.funding {
        OrganizerAidFunding::Unavailable => "There's no money for it.".into(),
        OrganizerAidFunding::Mandated => {
            format!("Another group pays up to {most}, and we don't know how much it has.")
        }
        OrganizerAidFunding::Organization { cash_micros } => {
            let ours = human_numbers::money(cash_micros);
            if cash_micros < terms.maximum_cash_micros {
                format!("We have {ours}, and that's the most we can give.")
            } else {
                format!("We have {ours}, and can give up to {most} of it.")
            }
        }
    };
    let mut lines = vec![(Glyph::Coin, pays)];
    lines.push(match terms.cash_receiving_consent {
        OrganizerGiftConsent::Refuse => (Glyph::Lock, "They won't take money.".into()),
        OrganizerGiftConsent::Accept => (
            Glyph::Hourglass,
            gift.period.checked_add(1).map_or_else(
                || "They'd take it, but the game ends before they could spend it.".into(),
                |next| {
                    format!(
                        "They'd take it. It comes after period {}'s own payments, to spend from period {next}.",
                        gift.period
                    )
                },
            ),
        ),
    });
    card(
        gift,
        format!("{} in money", human_numbers::money(gift.cash_micros)),
        lines,
    )
}

/// The people who get it, whether they'd take it, and how it reaches them.
fn recipient(
    gift: Gift,
    view: &OrganizerView,
    terms: &OrganizerMaterialAidPreview,
    to: &str,
) -> Sheet {
    let mut lines = vec![(
        Glyph::House,
        format!(
            "{}.",
            partner_copy::aid_food_report(view, terms).trim_end_matches('.')
        ),
    )];
    lines.push(match terms.receiving_consent {
        OrganizerGiftConsent::Accept => (Glyph::People, "They've said they'd take food.".into()),
        OrganizerGiftConsent::Refuse => (Glyph::Lock, "They've said they won't take food.".into()),
    });
    match terms.food.as_ref().map(|food| (food, &food.transport)) {
        None => {}
        Some((_, OrganizerAidTransportPreview::Local)) => lines.push((
            Glyph::Hourglass,
            format!(
                "It can reach them in period {}, if there's food to spare and there are hours for it.",
                gift.period
            ),
        )),
        Some((food, OrganizerAidTransportPreview::Routed { stages, .. })) => {
            lines.push((Glyph::Hourglass, arrival(stages)));
            let load = gift.food.saturating_mul(food.grams_per_unit);
            lines.push((Glyph::Crate, road(stages, load)));
        }
    }
    card(gift, to.to_owned(), lines)
}

/// The road a gift of `load` grams takes: how much of it gets lost, and whether there is room for it.
fn road(stages: &[OrganizerAidRouteStage], load: u64) -> String {
    let whole = stages.iter().fold(1.0, |left, stage| {
        left * (1.0 - f64::from(stage.loss_ppm) / 1_000_000.0)
    });
    let tenths = ((1.0 - whole) * 1_000.0).round() / 10.0;
    let lost = if tenths > 0.0 {
        format!("About {tenths}% of what we send gets lost on the way. ")
    } else {
        String::new()
    };
    let room = stages
        .iter()
        .flat_map(|stage| &stage.capacities)
        .map(|capacity| capacity.remaining_grams)
        .try_fold(None, |least: Option<u64>, room| {
            room.map(|room| Some(least.map_or(room, |least| least.min(room))))
        });
    let room = match room {
        None => "We don't know yet how much room the road will have.".to_owned(),
        Some(Some(room)) if room < load => format!(
            "The road has room for only {} grams of it.",
            crate::observer_ui::grouped(room)
        ),
        Some(_) => {
            "There's room for it on the road now, but businesses' freight can still take it."
                .to_owned()
        }
    };
    format!("{lost}{room}")
}

fn arrival(stages: &[OrganizerAidRouteStage]) -> String {
    stages
        .last()
        .and_then(|stage| {
            stage
                .departure_period
                .checked_add(u64::from(stage.travel_periods))
        })
        .map_or_else(
            || "We don't know yet when it would get there.".into(),
            |period| {
                format!("It gets there in period {period} at the earliest, and it may be late.")
            },
        )
}

/// What comes after the gift, and what stays where it is.
fn after(gift: Gift, terms: &OrganizerMaterialAidPreview, routine: &str) -> Sheet {
    card(
        gift,
        "After that".into(),
        vec![
            (
                Glyph::Speech,
                "Once money arrives or the food is eaten, we ask them once whether they'll work with us. It's their own choice."
                    .into(),
            ),
            (
                Glyph::Clock,
                format!(
                    "Working with them takes {} of ours, if we have them then.",
                    presentation::organizer_hours(terms.coordination_hours)
                ),
            ),
            (Glyph::Tin, routine.to_owned()),
        ],
    )
}

/// The gift the player reviews or has set, or `None` where the plan is something else.
fn gift(client: &OrganizerClient) -> Option<Gift> {
    let (choice, allocation, period) = client
        .commitment
        .as_ref()
        .map(|set| {
            (
                set.command.choice,
                set.command.allocation,
                set.resolves_period,
            )
        })
        .or_else(|| {
            client
                .preview
                .as_ref()
                .map(|plan| (plan.choice, plan.allocation, plan.resolves_period))
        })?;
    let OrganizerAllocation::Aid {
        food_quantity,
        cash_micros,
    } = allocation
    else {
        return None;
    };
    Some(Gift {
        choice,
        food: food_quantity,
        cash_micros,
        period,
    })
}

/// What the board shows of the gift under review, or `None` where there is none or its terms aren't known.
pub(super) fn shown(client: &OrganizerClient) -> Option<Shown> {
    let gift = gift(client)?;
    let view = client.view.as_ref()?;
    let terms = client.aid_preview(gift.choice)?;
    let to = &presentation::aid_recipient(view, terms)?.partner_label;
    let routine = if view.standing.authorized {
        "Our neighborhood work waits this once."
    } else {
        "Our neighborhood routine stays paused."
    };
    Some(Shown {
        lead: lead(gift, terms, to),
        cards: vec![
            food(gift, terms),
            money(gift, terms),
            recipient(gift, view, terms, to),
            after(gift, terms, routine),
        ],
    })
}

/// The board, laid again when what it shows changes.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty board above the plan's paper, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Review),
        Head::default(),
    ));
}

fn lay(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if heads.is_empty() || !(client.is_changed() || session.is_changed()) {
        return;
    }
    let shown = (session.viewed_tick == session.durable_tick)
        .then(|| shown(&client))
        .flatten();
    for (entity, mut head) in &mut heads {
        if head.laid == shown {
            continue;
        }
        head.laid.clone_from(&shown);
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|head| {
                if let Some(shown) = &shown {
                    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
                        .insert(ObserverFontRole::Display);
                    sheets::lay(head, FOUR_IN_A_ROW, &shown.cards);
                }
            });
    }
}

/// Every word painted on the board, a text to a line.
#[cfg(test)]
pub(super) fn painted(world: &mut World) -> String {
    let heads: Vec<_> = world
        .query_filtered::<Entity, With<Head>>()
        .iter(world)
        .collect();
    let mut texts = world.query::<&Text>();
    let mut waiting: Vec<_> = heads.into_iter().rev().collect();
    let mut words = Vec::new();
    while let Some(entity) = waiting.pop() {
        if let Ok(text) = texts.get(world, entity) {
            words.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            waiting.extend(children.iter().rev());
        }
    }
    words.join("\n")
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, lay.in_set(ObserverSet::Paint));
}
