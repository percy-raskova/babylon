//! The wiki page view: one Archive page with its typed cards on screen.
//!
//! One page read binds the exact committed observation the session shows:
//! the retained Archive dossier for the subject through the fog-safe
//! reader, the workplace's economy site resolved from snapshot rows the
//! reader already returned, and every registry card rendered against that
//! request. The page states which view it is showing, keeps back and
//! forward history, and links subjects with the fog-safe placeholder for
//! unknown pages. Nothing on the page invents a value: each card carries
//! its own rows, its own missing reason, or its own named refusal.

use babylon_material_circuit::SiteId;
use babylon_persistence::archive_revision::{
    ArchiveDossierBounds, ArchiveDossierLink, ArchiveDossierRead, ArchiveDossierState,
    ArchiveReadScope,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use babylon_persistence::{ArchiveSubjectKind, SemanticArchiveReader};

use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::tasks::{self, AsyncComputeTaskPool, Task};
use bevy::text::LineBreak;

use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::dossier;
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_focus::{ObserverFocusTarget, ObserverKeyboardActivate};
use crate::observer_io::ObserverSet;
use crate::observer_ui::{ObserverFontRole, ObserverFrame, ObserverUiState};
use crate::palette;
use crate::ui::dossier_card;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{self, CardOutcome, CardRequest, CardSpec};
use crate::wiki::nav::{WikiNavigation, WikiPageRequested, WikiPageTarget};
use crate::wiki::workplace::{self, WorkplaceSiteBinding};

use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// The one surface this view renders (ADR300).
const WIKI_SURFACE: SurfaceId = SurfaceId::ArchiveWiki;

/// The honest line when the registry serves no card for the page's kind.
const NO_CARDS_YET: &str = "No wiki cards serve this page kind yet.";

/// One complete page read at an exact committed observation.
///
/// No `Debug` or `PartialEq`: the carried `CardSpec` is a bare fn-pointer
/// table, so equality and printing are never claimed for a read.
#[derive(Clone)]
pub struct WikiPageRead {
    /// The exact request every card rendered against.
    pub request: CardRequest,
    /// The retained Archive dossier for the subject, with its own state.
    pub archive: ArchiveDossierRead,
    /// Every card for the page kind, in registry order, with its outcome.
    pub cards: Vec<(&'static CardSpec, CardOutcome)>,
}

/// Why one page read failed; database errors never become content absence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WikiFetchError {
    /// The fog-safe Archive reader is not configured.
    ReaderAbsent(String),
    /// The Archive read itself refused.
    ReadFailed(String),
}

impl std::fmt::Display for WikiFetchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::ReaderAbsent(detail) => {
                write!(formatter, "Archive reader not configured ({detail})")
            }
            Self::ReadFailed(detail) => {
                write!(formatter, "Archive fetch failed — {detail}")
            }
        }
    }
}

/// One read task for the currently open page.
#[derive(Resource, Debug, Default)]
pub enum WikiFetchState {
    /// No page read is pending.
    #[default]
    Idle,
    /// Reading the current page at its committed observation.
    InFlight {
        target: WikiPageTarget,
        request: CardRequest,
        task: Task<Result<WikiPageRead, WikiFetchError>>,
    },
    /// The read refused at this request; the reason shows on the page
    /// until the player opens a different observation.
    Failed {
        request: CardRequest,
        error: WikiFetchError,
    },
}

/// The installed page. Consumers must admit the captured request before
/// reading, exactly like the dossier card's installed observation.
#[derive(Resource, Default)]
pub struct InstalledWikiPage(pub Option<WikiPageRead>);

/// One wiki control: a subject link, history steps, or closing the view.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
enum WikiControl {
    /// Open one linked subject page.
    Link(WikiPageTarget),
    /// Step one page back.
    Back,
    /// Step one page forward.
    Forward,
    /// Close the page view.
    Close,
}

/// Which zone of the page one entity renders; one marker per zone.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WikiZone {
    /// The subject title line.
    Title,
    /// The page's decision question, or its honest fallback.
    Question,
    /// The dual-tick honesty header and the named view line.
    Status,
    /// The ordered cards.
    Cards,
    /// The subject-link chips.
    Places,
    /// Back, forward and close.
    Actions,
}

/// The page panel root marker.
#[derive(Component, Debug)]
pub struct WikiPageRoot;

/// The places-panel container; the repaint shows it only when the page has
/// subject links.
#[derive(Component, Debug)]
struct WikiPlacesPanel;

/// A clickable row on the page: a link chip or a history control.
#[derive(Component, Clone, Debug)]
struct WikiControlNode {
    control: WikiControl,
}

/// Derive the exact committed card request for one page from the session.
///
/// `None` refuses a campaign mismatch or a noncanonical committed
/// observation, exactly like the dossier card's scope admission. The
/// workplace's economy site binds here, once, from the snapshot rows the
/// reader already returned.
#[must_use]
pub fn page_request(
    target: &WikiPageTarget,
    campaign: CampaignId,
    session: &ObserverSession,
    snapshot: &ObserverEconomySnapshot,
) -> Option<CardRequest> {
    if campaign != session.campaign {
        return None;
    }
    Some(CardRequest {
        campaign,
        subject: target.subject().clone(),
        tick: snapshot.resolve_tick,
        foundation: crate::cli::identity_bytes(&snapshot.foundation_digest)?,
        tick_hash: snapshot
            .tick_content_hash
            .as_deref()
            .and_then(crate::cli::identity_bytes),
        visibility: snapshot.visibility,
        workplace_site: bound_workplace_site(target, snapshot),
        // The owning company is resolved off-thread by `fetch_page`, never
        // on the frame thread; unbound stays `None`.
        workplace_company: None,
    })
}

/// Bind the page's workplace subject to its economy site from the snapshot
/// rows the reader already returned; other subject kinds stay unbound, and
/// an unbindable workplace stays honestly unbound rather than guessed.
fn bound_workplace_site(
    target: &WikiPageTarget,
    snapshot: &ObserverEconomySnapshot,
) -> Option<SiteId> {
    if target.subject().kind() != ArchiveSubjectKind::Workplace {
        return None;
    }
    let workplace_id = target.subject().id().parse::<u64>().ok()?;
    let production = snapshot.production.as_ref()?;
    let staffing = production.staffing_accounts.iter().map(|account| {
        (
            account.site_id.as_str(),
            account.subject.scenario.as_str(),
            account.subject.local_name.as_str(),
        )
    });
    let cohorts = production.process_attributions.iter().map(|attribution| {
        (
            attribution.site_id.as_str(),
            attribution.cohort_subject.scenario.as_str(),
            attribution.cohort_subject.local_name.as_str(),
        )
    });
    match workplace::bind_workplace_site(workplace_id, staffing.chain(cohorts)) {
        WorkplaceSiteBinding::Bound(site) => Some(site),
        WorkplaceSiteBinding::Unbound | WorkplaceSiteBinding::Ambiguous => None,
    }
}

/// Read one whole page at the request's committed observation.
fn fetch_page(mut request: CardRequest) -> Result<WikiPageRead, WikiFetchError> {
    let scope = committed_scope(&request)?;
    let archive = archive_page_read(&scope, &request)?;
    // The owning-company binding runs beside the archive read, off-thread;
    // a refused or absent binding stays unbound and no card guesses one.
    request.workplace_company = super::cards::access::owning_company_read(&request);
    let cards = card::cards_for(request.subject.kind())
        .map(|spec| (spec, (spec.render)(&request)))
        .collect();
    Ok(WikiPageRead {
        request,
        archive,
        cards,
    })
}

/// The exact committed Archive scope for one request.
fn committed_scope(request: &CardRequest) -> Result<ArchiveReadScope, WikiFetchError> {
    let hash_hex = request.tick_hash.map(crate::dossier::hex_bytes);
    dossier::observation_scope(request.campaign, request.tick, hash_hex.as_deref())
        .map_err(WikiFetchError::ReadFailed)
}

/// The retained Archive dossier for the subject through the fog-safe reader.
fn archive_page_read(
    scope: &ArchiveReadScope,
    request: &CardRequest,
) -> Result<ArchiveDossierRead, WikiFetchError> {
    let reader = SemanticArchiveReader::from_env()
        .map_err(|error| WikiFetchError::ReaderAbsent(error.to_string()))?;
    reader
        .dossier_as_of(scope, &request.subject, &ArchiveDossierBounds::default())
        .map_err(|error| WikiFetchError::ReadFailed(error.to_string()))
}

/// The session and frame the page read binds to.
#[derive(SystemParam)]
struct WikiReadIdentity<'w> {
    campaign: Res<'w, crate::ui::dossier_card::DossierCampaignId>,
    session: Option<Res<'w, ObserverSession>>,
    frame: Option<Res<'w, ObserverFrame>>,
}

impl WikiReadIdentity<'_> {
    fn page_request(&self, target: &WikiPageTarget) -> Option<CardRequest> {
        let session = self.session.as_ref()?;
        let snapshot = self.frame.as_ref()?.for_session(session)?;
        page_request(target, self.campaign.0, session, snapshot)
    }

    /// The session still shows the observation the captured read bound.
    fn observation_still_open(&self, request: &CardRequest) -> bool {
        self.session.as_ref().is_some_and(|session| {
            session.campaign == request.campaign && session.viewed_tick == request.tick
        })
    }
}

/// Drive one page read per open target at the session's committed
/// observation; a stale completion is refused by the collector.
fn drive_wiki_page(
    identity: WikiReadIdentity,
    navigation: Res<WikiNavigation>,
    mut fetch: ResMut<WikiFetchState>,
    installed: Res<InstalledWikiPage>,
) {
    let Some(target) = navigation.current().cloned() else {
        return;
    };
    let Some(request) = identity.page_request(&target) else {
        return;
    };
    match &*fetch {
        WikiFetchState::InFlight { .. } => return,
        WikiFetchState::Failed {
            request: failed, ..
        } if *failed == request => return,
        WikiFetchState::Idle | WikiFetchState::Failed { .. } => {}
    }
    if installed
        .0
        .as_ref()
        .is_some_and(|read| read.request == request)
    {
        return;
    }
    let read_request = request.clone();
    let task = AsyncComputeTaskPool::get().spawn(async move { fetch_page(read_request) });
    *fetch = WikiFetchState::InFlight {
        target,
        request,
        task,
    };
}

/// Collect the completed page read, refusing a stale completion: the page
/// must still be open, and the session must still show the observation the
/// read captured.
fn collect_wiki_page(
    identity: WikiReadIdentity,
    navigation: Res<WikiNavigation>,
    mut fetch: ResMut<WikiFetchState>,
    mut installed: ResMut<InstalledWikiPage>,
) {
    let (target, request, done) = match &mut *fetch {
        WikiFetchState::InFlight {
            target,
            request,
            task,
        } => (
            target,
            request,
            tasks::block_on(bevy::tasks::futures_lite::future::poll_once(task)),
        ),
        WikiFetchState::Idle | WikiFetchState::Failed { .. } => return,
    };
    let Some(done) = done else {
        return;
    };
    let still_open =
        navigation.current() == Some(&*target) && identity.observation_still_open(&*request);
    if !still_open {
        // A stale completion never installs; the driver re-serves the page
        // the player still has open.
        *fetch = WikiFetchState::Idle;
        return;
    }
    match done {
        Ok(read) => {
            *installed = InstalledWikiPage(Some(read));
            *fetch = WikiFetchState::Idle;
        }
        Err(error) => {
            *fetch = WikiFetchState::Failed {
                request: request.clone(),
                error,
            };
        }
    }
}

/// Apply admitted page controls to the navigation.
fn apply_wiki_controls(
    mut requests: MessageReader<WikiControl>,
    mut requested: MessageReader<WikiPageRequested>,
    mut navigation: ResMut<WikiNavigation>,
) {
    for control in requests.read() {
        match control {
            WikiControl::Link(target) => navigation.open(target.clone()),
            WikiControl::Back => {
                navigation.go_back();
            }
            WikiControl::Forward => {
                navigation.go_forward();
            }
            WikiControl::Close => navigation.close(),
        }
    }
    for open in requested.read() {
        navigation.open(open.target.clone());
    }
}

/// Repaint the page panel from the installed read and navigation.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
fn repaint_wiki_page(
    mut commands: Commands,
    identity: WikiReadIdentity,
    navigation: Res<WikiNavigation>,
    fetch: Res<WikiFetchState>,
    installed: Res<InstalledWikiPage>,
    ui: Option<Res<ObserverUiState>>,
    zones: Query<(Entity, &WikiZone)>,
    mut panels: Query<&mut Node, With<WikiPlacesPanel>>,
    mut roots: Query<&mut Visibility, With<WikiPageRoot>>,
) {
    let visible = page_visible(&navigation, ui.as_deref());
    for mut root in &mut roots {
        *root = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    let Some(target) = navigation.current() else {
        return;
    };
    if !visible {
        return;
    }
    let focus_context = identity.session.as_ref().map(|session| session.context());

    let mut title = None;
    let mut question = None;
    let mut status = None;
    let mut cards = None;
    let mut places = None;
    let mut actions = None;
    for (entity, zone) in &zones {
        match zone {
            WikiZone::Title => title = Some(entity),
            WikiZone::Question => question = Some(entity),
            WikiZone::Status => status = Some(entity),
            WikiZone::Cards => cards = Some(entity),
            WikiZone::Places => places = Some(entity),
            WikiZone::Actions => actions = Some(entity),
        }
    }
    let (Some(title), Some(question), Some(status), Some(cards), Some(places), Some(actions)) =
        (title, question, status, cards, places, actions)
    else {
        return;
    };

    // Only the read that answers the still-open page may paint.
    let read = installed
        .0
        .as_ref()
        .filter(|read| read.request.subject == *target.subject());
    let retained = read.and_then(|read| dossier::retained_page(&read.archive));

    let title_text = retained
        .map(|page| page.title.clone())
        .or_else(|| target.label().map(str::to_owned))
        .unwrap_or_else(|| {
            babylon_persistence::fog_chip(target.subject().kind().as_str(), target.subject().id())
        });
    set_line(
        &mut commands,
        title,
        title_text,
        palette::BONE,
        24.0,
        ObserverFontRole::Display,
    );

    let question_text = retained.map_or_else(
        || "The committed Archive page for this subject is being read.".into(),
        |page| page.question.clone(),
    );
    set_line(
        &mut commands,
        question,
        question_text,
        palette::GOLD,
        13.0,
        ObserverFontRole::Body,
    );

    let status_segments = wiki_status_segments(read, &fetch);
    set_segments(&mut commands, status, &status_segments);

    let card_rows = wiki_card_rows(read);
    set_segment_rows(&mut commands, cards, &card_rows);

    let links: &[ArchiveDossierLink] = retained.map_or(&[], |page| page.links.as_slice());
    paint_wiki_places(&mut commands, places, links, focus_context.clone());
    for mut panel in &mut panels {
        panel.display = if links.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
    }

    paint_wiki_controls(&mut commands, actions, &navigation, focus_context);
}

/// The status zone: the named view with dual-tick honesty, or the read's
/// own failure or waiting state.
fn wiki_status_segments(
    read: Option<&WikiPageRead>,
    fetch: &WikiFetchState,
) -> Vec<DossierSegment> {
    if let WikiFetchState::Failed { error, .. } = fetch {
        return vec![DossierSegment {
            text: error.to_string(),
            tone: DossierTone::Crimson,
        }];
    }
    let Some(read) = read else {
        return vec![DossierSegment {
            text: "Waiting for the committed observation.".into(),
            tone: DossierTone::BoneDim,
        }];
    };
    let view = match read.request.visibility {
        ObserverVisibility::FullObserver => "full observer view",
        ObserverVisibility::KnownPreview => "known-only view",
    };
    let mut segments = vec![DossierSegment {
        text: format!("{view} · committed period {}", read.request.tick),
        tone: DossierTone::BoneDim,
    }];
    match &read.archive.state {
        ArchiveDossierState::Ready {
            verified_through_tick,
            ..
        } => segments.push(DossierSegment {
            text: format!(
                " · Archive verified through {verified_through_tick} of durable {}",
                read.archive.durable_tick
            ),
            tone: DossierTone::Gold,
        }),
        ArchiveDossierState::Pending { .. } => segments.push(DossierSegment {
            text: " · Archive processing is pending".into(),
            tone: DossierTone::Crimson,
        }),
        ArchiveDossierState::Unavailable(reason) => segments.push(DossierSegment {
            text: format!(" · {reason:?}"),
            tone: DossierTone::Crimson,
        }),
    }
    segments
}

/// The cards zone: per registry card, its question, its outcome rows or
/// honest refusal, and the committed-period citation. A kind the registry
/// serves no card names the gap instead of rendering an empty zone.
fn wiki_card_rows(read: Option<&WikiPageRead>) -> Vec<Vec<DossierSegment>> {
    let Some(read) = read else {
        return vec![vec![DossierSegment {
            text: "Reading the committed observation…".into(),
            tone: DossierTone::BoneDim,
        }]];
    };
    if read.cards.is_empty() {
        return vec![vec![DossierSegment {
            text: NO_CARDS_YET.to_owned(),
            tone: DossierTone::BoneDim,
        }]];
    }
    let mut card_rows: Vec<Vec<DossierSegment>> = Vec::new();
    for (spec, outcome) in &read.cards {
        card_rows.push(vec![DossierSegment {
            text: spec.question.to_owned(),
            tone: DossierTone::Gold,
        }]);
        match outcome {
            CardOutcome::Rows(rows) => card_rows.extend(rows.iter().cloned()),
            CardOutcome::Missing(why) => card_rows.push(vec![DossierSegment {
                text: why.clone(),
                tone: DossierTone::BoneDim,
            }]),
            CardOutcome::Refused(why) => card_rows.push(vec![DossierSegment {
                text: why.clone(),
                tone: DossierTone::Crimson,
            }]),
        }
        card_rows.push(vec![DossierSegment {
            text: card::citation(&read.request),
            tone: DossierTone::BoneDim,
        }]);
    }
    card_rows
}

/// The places zone: one fog-safe chip per retained link.
fn paint_wiki_places(
    commands: &mut Commands,
    places: Entity,
    links: &[ArchiveDossierLink],
    focus_context: Option<ObservationContext>,
) {
    commands.entity(places).despawn_related::<Children>();
    for link in links {
        let chip_text = link.retained_label.clone().unwrap_or_else(|| {
            babylon_persistence::fog_chip(link.target.kind().as_str(), link.target.id())
        });
        let chip_target = WikiPageTarget::new(
            link.target.kind(),
            link.target.id().to_owned(),
            link.retained_label.clone(),
        )
        .expect("the link's target satisfies the constructor invariants");
        commands.entity(places).with_child((
            Text::new(chip_text),
            TextColor(palette::BONE),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            Node {
                padding: UiRect::horizontal(px(8)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BorderColor::all(palette::GOLD.with_alpha(0.5)),
            ObserverFontRole::Body,
            DeclaredSurface::new(WIKI_SURFACE),
            WikiControlNode {
                control: WikiControl::Link(chip_target),
            },
            ObserverFocusTarget::action(focus_context.clone()),
        ));
    }
}

/// The actions zone: history controls, dimmed when unreachable.
fn paint_wiki_controls(
    commands: &mut Commands,
    actions: Entity,
    navigation: &WikiNavigation,
    focus_context: Option<ObservationContext>,
) {
    let controls = [
        ("Back", navigation.can_go_back(), WikiControl::Back),
        ("Forward", navigation.can_go_forward(), WikiControl::Forward),
        ("Close", true, WikiControl::Close),
    ];
    commands.entity(actions).despawn_related::<Children>();
    for (label, enabled, control) in controls {
        commands.entity(actions).with_child((
            Text::new(label),
            TextColor(if enabled {
                palette::BONE
            } else {
                palette::BONE.with_alpha(0.4)
            }),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            Node {
                padding: UiRect::horizontal(px(10)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BorderColor::all(palette::GOLD.with_alpha(0.5)),
            ObserverFontRole::Body,
            DeclaredSurface::new(WIKI_SURFACE),
            WikiControlNode { control },
            ObserverFocusTarget::action(focus_context.clone()),
        ));
    }
}

// ---- Panel chrome ----

fn wiki_gold_rule() -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(1),
            ..default()
        },
        BackgroundColor(palette::GOLD.with_alpha(0.25)),
    )
}

fn wiki_section_header(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextColor(palette::GOLD),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        ObserverFontRole::Body,
        DeclaredSurface::new(WIKI_SURFACE),
    )
}

/// Rebuild one zone entity's content from toned segments.
fn set_segments(commands: &mut Commands, zone: Entity, segments: &[DossierSegment]) {
    commands.entity(zone).despawn_related::<Children>();
    for segment in segments {
        commands.entity(zone).with_child((
            TextSpan::new(segment.text.clone()),
            TextColor(dossier_card::tone_color(segment.tone)),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            ObserverFontRole::Body,
            DeclaredSurface::new(WIKI_SURFACE),
        ));
    }
}

/// Rebuild one zone entity as a single styled line.
fn set_line(
    commands: &mut Commands,
    zone: Entity,
    text: String,
    color: Color,
    font_size: f32,
    font_role: ObserverFontRole,
) {
    commands.entity(zone).despawn_related::<Children>();
    commands.entity(zone).with_child((
        TextSpan::new(text),
        TextColor(color),
        TextFont {
            font_size: FontSize::Px(font_size),
            ..default()
        },
        font_role,
        DeclaredSurface::new(WIKI_SURFACE),
    ));
}

/// Rebuild one zone entity's children as one multi-segment row per entry.
fn set_segment_rows(commands: &mut Commands, zone: Entity, rows: &[Vec<DossierSegment>]) {
    commands.entity(zone).despawn_related::<Children>().insert((
        Node {
            width: percent(100),
            min_width: px(0),
            max_width: percent(100),
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            row_gap: px(12),
            ..default()
        },
        TextLayout::linebreak(LineBreak::WordOrCharacter),
    ));
    for row in rows {
        commands.entity(zone).with_children(|parent| {
            parent
                .spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextLayout::linebreak(LineBreak::WordOrCharacter),
                    Node {
                        width: percent(100),
                        min_width: px(0),
                        max_width: percent(100),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    ObserverFontRole::Exact,
                    DeclaredSurface::new(WIKI_SURFACE),
                ))
                .with_children(|text| {
                    for segment in row {
                        text.spawn((
                            TextSpan::new(segment.text.clone()),
                            TextColor(dossier_card::tone_color(segment.tone)),
                            TextFont {
                                font_size: FontSize::Px(if segment.tone == DossierTone::Dim {
                                    11.0
                                } else {
                                    14.0
                                }),
                                ..default()
                            },
                            ObserverFontRole::Exact,
                            DeclaredSurface::new(WIKI_SURFACE),
                        ));
                    }
                });
        });
    }
}

/// Focused activation of one wiki control emits its message.
fn wiki_control_activate(
    event: On<ObserverKeyboardActivate>,
    controls: Query<&WikiControlNode>,
    mut writer: MessageWriter<WikiControl>,
) {
    let Ok(node) = controls.get(event.entity) else {
        return;
    };
    writer.write(node.control.clone());
}

/// `Startup`: spawn the centered wiki panel with every zone present but
/// empty; the repaint fills zones from resources.
fn spawn_wiki_page(mut commands: Commands) {
    let zone = |kind: WikiZone| (kind, DeclaredSurface::new(WIKI_SURFACE));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(25),
                right: percent(25),
                top: px(24),
                bottom: px(24),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: UiRect::all(px(16)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(palette::FIELD.with_alpha(0.96)),
            BorderColor::all(palette::GOLD.with_alpha(0.35)),
            BoxShadow::new(Color::BLACK.with_alpha(0.5), px(0), px(4), px(0), px(8)),
            ZIndex(25),
            Visibility::Hidden,
            DeclaredSurface::new(WIKI_SURFACE),
            WikiPageRoot,
            TabGroup::new(21),
        ))
        .with_children(|page| {
            page.spawn((
                Text::new(""),
                TextColor(palette::BONE),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                ObserverFontRole::Display,
                zone(WikiZone::Title),
                ObserverFocusTarget::reading(None),
            ));
            page.spawn((
                Text::new(""),
                TextColor(palette::GOLD),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                ObserverFontRole::Body,
                zone(WikiZone::Question),
            ));
            page.spawn((
                Text::new(""),
                TextFont::default(),
                ObserverFontRole::Body,
                zone(WikiZone::Status),
            ));
            page.spawn(wiki_gold_rule());
            page.spawn(wiki_section_header("C A R D S"));
            page.spawn((
                Text::new(""),
                TextFont::default(),
                ObserverFontRole::Exact,
                zone(WikiZone::Cards),
            ));
            page.spawn((
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    row_gap: px(12.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                DeclaredSurface::new(WIKI_SURFACE),
                WikiPlacesPanel,
            ))
            .with_children(|places| {
                places.spawn(wiki_gold_rule());
                places.spawn(wiki_section_header("S U B J E C T S"));
                places.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(6.0),
                        row_gap: px(6.0),
                        ..default()
                    },
                    zone(WikiZone::Places),
                ));
            });
            page.spawn(wiki_gold_rule());
            page.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(8.0),
                    ..default()
                },
                zone(WikiZone::Actions),
            ));
        });
}

/// The page panel's visibility policy.
fn page_visible(navigation: &WikiNavigation, ui: Option<&ObserverUiState>) -> bool {
    navigation.current().is_some()
        && ui.is_none_or(|ui| {
            ui.archive_open && !ui.menu_open && !ui.splash_visible && !ui.comparison_open
        })
}

/// Wires the wiki page view into an `App`.
pub struct WikiPlugin;

impl Plugin for WikiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WikiNavigation>()
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiFetchState>()
            .add_message::<WikiControl>()
            .add_systems(Startup, spawn_wiki_page)
            .add_systems(
                Update,
                (
                    drive_wiki_page,
                    collect_wiki_page,
                    apply_wiki_controls,
                    repaint_wiki_page,
                )
                    .chain()
                    .after(ObserverSet::Install)
                    .before(ObserverSet::Paint),
            )
            .add_observer(wiki_control_activate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HeadlessVisibilityPlugin;
    use crate::ui::dossier_card::DossierCampaignId;
    use babylon_persistence::archive_revision::{
        ArchiveChangePage, ArchiveDossierPage, ArchiveDossierState,
        ArchiveLinkedPageState as LinkedState,
    };
    use babylon_persistence::{ArchiveCitation, ArchivePageRef, ArchiveSubjectKind};
    use bevy::tasks::TaskPool;
    use uuid::Uuid;

    const VIEW_LINE: &str = "full observer view · committed period 3";
    const MISSING_TEXT: &str =
        "No economy site is bound to this workplace at this committed period.";
    const REFUSED_TEXT: &str = "the committed observer refused this read";

    fn target(id: &str) -> WikiPageTarget {
        WikiPageTarget::new(
            ArchiveSubjectKind::Workplace,
            id,
            Some("Wayne metal-parts workplace".into()),
        )
        .expect("the authored fixture satisfies the constructor invariants")
    }

    fn session() -> ObserverSession {
        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(3, Some("cd".repeat(32)));
        session
    }

    fn frame() -> ObserverFrame {
        ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: campaign_id().as_uuid().to_string(),
                resolve_tick: 3,
                foundation_digest: "ab".repeat(32),
                nominal_world_hash: None,
                tick_content_hash: Some("cd".repeat(32)),
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
                counties: Vec::new(),
                production: None,
            }),
            None,
        )
    }

    fn campaign_id() -> CampaignId {
        CampaignId::from_uuid(Uuid::nil())
    }

    fn expected_request(subject: &ArchivePageRef) -> CardRequest {
        CardRequest {
            campaign: campaign_id(),
            subject: subject.clone(),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: None,
            workplace_company: None,
        }
    }

    fn archive_read(subject: ArchivePageRef) -> ArchiveDossierRead {
        let scope = ArchiveReadScope::committed(campaign_id(), 3, [0xcd; 32])
            .expect("the fixture observation carries the committed value");
        ArchiveDossierRead {
            scope,
            subject: subject.clone(),
            durable_tick: 3,
            processed_tick: 3,
            state: ArchiveDossierState::Ready {
                page: archive_page(),
                verified_through_tick: 3,
            },
        }
    }

    fn archive_page() -> ArchiveDossierPage {
        ArchiveDossierPage {
            revision_id: [1; 32],
            effective_tick: 2,
            content_source: ArchiveReadScope::committed(campaign_id(), 2, [0xaa; 32])
                .expect("the fixture observation carries the committed value"),
            title: "Wayne metal-parts workplace".into(),
            question:
                "What have we learned or performed, and which commitment should we review next?"
                    .into(),
            signals: Vec::new(),
            markdown: "Exact retained narrative".into(),
            content_sha256: [2; 32],
            citations: vec![ArchiveCitation::try_new(
                "observed-source".into(),
                "exact/locator".into(),
            )
            .expect("the authored fixture satisfies the constructor invariants")],
            atoms: Vec::new(),
            links: vec![
                ArchiveDossierLink {
                    target: ArchivePageRef::try_new(ArchiveSubjectKind::Place, "2622000".into())
                        .expect("the authored fixture satisfies the constructor invariants"),
                    retained_label: Some("Retained Detroit".into()),
                    target_state: LinkedState::KnownReady,
                },
                ArchiveDossierLink {
                    target: ArchivePageRef::try_new(ArchiveSubjectKind::Place, "2674900".into())
                        .expect("the authored fixture satisfies the constructor invariants"),
                    retained_label: None,
                    target_state: LinkedState::Unknown,
                },
            ],
            changes: ArchiveChangePage {
                coverage_from_tick: 2,
                changes: Vec::new(),
                next_cursor: None,
            },
        }
    }

    fn installed_read(subject: ArchivePageRef) -> WikiPageRead {
        let request = CardRequest {
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: None,
            ..expected_request(&subject)
        };
        let outcomes = [
            CardOutcome::Rows(vec![vec![DossierSegment {
                text: "Spendable cash  $1.00 → $2.00".into(),
                tone: DossierTone::Bone,
            }]]),
            CardOutcome::Missing(MISSING_TEXT.into()),
            CardOutcome::Refused(REFUSED_TEXT.into()),
        ];
        let cards: Vec<_> = card::cards_for(ArchiveSubjectKind::Workplace)
            .zip(outcomes)
            .collect();
        WikiPageRead {
            request,
            archive: archive_read(subject),
            cards,
        }
    }

    #[test]
    fn a_page_kind_with_no_cards_names_the_gap_honestly() {
        let subject = ArchivePageRef::try_new(ArchiveSubjectKind::County, "26163".into())
            .expect("the authored fixture satisfies the constructor invariants");
        let read = WikiPageRead {
            request: expected_request(&subject),
            archive: archive_read(subject),
            cards: Vec::new(),
        };
        let rows = wiki_card_rows(Some(&read));
        let text: String = rows
            .iter()
            .flat_map(|row| row.iter().map(|segment| segment.text.as_str()))
            .collect();
        assert_eq!(text, "No wiki cards serve this page kind yet.");
    }

    #[test]
    fn the_page_request_binds_the_exact_committed_observation() {
        let target = target("7");
        let session = session();
        let frame = frame();
        let snapshot = frame
            .0
            .as_ref()
            .expect("the fixture frame carries a snapshot");
        let request = page_request(&target, campaign_id(), &session, snapshot)
            .expect("the fixture observation admits the request");
        assert_eq!(request, expected_request(target.subject()));
    }

    #[test]
    fn the_page_request_refuses_a_campaign_mismatch() {
        let target = target("7");
        let session = session();
        let frame = frame();
        let snapshot = frame
            .0
            .as_ref()
            .expect("the fixture frame carries a snapshot");
        let other = CampaignId::from_uuid(Uuid::new_v4());
        assert!(page_request(&target, other, &session, snapshot).is_none());
    }

    #[test]
    fn driving_an_open_page_spawns_one_read_at_the_committed_observation() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<WikiNavigation>()
            .init_resource::<WikiFetchState>()
            .init_resource::<InstalledWikiPage>()
            .add_systems(Update, drive_wiki_page);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.update();

        match app.world().resource::<WikiFetchState>() {
            WikiFetchState::InFlight {
                target, request, ..
            } => {
                assert_eq!(target.subject().id(), "7");
                assert_eq!(request, &expected_request(target.subject()));
            }
            other => panic!("expected one in-flight page read, got {other:?}"),
        }
    }

    #[test]
    fn a_completed_read_installs_for_the_still_open_page() {
        let read = installed_read(
            ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".into())
                .expect("the authored fixture satisfies the constructor invariants"),
        );
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let task = AsyncComputeTaskPool::get().spawn(async move { Ok(read) });
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiNavigation>()
            .insert_resource(WikiFetchState::InFlight {
                target: target("7"),
                request: expected_request(target("7").subject()),
                task,
            })
            .add_systems(Update, collect_wiki_page);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        for _ in 0..16 {
            app.update();
            if app.world().resource::<InstalledWikiPage>().0.is_some() {
                break;
            }
        }

        let installed = app.world().resource::<InstalledWikiPage>();
        assert!(
            installed.0.is_some(),
            "the completed read for the open page installs"
        );
        assert!(matches!(
            app.world().resource::<WikiFetchState>(),
            WikiFetchState::Idle
        ));
    }

    #[test]
    fn a_completed_read_for_a_page_no_longer_open_installs_nothing() {
        let read = installed_read(
            ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".into())
                .expect("the authored fixture satisfies the constructor invariants"),
        );
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let task = AsyncComputeTaskPool::get().spawn(async move { Ok(read) });
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiNavigation>()
            .insert_resource(WikiFetchState::InFlight {
                target: target("7"),
                request: expected_request(target("7").subject()),
                task,
            })
            .add_systems(Update, collect_wiki_page);
        let mut navigation = app.world_mut().resource_mut::<WikiNavigation>();
        navigation.open(target("7"));
        navigation.open(target("9"));
        for _ in 0..16 {
            app.update();
        }

        let installed = app.world().resource::<InstalledWikiPage>();
        assert!(
            installed.0.is_none(),
            "a stale completion for a page no longer open installs nothing"
        );
        assert!(matches!(
            app.world().resource::<WikiFetchState>(),
            WikiFetchState::Idle
        ));
    }

    #[test]
    fn applied_controls_step_history_and_close_the_view() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<WikiNavigation>()
            .add_message::<WikiControl>()
            .add_message::<WikiPageRequested>()
            .add_systems(Update, apply_wiki_controls);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("9"));
        app.world_mut().write_message(WikiControl::Back);
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("7"))
        );
        app.world_mut().write_message(WikiControl::Forward);
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("9"))
        );
        app.world_mut().write_message(WikiControl::Close);
        app.update();
        assert_eq!(app.world().resource::<WikiNavigation>().current(), None);
    }

    #[test]
    fn the_panel_paints_the_page_the_cards_and_the_named_view() {
        let subject = ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".into())
            .expect("the authored fixture satisfies the constructor invariants");
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .insert_resource(InstalledWikiPage(Some(installed_read(subject))))
            .init_resource::<WikiFetchState>()
            .init_resource::<WikiNavigation>()
            .add_message::<WikiControl>()
            .add_message::<WikiPageRequested>()
            .add_systems(Startup, spawn_wiki_page)
            .add_systems(Update, repaint_wiki_page);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.update();
        app.update();

        let spans: String = app
            .world_mut()
            .query::<&TextSpan>()
            .iter(app.world())
            .map(|span| span.0.as_str())
            .collect();
        let root_texts: String = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.as_str())
            .collect();
        let text = format!("{spans}{root_texts}");
        assert!(text.contains("Wayne metal-parts workplace"), "title shows");
        assert!(text.contains(VIEW_LINE), "the named view line shows");
        assert!(
            text.contains("What does this business own and owe at the committed period?"),
            "the balance card's question shows"
        );
        assert!(
            text.contains("Spendable cash  $1.00 → $2.00"),
            "the card's rows show"
        );
        assert!(text.contains(MISSING_TEXT), "a missing read says why");
        assert!(text.contains(REFUSED_TEXT), "a refusal names itself");
        assert!(
            text.contains(&card::citation(&expected_request(target("7").subject()))),
            "every card cites the committed period"
        );
        assert!(text.contains("Retained Detroit"), "known links show");
        assert!(
            text.contains(&babylon_persistence::fog_chip("place", "2674900")),
            "unknown links stay fog-safe"
        );
        assert!(text.contains("Back"), "history controls show");

        let mut zone_kinds: Vec<WikiZone> = app
            .world_mut()
            .query::<&WikiZone>()
            .iter(app.world())
            .copied()
            .collect();
        zone_kinds.sort();
        assert_eq!(
            zone_kinds,
            vec![
                WikiZone::Title,
                WikiZone::Question,
                WikiZone::Status,
                WikiZone::Cards,
                WikiZone::Places,
                WikiZone::Actions,
            ],
            "every declared zone exists exactly once"
        );
    }
}
