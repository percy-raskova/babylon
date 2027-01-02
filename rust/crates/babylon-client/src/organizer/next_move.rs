//! What is at stake, and the most useful thing to do next (ADR410 L11).
//!
//! The home screen opens on both, so a first turn has somewhere to go. The next move is worked out from
//! what the committed view says of our own organization: the line it holds, who is ready to act, a call that
//! stands and a plan already set. It names what a thing opens and never what it will bring: it forecasts
//! nothing, and it chooses no line for the player.
//!
//! There are two ways to begin: at work, and at home, where a rent strike is open with no line taken up (ADR434).
//! The next move is on the way to the nearest win the committed view shows (ADR437), and the other way stands beside
//! it. Before that one, while a campaign of ours stands or we hold a seat, stands our part in the county's election
//! (ADR364): by when to file, when the county votes, and what the seat is good for.
use super::care_hint;
use super::county_line::{self, Leads};
use super::doctrine;
use super::scene::OrganizerSubject;
use super::ui::{self, OrganizerAction, Scope};
use super::workspace::{self, AGITATE_AT_WORKPLACE};
use super::{
    ending, organize_sites, organizing_demand, presentation, strike_sites, tenants,
    OrganizerClient, OrganizerInspector,
};
use crate::observer::{ObserverSession, SessionPhase};
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use babylon_interface::kit::card_table as lay_out;
use babylon_kernel::clock::CampaignDuration;
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerView};
use babylon_practice_contract::{
    OrganizerDoctrineNotice, PracticeId, PracticeTargetTag, TreeCatalog, TreeNode, TreeNodeId,
};
use bevy::prelude::*;
use std::collections::BTreeSet;

/// Where the next move is made.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Take up a line, on the doctrine table.
    Line,
    /// Agitate at our workplace.
    Agitate,
    /// Read where a call would win.
    Call,
    /// Find a workplace of the county to organize at.
    Organize,
    /// Meet a landlord's tenants, or call a rent strike where their committee is large enough.
    Tenants,
    /// Send the members to look after people who go without care.
    Care,
    /// Meet the militia that comes for us.
    Meet,
    /// File for a seat, or reach households before the count.
    Campaign,
    /// Move a bill from our seat, or read the county's books.
    Government,
}

impl Step {
    const ALL: [Self; 9] = [
        Self::Line,
        Self::Agitate,
        Self::Call,
        Self::Organize,
        Self::Meet,
        Self::Campaign,
        Self::Government,
        Self::Tenants,
        Self::Care,
    ];

    const fn caption(self) -> &'static str {
        match self {
            Self::Line => "Choose a line",
            Self::Agitate => "Plan to agitate",
            Self::Call => "See where a strike would win",
            Self::Organize => "See where to organize",
            Self::Tenants => "See the tenants and landlords",
            Self::Care => "Look after people",
            Self::Meet => "Meet them in the street",
            Self::Campaign => "See our campaign",
            Self::Government => "See the county's government",
        }
    }

    const fn action(self) -> OrganizerAction {
        match self {
            Self::Line => OrganizerAction::Inspect(OrganizerInspector::Doctrine),
            Self::Agitate => OrganizerAction::Choose(AGITATE_AT_WORKPLACE),
            Self::Call => OrganizerAction::Inspect(OrganizerInspector::StrikeSites),
            Self::Organize => OrganizerAction::Inspect(OrganizerInspector::OrganizeSites),
            Self::Tenants => OrganizerAction::Inspect(OrganizerInspector::Tenants),
            Self::Care => OrganizerAction::Choose(care_hint::GO),
            Self::Meet => OrganizerAction::Inspect(OrganizerInspector::Contact),
            Self::Campaign => OrganizerAction::Inspect(OrganizerInspector::Campaign),
            Self::Government => OrganizerAction::Inspect(OrganizerInspector::Government),
        }
    }
}

/// The next move, and the place it is made where there is one to go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NextMove {
    pub(super) words: String,
    pub(super) step: Option<Step>,
}

/// The act a strike needs in two parts: one line opens agitation, another the call itself.
const AGITATION: (PracticeId, PracticeTargetTag) =
    (PracticeId::Agitate, PracticeTargetTag::SocialClass);
const CALL: (PracticeId, PracticeTargetTag) = (PracticeId::Strike, PracticeTargetTag::LaborProcess);

/// What is at stake, for as long as the campaign has periods to run.
pub(super) fn stakes(session: &ObserverSession) -> String {
    const STAKES: &str = "People side with whoever they think will keep them alive.";
    session
        .duration
        .and_then(CampaignDuration::final_period)
        .and_then(|last| last.checked_sub(session.viewed_tick))
        .filter(|left| *left > 0)
        .map_or_else(
            || STAKES.to_owned(),
            |left| {
                let periods = if left == 1 { "period" } else { "periods" };
                format!(
                    "{STAKES} In {left} {periods} Wayne County settles that question, with us or without us."
                )
            },
        )
}

/// The nodes still to take up, in order, before `node` is held: none where a held line shuts it out.
fn way_to<'a>(
    catalog: &'a TreeCatalog,
    held: &BTreeSet<&TreeNodeId>,
    node: &'a TreeNode,
) -> Option<Vec<&'a TreeNode>> {
    let mut way = Vec::new();
    let mut next = Some(node);
    while let Some(node) = next {
        if held.contains(&node.id) {
            break;
        }
        let shut = node.excludes.iter().any(|other| held.contains(other))
            || catalog
                .nodes()
                .any(|other| held.contains(&other.id) && other.excludes.contains(&node.id));
        if shut {
            return None;
        }
        way.push(node);
        next = node.parent.as_ref().and_then(|parent| catalog.get(parent));
    }
    way.reverse();
    Some(way)
}

/// The first node still to take up on a way to an act.
struct Way {
    first: String,
    /// Whether it opens the act itself, or only leads to the node that does.
    opens_it: bool,
}

/// Each way to `act` that is still open to us.
fn ways(notice: &OrganizerDoctrineNotice, act: PracticeId) -> Vec<Way> {
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    let held: BTreeSet<&TreeNodeId> = notice.held.iter().map(|row| &row.node).collect();
    catalog
        .nodes()
        .filter(|node| doctrine::opens(node, act))
        .filter_map(|node| {
            let first = *way_to(&catalog, &held, node)?.first()?;
            Some(Way {
                first: doctrine::node_name(&first.id),
                opens_it: first.id == node.id,
            })
        })
        .collect()
}

/// The move that takes up a line for `act`, after `why`: "start with" where the first node only leads to
/// the one that opens the act, "take up" where it opens it itself.
fn line_move(why: &str, notice: &OrganizerDoctrineNotice, act: PracticeId) -> NextMove {
    let ways = ways(notice, act);
    let verb = if ways.iter().all(|way| way.opens_it) {
        "take up"
    } else {
        "start with"
    };
    let first: Vec<&str> = ways.iter().map(|way| way.first.as_str()).collect();
    NextMove {
        words: format!("{why} {verb} {}.", first.join(" or ")),
        step: Some(Step::Line),
    }
}

/// The next move of the live period: none where the campaign plays no doctrine, whose board offers all it
/// has without a line.
pub(super) fn of(client: &OrganizerClient, session: &ObserverSession) -> Option<NextMove> {
    let next = without_news(client, session)?;
    if session.phase == SessionPhase::Advancing || client.commitment.is_some() {
        return Some(next);
    }
    // In the period in which a strike, a bill or a race of ours ends, the advice starts from the result. A rent strike
    // of ours that stands leads too, since everything else on the screen is about the next fight.
    let news = ending::news(client, session)
        .or_else(|| tenants::our_strike(doctrine::live_view(client, session)?));
    let Some(news) = news else {
        return Some(next);
    };
    Some(NextMove {
        words: format!("{news} {}", next.words),
        ..next
    })
}

fn without_news(client: &OrganizerClient, session: &ObserverSession) -> Option<NextMove> {
    let view = doctrine::live_view(client, session)?;
    if session.phase == SessionPhase::Advancing {
        return Some(NextMove {
            words: format!(
                "Period {} is playing out.",
                session.durable_tick.saturating_add(1)
            ),
            step: None,
        });
    }
    if let Some(set) = &client.commitment {
        return Some(NextMove {
            words: format!(
                "The plan is set. Advance, and period {} plays out.",
                set.resolves_period
            ),
            step: None,
        });
    }
    // What comes for us leads, whatever else is planned, until we have picked to meet it (ADR481).
    if !matches!(client.choice(), OrganizerChoice::Engage(_)) {
        if let Some(next) = super::militia::next_move(view) {
            return Some(next);
        }
    }
    // A crew that leaves unless we go back this period comes before anything but a strike we can call.
    if let Some(leaving) =
        organizing_demand::runs_out(view, client.choice()).filter(|leaving| leaving.last_chance)
    {
        if from_view(view).is_none_or(|next| next.step != Some(Step::Call)) {
            return Some(NextMove {
                words: leaving.words,
                step: Some(Step::Organize),
            });
        }
    }
    // A strike that can be called comes before care: it is over in a turn or two, and people go short again.
    if let Some(words) = care_hint::of(view, client.holding.as_ref(), client.choice()) {
        if from_view(view).is_none_or(|next| next.step != Some(Step::Call)) {
            let step = !matches!(client.choice(), OrganizerChoice::SendMembers { .. });
            return Some(NextMove {
                words,
                step: step.then_some(Step::Care),
            });
        }
    }
    if matches!(
        client.choice(),
        OrganizerChoice::DeclareDoctrine { .. }
            | OrganizerChoice::Agitate { .. }
            | OrganizerChoice::CallStrike { .. }
            | OrganizerChoice::Engage(_)
            | OrganizerChoice::MeetTenants { .. }
            | OrganizerChoice::CallRentStrike { .. }
    ) && workspace::reviewable(client, session, client.choice())
    {
        // The plan is carried from period to period, so agitation picked long ago hides nothing it has opened, and not
        // the line that people made ready still need.
        if matches!(client.choice(), OrganizerChoice::Agitate { .. }) {
            if let Some(next) = from_view(view).filter(|next| {
                matches!(
                    next.step,
                    Some(Step::Line | Step::Call | Step::Organize | Step::Tenants)
                )
            }) {
                return Some(NextMove {
                    words: format!(
                        "{} The plan picked now is to agitate again: confirm it, or change it.",
                        next.words
                    ),
                    ..next
                });
            }
        }
        if matches!(client.choice(), OrganizerChoice::MeetTenants { .. }) {
            if let Some(next) = tenants_move(view) {
                return Some(NextMove {
                    words: format!(
                        "{} The plan picked now is to meet tenants again: confirm it, or change it.",
                        next.words
                    ),
                    ..next
                });
            }
        }
        return Some(NextMove {
            words: "The plan is picked. Look it over and confirm it, then advance.".into(),
            step: None,
        });
    }
    from_view(view)
}

/// The crew about to leave us, beside the next move: none while a period plays out, once its plan is set, once we have
/// picked to go back there, or where the next move says it already.
pub(super) fn about_to_leave(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<NextMove> {
    let view = doctrine::live_view(client, session)?;
    if session.phase == SessionPhase::Advancing || client.commitment.is_some() {
        return None;
    }
    let next = of(client, session);
    organizing_demand::runs_out(view, client.choice())
        .filter(|leaving| {
            next.as_ref()
                .is_none_or(|next| !next.words.ends_with(&leaving.words))
        })
        .map(|leaving| NextMove {
            words: leaving.words,
            step: Some(Step::Organize),
        })
}

/// Whether the home screen offers `choice` as the next move.
pub(super) fn offers(
    choice: OrganizerChoice,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> bool {
    // A control of agitation takes the hex of its place once a view names it.
    let placed = client
        .view
        .as_ref()
        .map_or(choice, |view| workspace::placed(view, choice));
    placed == AGITATE_AT_WORKPLACE
        && [of(client, session), beside(client, session)]
            .into_iter()
            .flatten()
            .any(|next| next.step == Some(Step::Agitate))
}

/// The move a tenants' committee opens once it is large enough to leave its landlord short.
fn tenants_move(view: &OrganizerView) -> Option<NextMove> {
    Some(NextMove {
        words: tenants::ready_committee(view)?,
        step: Some(Step::Tenants),
    })
}

/// The other way to begin, beside the next move: whose tenants to meet where the next move is at work, and the way at
/// work where it is to meet tenants. None once this period's plan is set or is itself at a landlord's homes, or where a
/// committee is large enough to strike.
pub(super) fn beside(client: &OrganizerClient, session: &ObserverSession) -> Option<NextMove> {
    let view = doctrine::live_view(client, session)?;
    let busy = session.phase == SessionPhase::Advancing || client.commitment.is_some();
    if busy || babylon_practice_contract::tenant_act(client.choice()).is_some() {
        return None;
    }
    let next = from_view(view)?;
    if next.step == Some(Step::Tenants) {
        return tenants_move(view).is_none().then(|| work_move(view))?;
    }
    meet_move(view)
}

/// Our part in the county's election, beside the next move: none while a period plays out or once its plan is set.
pub(super) fn in_the_county(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<NextMove> {
    let view = doctrine::live_view(client, session)?;
    if session.phase == SessionPhase::Advancing || client.commitment.is_some() {
        return None;
    }
    let page = client.government.as_ref()?;
    let (words, leads) = county_line::of(page, view.actor_id)?;
    let step = match leads {
        Leads::Campaign => Step::Campaign,
        Leads::Government => Step::Government,
    };
    Some(NextMove {
        words,
        step: Some(step),
    })
}

/// A workplace to look into, once we can call a strike and know of none that would win. It comes before agitation:
/// readiness fades each period, so people made ready before we know where a strike wins are made ready for nothing.
fn look_first(view: &OrganizerView) -> Option<NextMove> {
    if !strike_sites::none_wins(view) || organize_sites::known_win(view).is_some() {
        return None;
    }
    let first = organize_sites::first_to_investigate(view)?;
    let looked = match view.investigated_workplaces.len() {
        0 => String::new(),
        1 => ", or at the one we've looked into".into(),
        count => format!(
            ", or at the {} we've looked into",
            crate::human_numbers::grouped(u128::try_from(count).unwrap_or_default())
        ),
    };
    Some(NextMove {
        words: format!(
            "We can call a strike, but the forecast shows none winning where our members work now{looked}. Investigate the county's other workplaces to find one where it would. Start with {first}."
        ),
        step: Some(Step::Organize),
    })
}

/// The next move of the two ways to begin. A call that stands and a committee that is large enough come first. A
/// strike at work comes next where one can win and we can call it, now or once people are readier. Everywhere else the
/// tenants are nearer: two meetings and a call, against a line, a workplace to find and organize, and agitation.
fn from_view(view: &OrganizerView) -> Option<NextMove> {
    let work = work_move(view)?;
    let stands = view
        .strike
        .as_ref()
        .is_some_and(|notice| notice.call.is_some());
    if stands {
        return Some(work);
    }
    tenants_move(view)
        .or_else(|| (!wins_at_work(view)).then(|| meet_move(view))?)
        .or(Some(work))
}

/// Whether we can call strikes, and the forecast has one win where our members work.
fn wins_at_work(view: &OrganizerView) -> bool {
    view.doctrine
        .as_ref()
        .is_some_and(|notice| notice.opens(CALL.0, CALL.1))
        && !view.strike_forecast.is_empty()
        && !strike_sites::none_wins(view)
}

/// Whose tenants to meet, and how many of their homes it takes.
fn meet_move(view: &OrganizerView) -> Option<NextMove> {
    Some(NextMove {
        words: tenants::whom_to_meet(view)?,
        step: Some(Step::Tenants),
    })
}

/// The next move on the way to a strike at work.
fn work_move(view: &OrganizerView) -> Option<NextMove> {
    let notice = view.doctrine.as_ref()?;
    let agitation = view.agitation?;
    view.strike.as_ref()?;
    let agitates = notice.opens(AGITATION.0, AGITATION.1);
    let calls = notice.opens(CALL.0, CALL.1);
    if let Some(call) = view.strike.as_ref().and_then(|notice| notice.call) {
        let now = if call.called_period < view.period {
            "Our strike call stands. Each close tells who stopped work and what it cost the employer: the dispatch has both."
        } else {
            "Our strike call stands. Each household decides whether to stop, and we learn it when the period closes."
        };
        return Some(NextMove {
            words: format!("{now} Meanwhile, look into the workplace it could spread to next."),
            step: Some(Step::Organize),
        });
    }
    // Each unit of readiness lets us reach one household we don't know (ADR348 R3), so with none nobody new is reached
    // wherever we organize. A few are made ready first, and are used up where a strike would win.
    let elsewhere = calls && agitates && strike_sites::none_wins(view);
    if let Some(place) = elsewhere.then(|| organize_sites::known_win(view)).flatten() {
        let ready = agitation.workplace_readiness_after_fade;
        let nobody =
            format!("A strike would win at {place}, but none of our members work there yet.");
        return Some(if ready == 0 {
            NextMove {
                words: format!("{nobody} We reach new people only once agitation has made them ready. Agitate, then organize there."),
                step: Some(Step::Agitate),
            }
        } else {
            let households = if ready == 1 {
                "household"
            } else {
                "households"
            };
            NextMove {
                words: format!("{nobody} Organize there now: people are ready enough for us to invite up to {ready} {households}."),
                step: Some(Step::Organize),
            }
        });
    }
    Some(if !agitates {
        line_move(
            "A strike takes people made ready by agitation, and a line that can call it. To agitate,",
            notice,
            AGITATION.0,
        )
    } else if let Some(next) = calls.then(|| look_first(view)).flatten() {
        next
    } else if agitation.workplace_readiness_after_fade == 0 {
        NextMove {
            words: "We can agitate now. It makes people at the workplace ready, and a strike call needs them ready.".into(),
            step: Some(Step::Agitate),
        }
    } else if !calls {
        line_move(
            "People at the workplace are ready to act. To call a strike,",
            notice,
            CALL.0,
        )
    } else if strike_sites::none_wins(view) && !view.county_workplaces.is_empty() {
        NextMove {
            words: "We can call a strike, but the forecast shows none winning at any workplace here now. Look again as pay and prices move.".into(),
            step: Some(Step::Organize),
        }
    } else if let Some((row, least)) = strike_sites::waits_for_readiness(view) {
        NextMove {
            words: format!(
                "A strike would win at {} if we ask for {}. {} Agitate, and we can call it.",
                strike_sites::workplace_name(view, Some(row.workplace)),
                presentation::asked_percent(least),
                strike_sites::ready_words(view)
            ),
            step: Some(Step::Agitate),
        }
    } else {
        let asked = strike_sites::ready_steps(view)?;
        NextMove {
            words: format!(
                "We can call a strike. People are ready enough for us to ask for up to {} more pay.",
                presentation::asked_percent(asked)
            ),
            step: Some(Step::Call),
        }
    })
}

/// A line of the home panel.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
enum Told {
    Stakes,
    Next,
    /// The crew about to leave us, over the control that goes back to it.
    Leaving,
    /// The other way to begin, over its own control.
    Beside,
    /// Our part in the county's election, over the control that opens it.
    County,
}

/// The control of a move, under its words.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
struct Under(Told);

/// Lays the next move with its control under it, then our part in the county's election with its own, then the other way
/// to begin with its own. The controls shown are the ones the three are made with.
pub(super) fn spawn(panel: &mut ChildSpawnerCommands) {
    for told in [Told::Next, Told::Leaving, Told::County, Told::Beside] {
        panel.spawn((ui::text("", 15.0, theme::PAPER), told));
        for step in Step::ALL {
            // A control takes no room until the screen names its step.
            let mut place = lay_out::rank(0.0);
            place.display = Display::None;
            panel
                .spawn((place, step, Under(told)))
                .with_children(|place| {
                    ui::button(place, step.caption(), step.action());
                });
        }
    }
}

/// What is at stake stands under the panel's picture, so the move and its button stay in view above both.
pub(super) fn spawn_stakes(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((ui::text("", 18.0, theme::PAPER), Told::Stakes))
        .insert(ObserverFontRole::Display);
}

/// Says them while our own organization is what the panel is about, at the live period. A line with nothing to say
/// takes no room.
fn paint(
    scope: Scope,
    mut lines: Query<(&Told, &mut Text, &mut Node), Without<Step>>,
    mut steps: Query<(&Step, &Under, &mut Node), Without<Told>>,
) {
    let ours = scope.client.view.as_ref().is_some_and(|view| {
        scope
            .client
            .selected_subject
            .is_none_or(|subject| subject == OrganizerSubject::Collective(view.actor_id))
    }) && scope.session.viewed_tick == scope.session.durable_tick;
    let next = ours.then(|| of(&scope.client, &scope.session)).flatten();
    let beside = ours
        .then(|| beside(&scope.client, &scope.session))
        .flatten();
    let county = ours
        .then(|| in_the_county(&scope.client, &scope.session))
        .flatten();
    let leaving = ours
        .then(|| about_to_leave(&scope.client, &scope.session))
        .flatten();
    for (told, mut text, mut node) in &mut lines {
        let words = match told {
            Told::Stakes if ours => stakes(&scope.session),
            Told::Next => words_of(next.as_ref()),
            Told::Leaving => words_of(leaving.as_ref()),
            Told::Beside => words_of(beside.as_ref()),
            Told::County => words_of(county.as_ref()),
            Told::Stakes => String::new(),
        };
        show(&mut node, !words.is_empty());
        text.set_if_neq(Text::new(words));
    }
    for (own, under, mut node) in &mut steps {
        let told = match under.0 {
            Told::Leaving => &leaving,
            Told::Beside => &beside,
            Told::County => &county,
            _ => &next,
        };
        let step = told.as_ref().and_then(|told| told.step);
        show(&mut node, step == Some(*own));
    }
}

fn words_of(told: Option<&NextMove>) -> String {
    told.map_or_else(String::new, |told| told.words.clone())
}

fn show(node: &mut Mut<Node>, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, paint.in_set(ObserverSet::Paint));
}

#[cfg(test)]
#[path = "home_screen_play_tests.rs"]
mod play_tests;
