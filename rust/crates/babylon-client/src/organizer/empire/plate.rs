//! Lays the head on its dark plate: the engraving, the eyes and the teeth over it, Φ in the great socket and between
//! the teeth, and the words at its sides. A box over each part tells its figures.

use std::cmp::Ordering;

use babylon_interface::kit::card_table;
use babylon_interface::kit::{
    ImperialRent, TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems,
};
use babylon_interface::theme::{
    text, CardPrints, ColorToken, InterfaceFonts, Theme, ToothPrint, TypeStyle,
};
use bevy::prelude::*;

use super::page;
use super::places::{self, Eye, Eyes, Set, ENGRAVED, PLATE};
use super::reading::{self, Loss};
use super::{Head, Sight, Tooth, ToothKind};
use crate::glance::named;
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::organizer::region_names;
use crate::organizer::ui::{self, DetailControls};
use crate::organizer::{OrganizerClient, OrganizerInspector};
use crate::tooltip::{self, Composed, Span};

/// Where the names of the row in the jaws are listed: the right end of the hours, the left end of the names, the
/// height of the first and the step to the next.
const LIST: (f32, f32, f32, f32) = (1068.0, 1080.0, 330.0, 22.0);
/// How wide the plate may be, in hundredths of the window's height, so that the whole head is seen at once.
const HIGHEST: f32 = 172.0;
/// The width of a line round an eye.
const EDGE: f32 = 1.2;
/// Half the height of a line of small words.
const LINE: f32 = 10.0;

/// The prefix of the boxes over the plate's parts.
const PART: &str = "empire/";
const HERE: &str = "here";
const THIRD: &str = "third";
const CROWN: &str = "crown/";
const GRIP: &str = "grip/";
const RIVAL: &str = "rival/";
const UPPER: &str = "upper/";
const LOWER: &str = "lower/";

/// What the plate is printed with.
#[derive(Clone, Copy)]
struct Press<'a> {
    theme: Theme,
    fonts: &'a InterfaceFonts,
    prints: &'a CardPrints,
}

impl Press<'_> {
    fn words(
        self,
        plate: &mut ChildSpawnerCommands,
        room: Rect,
        (style, ink): (TypeStyle, ColorToken),
        side: Justify,
        words: &str,
    ) {
        plate
            .spawn((card_table::on_sheet(PLATE, room), Pickable::IGNORE))
            .with_children(|slip| {
                slip.spawn((
                    text::text(&self.theme, self.fonts, style, ink, words),
                    TextLayout::justify(side),
                    card_table::filling(Node::default()),
                    Pickable::IGNORE,
                ));
            });
    }

    /// The name of a country, which picks it.
    fn name(self, plate: &mut ChildSpawnerCommands, room: Rect, side: Justify, sight: &Sight) {
        let (style, ink) = (TypeStyle::BodySmStrong, ColorToken::Ink);
        plate
            .spawn((card_table::on_sheet(PLATE, room), Pickable::IGNORE))
            .with_children(|slip| {
                let mut name = slip.spawn((
                    text::text(&self.theme, self.fonts, style, ink, &sight.name),
                    TextLayout::justify(side),
                    card_table::filling(Node::default()),
                ));
                if let Some(names) = sight.region.and_then(region_names::names) {
                    name.insert(named::on_dark(names));
                }
            });
    }

    /// A slip of the plate's own dark, so no line of the engraving runs through what stands on it.
    fn dark(self, plate: &mut ChildSpawnerCommands, room: Rect) {
        plate.spawn((
            card_table::on_sheet(PLATE, room),
            BackgroundColor(self.theme.color(ColorToken::Field)),
            Pickable::IGNORE,
        ));
    }

    /// Words on such a slip.
    fn slip(
        self,
        plate: &mut ChildSpawnerCommands,
        room: Rect,
        style: (TypeStyle, ColorToken),
        words: &str,
    ) {
        self.dark(plate, room);
        self.words(plate, room, style, Justify::Center, words);
    }

    /// A small eye: gold on the crown, red between the jaws, bone outside the head. Its ring is the hours given, the
    /// light in it what comes back of them, and the light round it what some get beyond their own. A country that has
    /// broken away leaves its place in the mouth empty.
    fn eye(self, plate: &mut ChildSpawnerCommands, eye: &Eye, iris: ColorToken, free: bool) {
        let dark = ColorToken::Field;
        let (white, ring, pupil) = (eye.white, eye.ring, eye.pupil);
        let mut spots = if free {
            vec![(white, ColorToken::Ember), (white - EDGE, dark)]
        } else {
            vec![(white, iris), (white - EDGE, dark)]
        };
        if !free {
            spots.extend([
                (eye.past, iris),
                (ring, ColorToken::Ink),
                (ring - EDGE, dark),
                (pupil.min(ring - EDGE), iris),
            ]);
        }
        for (radius, ink) in spots {
            let room = Rect::from_center_half_size(eye.middle, Vec2::splat(radius));
            let mut spot = self.prints.disc();
            spot.color = self.theme.color(ink);
            plate.spawn((card_table::on_sheet(PLATE, room), spot, Pickable::IGNORE));
        }
    }

    /// Φ of `sight`, burning at `room`.
    fn sign(
        plate: &mut ChildSpawnerCommands,
        room: Rect,
        sight: &Sight,
        (bright, lost): (f32, f32),
    ) {
        plate.spawn((
            card_table::on_sheet(PLATE, room),
            ImperialRent {
                worked: sight.given,
                worth: sight.worth(),
                bright,
                lost,
            },
            Pickable::IGNORE,
        ));
    }

    /// The box of `part` opens over `room`.
    fn over(plate: &mut ChildSpawnerCommands, room: Rect, part: impl std::fmt::Display) {
        plate.spawn((
            card_table::on_sheet(PLATE, room),
            TooltipAnchor(TooltipKey::new(format!("{PART}{part}"))),
        ));
    }

    fn jaw(self, plate: &mut ChildSpawnerCommands, teeth: &[Tooth], places: &[Set]) {
        for (tooth, set) in teeth.iter().zip(places) {
            if tooth.hours == 0 {
                continue;
            }
            let mut print = self.prints.tooth(match tooth.kind {
                ToothKind::Abroad => ToothPrint::Hatched,
                ToothKind::Here => ToothPrint::Bone,
                ToothKind::Got | ToothKind::GotAbroad => ToothPrint::Gold,
            });
            print.flip_y = matches!(tooth.kind, ToothKind::Got | ToothKind::GotAbroad);
            plate.spawn((
                card_table::on_sheet(PLATE, set.place),
                print,
                Pickable::IGNORE,
            ));
        }
    }

    fn rule(self, plate: &mut ChildSpawnerCommands, from: Vec2, to: Vec2, ink: ColorToken) {
        let along = to - from;
        let room = Rect::from_center_size(from.midpoint(to), Vec2::new(along.length(), 0.0));
        // The dark on either side of the line keeps it clear of the engraver's own.
        for (height, ink) in [(4.0, ColorToken::Field), (1.0, ink)] {
            plate.spawn((
                card_table::high(card_table::on_sheet(PLATE, room), height),
                UiTransform::from_rotation(Rot2::radians(along.to_angle())),
                BackgroundColor(self.theme.color(ink)),
                Pickable::IGNORE,
            ));
        }
    }

    /// What the plate says at its upper left, and along its foot.
    fn sentence(self, plate: &mut ChildSpawnerCommands) {
        for (room, side, style, words) in [
            (
                Rect::new(42.0, 36.0, 286.0, 60.0),
                Justify::Left,
                (TypeStyle::BodyStrong, ColorToken::Gold),
                "Φ = W \u{2212} V",
            ),
            (
                Rect::new(42.0, 66.0, 290.0, 142.0),
                Justify::Left,
                (TypeStyle::Caption, ColorToken::InkMuted),
                "V, the ring, is every hour worked for a wage, at work and at home. W, the light, is what that wage is worth at the world's average pay. Φ counts the people who are paid past what they give.",
            ),
            (
                Rect::new(243.0, 642.0, 1083.0, 682.0),
                Justify::Center,
                (TypeStyle::Caption, ColorToken::InkMuted),
                "The jaws don't hold the same. China and Russia stand outside them, and the world's average pay also counts the hours of people who work for themselves and of homes where nobody has a job. What owners keep is in neither jaw.",
            ),
        ] {
            self.words(plate, room, style, side, words);
        }
    }

    /// The name of each eye, and the hours of those that the plate tells beside it.
    fn names(self, plate: &mut ChildSpawnerCommands, head: &Head, eyes: &Eyes) {
        for (sight, eye) in head.crown.iter().zip(&eyes.crown) {
            let side = if eye.middle.x < PLATE.x * 0.5 + 1.0 {
                -1.0
            } else {
                1.0
            };
            let near = eye.middle.x + side * (eye.white + 8.0);
            let letters = u8::try_from(sight.name.chars().count()).unwrap_or(u8::MAX);
            let far = near + side * f32::from(letters).mul_add(7.0, 10.0);
            // The words stand by the eye's upper side, but never past the head of the plate.
            let line = (eye.middle.y - eye.white - 2.0).max(38.0);
            let row = |line: f32| Rect::new(near.min(far), line - LINE, near.max(far), line + LINE);
            self.dark(plate, row(line));
            self.name(plate, row(line), Justify::Center, sight);
            self.slip(
                plate,
                row(line + 2.0 * LINE),
                toward(sight),
                &reading::phi(sight),
            );
        }
        let (great, bitten) = places::signs();
        let mut here = format!("{}\nΦ {}", head.here.name, reading::hours(head.rent));
        let lost = head.loss.and_then(Loss::words);
        for line in lost.iter().flatten() {
            here.push('\n');
            here.push_str(line);
        }
        let mut told = vec![(
            great,
            here,
            ColorToken::Gold,
            if lost.is_some() { 88.0 } else { 44.0 },
        )];
        if let Some(third) = &head.third {
            let words = format!(
                "{}\nW \u{2212} V: {} of each hour",
                third.name,
                reading::phi(third)
            );
            told.push((bitten, words, ColorToken::CrimsonInk, 44.0));
        }
        for (sign, words, ink, height) in told {
            let middle = Vec2::new(sign.min.x + 0.12 * sign.width() - 80.0, sign.center().y);
            let slip = Rect::from_center_size(middle, Vec2::new(160.0, height));
            self.slip(plate, slip, (TypeStyle::BodySmStrong, ink), &words);
        }
        let (hours_end, names_start, first, step) = LIST;
        let mut line = first;
        let over = Rect::new(hours_end - 44.0, first - 34.0, PLATE.x - 24.0, first - 14.0);
        let muted = (TypeStyle::Caption, ColorToken::InkMuted);
        self.words(
            plate,
            over,
            muted,
            Justify::Left,
            "W \u{2212} V, of each hour they work",
        );
        for (sight, eye) in head.grip.iter().zip(&eyes.grip) {
            let row = |from: f32, to: f32| Rect::new(from, line - LINE, to, line + LINE);
            let (told, style) = if sight.free.is_some() {
                ("free".into(), (TypeStyle::BodySmStrong, ColorToken::Gold))
            } else {
                (reading::phi(sight), toward(sight))
            };
            let figure = row(hours_end - 70.0, hours_end);
            self.words(plate, figure, style, Justify::Right, &told);
            let name = row(names_start, PLATE.x - 24.0);
            self.name(plate, name, Justify::Left, sight);
            if sight.free.is_none() {
                let from = Vec2::new(hours_end - 62.0, line);
                let edge = eye.middle + (from - eye.middle).clamp_length_max(eye.white);
                self.rule(plate, from, edge, ColorToken::Crimson);
            }
            line += step;
        }
    }

    /// The rivals, outside the head: what they are, and the hours that some there give and others get.
    fn rivals(self, plate: &mut ChildSpawnerCommands, head: &Head, eyes: &Eyes) {
        let muted = (TypeStyle::Caption, ColorToken::InkMuted);
        let heading = (TypeStyle::Nameplate, ColorToken::Ink);
        let edge = PLATE.x - 24.0;
        for (room, style, words) in [
            (Rect::new(1048.0, 466.0, edge, 486.0), heading, "The rivals"),
            (
                Rect::new(1048.0, 488.0, edge, 524.0),
                muted,
                "They make machines and keep their own profit, so they stand outside the beast.",
            ),
        ] {
            self.words(plate, room, style, Justify::Left, words);
        }
        for (sight, eye) in head.rivals.iter().zip(&eyes.rivals) {
            self.eye(plate, eye, ColorToken::InkMuted, sight.free.is_some());
            let (left, middle) = (eye.middle.x + 32.0, eye.middle.y);
            let sides = format!(
                "Some give {},\nothers take {}",
                reading::hours(sight.short()),
                reading::hours(sight.beyond)
            );
            let name = Rect::new(left, middle - 28.0, left + 52.0, middle - 8.0);
            self.name(plate, name, Justify::Left, sight);
            for (room, style, words) in [
                (
                    Rect::new(left + 54.0, middle - 28.0, edge, middle - 8.0),
                    toward(sight),
                    &reading::phi(sight),
                ),
                (
                    Rect::new(left, middle - 8.0, edge, middle + 28.0),
                    muted,
                    &sides,
                ),
            ] {
                self.words(plate, room, style, Justify::Left, words);
            }
        }
    }

    /// What each jaw holds, beside it.
    fn jaws(self, plate: &mut ChildSpawnerCommands, head: &Head) {
        let strong = (TypeStyle::BodySmStrong, ColorToken::Ink);
        let heading = (TypeStyle::Nameplate, ColorToken::CrimsonInk);
        for (x, y, lines, style, words) in [
            (1048.0, 34.0, 1.0, heading, "The upper jaw gives".to_owned()),
            (
                1048.0,
                56.0,
                2.0,
                strong,
                "People in the third world, past what their pay brings back:".into(),
            ),
            (1048.0, 96.0, 1.0, strong, short(&head.grip)),
            (
                1048.0,
                122.0,
                2.0,
                strong,
                "Some people in Canada, Japan and Europe:".into(),
            ),
            (1048.0, 162.0, 1.0, strong, short(&head.crown)),
            (
                1048.0,
                188.0,
                2.0,
                strong,
                "People here who are paid less than they give:".into(),
            ),
            (
                1048.0,
                228.0,
                1.0,
                strong,
                reading::hours(head.here.short()),
            ),
            (42.0, 232.0, 1.0, heading, "The lower jaw takes".into()),
            (
                42.0,
                254.0,
                1.0,
                strong,
                "People here, past the hours they give:".into(),
            ),
            (42.0, 274.0, 1.0, strong, reading::hours(head.rent)),
            (
                42.0,
                302.0,
                1.0,
                strong,
                "People in Canada, Japan and Europe:".into(),
            ),
            (42.0, 322.0, 1.0, strong, beyond(&head.crown)),
            (
                42.0,
                350.0,
                1.0,
                strong,
                "Some people in the third world:".into(),
            ),
            (42.0, 370.0, 1.0, strong, beyond(&head.grip)),
        ] {
            let room = Rect::new(x, y, x + 252.0, y + lines * 2.0 * LINE);
            self.words(plate, room, style, Justify::Left, &words);
        }
    }

    /// Prints everything on `plate`, a node that keeps the plate's own shape.
    fn print(self, plate: &mut ChildSpawnerCommands, head: &Head) {
        let eyes = places::eyes(head);
        let (upper, lower) = places::teeth(head);
        let (great, bitten) = places::signs();
        let whole = Rect::from_corners(Vec2::ZERO, PLATE);
        plate.spawn((
            card_table::on_sheet(PLATE, whole),
            BackgroundColor(self.theme.color(ColorToken::Field)),
            Pickable::IGNORE,
        ));
        let burning = reading::burning(head.loss);
        // The fire lights the lines round it, and less of them as it dims.
        for (mut lines, ink) in [
            (self.prints.head(), self.theme.color(ColorToken::Ember)),
            (
                self.prints.firelight(),
                self.theme.color(ColorToken::Flame).with_alpha(burning.0),
            ),
        ] {
            lines.color = ink;
            plate.spawn((
                card_table::on_sheet(PLATE, ENGRAVED),
                lines,
                Pickable::IGNORE,
            ));
        }
        for eye in &eyes.crown {
            self.eye(plate, eye, ColorToken::Gold, false);
        }
        // The jaws close over what they hold, so the teeth are printed last.
        if let Some(third) = &head.third {
            Self::sign(plate, bitten, third, (0.0, 0.0));
        }
        for (sight, eye) in head.grip.iter().zip(&eyes.grip) {
            self.eye(plate, eye, ColorToken::Crimson, sight.free.is_some());
        }
        self.jaw(plate, &head.upper, &upper);
        self.jaw(plate, &head.lower, &lower);
        Self::sign(plate, great, &head.here, burning);
        self.sentence(plate);
        self.names(plate, head, &eyes);
        self.jaws(plate, head);
        self.rivals(plate, head, &eyes);
        Self::boxes(plate, head, &eyes, (&upper, &lower));
    }

    /// The boxes over the parts. A tooth's opens over the eye it bites, so the eyes come first.
    fn boxes(
        plate: &mut ChildSpawnerCommands,
        head: &Head,
        eyes: &Eyes,
        (upper, lower): (&[Set], &[Set]),
    ) {
        let (great, bitten) = places::signs();
        Self::over(plate, great.inflate(-0.2 * great.width()), HERE);
        if head.third.is_some() {
            Self::over(plate, bitten.inflate(-0.2 * bitten.width()), THIRD);
        }
        for (row, part) in [
            (&eyes.crown, CROWN),
            (&eyes.grip, GRIP),
            (&eyes.rivals, RIVAL),
        ] {
            for (at, eye) in row.iter().enumerate() {
                let room = Rect::from_center_half_size(eye.middle, Vec2::splat(eye.white));
                Self::over(plate, room, format!("{part}{at}"));
            }
        }
        for (at, (tooth, set)) in head.upper.iter().zip(upper).enumerate() {
            if tooth.hours > 0 {
                Self::over(plate, set.place, format!("{UPPER}{at}"));
            }
        }
        for (at, set) in lower.iter().enumerate() {
            Self::over(plate, set.place, format!("{LOWER}{at}"));
        }
    }
}

/// What people of all of `places` give past what comes back.
fn short(places: &[Sight]) -> String {
    reading::hours(places.iter().map(Sight::short).sum())
}

/// What a jaw takes for all of `places`.
fn beyond(places: &[Sight]) -> String {
    reading::hours(places.iter().map(|sight| sight.beyond).sum())
}

/// How Φ of one hour is told: gold where these people get it, and red where it goes from them.
fn toward(sight: &Sight) -> (TypeStyle, ColorToken) {
    let ink = match reading::goes_to(sight) {
        Ordering::Greater => ColorToken::Gold,
        Ordering::Equal => ColorToken::Ink,
        Ordering::Less => ColorToken::CrimsonInk,
    };
    (TypeStyle::BodySmStrong, ink)
}

/// Where an eye abroad stands, for its box.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stands {
    Crown,
    Jaws,
    Outside,
}

/// What the box over an eye abroad tells. An eye is an average, so the box says how much some gain and others lose.
fn abroad(sight: &Sight, period: u64, stands: Stands) -> Composed {
    let gave = format!(
        "People there gave {} for their wages in period {period}, at work and at home.",
        reading::hours(sight.given)
    );
    let mut lines = if let Some(since) = sight.free {
        vec![
            gave,
            format!("Its working people have held it since period {since}, and none of those hours come here."),
        ]
    } else {
        let worth = reading::worth_of_an_hour(sight);
        let average = if reading::goes_to(sight) == Ordering::Equal {
            format!("On the average, the pay of an hour is worth {worth}, so its figure reads 0.0. That isn't because nobody loses there: it hides two sides.")
        } else {
            format!("On the average, the pay of an hour is worth {worth}. That hides two sides.")
        };
        vec![
            gave,
            average,
            format!(
                "Some don't get back {} of theirs. Others are paid for {} past those they give.",
                reading::hours(sight.short()),
                reading::hours(sight.beyond)
            ),
            "The game knows one average wage for each trade there, and spreads it as that trade's pay is spread here. So who is on which side is an estimate."
                .into(),
        ]
    };
    if stands == Stands::Outside {
        lines.push("It makes its own machines, and its owners keep the profit. So it's a rival of the empire, and stands outside the beast.".into());
    } else if stands == Stands::Jaws
        && sight.free.is_none()
        && reading::goes_to(sight) == Ordering::Equal
    {
        lines.push("It stays in the jaws, because rulers paid with a cut of what leaves still hold it. Its people can break it free.".into());
    }
    composed(&sight.name, lines)
}

/// What the box over the great eye tells.
fn here(head: &Head) -> Composed {
    let mut lines = vec![
        format!(
            "People who work for a wage here gave {} in period {}, at work and at home.",
            reading::hours(head.here.given),
            head.period
        ),
        format!(
            "Their pay is worth {} at the world's average pay.",
            reading::hours(head.here.worth())
        ),
        format!(
            "Those who are paid for more than they give get {} past their own hours. That is Φ, imperial rent.",
            reading::hours(head.rent)
        ),
    ];
    if let Some(loss) = head.loss {
        lines.push(format!(
            "In period {}, the last before a region broke away, it was {}. The iron cracks and the fire dims by what is gone.",
            loss.since,
            reading::hours(loss.before)
        ));
    }
    composed(&head.here.name, lines)
}

fn tooth(tooth: &Tooth) -> Composed {
    let words = match tooth.kind {
        ToothKind::Abroad => "that some of its people gave past what their pay brought back.",
        ToothKind::GotAbroad => "that some of its people are paid for past the hours they give.",
        ToothKind::Here => "that people here gave past what their pay is worth: those who are paid less than they give.",
        ToothKind::Got => "that people here are paid for past the hours they give: Φ.",
    };
    composed(
        &tooth.name,
        vec![format!("{} {words}", reading::hours(tooth.hours))],
    )
}

fn composed(heading: &str, lines: Vec<String>) -> Composed {
    Composed {
        heading: heading.into(),
        lines: lines
            .into_iter()
            .map(|line| vec![Span::Words(line)])
            .collect(),
    }
}

/// What the box of `key` tells.
pub(super) fn told(key: &TooltipKey, head: &Head) -> Option<Composed> {
    let part = key.as_str().strip_prefix(PART)?;
    let at = |prefix: &str| part.strip_prefix(prefix)?.parse::<usize>().ok();
    match part {
        HERE => return Some(here(head)),
        THIRD => {
            return head
                .third
                .as_ref()
                .map(|third| abroad(third, head.period, Stands::Jaws))
        }
        _ => {}
    }
    for (jaw, prefix) in [(&head.upper, UPPER), (&head.lower, LOWER)] {
        if let Some(at) = at(prefix) {
            return jaw.get(at).map(tooth);
        }
    }
    [
        (CROWN, &head.crown, Stands::Crown),
        (GRIP, &head.grip, Stands::Jaws),
        (RIVAL, &head.rivals, Stands::Outside),
    ]
    .into_iter()
    .find_map(|(prefix, row, stands)| {
        row.get(at(prefix)?)
            .map(|sight| abroad(sight, head.period, stands))
    })
}

/// The plate, laid again when what it shows changes.
#[derive(Component, Default)]
pub(in crate::organizer) struct Plate {
    pub(super) laid: Option<Head>,
}

/// Spawns the empty plate beside the reading, once.
pub(in crate::organizer) fn spawn(panel: &mut ChildSpawnerCommands) {
    let mut page = ui::column();
    page.align_items = AlignItems::Center;
    panel
        .spawn((page, DetailControls(OrganizerInspector::Empire)))
        .with_children(|page| {
            page.spawn((card_table::sheet(PLATE, HIGHEST), Plate::default()));
        });
}

fn lay(
    position: Navigation,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    (theme, fonts, prints): (Res<Theme>, Res<InterfaceFonts>, Res<CardPrints>),
    mut plates: Query<(Entity, &mut Plate)>,
    mut commands: Commands,
) {
    if position.inspector() != OrganizerInspector::Empire {
        return;
    }
    let shown = page::head(&client, &session);
    let press = Press {
        theme: *theme,
        fonts: &fonts,
        prints: &prints,
    };
    for (entity, mut plate) in &mut plates {
        if plate.laid == shown {
            continue;
        }
        plate.laid.clone_from(&shown);
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|plate| {
                if let Some(head) = &shown {
                    press.print(plate, head);
                }
            });
    }
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    plates: Query<&Plate>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        let told = plates
            .iter()
            .find_map(|plate| told(&request.key, plate.laid.as_ref()?));
        if let Some(composed) = told {
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

pub(in crate::organizer) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (lay.run_if(resource_exists::<CardPrints>), super::sign::lay).in_set(ObserverSet::Paint),
    );
}

/// Fills the boxes, where the client shows any.
pub(in crate::organizer) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}
