use super::{self as nations};
use babylon_persistence::runtime_session::{
    NationHomesRow, NationJailRow, NationRow, NationSidesRow, NationWorkRow, NationsPage,
    OwnersCouncilRow, SettlerProgramRow,
};

fn row(key: &str, (oppressed, settler): (bool, bool), persons: u64) -> NationRow {
    NationRow {
        key: key.into(),
        oppressed,
        settler,
        persons,
        also_counted: 0,
        hours_against: 0,
        liberation_hours: 0,
        taken_micros: 0,
        paid_micros: 0,
        work: NationWorkRow {
            called_bps: 10_000,
            called_with_record_bps: 5_400,
            let_go_bps: 10_000,
            ..NationWorkRow::default()
        },
        homes: NationHomesRow::default(),
        jail: NationJailRow {
            arrested_bps: 10_000,
            ..NationJailRow::default()
        },
        sides: NationSidesRow::default(),
    }
}

fn page(since: u64, next_cut_bps: u64) -> NationsPage {
    let taken = i64::from(since > 0) * 2_000_000_000;
    let mut nations = vec![
        row("settler", (false, true), 741_216),
        row("black", (true, false), 638_483),
        row("migrants", (true, false), 66_230),
        row("unnamed", (false, false), 126_870),
    ];
    nations[0].paid_micros = taken;
    nations[0].hours_against = 40;
    nations[1].taken_micros = taken;
    nations[1].hours_against = 60;
    nations[1].liberation_hours = 60;
    nations[2].also_counted = 9_738;
    NationsPage {
        period: 46,
        program: SettlerProgramRow {
            since,
            taken_micros: taken,
            paid_micros: taken,
            next_cut_bps,
        },
        council: None,
        nations,
    }
}

#[test]
fn the_record_says_whom_the_program_takes_from_and_whom_it_pays() {
    let text = nations::body(&page(45, 3_000));
    for words in [
        "took $2,000 of relief from oppressed nations and migrants and paid Settler households $2,000",
        "since period 45",
        "$30 of every $100",
        "The Settler nation · 741,216 people · got $2,000",
        "The Black nation · 638,483 people · lost $2,000 of relief",
        "66,230 people, 9,738 of them counted in another nation too",
        "The Black nation · 60 hours, for national liberation",
        "The Settler nation · 40 hours\n",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
}

/// ADR482: who is shut out of work, and whom employers turn away, with where the figures come from.
#[test]
fn the_page_says_who_is_shut_out_and_whom_employers_turn_away() {
    let mut page = page(0, 0);
    assert!(!nations::body(&page).contains("have looked for a year"));
    assert!(!nations::body(&page).contains("shut out of both"));
    page.nations[0].work = NationWorkRow {
        at_work: 365_483,
        looking: 14_463,
        shut_out: 2_100,
        shut_out_with_record: 300,
        lumpen: 21_000,
        ..page.nations[0].work
    };
    page.nations[1].work = NationWorkRow {
        shut_out: 9_000,
        shut_out_with_record: 4_000,
        lumpen: 24_500,
        called_bps: 7_400,
        let_go_bps: 18_000,
        ..page.nations[1].work
    };
    let text = nations::body(&page);
    for words in [
        "The Settler nation · 365,483 at work · 14,463 looking for work · 2,100 of them for a year · 21,000 shut out of both\n",
        "45,500 neither work nor look for work",
        "11,100 have looked for a year. 4,300 of them have a prison record.",
        "The Black nation · 100 who apply are called back as often as 74 others\n",
        "The Black nation · 100 at work are let go as often as 180 others\n",
        "People with a prison record · 100 who apply are called back as often as 54 without one\n",
        "28 hiring experiments",
        "women and men",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    assert!(!text.contains("The Settler nation · 100"));
    // A mod that changes the figure has its own sources to give.
    page.nations[1].work.called_bps = 6_000;
    assert!(!nations::body(&page).contains("hiring experiments"));
}

/// ADR436: who owns, who rents and who was put out, by nation, and nothing where no home is counted.
#[test]
fn the_page_says_who_owns_and_who_is_put_out_by_nation() {
    let mut page = page(0, 0);
    assert!(!nations::body(&page).contains("WHO OWNS"));
    page.nations[0].homes = NationHomesRow {
        owns: 770,
        rents: 226,
        without: 4,
        put_out: 0,
    };
    page.nations[1].homes = NationHomesRow {
        owns: 4_700,
        rents: 5_200,
        without: 100,
        put_out: 90,
    };
    let text = nations::body(&page);
    for words in [
        "The Settler nation · 77 of 100 households own · 226 rent · 4 without a home\n",
        "The Black nation · 47 of 100 households own · 5,200 rent · 100 without a home · 90 put out this period\n",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
}

#[test]
fn the_news_tells_the_program_once_as_it_begins_and_once_as_it_ends() {
    assert_eq!(nations::news(&page(0, 0)), None);
    assert!(nations::news(&page(0, 1_000)).is_some_and(|text| text.contains("IS LAW")));
    assert_eq!(nations::news(&page(45, 3_000)), None);
    assert!(nations::news(&page(45, 0)).is_some_and(|text| text.contains("ENDS")));
}

/// ADR484: the page says whom the county buys, out of what, and that they are nobody of the player's.
#[test]
fn the_council_is_told_apart_and_its_contracts_begin_and_end_in_the_news() {
    let with = |since: u64, next_bps: u64| {
        let mut page = page(0, 0);
        page.council = Some(OwnersCouncilRow {
            people: 41_200,
            pressure: 6_000,
            force_hours: 564_640,
            since,
            paid_micros: i64::from(since > 0) * 198_000_000_000,
            next_bps,
        });
        page
    };
    let text = nations::body(&with(0, 0));
    assert!(text.contains("41,200 owners"), "{text}");
    assert!(text.contains("not part of your organization"), "{text}");
    assert!(text.contains("The county pays it nothing."), "{text}");
    let text = nations::body(&with(12, 200));
    assert!(text.contains("paid it $198,000 for contracts"), "{text}");
    assert!(text.contains("$2 of every $100 of the police"), "{text}");
    assert_eq!(nations::news(&with(0, 0)), None);
    assert!(nations::news(&with(0, 100)).is_some_and(|text| text.contains("OFFERS CONTRACTS")));
    assert_eq!(nations::news(&with(12, 200)), None);
    assert!(nations::news(&with(12, 0)).is_some_and(|text| text.contains("CONTRACTS END")));
}

/// ADR486: the policy the police arrest by has a name on the page, with whom it takes and where its number comes from.
#[test]
fn the_page_names_the_policy_the_police_arrest_by() {
    let mut page = page(0, 0);
    assert!(!nations::body(&page).contains("WHOM THE POLICE ARREST"));
    page.nations[0].jail.arrested = 30;
    page.nations[0].jail.away = 1_300;
    page.nations[1].jail = NationJailRow {
        away: 4_200,
        arrested: 114,
        arrested_bps: 51_667,
    };
    let text = nations::body(&page);
    for words in [
        "Their policy: by the record. The Black nation · one is arrested as often as 5.2 others\n",
        "The Black nation · 114 taken this period · 4,200 away in jail or prison\n",
        "The Settler nation · 30 taken this period · 1,300 away",
        "of 100 people in Wayne's jail 76 were Black, and of 100 residents 38",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    page.nations[1].jail.arrested_bps = 10_000;
    let text = nations::body(&page);
    assert!(text.contains("Their policy: everyone alike.\n"));
    assert!(!text.contains("Vera"));
}

/// ADR487: whom a layoff pushed where stands on the page, nation by nation.
#[test]
fn the_page_says_which_way_each_nation_turns() {
    let mut page = page(0, 0);
    assert!(!nations::body(&page).contains("WHICH WAY THEY TURN"));
    page.nations[0].sides = NationSidesRow {
        along: 361_000,
        movement: 40,
        fascist: 12_500,
        stranded: 0,
    };
    page.nations[1].sides = NationSidesRow {
        along: 240_000,
        movement: 310,
        fascist: 0,
        stranded: 26_800,
    };
    let text = nations::body(&page);
    for words in [
        "The Settler nation · 361,000 go along · 40 with the movement · 12,500 took the fascists' offer · 0 stranded\n",
        "The Black nation · 240,000 go along · 310 with the movement · 0 took the fascists' offer · 26,800 stranded\n",
        "The fascists' offer is to Settlers and to the police.",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    assert!(!text.contains("People of no nation named here · 0 go along"));
}
