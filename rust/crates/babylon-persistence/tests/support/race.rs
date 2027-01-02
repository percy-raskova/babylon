//! What a newcomer does who also runs for a seat of the county's body (ADR364), and one game's orders played in another.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_practice_contract::{
    OrganizerBill, OrganizerChoice, OrganizerMemberHours, OrganizerProgramme, OrganizerReliefUnit,
    PartyLine, Road,
};
use babylon_tick::material_replay::MaterialReplaySession;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write as _};
use std::time::Duration;

type Live = MaterialReplaySession<HypergraphStore>;
type Wish = (OrganizerChoice, &'static str);

/// The period from which the campaign is declared, the members go to doors, and the filing is made.
const DECLARE_FROM: u64 = 18;
const DOORS_FROM: u64 = 41;
const FILE_FROM: u64 = 42;
const ROAD: Road = Road::Primary(PartyLine::LargerParty);

/// The line that calls strikes for pay: a movement on the mass line alone can call none.
pub const LINE: [&str; 3] = [
    babylon_practice_contract::WORKPLACE_COMMITTEES,
    babylon_practice_contract::WAGE_DEMANDS,
    babylon_practice_contract::THIRTY_FOR_FORTY,
];
/// The age in periods at which a demand is renewed: one that lapses takes its members with it.
const RENEW_AT: u64 = 9;

/// The demand that is about to lapse, renewed.
fn renewal(live: &Live, next: u64) -> Option<Wish> {
    let book = live.material().organizer_state()?.organization.as_ref()?;
    let old = book
        .organizing_demands
        .iter()
        .min_by_key(|row| row.period)?;
    let workplace = old.workplace;
    let due = next.saturating_sub(old.period) >= RENEW_AT;
    due.then_some((
        OrganizerChoice::OrganizeAt { workplace },
        "renew the demand",
    ))
}

/// The campaign's orders for the next period, best first: a programme that doubles the county's relief, the filing in
/// the larger party's primary for the home district, the doors before the count, and the bill once a seat is held.
pub fn wishes(live: &Live) -> Vec<Wish> {
    let mut wishes = Vec::new();
    let material = live.material();
    let (Some(config), Some(state)) = (material.organizer_config(), material.organizer_state())
    else {
        return wishes;
    };
    let (Some(terms), Some(county)) = (config.election.as_ref(), material.county_review()) else {
        return wishes;
    };
    let relief = OrganizerReliefUnit {
        unit_micros: county.config().unit_price_micros * 2,
    };
    let next = state.period + 1;
    let cycle = terms.cycles[0];
    let book = state.election.as_ref();
    if book.is_some_and(|book| !book.seats.is_empty()) {
        let bill = OrganizerBill::CountyRelief(relief);
        wishes.push((OrganizerChoice::MoveBill { bill }, "move county relief"));
    }
    wishes.extend(renewal(live, next));
    let Some(campaign) = book.and_then(|book| book.campaign.as_ref()) else {
        if next >= DECLARE_FROM && next <= terms.last_close(&cycle) {
            let programme = OrganizerProgramme {
                county_pay_floor: None,
                order_when_short: None,
                private_pay_floor: None,
                street_policing: None,
                county_relief: Some(relief),
            };
            wishes.push((
                OrganizerChoice::DeclareCampaign { programme },
                "declare the campaign",
            ));
        }
        return wishes;
    };
    if next > cycle.count {
        return wishes;
    }
    let seat = terms.home_seat;
    let filed = campaign.candidacies.iter().any(|row| row.seat == seat);
    let organizer = state.organization.as_ref();
    if let (false, Some(book)) = (filed || next < FILE_FROM, organizer) {
        let member = book.roster.organizer().id;
        let road = ROAD;
        wishes.push((
            OrganizerChoice::FileCandidacy { seat, member, road },
            "file for the home district",
        ));
    }
    if next >= DOORS_FROM {
        if campaign.members_to != OrganizerMemberHours::Doors {
            let to = OrganizerMemberHours::Doors;
            wishes.push((OrganizerChoice::SendMembers { to }, "members to doors"));
        }
        let site = terms.canvass_cell;
        wishes.push((
            OrganizerChoice::Canvass { site },
            "canvass the neighbourhood",
        ));
        let agitation = config.agitation.as_ref().expect("the organizer agitates");
        let site = agitation.neighbourhood_cell;
        wishes.push((
            OrganizerChoice::Agitate { site },
            "agitate the neighbourhood",
        ));
    }
    wishes
}

/// Write down what the leading game ordered in a period.
pub fn write(path: &str, choice: Option<OrganizerChoice>) {
    let line = serde_json::to_string(&choice).expect("an order is written");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("the list of orders opens");
    writeln!(file, "{line}").expect("the order is written");
}

/// What the leading game ordered in `period`: waits until it has.
pub fn read(path: &str, period: u64) -> Option<OrganizerChoice> {
    let at = usize::try_from(period - 1).expect("a period fits");
    loop {
        let line = File::open(path).ok().and_then(|file| {
            let mut lines = BufReader::new(file).lines();
            lines.nth(at)
        });
        let read = line.and_then(|line| serde_json::from_str(&line.ok()?).ok());
        if let Some(choice) = read {
            return choice;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
