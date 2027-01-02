//! The state types of the tree and the two computed states.

use bevy::prelude::*;

use crate::map::UsState;

/// The screen the player is on. The default is the warning that opens the client.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    /// The content warning shown first.
    #[default]
    Warning,
    /// The production introduction.
    Intro,
    /// The title screen. It can hold a loaded campaign.
    Title,
    /// The game over a loaded campaign.
    InGame,
}

/// The page of the title menu. It exists only on [`Screen::Title`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::Title)]
pub enum TitleMenu {
    /// The home page with New Game, Continue and the other destinations.
    #[default]
    Home,
    /// The list of saved games.
    SavedGames,
    /// The list of observer campaigns.
    Campaigns,
    /// The settings page.
    Settings,
    /// The comparison of two saved games. Back returns to the saved games.
    Comparison,
}

/// Whether the title is starting a campaign. It exists only on [`Screen::Title`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::Title)]
pub enum Launch {
    /// Nothing is starting.
    #[default]
    Idle,
    /// A campaign was requested and the runtime has not yet answered.
    Pending,
}

/// The overlay over the game world. It exists only on [`Screen::InGame`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::InGame)]
pub enum Overlay {
    /// No overlay: the world is live.
    #[default]
    None,
    /// The pause menu.
    PauseMenu,
    /// The in-game settings page, reached from the pause menu.
    Settings,
}

/// The popover open over the live world. It exists only while [`Overlay::None`] holds.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Overlay = Overlay::None)]
pub enum Popover {
    /// No popover.
    #[default]
    None,
    /// The time controls.
    TimeControls,
    /// The lens picker.
    LensPicker,
    /// The interface tour. The world under it shows and takes no input.
    InterfaceTour,
}

/// The workspace of the game. It exists only on [`Screen::InGame`].
///
/// Entering the game gives the workspace the campaign opens in. A visit to the title forgets it.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::InGame)]
pub enum Workspace {
    /// The map of the world.
    #[default]
    Map,
    /// The production view of one county.
    Production,
    /// The organizer's own workspace.
    Organizer,
    /// The class hypergraph of one county.
    Classes,
    /// The money and the work of the whole country, on two maps over each other.
    Circulation,
    /// What every company's shares sell for, and what moved them.
    Market,
}

/// The rail of the map. It exists only in [`Workspace::Map`], and leaving the map forgets it.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Map)]
pub enum MapRail {
    /// The inspector of the selected county.
    #[default]
    Inspector,
    /// The Archive dossier. The wiki page is a panel that shows with it.
    Dossier,
    /// The history of committed periods.
    History,
}

/// How close the map stands: the whole country by state, or one state by county.
///
/// It exists in a game and not only on the map, so a visit to another workspace comes back to the
/// state that was open.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Screen = Screen::InGame)]
pub enum MapLevel {
    /// The country. A press on the land opens its state.
    #[default]
    Country,
    /// One state. A press on one of its counties selects it.
    State(UsState),
}

impl MapLevel {
    /// The state that is open; `None` over the whole country.
    #[must_use]
    pub const fn state(self) -> Option<UsState> {
        match self {
            Self::Country => None,
            Self::State(state) => Some(state),
        }
    }
}

/// The rail of the production view. It exists only in [`Workspace::Production`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Production)]
pub enum ProductionRail {
    /// No rail.
    #[default]
    Closed,
    /// The readings of the selected site.
    Readings,
    /// The history of committed periods.
    History,
}

/// The rail of the class hypergraph. It exists only in [`Workspace::Classes`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Classes)]
pub enum ClassesRail {
    /// No rail.
    #[default]
    Closed,
    /// The history of committed periods.
    History,
}

/// The rail of the money and the work. It exists only in [`Workspace::Circulation`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Circulation)]
pub enum CirculationRail {
    /// No rail.
    #[default]
    Closed,
    /// The history of committed periods.
    History,
}

/// The rail of the share market. It exists only in [`Workspace::Market`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Market)]
pub enum MarketRail {
    /// No rail.
    #[default]
    Closed,
    /// The history of committed periods.
    History,
}

/// What the share market's page stands on. It exists only in [`Workspace::Market`], beside its rail, and leaving the
/// workspace forgets it.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Market)]
pub enum MarketPlate {
    /// Every company, in a table.
    #[default]
    Everybody,
    /// One company, close: what moved its price, where its people work, and a strike there.
    Company,
}

/// The side of the plate the class workspace shows. It exists only in [`Workspace::Classes`],
/// beside its rail, and leaving the workspace forgets it.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Classes)]
pub enum ClassesPlate {
    /// The body of the county: who works for whom, and what flows between them.
    Economy,
    /// The topology, which the workspace opens on: where the county's people stand, and what they gave their hours to.
    #[default]
    Standing,
    /// How everybody spends the hours of a turn, from the Earth down to a household group.
    Day,
    /// What ties the county to other places: the money and the goods that go in and out.
    Ties,
}

impl ClassesPlate {
    /// The next side of the plate.
    #[must_use]
    pub const fn turned(self) -> Self {
        match self {
            Self::Economy => Self::Standing,
            Self::Standing => Self::Day,
            Self::Day => Self::Ties,
            Self::Ties => Self::Economy,
        }
    }
}

/// The inspector of the organizer's workspace. It exists only in [`Workspace::Organizer`].
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(Workspace = Workspace::Organizer)]
pub enum OrganizerInspector {
    /// No inspector.
    #[default]
    Closed,
    /// The cited evidence.
    Evidence,
    /// The relationships of the organization.
    Relationships,
    /// The direction of the organization.
    Direction,
    /// The receipts of committed acts.
    Receipts,
    /// The organizer's personal notes.
    Notes,
    /// The review of a pending act.
    Review,
    /// The practices of the organization.
    Practices,
    /// The hearing.
    Hearing,
    /// The organization's next meeting: its agenda and the answer to each item.
    Meeting,
    /// The events of the viewed period and what each came after (ADR340).
    Events,
    /// The county's ledger.
    CountyLedger,
    /// The county's roster.
    CountyRoster,
    /// The county's session.
    CountySession,
    /// The food run.
    FoodRun,
    /// The closing report of a campaign that has run its final period (PER-403).
    ClosingReport,
    /// The strike fund behind a call of a stoppage: how long it pays the members who stop
    /// (PER-403).
    StrikeFund,
    /// How a strike of ours ended, in the period in which we learn of it: what it won, what it cost us and what
    /// comes next.
    StrikeOver,
    /// Where to call a stoppage: the forecast of a call at each workplace where the
    /// organization has members, and the controls that draft a call there (ADR349).
    StrikeSites,
    /// Where to organize: each workplace of the organization's county where it may organize, what
    /// it knows of each, and the controls that draft an investigation or a contact there (ADR360).
    OrganizeSites,
    /// Tenants and landlords: who owns the county's rented homes, whom they put out, and the controls that meet
    /// their tenants or call a rent strike (ADR430).
    Tenants,
    /// Living off the books: what employers keep of the pay they owe, and how people who go short make up some of
    /// what they lack (ADR490).
    OffTheBooks,
    /// City PD's detention of a member: who was taken, for how long, and whose contacts went
    /// cold (PER-403).
    Detention,
    /// The doctrine tree and the State's tree: which line we declare, and what the police can
    /// do to us now, as far as we know (PER-403).
    Doctrine,
    /// The campaign for the county's body: which road we take for each seat, whom we must reach
    /// before its count, and what it costs us; the controls that draft the campaign's acts
    /// (ADR364, elections and government design G.3).
    Campaign,
    /// The county's government: who holds the county, what law is in force over us, and what our
    /// seats can do; the controls that move a bill (ADR364, design G.3).
    Government,
    /// How the commission voted on our bill, in the period of the vote: whether it is law, for whom, and who voted
    /// which way (ADR364).
    CountyVote,
    /// The notice of a count that is news: what it said, and why, row by row (ADR364, design G.3).
    Election,
    /// The head of the empire: imperial rent, who gives the hours of it and who takes them (ADR413, ADR414).
    Empire,
    /// The regions abroad: what each sends the country, which are cut off, and what the loss does at home
    /// (ADR392).
    Abroad,
    /// The jails and prisons: who is held, where an uprising stands, and the order that sends our members' hours there
    /// (ADR450, ADR452).
    Prisons,
    /// Every jail and prison, one by one: what the reading of the jails and prisons leaves behind a tap.
    PrisonRoll,
    /// The land: how much soil each place's farming has left, and whose soil the country's food comes from (ADR440).
    Land,
    /// The contradictions the game measures: which side of each leads, and how far apart the two are; shown in
    /// god mode's full view alone (ADR422).
    Contradictions,
    /// The nations of the county's people, and what the settler program takes and pays (ADR480).
    Nations,
    /// Contact: the card table of an engagement with the State at the street, where the
    /// organizer loads a hand, plays it out against the State's dice or leaves it to the engine.
    Contact,
    /// The history of committed periods, which the board's Trends button opens. It is not a
    /// reading: it shows in the shell's History region and the board under it takes input.
    History,
}

/// The view of a campaign: which of the two read capabilities the page shows.
///
/// It is a root state, so it holds on every screen. The session keys its reads to a view, and
/// the reducer brings this state into line with that key at each of its points.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Perspective {
    /// Everything the observer product can read.
    #[default]
    FullObserver,
    /// Only what the player knows.
    PlayerKnowledge,
}

impl Workspace {
    /// The workspace a campaign opens in: the organizer's for an organizer campaign and the
    /// map for any other.
    #[must_use]
    pub const fn opening(organizer_campaign: bool) -> Self {
        if organizer_campaign {
            Self::Organizer
        } else {
            Self::Map
        }
    }
}

impl OrganizerInspector {
    /// Whether a reading is open over the board: any value but [`Self::Closed`] and
    /// [`Self::History`].
    #[must_use]
    pub const fn is_reading(self) -> bool {
        !matches!(self, Self::Closed | Self::History)
    }

    /// Whether the organizer's boards can be opened from here: from the board itself, and from Everything we can do,
    /// which lists them first.
    #[must_use]
    pub const fn lists_boards(self) -> bool {
        !self.is_reading() || matches!(self, Self::Practices)
    }

    /// The reading open over the board; [`Self::Closed`] while History shows.
    #[must_use]
    pub const fn reading(self) -> Self {
        if self.is_reading() {
            self
        } else {
            Self::Closed
        }
    }
}

impl Perspective {
    /// The words the interface shows for the view.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FullObserver => "FULL OBSERVER",
            Self::PlayerKnowledge => "PLAYER KNOWLEDGE",
        }
    }

    /// The other view.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::FullObserver => Self::PlayerKnowledge,
            Self::PlayerKnowledge => Self::FullObserver,
        }
    }
}

/// Computed: the game world is live, with no overlay over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldLive;

impl ComputedStates for WorldLive {
    type SourceStates = (Screen, Option<Overlay>);

    fn compute((screen, overlay): (Screen, Option<Overlay>)) -> Option<Self> {
        (screen == Screen::InGame && overlay == Some(Overlay::None)).then_some(Self)
    }
}

/// Computed: the title shows the comparison page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Comparing;

impl ComputedStates for Comparing {
    type SourceStates = Option<TitleMenu>;

    fn compute(page: Option<TitleMenu>) -> Option<Self> {
        (page == Some(TitleMenu::Comparison)).then_some(Self)
    }
}
