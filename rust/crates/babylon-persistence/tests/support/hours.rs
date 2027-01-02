//! How many hours the player asks of each member household (R261231), and the hours that hold the county.

use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::AidOutcome;
use babylon_practice_contract::{
    BenefitKind, OrganizationMemberId, OrganizerChoice, OrganizerElectionTerms,
    OrganizerMemberHours, OrganizerMembersGive, OrganizerView, StateForces,
};
use babylon_tick::class_orientation::{self, Movement};
use babylon_tick::material_world::{self, MaterialTickReceipts};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::Live;

/// The hours that keep a crew whose raise is still only asked for, and bring in the people it talks with.
const WHILE_WE_GROW: u64 = 2;

/// The hours the player asks for from the next meeting on, up to `PLAY_GIVE`: the number that brings in the most, and no
/// more than new people join at before `PLAY_GIVE_ALL`, the period it stops growing for. None where they stand already
/// or it leaves them alone. `PLAY_DOORS` sends members to doors, from that period on, with the hours they have left at work.
pub(crate) fn asked(view: &OrganizerView) -> Vec<OrganizerMembersGive> {
    let Some(now) = &view.members_hours else {
        return Vec::new();
    };
    let up_to = super::env::<u64>("PLAY_GIVE").unwrap_or(now.gives);
    let left_over_to_doors =
        super::env::<u64>("PLAY_DOORS").is_some_and(|from| view.period + 1 >= from);
    let grows = view.period < super::env("PLAY_GIVE_ALL").unwrap_or(u64::MAX);
    let most = up_to.min(if grows { WHILE_WE_GROW } else { now.most });
    let homes: BTreeMap<_, _> = view
        .meeting
        .iter()
        .flat_map(|meeting| &meeting.slices)
        .map(|row| (row.member, row.households))
        .collect();
    // The number that brings in the most hours from the crews that stay at it; the lower one of two that bring in as many.
    let brings = |hours: u64| -> u64 {
        let stay = now.crews.iter();
        stay.filter(|crew| crew.stays_at(most).is_some_and(|up_to| up_to >= hours))
            .map(|crew| hours * homes.get(&crew.member).copied().unwrap_or(0))
            .sum()
    };
    let hours = (1..=most)
        .max_by_key(|hours| (brings(*hours), Reverse(*hours)))
        .filter(|hours| brings(*hours) > 0)
        .unwrap_or(now.gives);
    if (hours, left_over_to_doors) == (now.gives, now.left_over_to_doors) {
        Vec::new()
    } else {
        vec![OrganizerMembersGive {
            to: None,
            hours,
            left_over_to_doors,
        }]
    }
}

/// Whether the player wants its members at the care program in `next`: from `PLAY_CARE` on and until `PLAY_CARE_UNTIL`,
/// and of every `PLAY_CARE_EVERY` periods the first `PLAY_CARE_FOR`, since the members all go to one place at a time.
fn wants_care(next: u64) -> bool {
    let Some(from) = super::env::<u64>("PLAY_CARE").filter(|from| next >= *from) else {
        return false;
    };
    let every = super::env::<u64>("PLAY_CARE_EVERY").unwrap_or(1).max(1);
    super::env::<u64>("PLAY_CARE_UNTIL").is_none_or(|until| next < until)
        && (next - from) % every < super::env("PLAY_CARE_FOR").unwrap_or(every)
}

/// The order that sends the members to the care program or brings them back.
pub(crate) fn to_care(view: &OrganizerView) -> Option<(OrganizerChoice, &'static str)> {
    let to = match (wants_care(view.period + 1), view.care?.ordered) {
        (true, false) => OrganizerMemberHours::Care,
        (false, true) => OrganizerMemberHours::Workplaces,
        _ => return None,
    };
    Some((OrganizerChoice::SendMembers { to }, "send the members"))
}

/// A good in its unit.
type Good = ([u8; 32], [u8; 32]);

/// Where the member households are, how many a care program brought this year, and how many it asked.
fn members_by_where(live: &Live) -> String {
    let register = live.material();
    let book = register
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("the book");
    let slices = book.roster.members().filter_map(|member| member.slice);
    let (mut at_home, mut at_work, mut places) = (0, 0, BTreeSet::new());
    for slice in slices {
        if slice.is_at_home() {
            at_home += slice.households;
        } else {
            at_work += slice.households;
            places.insert(slice.site_id);
        }
    }
    let through = |home: bool| -> u64 {
        let asked = book
            .pending_invitations
            .iter()
            .filter(|row| row.care.is_some());
        asked
            .filter_map(|row| row.slice)
            .filter(|slice| slice.is_at_home() == home)
            .map(|slice| slice.households)
            .sum()
    };
    let won_by_care = book
        .brought
        .iter()
        .filter(|row| row.benefit.kind == BenefitKind::CareGiven)
        .filter_map(|row| book.roster.member(row.member)?.slice)
        .map(|slice| slice.households)
        .sum::<u64>();
    format!(
        "members: {at_home} homes where nobody is paid, {at_work} at work in {} places, {won_by_care} of them for care this year | asked {} at home, {} at work",
        places.len(),
        through(true),
        through(false),
    )
}

/// Both counts of who holds the county (ADR521), ours against the order's: the hours against the police are in [`line`],
/// and here are the food and the care, in person-days. Then who joined through the program (ADR190).
pub(crate) fn alive_line(live: &Live, receipts: &MaterialTickReceipts) -> String {
    let register = live.material();
    let config = register.organizer_config().expect("the organizer's terms");
    let county = config
        .election
        .as_ref()
        .and_then(OrganizerElectionTerms::county)
        .and_then(|county| String::from_utf8(county.to_vec()).ok())
        .and_then(|county| format!("county:{county}").parse::<EconomicLocation>().ok())
        .expect("the organization's county");
    let people: BTreeSet<_> = register
        .state()
        .final_demand_principals
        .iter()
        .filter(|row| row.location == county)
        .map(|row| row.id)
        .collect();
    let food: BTreeSet<_> = config
        .aid_bindings
        .iter()
        .flat_map(|binding| &binding.report_sharing.food)
        .map(|row| (row.good_id, row.unit_id))
        .collect();
    let care = config.organization.and_then(|terms| terms.care);
    let care = care.map(|care| (care.good_id, care.unit_id));
    let given = |is: &dyn Fn(&Good) -> bool| -> u64 {
        let rows = receipts.common_harvests.iter();
        rows.filter(|row| {
            people.contains(&row.household) && is(&(row.good_id.as_bytes(), row.unit_id.as_bytes()))
        })
        .map(|row| row.quantity)
        .sum()
    };
    let grown = given(&|good| food.contains(good));
    let aid: u64 = receipts
        .aid
        .iter()
        .filter(|row| {
            row.outcome == AidOutcome::Granted
                && people.contains(&row.recipient)
                && food.contains(&(row.good_id.as_bytes(), row.unit_id.as_bytes()))
        })
        .map(|row| row.quantity)
        .sum();
    let eaten: u64 = receipts
        .household_consumption
        .iter()
        .filter(|row| {
            people.contains(&row.principal_id)
                && food.contains(&(row.good_id.as_bytes(), row.unit_id.as_bytes()))
        })
        .map(|row| row.consumed_quantity)
        .sum();
    let services = receipts.household_services.iter().filter(|row| {
        people.contains(&row.principal_id)
            && care == Some((row.good_id.as_bytes(), row.unit_id.as_bytes()))
    });
    let [looked_after, short] = services.fold([0, 0], |sum, row| {
        [sum[0] + row.satisfied_quantity, sum[1] + row.unmet_quantity]
    });
    let cared = given(&|good| care == Some(*good));
    format!(
        "ALIVE food theirs {} ours {} | care theirs {looked_after} ours {cared} short {} | {}",
        eaten.saturating_sub(grown + aid),
        grown + aid,
        short.saturating_sub(cared),
        members_by_where(live),
    )
}

/// The people a care program kept, this period and the most in a year, and those who came over at work.
fn with_us(live: &Live) -> [u64; 3] {
    let Some(memory) = live.material().class_hours() else {
        return [0; 3];
    };
    let nations = memory.nations.values().flatten();
    let kept = memory.groups.values().chain(nations);
    let [now, year] = kept.fold([0, 0], |sum, row| {
        let now = row.kept.last().copied().unwrap_or(0);
        [sum[0] + now, sum[1] + row.kept_in_a_year()]
    });
    let won = memory
        .workplaces
        .values()
        .flat_map(|place| place.won.values());
    [now, year, won.sum::<u64>() / material_world::PERSON]
}

/// The hours a household gives, what everyone gave, what counts for holding the county, and the hours of police it pays
/// for.
pub(crate) fn line(live: &Live, view: &OrganizerView) -> String {
    let register = live.material();
    let (state, pd) = (
        register.organizer_state().expect("the organizer"),
        register.city_pd().expect("the police"),
    );
    let forces = StateForces::default();
    let movement =
        Movement::read(state, register.organizer_journal(), None, &forces, &[]).expect("a book");
    let graph = live.graph_session().graph();
    let with: BTreeMap<_, _> = live
        .labor()
        .households()
        .iter()
        .filter(|row| movement.gave.crews.contains_key(&row.principal()))
        .map(|row| {
            let StableElementKey::Node { local_name, .. } = row.subject() else {
                panic!("a household is a node");
            };
            let resolver = live.graph_session().stable_resolver();
            let node = resolver
                .node_handle_by_local_name(local_name)
                .expect("a node");
            let with_us = class_orientation::with_the_movement(graph, node).expect("a count");
            (row.principal(), with_us)
        })
        .collect();
    let now = view.members_hours.as_ref();
    let most = now.map_or(0, |now| now.most);
    let counted = movement
        .gave
        .hold(most, |group| with.get(&group).copied().unwrap_or(0));
    let police = pd.paid_time(register.state()).expect("a payment");
    let mut stays: BTreeMap<Option<u64>, u64> = BTreeMap::new();
    for crew in now.into_iter().flat_map(|now| &now.crews) {
        *stays.entry(crew.stays_at(most)).or_default() += 1;
    }
    let [kept, year, came_over] = with_us(live);
    let care = view.care.map_or(0, |care| care.hours);
    let homes: u64 = movement
        .gave
        .crews
        .values()
        .map(|crew| crew.households)
        .sum();
    format!(
        "HOURS each {} | left over {} to doors {} | all {} counted {counted} police {} | crews {homes} households, {} of their groups with the movement | crews by the most hours they'd stay at {stays:?} | care {care} hours kept {kept}, {year} in a year | {came_over} came over at work | {}",
        now.map_or(0, |now| now.gives),
        now.map_or(0, |now| now.left_over),
        now.is_some_and(|now| now.left_over_to_doors),
        movement.organization_hours,
        police.hours,
        with.values().sum::<u64>(),
        watched(live),
    )
}

/// How the people of the members' groups lean, class by class: with the order, with the movement, with the fascists, and
/// with nobody. Beside it what brings somebody over: care, being met at work, and whether the movement has proven itself.
pub(crate) fn leaning_line(live: &Live, view: &OrganizerView) -> String {
    let state = live.material().organizer_state().expect("the organizer");
    let groups: BTreeSet<_> = view
        .meeting
        .iter()
        .flat_map(|meeting| &meeting.slices)
        .map(|slice| slice.household)
        .collect();
    let session = live.graph_session();
    let (graph, resolver) = (session.graph(), session.stable_resolver());
    let mut classes: BTreeMap<String, [f64; 4]> = BTreeMap::new();
    for row in live.labor().households() {
        if !groups.contains(&row.principal().as_bytes()) {
            continue;
        }
        let StableElementKey::Node { local_name, .. } = row.subject() else {
            panic!("a household is a node");
        };
        let node = resolver
            .node_handle_by_local_name(local_name)
            .expect("a node");
        for class in graph.hyperedges_of(node, "CLASS").expect("its classes") {
            let name = resolver.hyperedge_key(class).map_or_else(
                |_| format!("{class:?}"),
                |key| {
                    format!("{key:?}")
                        .split('"')
                        .nth(1)
                        .unwrap_or("?")
                        .to_owned()
                },
            );
            let sum = classes.entry(name).or_default();
            for (sum, field) in sum.iter_mut().zip(class_orientation::LEANINGS) {
                *sum += graph
                    .membership_attribute(class, node, field)
                    .expect("a count");
            }
        }
    }
    let total = classes.values().fold([0.0; 4], |mut all, row| {
        all.iter_mut()
            .zip(row)
            .for_each(|(sum, count)| *sum += count);
        all
    });
    let memory = live.material().class_hours();
    let rows = memory.iter().flat_map(|memory| {
        let nations = memory
            .nations
            .iter()
            .flat_map(|(id, rows)| rows.iter().map(move |row| (id, row)));
        memory.groups.iter().chain(nations)
    });
    let [down, up] = rows
        .filter(|(id, _)| groups.contains(&id.as_bytes()))
        .fold([0, 0], |[down, up], (_, row)| {
            [down + row.looking_down, up + row.turned]
        });
    let [_, kept, came_over] = with_us(live);
    let proven = state.engagement.as_ref().and_then(|book| book.proven);
    format!(
        "LEAN {} groups: order {} us {} fascists {} nobody {} | lost ground, met before {down}, not met {up} | came over at work {came_over}, kept by care in a year {kept}, proven {proven:?} | {}",
        groups.len(),
        total[0],
        total[1],
        total[2],
        total[3],
        classes
            .iter()
            .map(|(name, [order, us, fascists, nobody])| {
                format!("{name} {order}/{us}/{fascists}/{nobody}")
            })
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// How many member crews City PD's file names and how many of its records do, and how often a member was held so far.
fn watched(live: &Live) -> String {
    let register = live.material();
    let journal = register.organizer_journal().expect("the journal");
    let (state, pd) = (
        register.organizer_state().expect("the organizer"),
        register.city_pd().expect("the police"),
    );
    let book = state.organization.as_ref().expect("the book");
    let crews: BTreeSet<_> = book
        .roster
        .members()
        .filter(|member| member.slice.is_some())
        .map(|member| member.id)
        .collect();
    let records = pd.detention.iter().flat_map(|file| &file.records);
    let named: Vec<_> = records.filter(|row| crews.contains(&row.member)).collect();
    let on_file: BTreeSet<_> = named.iter().map(|row| row.member).collect();
    let held: BTreeSet<_> = journal
        .periods
        .iter()
        .filter_map(|row| row.meeting.as_ref())
        .flat_map(|meeting| &meeting.detentions)
        .map(|row| {
            let held = &row.item.detention;
            (held.participant_id, held.from_period)
        })
        .collect();
    let crews_held = held
        .iter()
        .filter(|(member, _)| crews.contains(&OrganizationMemberId::from_bytes(*member)))
        .count();
    format!(
        "City PD: {} of {} crews on file in {} records, members held {} times so far, crews of ours {crews_held}",
        on_file.len(),
        crews.len(),
        named.len(),
        held.len(),
    )
}
