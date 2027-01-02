//! The things that hours go to, drawn on the plate: workplaces, strikes and the organization, with a line for the hours
//! of each group and the ties of the one that is picked (ADR573).
//!
//! [`super::topology`] says who gave what and where each part stands, and this module draws it. What is picked is drawn
//! strongly and the rest faintly, and a press on a ball picks it. It computes no figure.

use babylon_interface::theme::ColorToken;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_persistence::observer_reader::TieKind;
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::HoverMap;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::collections::BTreeMap;

use super::ropes;
use super::scene::{self, ClassesCamera};
use super::standing::{self, BodyKind, Standing, FRONT};
use super::topology::{Board, Focus, Group, Hub, RunBy, Spot, Strength, Topology};
use super::topology_card::{self, Card, Question, Sources};
use super::wells::{self, StandingModel, WellsAssets};
use crate::class_graph::read::ClassGraphReading;
use crate::class_layout::LayoutPositions;
use crate::glance::named::Names;
use crate::glance::Whose;
use crate::navigation::{ClassesPlate, Navigation};
use crate::observer::ObserverSession;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::organizer::{members_hours, OnTheRoll, OrganizerClient, OurCounty, OurHomes};
use crate::selection::{Selection, Thing};

/// The radius of the thinnest and of the widest line of hours.
const LINE_RADIUS: (f32, f32) = (0.004, 0.13);
/// The least radius of a line of what is picked: every hour of it is seen.
const PICKED_LINE: f32 = 0.014;
/// The radius of the line of the hours given to the organization, which are few.
const OURS_LINE: f32 = 0.02;
/// The radius of the organization's own ball, which its few hours would leave too small to press.
const OURS_BALL: f32 = 0.13;
/// How much wider than a ball the ring of its hours at home is, and the radius of the thickest one.
const HOME_AROUND: f32 = 1.28;
const HOME_RADIUS: f32 = 0.12;
/// The radius of the ring of an outline, and of the ring that an emptied workplace keeps.
const OUTLINE_RADIUS: f32 = 0.018;
const EMPTIED_RADIUS: f32 = 0.05;
/// The radius of the thinnest and of the widest rope between two groups.
const ROPE_RADIUS: (f32, f32) = (0.02, 0.075);
/// The radius of the line of what the order or the State pays a picked group.
const PULL_RADIUS: f32 = 0.03;
/// How near the edge of a ball a press must be, and how near its middle where the ball is small, in window pixels.
const PRESS_EDGE: f32 = 4.0;
const PRESS_LEAST: f32 = 11.0;

/// The question that the player asks of the whole plate. A pick ends it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Asked(pub(crate) Option<Question>);

/// What the plate shows of the reading on screen.
#[derive(Resource, Debug, Default)]
pub(crate) struct Picture {
    pub(crate) board: Board,
    pub(crate) focus: Focus,
    roll: Vec<OnTheRoll>,
    homes: BTreeMap<FinalDemandPrincipalId, OurHomes>,
    spent: Vec<(&'static str, u64)>,
    /// The hours a turn that each member household gives, in a game where the organization sets them.
    members_give: Option<u64>,
    /// Counts the changes of all of it, so a drawer knows when to draw again.
    pub(crate) revision: u64,
}

impl Picture {
    /// The picture of `board` with nothing picked, for a test that needs no application.
    #[cfg(test)]
    pub(crate) fn of(board: Board) -> Self {
        Self {
            board,
            ..Self::default()
        }
    }

    /// Whether the reading gives the plate anything to draw. An own view without an organization has nothing.
    pub(crate) fn has_things(&self) -> bool {
        self.board
            .hubs
            .iter()
            .any(|hub| matches!(hub.spot, Spot::Workplace(_) | Spot::Elsewhere))
    }

    /// Whether the organization's own books of this period are open, which the two questions ask.
    pub(crate) const fn has_a_roll(&self) -> bool {
        !self.roll.is_empty()
    }

    /// The card beside the plate.
    pub(crate) fn card(
        &self,
        reading: &ClassGraphReading,
        selection: &Selection,
        asked: Asked,
    ) -> Option<Card> {
        let sources = Sources {
            board: &self.board,
            topology: reading.topology()?,
            roll: &self.roll,
            homes: &self.homes,
            spent: &self.spent,
            members_give: self.members_give,
            county: reading.key()?.county,
        };
        Some(sources.card(selection, asked.0))
    }

    /// The things that the plate names: every strike, the organization, and the largest workplaces or those looked at.
    pub(crate) fn named(&self) -> Vec<usize> {
        const LARGEST: usize = 6;
        let mut order: Vec<usize> = (0..self.board.hubs.len()).collect();
        order.sort_by_key(|index| {
            let hub = &self.board.hubs[*index];
            std::cmp::Reverse((hub.hours.unwrap_or(0).saturating_add(hub.held_back), *index))
        });
        let mut large = 0;
        order.retain(|index| {
            let hub = &self.board.hubs[*index];
            if matches!(hub.spot, Spot::Strike(_) | Spot::Ours) {
                return true;
            }
            if self.focus.looking {
                return self.focus.hub(&self.board, *index) == Strength::Strong;
            }
            large += usize::from(hub.hours.is_some());
            hub.hours.is_some() && large <= LARGEST
        });
        order
    }

    /// What a press on a thing picks; `None` for the workplaces of other counties, which are many.
    pub(crate) fn names_of(hub: &Hub, county: CountyGeoid) -> Option<Names> {
        match hub.spot {
            Spot::Ours => Some(Names::of(Thing::Organization, county)),
            _ => hub
                .sites
                .first()
                .map(|site| Names::workplace(site.as_bytes(), county)),
        }
    }
}

/// What the player looks at on `board`.
fn focus(board: &Board, selection: &Selection, asked: Asked, roll: &[OnTheRoll]) -> Focus {
    if let Some(question) = asked.0 {
        let lit = roll.iter().filter(|place| question.answers(place));
        return Focus {
            hubs: lit
                .flat_map(|place| board.hubs_at(SiteId::from_bytes(place.site)))
                .collect(),
            looking: true,
            ..Focus::default()
        };
    }
    let mut seen = Focus::default();
    match selection.thing() {
        Some(Thing::Group(home)) => seen.groups.extend(board.group(*home)),
        Some(Thing::Organization) => seen
            .hubs
            .extend(board.hubs.iter().position(|hub| hub.spot == Spot::Ours)),
        Some(Thing::Site(id)) => {
            let picked = |hub: &Hub| {
                hub.sites
                    .iter()
                    .any(|site| topology_card::site_id(*site) == *id)
            };
            let hubs = board.hubs.iter().enumerate();
            seen.hubs
                .extend(hubs.filter(|(_, hub)| picked(hub)).map(|(index, _)| index));
        }
        // The plate is of one county, and a region abroad is on no part of it.
        Some(Thing::Region(_)) | None => {}
    }
    seen.looking = !seen.groups.is_empty() || !seen.hubs.is_empty();
    seen
}

/// What the picture is composed of.
#[derive(SystemParam)]
pub(super) struct Composed<'w> {
    reading: Res<'w, ClassGraphReading>,
    model: Res<'w, StandingModel>,
    selection: Res<'w, Selection>,
    asked: Res<'w, Asked>,
    organizer: Option<Res<'w, OrganizerClient>>,
    session: Option<Res<'w, ObserverSession>>,
}

impl Composed<'_> {
    fn changed(&self) -> bool {
        self.reading.is_changed()
            || self.model.is_changed()
            || self.selection.is_changed()
            || self.asked.is_changed()
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self.session.as_ref().is_some_and(DetectChanges::is_changed)
    }

    fn board(&self, roll: &[OnTheRoll]) -> Board {
        let (Some(key), Some(topology)) = (self.reading.key(), self.reading.topology()) else {
            return Board::default();
        };
        match topology {
            Topology::Full(full) => self
                .model
                .standing()
                .map_or_else(Board::default, |standing| {
                    Board::full(full, standing, key.county)
                }),
            Topology::Known(known) => Board::known(known, roll),
        }
    }
}

/// Composes the picture again when anything it is made of changes.
pub(super) fn compose(sources: Composed, mut picture: ResMut<Picture>) {
    if !sources.changed() {
        return;
    }
    let books = sources.organizer.as_deref().zip(sources.session.as_deref());
    let ours = books.and_then(|(client, session)| OurCounty::of(client, session));
    let members_give = books
        .and_then(|(client, session)| members_hours::members_hours(client, session))
        .map(|hours| hours.asked.hours);
    let roll = ours.map_or_else(Vec::new, OurCounty::roll);
    let homes = ours.map_or_else(BTreeMap::new, OurCounty::homes);
    let spent = ours.map_or_else(Vec::new, OurCounty::spent);
    let board = sources.board(&roll);
    let focus = focus(&board, &sources.selection, *sources.asked, &roll);
    let same = picture.board == board
        && picture.focus == focus
        && picture.roll == roll
        && picture.homes == homes
        && picture.spent == spent
        && picture.members_give == members_give
        // The card tells a tie, which the focus of its group doesn't show.
        && !sources.selection.is_changed()
        && !sources.asked.is_changed();
    if same {
        return;
    }
    let revision = picture.revision + 1;
    *picture = Picture {
        board,
        focus,
        roll,
        homes,
        spent,
        members_give,
        revision,
    };
}

/// A pick ends the question.
pub(super) fn end_question(selection: Res<Selection>, mut asked: ResMut<Asked>) {
    if selection.is_changed() && selection.thing().is_some() && asked.0.is_some() {
        asked.0 = None;
    }
}

/// The ball of a thing, by its place in [`Board::hubs`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ThingBall(pub(crate) usize);

/// The ring of a workplace: of one we know nothing more of, or of one whose people are out.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThingRing {
    Outline(usize),
    Emptied(usize),
}

/// The line of the hours that a group gave to a thing, by its place in [`Board::lines`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HourLine(pub(crate) usize);

/// The ring of the hours that a group worked at home, by its place in [`Board::groups`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HomeRing(pub(crate) usize);

/// The rope of a tie of the picked group to another.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TieRope {
    pub(crate) to: FinalDemandPrincipalId,
    pub(crate) kind: TieKind,
}

/// The line of what the order or the State pays the picked group.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PullLine(pub(crate) BodyKind);

/// One ink at each strength.
struct Inks([Handle<StandardMaterial>; 3]);

impl Inks {
    fn of(materials: &mut Assets<StandardMaterial>, colour: Color, alphas: [f32; 3]) -> Self {
        Self(alphas.map(|alpha| materials.add(scene::flow(colour, alpha))))
    }

    const fn at(&self, strength: Strength) -> &Handle<StandardMaterial> {
        match strength {
            Strength::Plain => &self.0[0],
            Strength::Strong => &self.0[1],
            Strength::Faint => &self.0[2],
        }
    }
}

/// The materials of the things and of their lines.
#[derive(Resource)]
pub(super) struct ThingAssets {
    at_work: Inks,
    red: Inks,
    at_home: Inks,
    business: [Handle<StandardMaterial>; 2],
    public: [Handle<StandardMaterial>; 2],
    ours: [Handle<StandardMaterial>; 2],
    outline: Inks,
    pull: Handle<StandardMaterial>,
    /// The people of a group in the own view, which reads no class of theirs.
    pub(super) known_group: Handle<StandardMaterial>,
    ropes: [(TieKind, Inks); 4],
}

impl ThingAssets {
    pub(super) fn new(materials: &mut Assets<StandardMaterial>) -> Self {
        let mut ball = |colour: Color| {
            [
                materials.add(scene::solid(colour)),
                materials.add(scene::pale(colour)),
            ]
        };
        let (business, public, ours) = (
            ball(theme::CLASS_OWNER),
            ball(theme::CLASS_PUBLIC_REVENUE),
            ball(theme::PRINT_RED),
        );
        let ropes = [
            TieKind::SideBySide,
            TieKind::Solidarity,
            TieKind::Against,
            TieKind::Extraction,
        ]
        .map(|kind| {
            let ink = topology_card::tie_ink(kind);
            (kind, Inks::of(materials, ink, [0.85, 1.0, 0.2]))
        });
        Self {
            at_work: Inks::of(materials, theme::HOURS_AT_WORK, [0.42, 0.95, 0.07]),
            red: Inks::of(materials, theme::PRINT_RED, [0.95, 1.0, 0.15]),
            at_home: Inks::of(materials, theme::HOURS_AT_HOME, [0.75, 0.9, 0.2]),
            business,
            public,
            ours,
            outline: Inks::of(materials, theme::PRINT_MUTED, [0.8, 1.0, 0.25]),
            pull: materials.add(scene::flow(theme::CLASS_OWNER, 0.8)),
            known_group: materials.add(scene::solid(theme::PRINT_MUTED)),
            ropes,
        }
    }

    fn ball(&self, hub: &Hub, strength: Strength) -> &Handle<StandardMaterial> {
        let faint = usize::from(strength == Strength::Faint);
        match (hub.spot, hub.run_by) {
            (Spot::Strike(_) | Spot::Ours, _) => &self.ours[faint],
            (_, RunBy::Public) => &self.public[faint],
            (_, RunBy::Business) => &self.business[faint],
        }
    }

    fn line(&self, spot: Spot, strength: Strength) -> &Handle<StandardMaterial> {
        match spot {
            Spot::Strike(_) | Spot::Ours => self.red.at(strength),
            Spot::Workplace(_) | Spot::Elsewhere => self.at_work.at(strength),
        }
    }

    fn rope(&self, kind: TieKind, strength: Strength) -> Option<&Handle<StandardMaterial>> {
        let found = self.ropes.iter().find(|(known, _)| *known == kind)?;
        Some(found.1.at(strength))
    }
}

/// What a drawer of the plate spawns with.
pub(super) struct Pen<'a, 'w, 's> {
    pub(super) commands: &'a mut Commands<'w, 's>,
    pub(super) root: Entity,
    pub(super) meshes: &'a mut Assets<Mesh>,
    pub(super) things: &'a ThingAssets,
    pub(super) shapes: &'a WellsAssets,
}

impl Pen<'_, '_, '_> {
    fn rod(
        &mut self,
        (from, to): (Vec3, Vec3),
        radius: f32,
        ink: &Handle<StandardMaterial>,
        of: impl Component,
    ) {
        if let Some(at) = scene::rod_transform(from, to, radius) {
            self.commands.spawn((
                wells::part(self.root, at),
                of,
                Mesh3d(self.shapes.rod.clone()),
                MeshMaterial3d(ink.clone()),
            ));
        }
    }

    fn ring(
        &mut self,
        at: Transform,
        (around, thick): (f32, f32),
        ink: &Handle<StandardMaterial>,
        of: impl Component,
    ) {
        let ring = Torus {
            minor_radius: thick,
            major_radius: around,
        };
        self.commands.spawn((
            wells::part(self.root, at),
            of,
            Mesh3d(self.meshes.add(ring)),
            MeshMaterial3d(ink.clone()),
        ));
    }

    /// Draws every thing, the hours given to it, and the hours at home.
    pub(super) fn draw(&mut self, picture: &Picture) {
        let Picture { board, focus, .. } = picture;
        // A ring at the back of the plate faces the player.
        let facing = Vec3::new(FRONT.cos(), 0.45, FRONT.sin()).normalize();
        let facing = Quat::from_rotation_arc(Vec3::Y, facing);
        for (index, hub) in board.hubs.iter().enumerate() {
            let strength = focus.hub(board, index);
            let at = Transform::from_translation(hub.at).with_rotation(facing);
            if hub.hours.is_none() {
                let ring = (hub.radius, OUTLINE_RADIUS);
                let ink = self.things.outline.at(strength);
                self.ring(at, ring, ink, ThingRing::Outline(index));
                continue;
            }
            if hub.held_back > 0 {
                let ring = (hub.radius.max(0.3) * HOME_AROUND, EMPTIED_RADIUS);
                let ink = self.things.red.at(strength);
                self.ring(at, ring, ink, ThingRing::Emptied(index));
            }
            let radius = if hub.spot == Spot::Ours {
                hub.radius.max(OURS_BALL)
            } else {
                hub.radius
            };
            let ink = self.things.ball(hub, strength);
            let ball =
                wells::spawn_ball(self.commands, self.root, (hub.at, radius), ink, self.shapes);
            self.commands.entity(ball).insert(ThingBall(index));
        }
        self.lines(board, focus);
        self.homes(board, focus);
    }

    fn lines(&mut self, board: &Board, focus: &Focus) {
        let of_work = board
            .lines
            .iter()
            .filter(|line| board.hubs[line.hub].spot != Spot::Ours);
        let most = of_work.map(|line| line.hours).max().unwrap_or(0);
        for (index, line) in board.lines.iter().enumerate() {
            let (hub, group) = (&board.hubs[line.hub], &board.groups[line.group]);
            let Some((from, _)) = group.ball else {
                continue;
            };
            let strength = focus.line(line);
            let share = standing::share(line.hours.into(), most.into()).sqrt();
            let radius = match (hub.spot, strength) {
                (Spot::Ours, _) => OURS_LINE,
                (_, Strength::Strong) => (share * LINE_RADIUS.1).max(PICKED_LINE),
                (_, Strength::Plain | Strength::Faint) => share * LINE_RADIUS.1,
            };
            if radius >= LINE_RADIUS.0 {
                let ink = self.things.line(hub.spot, strength);
                self.rod((from, hub.at), radius, ink, HourLine(index));
            }
        }
    }

    fn homes(&mut self, board: &Board, focus: &Focus) {
        let most = board.groups.iter().filter_map(|group| group.at_home).max();
        for (index, group) in board.groups.iter().enumerate() {
            let (Some((at, radius)), Some(at_home)) = (group.ball, group.at_home) else {
                continue;
            };
            if at_home == 0 {
                continue;
            }
            let share = standing::share(at_home.into(), most.unwrap_or(0).into()).sqrt();
            let thick = (share * HOME_RADIUS).max(LINE_RADIUS.0);
            let strength = match (focus.looking, focus.groups.contains(&index)) {
                (false, _) => Strength::Plain,
                (true, true) => Strength::Strong,
                (true, false) => Strength::Faint,
            };
            let ring = (radius.mul_add(HOME_AROUND, thick), thick);
            let ink = self.things.at_home.at(strength);
            self.ring(Transform::from_translation(at), ring, ink, HomeRing(index));
        }
    }

    /// Lays the ties of the picked group over the plate. Where one of them is open, it alone is drawn strongly.
    pub(super) fn ties(
        &mut self,
        (board, topology): (&Board, &Topology),
        selection: &Selection,
        depths: [f32; 3],
    ) {
        let Some(home) = selection.group() else {
            return;
        };
        let ball = |home| board.groups[board.group(home)?].ball.map(|(at, _)| at);
        let Some(from) = ball(home) else {
            return;
        };
        let open = selection.tied().map(|[_, other]| other);
        let ties: Vec<_> = topology
            .ties_of(home)
            .into_iter()
            .filter_map(|seen| Some((ball(seen.other)?, seen)))
            .collect();
        let most = ties
            .iter()
            .map(|(_, seen)| seen.weight())
            .max()
            .unwrap_or(0);
        for (to, seen) in ties {
            let strength = match open {
                None => Strength::Plain,
                Some(other) if other == seen.other => Strength::Strong,
                Some(_) => Strength::Faint,
            };
            let share = standing::share(seen.weight().into(), most.into()).sqrt();
            let radius = wells::between(ROPE_RADIUS, share);
            let Some((rope, ink)) = ropes::rope(depths, (from, to), radius)
                .zip(self.things.rope(seen.tie.kind, strength))
            else {
                continue;
            };
            self.commands.spawn((
                wells::part(self.root, Transform::default()),
                TieRope {
                    to: seen.other,
                    kind: seen.tie.kind,
                },
                Mesh3d(self.meshes.add(rope)),
                MeshMaterial3d(ink.clone()),
            ));
        }
    }

    /// Draws what the order and the State pay the picked group, from where they stand to the group.
    pub(super) fn pulls(&mut self, (board, standing): (&Board, &Standing), selection: &Selection) {
        let picked = selection.group().and_then(|home| board.group(home));
        let Some(group) = picked.map(|index| &board.groups[index]) else {
            return;
        };
        for (kind, at) in reaching(group, standing) {
            let ink = self.things.pull.clone();
            self.rod((kind.place(), at), PULL_RADIUS, &ink, PullLine(kind));
        }
    }
}

/// The bodies that pay a group beside its wage, each with where the group stands.
pub(super) fn reaching(group: &Group, standing: &Standing) -> Vec<(BodyKind, Vec3)> {
    let Some((at, _)) = group.ball else {
        return Vec::new();
    };
    standing
        .particles
        .iter()
        .find(|particle| particle.id == group.id)
        .into_iter()
        .flat_map(|particle| &particle.pulls)
        .map(|pull| (pull.from, at))
        .collect()
}

/// Where the pointer is on the plate, and what is under it.
#[derive(SystemParam)]
pub(super) struct Pointer<'w, 's> {
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    viewport: Res<'w, ObserverViewport>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<ClassesCamera>>,
    positions: Res<'w, LayoutPositions>,
    hover: Option<Res<'w, HoverMap>>,
    parts: Query<'w, 's, (), With<Node>>,
}

impl Pointer<'_, '_> {
    /// The part of the picture that the player presses now, if any: `parts` are the places and radii of all of them.
    fn pressed(&self, parts: impl Iterator<Item = (Names, Vec3, f32)>) -> Option<Names> {
        let mouse = self.mouse.as_ref()?;
        if !mouse.just_pressed(MouseButton::Left) || self.on_a_page() {
            return None;
        }
        let pointer = self.windows.single().ok()?.cursor_position()?;
        self.viewport.0?.contains(pointer).then_some(())?;
        let (camera, transform) = self.cameras.single().ok()?;
        let (eye, up) = (GlobalTransform::from(*transform), transform.up());
        let plate = wells::plate_transform(&self.positions);
        parts
            .filter_map(|(names, at, radius)| {
                let at = plate.transform_point(at);
                let middle = camera.world_to_viewport(&eye, at).ok()?;
                let edge = camera
                    .world_to_viewport(&eye, at + up * radius * plate.scale.y)
                    .ok()?;
                let reach = (middle.distance(edge) + PRESS_EDGE).max(PRESS_LEAST);
                let far = middle.distance(pointer);
                (far <= reach).then_some((names, far / reach))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(names, _)| names)
    }

    /// Whether the pointer is on a part of the interface, which takes the press itself.
    fn on_a_page(&self) -> bool {
        self.hover.as_ref().is_some_and(|hover| {
            hover
                .values()
                .flat_map(|under| under.keys())
                .any(|under| self.parts.contains(*under))
        })
    }
}

/// Picks the ball that the player presses.
pub(super) fn press(
    position: Navigation,
    pointer: Pointer,
    (picture, reading): (Res<Picture>, Res<ClassGraphReading>),
    whose: Whose,
    mut selection: ResMut<Selection>,
) {
    if !position.world_takes_input() || position.classes_plate() != Some(ClassesPlate::Standing) {
        return;
    }
    let Some(county) = reading.key().map(|key| key.county) else {
        return;
    };
    let groups = picture.board.groups.iter().filter_map(|group| {
        let (at, radius) = group.ball?;
        Some((Names::of(Thing::Group(group.home), county), at, radius))
    });
    let things = picture
        .board
        .hubs
        .iter()
        .filter_map(|hub| Some((Picture::names_of(hub, county)?, hub.at, hub.radius)));
    if let Some(names) = pointer.pressed(groups.chain(things)) {
        names.pick(&mut selection, &whose);
    }
}

/// The ink of the name of a thing.
pub(super) const fn name_ink(spot: Spot) -> ColorToken {
    match spot {
        Spot::Strike(_) | Spot::Ours => ColorToken::PrintRed,
        Spot::Workplace(_) | Spot::Elsewhere => ColorToken::Print,
    }
}
