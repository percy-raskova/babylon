//! Lays the head on its dark plate: the engraving, the eyes and the teeth over it, Φ in the great socket and between
//! the teeth, and the words at its sides.

use bevy::prelude::*;

use babylon_interface::kit::card_table;
use babylon_interface::kit::ImperialRent;

use babylon_interface::theme::{
    text, CardPrints, ColorToken, InterfaceFonts, Theme, ToothPrint, TypeStyle,
};

use super::places::{self, Eye, Eyes, Set, ENGRAVED, PLATE};
use super::{Head, Sight, Tooth, ToothKind};
use crate::classes::callouts;
use crate::human_numbers;

const TITLE: &str = "The head of the empire";
/// Where the names of the row in the jaws are listed: the right end of the hours, the left end of the names, the
/// height of the first and the step to the next.
const LIST: (f32, f32, f32, f32) = (1094.0, 1106.0, 262.0, 22.0);
/// The width of a line round an eye.
const EDGE: f32 = 1.2;
/// Half the height of a line of small words.
const LINE: f32 = 10.0;

/// What the plate is printed with.
#[derive(Clone, Copy)]
pub(super) struct Press<'a> {
    pub(super) theme: Theme,
    pub(super) fonts: &'a InterfaceFonts,
    pub(super) prints: &'a CardPrints,
}

/// An hour worked, in the unit a pay is counted in.
const HOUR: u64 = 1_000_000;

/// Φ of one hour: what its pay is worth past the hour, or how far it falls short, as "+1.1 h".
pub(super) fn phi(sight: &Sight) -> String {
    let past = sight.micro_hours.abs_diff(HOUR);
    let tenths = past.saturating_add(50_000) / 100_000;
    let sign = if tenths == 0 {
        ""
    } else if sight.micro_hours > HOUR {
        "+"
    } else {
        "\u{2212}"
    };
    format!("{sign}{}.{} h", tenths / 10, tenths % 10)
}

/// Every hour of a jaw's teeth of one of `kinds`.
fn hours_of(jaw: &[Tooth], kinds: &[ToothKind]) -> String {
    let sum = jaw
        .iter()
        .filter(|tooth| kinds.contains(&tooth.kind))
        .map(|tooth| u128::from(tooth.micro_hours))
        .sum();
    human_numbers::hours_at_a_glance(sum)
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

    /// Words on a slip of the plate's own dark, so no line of the engraving runs through them.
    fn slip(
        self,
        plate: &mut ChildSpawnerCommands,
        room: Rect,
        style: (TypeStyle, ColorToken),
        words: &str,
    ) {
        plate.spawn((
            card_table::on_sheet(PLATE, room),
            BackgroundColor(self.theme.color(ColorToken::Field)),
            Pickable::IGNORE,
        ));
        self.words(plate, room, style, Justify::Center, words);
    }

    /// A small eye: gold in the first world, red in the third. Its pupil is what an hour's pay is worth, and its ring
    /// the hour worked, dark where the pupil has grown past it. A country that has broken away leaves its place in the
    /// mouth empty.
    fn eye(self, plate: &mut ChildSpawnerCommands, eye: &Eye, iris: ColorToken, free: bool) {
        let dark = ColorToken::Field;
        let (white, ring, pupil) = (eye.white, eye.ring, eye.pupil);
        let mut spots = if free {
            vec![(white, ColorToken::Ember), (white - EDGE, dark)]
        } else {
            vec![(white, iris), (white - EDGE, dark)]
        };
        if !free && pupil > ring {
            spots.extend([(pupil, iris), (ring, dark), (ring - EDGE, iris)]);
        } else if !free {
            spots.extend([(ring, ColorToken::Ink), (ring - EDGE, dark), (pupil, iris)]);
        }
        for (radius, ink) in spots {
            let room = Rect::from_center_half_size(eye.middle, Vec2::splat(radius));
            let mut spot = self.prints.disc();
            spot.color = self.theme.color(ink);
            plate.spawn((card_table::on_sheet(PLATE, room), spot, Pickable::IGNORE));
        }
    }

    /// Φ of an hour of `sight`, burning at `room`.
    fn sign(
        plate: &mut ChildSpawnerCommands,
        room: Rect,
        sight: &Sight,
        (brightest, lost): (u64, f32),
    ) {
        plate.spawn((
            card_table::on_sheet(PLATE, room),
            ImperialRent {
                worked: HOUR,
                worth: sight.micro_hours,
                brightest,
                lost,
            },
            Pickable::IGNORE,
        ));
    }

    fn jaw(self, plate: &mut ChildSpawnerCommands, teeth: &[Tooth], places: &[Set]) {
        for (tooth, set) in teeth.iter().zip(places) {
            let mut print = self.prints.tooth(match tooth.kind {
                ToothKind::Home => ToothPrint::Hatched,
                ToothKind::Work => ToothPrint::Bone,
                ToothKind::Got => ToothPrint::Gold,
            });
            print.flip_y = tooth.kind == ToothKind::Got;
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

    /// What the plate says at its upper left.
    fn sentence(self, plate: &mut ChildSpawnerCommands) {
        for (top, bottom, style, words) in [
            (36.0, 62.0, (TypeStyle::CardHeading, ColorToken::Ink), TITLE),
            (
                74.0,
                98.0,
                (TypeStyle::BodyStrong, ColorToken::Gold),
                "Φ = W \u{2212} V",
            ),
            (
                104.0,
                160.0,
                (TypeStyle::Caption, ColorToken::InkMuted),
                "V, the ring, is an hour worked. W, the light, is what that hour is paid, in the world's hours.",
            ),
        ] {
            let room = Rect::new(42.0, top, 286.0, bottom);
            self.words(plate, room, style, Justify::Left, words);
        }
    }

    /// The name and the hour of each eye.
    fn names(self, plate: &mut ChildSpawnerCommands, head: &Head, eyes: &Eyes) {
        let strong = (TypeStyle::BodySmStrong, ColorToken::Ink);
        for (sight, eye) in head.crown.iter().zip(&eyes.crown) {
            let left = eye.middle.x < PLATE.x * 0.5 + 1.0;
            let words = format!("{}\n{}", sight.name, phi(sight));
            let side = if left { -1.0 } else { 1.0 };
            let near = eye.middle.x + side * (eye.white + 8.0);
            let hour = phi(sight);
            let letters = sight.name.chars().count().max(hour.chars().count());
            let far =
                near + side * (f32::from(u8::try_from(letters).unwrap_or(u8::MAX)) * 7.0 + 10.0);
            // The words stand by the eye's upper side, but never past the head of the plate.
            let line = (eye.middle.y - eye.white - 6.0).max(48.0);
            let slip = Rect::new(
                near.min(far),
                line - 2.0 * LINE,
                near.max(far),
                line + 2.0 * LINE,
            );
            self.slip(plate, slip, strong, &words);
        }
        for (sight, eye, ink) in [
            (&head.here, eyes.here, ColorToken::Gold),
            (&head.third, eyes.third, ColorToken::CrimsonInk),
        ] {
            let middle = eye.middle - Vec2::new(eye.white + 108.0, 0.0);
            let slip = Rect::from_center_size(middle, Vec2::new(136.0, 44.0));
            let words = format!("{}\nΦ {} an hour", sight.name, phi(sight));
            self.slip(plate, slip, (TypeStyle::BodySmStrong, ink), &words);
        }
        let (hours_end, names_start, first, step) = LIST;
        let mut line = first;
        for (sight, eye) in head.grip.iter().zip(&eyes.grip) {
            let row = |from: f32, to: f32| Rect::new(from, line - LINE, to, line + LINE);
            let free = sight.free;
            let words = if free { "free".into() } else { phi(sight) };
            let ink = if free {
                ColorToken::Gold
            } else {
                ColorToken::CrimsonInk
            };
            let style = (TypeStyle::BodySmStrong, ink);
            self.words(
                plate,
                row(hours_end - 70.0, hours_end),
                style,
                Justify::Right,
                &words,
            );
            self.words(
                plate,
                row(names_start, PLATE.x - 24.0),
                strong,
                Justify::Left,
                &sight.name,
            );
            if !free {
                let list = Rect::new(hours_end - 62.0, line - LINE, PLATE.x, line + LINE);
                let (from, to) = callouts::ends(list, eye.middle);
                let edge = to + (from - to).clamp_length_max(eye.white);
                self.rule(plate, from, edge, ColorToken::Crimson);
            }
            line += step;
        }
    }

    /// What each jaw holds, beside it.
    fn jaws(self, plate: &mut ChildSpawnerCommands, head: &Head) {
        let strong = (TypeStyle::BodySmStrong, ColorToken::Ink);
        let heading = |ink| (TypeStyle::Nameplate, ink);
        let mut lines = vec![
            (
                1048.0,
                34.0,
                heading(ColorToken::CrimsonInk),
                "The upper jaw gives".to_owned(),
            ),
            (1048.0, 56.0, strong, "Work at home, for no pay:".to_owned()),
            (
                1048.0,
                74.0,
                strong,
                hours_of(&head.upper, &[ToothKind::Home]),
            ),
            (
                1048.0,
                100.0,
                strong,
                "Work paid less than its hours:".to_owned(),
            ),
            (
                1048.0,
                118.0,
                strong,
                hours_of(&head.upper, &[ToothKind::Work]),
            ),
            (
                42.0,
                400.0,
                heading(ColorToken::CrimsonInk),
                "The lower jaw takes".to_owned(),
            ),
        ];
        if let Some(most) = head.lower.iter().max_by_key(|tooth| tooth.micro_hours) {
            let theirs = human_numbers::hours_at_a_glance(u128::from(most.micro_hours));
            lines.push((42.0, 422.0, strong, format!("Workplaces in {}:", most.name)));
            lines.push((42.0, 440.0, strong, theirs));
        }
        for (x, y, style, words) in lines {
            let room = Rect::new(x, y, x + 256.0, y + 2.0 * LINE);
            self.words(plate, room, style, Justify::Left, &words);
        }
    }

    /// Prints everything on `plate`, a node that keeps the plate's own shape.
    pub(super) fn print(self, plate: &mut ChildSpawnerCommands, head: &Head) {
        let eyes = places::eyes(head);
        let (upper, lower) = places::teeth(head);
        let (great, bitten) = places::signs();
        let whole = Rect::from_corners(Vec2::ZERO, PLATE);
        plate.spawn((
            card_table::on_sheet(PLATE, whole),
            BackgroundColor(self.theme.color(ColorToken::Field)),
            Pickable::IGNORE,
        ));
        // The fire lights the lines round it, and less of them as it dims.
        let shine = f32::from(u8::try_from(head.fire(100)).unwrap_or(100)) / 100.0;
        for (mut lines, ink) in [
            (self.prints.head(), self.theme.color(ColorToken::Ember)),
            (
                self.prints.firelight(),
                self.theme.color(ColorToken::Flame).with_alpha(shine),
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
        if !head.third.free {
            Self::sign(plate, bitten, &head.third, (0, 0.0));
        }
        for (sight, eye) in head.grip.iter().zip(&eyes.grip) {
            self.eye(plate, eye, ColorToken::Crimson, sight.free);
        }
        self.jaw(plate, &head.upper, &upper);
        self.jaw(plate, &head.lower, &lower);
        Self::sign(plate, great, &head.here, (head.brightest, head.lost));
        self.sentence(plate);
        self.names(plate, head, &eyes);
        self.jaws(plate, head);
    }
}
