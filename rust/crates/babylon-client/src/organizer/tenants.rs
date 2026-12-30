//! Tenants and landlords (ADR430): who owns the county's rented homes, what they charge and whom they put out.
//! `tenant_cards` lays the landlords we can organize against, each with what we can do at its homes.
//!
//! The reading shows what the public can see: rents, the court's docket, the mortgages on the county's register
//! and the tenants' own count of their committee. It reads only the organizer view of the live period. How many homes
//! must hold back their rent before a landlord gives way comes with that view: the engine plays the strike out by
//! its own rules (ADR434), and nothing here works it out again.
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    self as contract, CausalEvent, EventDecision, LandlordPeriodBody, OrganizerChoice,
    OrganizerCountyLandlord, OrganizerLandlord, OrganizerRefusal, OrganizerRentStrikeEnd,
    OrganizerTenantActKind, HOMES_DOORS_HELD, HOMES_EVICTED, HOMES_FILED, HOMES_FORECLOSED,
    HOMES_NOTICED, HOMES_RECEIVER, HOMES_STRIKE_ENDED, HOMES_STRIKE_LOST, HOMES_STRIKE_WON,
};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Tenants and landlords";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Whose tenants do we organize, and can a rent strike beat that landlord?";

/// What we can do at a landlord's homes.
pub(super) const ACTS: [OrganizerTenantActKind; 5] = [
    OrganizerTenantActKind::Met,
    OrganizerTenantActKind::Called,
    OrganizerTenantActKind::Ended,
    OrganizerTenantActKind::Doors,
    OrganizerTenantActKind::TakenIn,
];

/// The word that spells an order inside a tooltip key.
pub(super) const fn act_word(act: OrganizerTenantActKind) -> &'static str {
    match act {
        OrganizerTenantActKind::Met => "meet",
        OrganizerTenantActKind::Called => "strike",
        OrganizerTenantActKind::Ended => "end",
        OrganizerTenantActKind::Doors => "doors",
        OrganizerTenantActKind::TakenIn => "take-in",
    }
}

/// The box over an order: its heading and what the order does (ADR410 L8).
pub(super) const fn act_rule(
    act: OrganizerTenantActKind,
) -> (&'static str, &'static [&'static str]) {
    match act {
        OrganizerTenantActKind::Met => (
            "Hold a meeting",
            &["Homes there join their committee, whether they rent or owe on a loan."],
        ),
        OrganizerTenantActKind::Called => (
            "Call a rent strike",
            &[
                "The committee puts its rent aside from the next collection on.",
                "Every landlord keeps some money in hand, so the more homes withhold, the sooner it runs out.",
                "One that can no longer pay its lender gives way: it cuts the rent, and from then on it rents to people with an eviction on record.",
                "After a few periods the court orders the rent paid over, so one that owes nobody, or has enough in hand, can wait for that.",
            ],
        ),
        OrganizerTenantActKind::Ended => (
            "End the rent strike",
            &["The rent put aside goes to the landlord. It does not come back."],
        ),
        OrganizerTenantActKind::Doors => (
            "Stand at the doors",
            &[
                "The court's officers have a few hours for each home. Where the people at the door give more, they leave.",
                "Our organizer comes, the members with the hours they have for contacts, and the homes of the committee there.",
                "The home is kept for now: the landlord files again, or the lender asks for its order again.",
            ],
        ),
        OrganizerTenantActKind::TakenIn => (
            "Take people in",
            &[
                "Members make room for households that sleep outside or in a shelter, those outside first.",
                "Our organizer's hours and the hours the members have for contacts say how many.",
                "They stay until they have the money for a home and a landlord who takes them.",
            ],
        ),
    }
}

/// Whether the board offers the reading: the live view names landlords of the county.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    super::strike_fund::live_view(client, session)
        .is_some_and(|view| !view.county_landlords.is_empty())
}

/// A landlord's figures as the last period closed, once one has.
pub(super) fn known(view: &OrganizerView, landlord: u64) -> Option<&OrganizerLandlord> {
    view.landlords.iter().find(|row| row.landlord == landlord)
}

/// Why the view refuses an act at a landlord's homes before review, as the contract refuses it. `None` for every
/// other practice.
pub(super) fn refusal(view: &OrganizerView, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    let act = contract::tenant_act(choice)?;
    if act.kind == OrganizerTenantActKind::TakenIn {
        return contract::host_refusal(view.county_doors, view.without_homes);
    }
    if view
        .county_lender
        .as_ref()
        .is_some_and(|row| row.lender == act.landlord)
    {
        return contract::lender_refusal(view.lender.as_ref(), act.kind);
    }
    if view.county_landlords.is_empty() {
        return Some(OrganizerRefusal::TenantsUnavailable);
    }
    if !view.county_landlords.iter().any(|row| {
        row.landlord == act.landlord && (!row.many || act.kind == OrganizerTenantActKind::Doors)
    }) {
        return Some(OrganizerRefusal::NotACountyLandlord);
    }
    contract::tenant_refusal(known(view, act.landlord), act.kind)
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the board's control that
/// opens it, and, while it is open, each act its landlord's tenants can take now.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Tenants) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(choice)
            if open == OrganizerInspector::Tenants && contract::tenant_act(choice).is_some() =>
        {
            Some(
                super::strike_fund::live_view(client, session)
                    .is_some_and(|view| refusal(view, choice).is_none()),
            )
        }
        _ => None,
    }
}

/// The landlord's name as the campaign captured it, for the inside of a sentence, where a name that opens with "The"
/// goes on in lower case.
pub(super) fn landlord_name(view: &OrganizerView, landlord: u64) -> String {
    view.county_landlords
        .iter()
        .find(|row| row.landlord == landlord)
        .map_or_else(
            || "a landlord of the county".into(),
            |row| {
                row.label
                    .strip_prefix("The ")
                    .map_or_else(|| row.label.clone(), |rest| format!("the {rest}"))
            },
        )
}

/// The landlord's homes by their own name, once the landlord has been named: "the Seven Mile flats" for the owner of
/// them.
pub(super) fn homes_name(view: &OrganizerView, landlord: u64) -> String {
    let name = landlord_name(view, landlord);
    name.strip_prefix("the owner of ")
        .map_or(name.clone(), str::to_owned)
}

/// The homes that must pay for a landlord to meet its lender, at the rent its tenants pay.
pub(super) fn homes_its_lender_needs(row: &OrganizerLandlord) -> Option<u64> {
    if row.mortgage_due_micros <= 0 || row.sitting_rent_micros <= 0 {
        return None;
    }
    let (due, rent) = (row.mortgage_due_micros, row.sitting_rent_micros);
    u64::try_from(due / rent + i128::from(due % rent > 0)).ok()
}

/// What a strike there would weigh on: the landlord's debt against the homes that would still pay.
pub(super) fn strike_terms(view: &OrganizerView, landlord: u64) -> String {
    let Some(row) = known(view, landlord) else {
        return "What it owes is not known yet".into();
    };
    if let Some(needed) = row.homes_to_win {
        return format!(
            "{} would withhold; as things stand, the landlord has to give way if {} do",
            homes(row.organized),
            human_numbers::grouped(u128::from(needed))
        );
    }
    let paying = row.let_homes.saturating_sub(row.behind + row.organized);
    homes_its_lender_needs(row).map_or_else(
        || {
            format!(
                "{} would withhold; it owes no lender, so it can wait for the court",
                homes(row.organized)
            )
        },
        |needs| {
            format!(
                "{} would withhold and {} still pay; its lender needs the rent of {}",
                homes(row.organized),
                homes(paying),
                homes(needs)
            )
        },
    )
}

pub(super) fn homes(count: u64) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 { "home" } else { "homes" }
    )
}

fn append_landlord(
    text: &mut String,
    known: Option<&OrganizerLandlord>,
    landlord: &OrganizerCountyLandlord,
) {
    let _ = write!(text, "\n\n{}", landlord.label);
    let Some(row) = known else {
        text.push_str("\nNothing is known of it before the first period closes.");
        return;
    };
    let _ = write!(
        text,
        "\n{}, {} let · rent {} a period, {} asked for an empty one\nBehind on rent · {} · filed on {}, ordered out {}, put out {} this period",
        homes(row.homes),
        human_numbers::grouped(u128::from(row.let_homes)),
        human_numbers::currency_to_dollar(row.sitting_rent_micros),
        human_numbers::currency_to_dollar(row.asking_rent_micros),
        homes(row.behind),
        human_numbers::grouped(u128::from(row.filed)),
        human_numbers::grouped(u128::from(row.ordered)),
        human_numbers::grouped(u128::from(row.evicted)),
    );
    if row.closed_to_a_record > 0 {
        let _ = write!(
            text,
            "\nLet to nobody with an eviction on record · {}",
            homes(row.closed_to_a_record)
        );
    }
    if row.stopped > 0 {
        let _ = write!(
            text,
            "\nPEOPLE AT THE DOORS · the officers left {} alone",
            homes(row.stopped)
        );
    }
    if row.receiver {
        text.push_str("\nIts lender has taken the rents");
    } else if let Some(needs) = homes_its_lender_needs(row) {
        let _ = write!(
            text,
            "\nIts mortgage · {} a period, the rent of {}",
            human_numbers::currency_to_dollar(row.mortgage_due_micros),
            homes(needs)
        );
    } else {
        text.push_str("\nIts mortgage · none");
    }
    if let Some(needed) = row.homes_to_win {
        let _ = write!(
            text,
            "\nAs things stand, it has to give way if {} hold back rent",
            homes(needed)
        );
    }
    let _ = write!(text, "\nThe tenants' committee · {}", homes(row.organized));
    if row.striking > 0 {
        let _ = write!(
            text,
            "\nRENT STRIKE · {} withholding, {} put aside, {} so far",
            homes(row.striking),
            human_numbers::currency_to_dollar(row.withheld_micros),
            match row.strike_periods {
                1 => "1 period".to_owned(),
                periods => format!("{periods} periods"),
            }
        );
    }
    if let Some(end) = row.strike_end {
        text.push_str(match end {
            OrganizerRentStrikeEnd::Won => {
                "\nTHE TENANTS WON · the landlord gave way, cut the rent and rents to anyone"
            }
            OrganizerRentStrikeEnd::Lost => {
                "\nTHE COURT RULED FOR THE LANDLORD · the rent put aside was paid over"
            }
            OrganizerRentStrikeEnd::Ended => {
                "\nThe strike was ended · the rent put aside was paid over"
            }
        });
    }
}

/// The period's news of homes: our rent strikes, and whom the county's landlords put out.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct HomesNews {
    /// How each rent strike stands or ended, how large the committee we met has grown and the doors we held, a line
    /// each, for the head of the period's news.
    pub(super) strikes: Vec<String>,
    /// The county's evictions, or none in a period without any step of one.
    pub(super) evictions: Option<String>,
    /// The county's foreclosures, or none in a period without any step of one (ADR431).
    pub(super) foreclosures: Option<String>,
}

impl HomesNews {
    /// Whether the period had any news of homes.
    pub(super) const fn any(&self) -> bool {
        !self.strikes.is_empty() || self.evictions.is_some() || self.foreclosures.is_some()
    }
}

/// Whom the court's officers put out, in a sentence that is told in a period without any too.
fn put_out(evicted: u64) -> String {
    if evicted == 0 {
        "nobody".into()
    } else {
        households(evicted)
    }
}

pub(super) fn households(count: u64) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 {
            "household"
        } else {
            "households"
        }
    )
}

/// What the period's close says of a rent strike there, or none where no strike stood.
pub(super) fn strike_news(name: &str, row: &OrganizerLandlord) -> Option<String> {
    if let Some(end) = row.strike_end {
        return Some(match end {
            OrganizerRentStrikeEnd::Won => format!(
                "THE TENANTS WON at {name}: the landlord gave way. The rent is now {} a period, and people with an eviction on record can rent there.",
                human_numbers::currency_to_dollar(row.sitting_rent_micros)
            ),
            OrganizerRentStrikeEnd::Lost => format!(
                "The rent strike at {name} was lost: the court gave the landlord the rent put aside. {}",
                if row.mortgage_due_micros > 0 {
                    "Until it ruled, the landlord could still pay its lender."
                } else {
                    "The landlord owes no lender, so it could wait for the ruling."
                }
            ),
            OrganizerRentStrikeEnd::Ended => format!(
                "The rent strike at {name} was ended, and the landlord has the rent put aside."
            ),
        });
    }
    (row.striking > 0).then(|| {
        format!(
            "RENT STRIKE at {name}: {} are withholding their rent, {} so far.",
            homes(row.striking),
            human_numbers::currency_to_dollar(row.withheld_micros)
        )
    })
}

/// How our rent strike stands, for the home screen: how one ended this period, else the one that stands, else the one
/// we have just called.
pub(super) fn our_strike(view: &OrganizerView) -> Option<String> {
    let name = |row: &OrganizerLandlord| homes_name(view, row.landlord);
    let told = |of: fn(&OrganizerLandlord) -> bool| {
        view.landlords
            .iter()
            .filter(|row| of(row))
            .find_map(|row| strike_news(&name(row), row))
    };
    told(|row| row.strike_end.is_some())
        .or_else(|| told(|row| row.striking > 0))
        .or_else(|| {
            let last = view.receipts.iter().rev().find_map(|receipt| {
                let act = contract::tenant_act(receipt.choice)?;
                (receipt.period == view.period).then_some(act)
            })?;
            (last.kind == OrganizerTenantActKind::Called).then(|| {
                format!(
                    "We called a rent strike at {}. Its homes put their rent aside from this period on.",
                    homes_name(view, last.landlord)
                )
            })
        })
}

/// What the message line says when the end of a rent strike pauses play.
pub(super) fn pause_message(view: &OrganizerView) -> Option<String> {
    view.landlords
        .iter()
        .filter(|row| row.strike_end.is_some())
        .find_map(|row| strike_news(&homes_name(view, row.landlord), row))
        .map(|news| format!("Play paused: {news}"))
}

/// How large the tenants' committee is at the landlord whose tenants we met this period, and how many homes
/// make the landlord give way.
fn committee_news(view: &OrganizerView) -> Option<String> {
    let met = view
        .receipts
        .iter()
        .find_map(|receipt| match receipt.choice {
            OrganizerChoice::MeetTenants { landlord } if receipt.period == view.period => {
                Some(landlord)
            }
            _ => None,
        })?;
    let row = known(view, met).filter(|row| row.striking == 0)?;
    let mut text = format!(
        "THE TENANTS' COMMITTEE at {}: {} of {} are in it, and this meeting's homes join next period.",
        homes_name(view, met),
        human_numbers::grouped(u128::from(row.organized)),
        homes(row.let_homes)
    );
    if let Some(needed) = row.homes_to_win {
        let _ = write!(
            text,
            " As things stand, the landlord has to give way if {} hold back rent.",
            homes(needed)
        );
    }
    Some(text)
}

/// Whether the period that closed carried out `choice`, a rent strike called or ended. It takes hold with the next
/// collection, so the plan to order it is over though no strike shows yet.
pub(super) fn just_ordered(view: &OrganizerView, choice: OrganizerChoice) -> bool {
    matches!(
        choice,
        OrganizerChoice::CallRentStrike { .. } | OrganizerChoice::EndRentStrike { .. }
    ) && view
        .receipts
        .iter()
        .any(|receipt| receipt.period == view.period && receipt.choice == choice)
}

/// Whether the last thing we did at `landlord`'s homes, in the acts the view still carries, was to meet its tenants.
fn newly_met(view: &OrganizerView, landlord: u64) -> bool {
    let last = view.receipts.iter().rev().find_map(|receipt| {
        contract::tenant_act(receipt.choice).filter(|act| act.landlord == landlord)
    });
    last.is_some_and(|act| act.kind == OrganizerTenantActKind::Met)
}

/// The first landlord whose tenants' committee is large enough for it to give way, in the home screen's words:
/// none while a rent strike of ours stands, where no committee is large enough, or where we haven't lately met the
/// tenants. So a strike we have called is not named again until we meet them again, and an old meeting keeps
/// nothing else off the home screen.
pub(super) fn ready_committee(view: &OrganizerView) -> Option<String> {
    if view.landlords.iter().any(|row| row.striking > 0) {
        return None;
    }
    let row = view.landlords.iter().find(|row| {
        let call = OrganizerChoice::CallRentStrike {
            landlord: row.landlord,
        };
        refusal(view, call).is_none()
            && newly_met(view, row.landlord)
            && row
                .homes_to_win
                .is_some_and(|needed| row.organized >= needed)
    })?;
    Some(format!(
        "{} of {} at {} are in the tenants' committee. As things stand, the landlord has to give way if they all hold back rent. We can call a rent strike.",
        human_numbers::grouped(u128::from(row.organized)),
        homes(row.let_homes),
        homes_name(view, row.landlord)
    ))
}

/// Whose tenants to meet, in the home screen's words: those of the landlord whose committee lacks the fewest homes
/// to make it give way. None before the first period closes, while a rent strike of ours stands, and once a
/// committee is large enough, which [`ready_committee`] says.
pub(super) fn whom_to_meet(view: &OrganizerView) -> Option<String> {
    if view.landlords.iter().any(|row| row.striking > 0) || ready_committee(view).is_some() {
        return None;
    }
    let (row, needed) = view
        .landlords
        .iter()
        .filter_map(|row| Some((row, row.homes_to_win?)))
        .filter(|(row, needed)| {
            let meet = OrganizerChoice::MeetTenants {
                landlord: row.landlord,
            };
            row.organized < *needed && refusal(view, meet).is_none()
        })
        .min_by_key(|(row, needed)| (needed - row.organized, row.landlord))?;
    let name = landlord_name(view, row.landlord);
    let gives_way = format!(
        "{} of its {} hold back rent, the landlord has to give way.",
        human_numbers::grouped(u128::from(needed)),
        homes(row.let_homes)
    );
    Some(if row.organized == 0 {
        format!("Meet the tenants of {name}. As things stand, if {gives_way}")
    } else {
        format!(
            "Go on meeting the tenants of {}: {} are in their committee. As things stand, if {gives_way}",
            homes_name(view, row.landlord),
            homes(row.organized)
        )
    })
}

/// The news of homes as `view`'s period closed.
pub(super) fn news(view: &OrganizerView) -> HomesNews {
    let sum =
        |field: fn(&OrganizerLandlord) -> u64| -> u64 { view.landlords.iter().map(field).sum() };
    let (evicted, filed) = (sum(|row| row.evicted), sum(|row| row.filed));
    HomesNews {
        strikes: view
            .landlords
            .iter()
            .filter_map(|row| strike_news(&homes_name(view, row.landlord), row))
            .chain(committee_news(view))
            .chain(super::owners::doors_news(view))
            .chain(super::without_homes::news(view))
            .collect(),
        foreclosures: super::owners::news(view),
        evictions: (evicted > 0 || filed > 0).then(|| {
            format!(
                "EVICTIONS in the county: the court's officers put {} out, and landlords filed to evict from {}.",
                put_out(evicted),
                homes(filed)
            )
        }),
    }
}

/// The landlords that are too many to meet one by one, a line for each kind.
fn append_the_many(text: &mut String, view: &OrganizerView) {
    let many = view.county_landlords.iter().filter(|row| row.many);
    let mut rows = many
        .filter_map(|landlord| Some((landlord, known(view, landlord.landlord)?)))
        .peekable();
    if rows.peek().is_none() {
        return;
    }
    text.push_str(
        "\n\nMost homes belong to thousands of others, too many to organize against one by one:",
    );
    for (landlord, row) in rows {
        let _ = write!(
            text,
            "\n{} · {} let, rent {} · {} behind, {} filed on, {} put out this period",
            landlord.label,
            homes(row.let_homes),
            human_numbers::currency_to_dollar(row.sitting_rent_micros),
            human_numbers::grouped(u128::from(row.behind)),
            human_numbers::grouped(u128::from(row.filed)),
            human_numbers::grouped(u128::from(row.evicted)),
        );
    }
}

/// The body of the reading.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = super::strike_fund::live_view(client, session) else {
        return "Tenants and landlords are read at the live period. Return Live to read them."
            .into();
    };
    if view.county_landlords.is_empty() {
        return "This campaign keeps no landlords of the county.".into();
    }
    let sum =
        |field: fn(&OrganizerLandlord) -> u64| -> u64 { view.landlords.iter().map(field).sum() };
    if view.landlords.is_empty() {
        return String::new();
    }
    let mut text = format!(
        "Of the county's {} let, {} are behind on rent. In period {} landlords filed to evict from {}, and the court's officers put {} out.",
        homes(sum(|row| row.let_homes)),
        human_numbers::grouped(u128::from(sum(|row| row.behind))),
        view.period,
        homes(sum(|row| row.filed)),
        put_out(sum(|row| row.evicted))
    );
    append_the_many(&mut text, view);
    super::owners::append_reading(&mut text, view);
    super::without_homes::append_reading(&mut text, view);
    text
}

/// What a landlord's act of the record did, by what it wrote; none for another event.
pub(super) fn landlord_words(event: &CausalEvent) -> Option<String> {
    let words: Vec<String> = event
        .writes
        .iter()
        .filter_map(|write| {
            if let Some(homes) = write.strip_prefix(HOMES_FILED) {
                return Some(format!("files for eviction on {homes}"));
            }
            if let Some(homes) = write.strip_prefix(HOMES_EVICTED) {
                return Some(format!("has the court's officers empty {homes}"));
            }
            if let Some(homes) = write.strip_prefix(HOMES_NOTICED) {
                return Some(format!("gives notice that {homes} will be sold"));
            }
            if let Some(homes) = write.strip_prefix(HOMES_FORECLOSED) {
                return Some(format!("forecloses on {homes}"));
            }
            if let Some(homes) = write.strip_prefix(HOMES_DOORS_HELD) {
                return Some(format!("is kept from {homes} by people at the doors"));
            }
            match write.as_str() {
                HOMES_STRIKE_WON => Some("gives way to the rent strike".into()),
                HOMES_STRIKE_LOST => Some("wins the withheld rent in court".into()),
                HOMES_STRIKE_ENDED => Some("is paid the rent put aside".into()),
                HOMES_RECEIVER => Some("loses its rents to its lender".into()),
                _ => None,
            }
        })
        .collect();
    (!words.is_empty()).then(|| words.join(", "))
}

/// The panel of a landlord's act: who it is and its figures as the period closed.
pub(super) fn landlord_panel(decision: &EventDecision) -> Option<String> {
    let Ok(body) = serde_json::from_slice::<LandlordPeriodBody>(&decision.body_json) else {
        return super::owners::lender_panel(decision);
    };
    let row = OrganizerCountyLandlord {
        landlord: body.landlord.landlord,
        label: body.label,
        many: false,
    };
    let mut text = String::new();
    append_landlord(&mut text, Some(&body.landlord), &row);
    Some(indented(&text))
}

/// A reading set in under the act it belongs to.
pub(super) fn indented(text: &str) -> String {
    text.trim_start()
        .lines()
        .fold(String::new(), |all, line| all + "\n    " + line)
}

/// Why an act at a landlord's homes cannot be ordered.
pub(super) const fn refusal_words(value: OrganizerRefusal) -> &'static str {
    match value {
        OrganizerRefusal::TenantsUnavailable => {
            "This campaign keeps no landlords of the county, so there are no tenants to meet."
        }
        OrganizerRefusal::NotACountyLandlord => {
            "That is not one landlord of the county we can organize against."
        }
        OrganizerRefusal::NoOrganizedTenants => {
            "No home there is in the tenants' committee yet. Meet the tenants first."
        }
        OrganizerRefusal::RentStrikeStands => "A rent strike already stands there.",
        OrganizerRefusal::NobodyBehind => "No owner is behind on a home loan.",
        OrganizerRefusal::NoDoorsToHold => "Nobody there is about to be put out.",
        OrganizerRefusal::NobodyToTakeIn => "Nobody of the county sleeps outside or in a shelter.",
        OrganizerRefusal::NoRentStrike => "No rent strike stands there to end.",
        _ => "This ruling is unavailable under the current action contract.",
    }
}

#[cfg(test)]
#[path = "tenants_tests.rs"]
mod tests;
