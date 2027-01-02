//! The pages of what is decided: how a strike ended, how the commission voted on our bill, and how the county voted
//! (ADR410 L11, ADR364).
//!
//! Each opens once by itself in the period in which we learn of it, one after the other in [`PAGES`], and before any
//! notice of the police: a player who won, or lost, reads that first. All three are laid alike: the result in a
//! sentence, its picture across the page, who decided, and cards for what changed, how it went, what it took and what
//! comes next.

use super::rule_boxes::{self, Rules};
use super::sheets::{self, Sheet, FOUR_IN_A_ROW};
use super::ui::{self, DetailControls, OrganizerAction};
use super::{
    board, county_vote, election_notice, election_page, strike_over, OrganizerClient,
    OrganizerInspector,
};
use crate::navigation::{Navigation, Workspace};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{
    CardStock, ColorToken, Glyph, InterfaceFonts, PrintedStock, SheetLight, Theme,
};
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::prelude::*;
use std::path::Path;
use uuid::Uuid;

/// Every such page, in the order in which they open when one period decides more than one of them.
const PAGES: [OrganizerInspector; 3] = [
    OrganizerInspector::StrikeOver,
    OrganizerInspector::CountyVote,
    OrganizerInspector::Election,
];

/// The two pictures of each page, `design/bevy-assets/cards/make_cards.py` cuts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Picture {
    StrikeWon,
    StrikeLost,
    SeatsWon,
    SeatsLost,
    BillWon,
    BillLost,
}

impl Picture {
    /// The part of its sheet that shows this end.
    const fn cut(self) -> Rect {
        let (at, height) = match self {
            Self::StrikeWon => (0.0, STRIKE_HEIGHT),
            Self::StrikeLost => (1.0, STRIKE_HEIGHT),
            Self::SeatsWon => (0.0, VOTE_HEIGHT),
            Self::SeatsLost => (1.0, VOTE_HEIGHT),
            Self::BillWon => (2.0, VOTE_HEIGHT),
            Self::BillLost => (3.0, VOTE_HEIGHT),
        };
        Rect {
            min: Vec2::new(0.0, at * height),
            max: Vec2::new(WIDTH, (at + 1.0) * height),
        }
    }
}

/// One seat of the commission in the row under the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SeatMark {
    pub(super) number: u16,
    pub(super) ours: bool,
    /// What it did, under its number.
    pub(super) did: String,
}

/// What a page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) question: &'static str,
    pub(super) lead: String,
    pub(super) picture: Picture,
    /// Who decided it, or what it comes to, under the picture.
    pub(super) under: Option<String>,
    pub(super) seats: Vec<SeatMark>,
    pub(super) cards: Vec<Sheet>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the page, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone()];
        words.extend(self.under.clone());
        words.extend(
            self.seats
                .iter()
                .map(|seat| format!("{} {} {}", seat.number, holder(seat.ours), seat.did)),
        );
        words.extend(self.cards.iter().map(Sheet::words));
        words.join("\n")
    }
}

#[cfg(test)]
const fn holder(ours: bool) -> &'static str {
    if ours {
        "Ours"
    } else {
        "Theirs"
    }
}

/// What `page` shows of the live period, or `None` where nothing of its kind was decided.
fn shown(
    page: OrganizerInspector,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<Shown> {
    match page {
        OrganizerInspector::StrikeOver => strike_over::shown(client, session),
        OrganizerInspector::CountyVote => county_vote::shown(client, session),
        OrganizerInspector::Election => election_page::shown(client, session),
        _ => None,
    }
}

/// Whether `reading` is one of these pages, whose cards lead on to the boards.
pub(super) fn is_page(reading: OrganizerInspector) -> bool {
    PAGES.contains(&reading)
}

/// The rules behind `page`, and the prefix of their boxes.
const fn rules(page: OrganizerInspector) -> (&'static str, &'static Rules) {
    match page {
        OrganizerInspector::CountyVote => ("county-vote/rule/", county_vote::RULES),
        OrganizerInspector::Election => ("election/rule/", election_page::RULES),
        _ => ("strike-over/rule/", strike_over::RULES),
    }
}

/// Whether what `page` tells of became news in the live period itself.
fn is_news(page: OrganizerInspector, client: &OrganizerClient, session: &ObserverSession) -> bool {
    match page {
        OrganizerInspector::StrikeOver => strike_over::has_entry(client, session),
        OrganizerInspector::CountyVote => county_vote::has_entry(client, session),
        OrganizerInspector::Election => election_notice::is_news_now(client, session),
        _ => false,
    }
}

/// The result, for the advice of the period in which it is news.
pub(super) fn news(client: &OrganizerClient, session: &ObserverSession) -> Option<String> {
    PAGES
        .into_iter()
        .filter(|page| is_news(*page, client, session))
        .find_map(|page| shown(page, client, session))
        .map(|shown| shown.lead)
}

/// The live period in which each page has opened, so a page the player closes stays closed and what comes after waits
/// for it.
#[derive(Default, Resource)]
pub(super) struct Opened([Option<(Uuid, u64)>; PAGES.len()]);

fn key(session: &ObserverSession) -> (Uuid, u64) {
    (*session.campaign.as_uuid(), session.durable_tick)
}

impl Opened {
    /// The first page of the live period that is still to be read, by its place in [`PAGES`].
    fn next(&self, client: &OrganizerClient, session: &ObserverSession) -> Option<usize> {
        let now = Some(key(session));
        (0..PAGES.len()).find(|at| self.0[*at] != now && is_news(PAGES[*at], client, session))
    }

    /// Whether one is still to be read: every other notice waits behind it.
    pub(super) fn is_due(&self, client: &OrganizerClient, session: &ObserverSession) -> bool {
        self.next(client, session).is_some()
    }
}

/// Opens each page once for a live period in which it is news, through the board's own action.
pub(super) fn open_when_decided(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    position: Navigation,
    mut opened: ResMut<Opened>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    let open = position.inspector();
    if let Some(at) = PAGES.iter().position(|page| *page == open) {
        if is_news(open, &client, &session) && opened.0[at] != Some(key(&session)) {
            opened.0[at] = Some(key(&session));
        }
        return;
    }
    let Some(at) = opened.next(&client, &session) else {
        return;
    };
    if position.world_live()
        && !position.touring()
        && position.workspace() == Some(Workspace::Organizer)
        && open == OrganizerInspector::Closed
    {
        actions.write(OrganizerAction::Inspect(PAGES[at]));
    }
}

/// A page's head, laid again when what it shows changes.
#[derive(Component)]
pub(super) struct Head {
    page: OrganizerInspector,
    laid: Option<Shown>,
}

/// The two sheets of pictures, one end under the other.
#[derive(Default, Resource)]
struct Pictures {
    strikes: Handle<Image>,
    votes: Handle<Image>,
}

const STRIKES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/cards/strikes.png"
));
const VOTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/cards/votes.png"
));
/// The size of a picture on its sheet. A vote's is the lower, because the seats stand under it.
const WIDTH: f32 = 1410.0;
const STRIKE_HEIGHT: f32 = 300.0;
const VOTE_HEIGHT: f32 = 220.0;

impl Pictures {
    fn of(&self, picture: Picture) -> ImageNode {
        let sheet = match picture {
            Picture::StrikeWon | Picture::StrikeLost => &self.strikes,
            _ => &self.votes,
        };
        let mut image = ImageNode::new(sheet.clone());
        image.rect = Some(picture.cut());
        image
    }
}

fn load_pictures(app: &mut App) {
    let registry = app
        .world()
        .get_resource::<EmbeddedAssetRegistry>()
        .filter(|_| app.world().contains_resource::<Assets<Image>>());
    let pictures = if let Some(registry) = registry {
        let load = |name: &'static str, bytes: &'static [u8]| {
            let path = Path::new(name);
            registry.insert_asset(path.to_path_buf(), path, bytes);
            app.world()
                .resource::<AssetServer>()
                .load(format!("embedded://{name}"))
        };
        Pictures {
            strikes: load("cards/strikes.png", STRIKES),
            votes: load("cards/votes.png", VOTES),
        }
    } else {
        Pictures::default()
    };
    app.insert_resource(pictures);
}

/// Spawns the empty heads above the readings, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    for page in PAGES {
        body.spawn((
            ui::column(),
            DetailControls(page),
            Head { page, laid: None },
        ));
    }
}

fn lay(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    pictures: Res<Pictures>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if heads.is_empty() || !(client.is_changed() || session.is_changed()) {
        return;
    }
    for (entity, mut head) in &mut heads {
        let shown = shown(head.page, &client, &session);
        if head.laid == shown {
            continue;
        }
        head.laid.clone_from(&shown);
        let page = head.page;
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|head| {
                if let Some(shown) = &shown {
                    lay_head(head, page, shown, &pictures);
                }
            });
    }
}

fn lay_head(
    head: &mut ChildSpawnerCommands,
    page: OrganizerInspector,
    shown: &Shown,
    pictures: &Pictures,
) {
    head.spawn(ui::text(shown.question, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    let mut across = ui::row();
    across.width = percent(100);
    across.aspect_ratio = Some(WIDTH / shown.picture.cut().height());
    head.spawn((across, pictures.of(shown.picture)));
    if let Some(under) = &shown.under {
        head.spawn(ui::text(under, 17.0, theme::PAPER));
    }
    if !shown.seats.is_empty() {
        head.spawn(ui::text(SEATS, 13.0, theme::GRAY));
        head.spawn(lay_out::wrapping(lay_out::rank(4.0), 4.0))
            .with_children(|row| {
                for seat in &shown.seats {
                    lay_seat(row, seat);
                }
            });
    }
    sheets::lay(head, FOUR_IN_A_ROW, &shown.cards);
    let (prefix, rules) = rules(page);
    rule_boxes::headings(head, prefix, rules);
}

/// How to read the row of seats.
const SEATS: &str = "The seats: ours carry a flag, and the incumbents' a lock.";

/// The size at which the fifteen seats of the commission stand in a row.
const SEAT: Vec2 = Vec2::new(59.0, 52.0);

/// A seat: a slip with its number and what it did. Ours are lit and in red, and the others stand in the shade.
fn lay_seat(row: &mut ChildSpawnerCommands, seat: &SeatMark) {
    let (light, ink) = if seat.ours {
        (SheetLight::Lit, theme::play(ColorToken::PrintRed))
    } else {
        (SheetLight::Shaded, theme::PRINT)
    };
    // The stock's own margin would leave a slip this narrow no room for a word.
    let mut slip = lay_out::wide(lay_out::upright(lay_out::file(0.0), SEAT.y), SEAT.x);
    slip.padding = UiRect::axes(px(8), px(5));
    row.spawn((
        slip,
        PrintedStock {
            stock: CardStock::Ticket,
            light,
        },
        Name::new(format!("Seat {}", seat.number)),
    ))
    .with_children(|slip| {
        slip.spawn(lay_out::rank(3.0)).with_children(|top| {
            top.spawn(ui::text(seat.number.to_string(), 15.0, ink))
                .insert(ObserverFontRole::Display);
            top.spawn(board::glyph(
                if seat.ours { Glyph::Flag } else { Glyph::Lock },
                13.0,
            ));
        });
        slip.spawn(ui::text(&seat.did, 11.0, theme::PRINT));
    });
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        let told = PAGES.into_iter().find_map(|page| {
            let (prefix, rules) = rules(page);
            rule_boxes::told(&request.key, prefix, rules)
        });
        if let Some(composed) = told {
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

pub(super) fn install(app: &mut App) {
    load_pictures(app);
    app.init_resource::<Opened>()
        .add_systems(Update, lay.in_set(ObserverSet::Paint));
}

/// Fills the boxes, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}
