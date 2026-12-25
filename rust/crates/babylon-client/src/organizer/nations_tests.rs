use super::{self as nations};
use babylon_persistence::runtime_session::{
    NationRow, NationWorkRow, NationsPage, SettlerProgramRow,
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
    page.nations[0].work = NationWorkRow {
        at_work: 365_483,
        looking: 14_463,
        shut_out: 2_100,
        shut_out_with_record: 300,
        ..page.nations[0].work
    };
    page.nations[1].work = NationWorkRow {
        shut_out: 9_000,
        shut_out_with_record: 4_000,
        called_bps: 7_400,
        let_go_bps: 18_000,
        ..page.nations[1].work
    };
    let text = nations::body(&page);
    for words in [
        "The Settler nation · 365,483 at work · 14,463 looking for work · 2,100 of them for a year\n",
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

#[test]
fn the_news_tells_the_program_once_as_it_begins_and_once_as_it_ends() {
    assert_eq!(nations::news(&page(0, 0)), None);
    assert!(nations::news(&page(0, 1_000)).is_some_and(|text| text.contains("IS LAW")));
    assert_eq!(nations::news(&page(45, 3_000)), None);
    assert!(nations::news(&page(45, 0)).is_some_and(|text| text.contains("ENDS")));
}
