use super::{self as tenants};
use babylon_practice_contract::{
    self as contract, DecisionKind, EventDecision, LandlordPeriodBody, OrganizerCountyLandlord,
    OrganizerLandlord, OrganizerTenantActKind,
};

fn landlord(organized: u64, striking: u64) -> OrganizerLandlord {
    OrganizerLandlord {
        landlord: 7,
        homes: 48,
        let_homes: 45,
        behind: 3,
        filed: 2,
        ordered: 1,
        evicted: 1,
        stopped: 0,
        closed_to_a_record: 23,
        organized,
        striking,
        strike_periods: u64::from(striking > 0),
        strike_end: None,
        sitting_rent_micros: 780_000_000,
        asking_rent_micros: 772_200_000,
        mortgage_due_micros: 28_080_000_000,
        withheld_micros: 0,
        receiver: false,
    }
}

fn named() -> OrganizerCountyLandlord {
    OrganizerCountyLandlord {
        landlord: 7,
        label: "Linwood Avenue Apartments".into(),
        many: false,
    }
}

#[test]
fn a_landlords_lender_needs_whole_homes_of_rent() {
    let mut row = landlord(0, 0);
    assert_eq!(tenants::homes_its_lender_needs(&row), Some(36));
    row.mortgage_due_micros += 1;
    assert_eq!(tenants::homes_its_lender_needs(&row), Some(37));
    row.mortgage_due_micros = 0;
    assert_eq!(tenants::homes_its_lender_needs(&row), None);
}

#[test]
fn the_reading_says_how_many_homes_must_withhold_before_the_lender_goes_short() {
    // 45 homes let and 3 behind leave 42 paying, and the lender needs 36: a seventh home breaks it.
    let mut row = landlord(0, 0);
    let mut text = String::new();
    tenants::append_landlord(&mut text, Some(&row), &named());
    assert!(
        text.contains("With 7 homes withholding, the rent no longer covers it"),
        "{text}"
    );
    row.behind = 12;
    assert_eq!(
        tenants::homes_that_break_it(&row),
        None,
        "it is short already"
    );
    row.mortgage_due_micros = 0;
    row.behind = 0;
    assert_eq!(tenants::homes_that_break_it(&row), None, "it owes nobody");
}

#[test]
fn the_reading_says_who_was_put_out_and_what_a_strike_weighs() {
    let mut text = String::new();
    tenants::append_landlord(&mut text, Some(&landlord(24, 24)), &named());
    for words in [
        "Linwood Avenue Apartments",
        "Behind on rent · 3 homes · filed on 2, ordered out 1, put out 1 this period",
        "the rent of 36 homes",
        "RENT STRIKE · 24 homes withholding",
        "1 period so far",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    let mut unread = String::new();
    tenants::append_landlord(&mut unread, None, &named());
    assert!(unread.contains("before the first period closes"));
}

#[test]
fn a_strike_is_offered_only_where_tenants_are_organized() {
    for (row, called, ended) in [
        (landlord(0, 0), false, false),
        (landlord(12, 0), true, false),
        (landlord(12, 12), false, true),
    ] {
        let open = |kind| contract::tenant_refusal(Some(&row), kind).is_none();
        assert!(open(OrganizerTenantActKind::Met));
        assert_eq!(open(OrganizerTenantActKind::Called), called);
        assert_eq!(open(OrganizerTenantActKind::Ended), ended);
    }
}

#[test]
fn a_landlords_act_reads_in_words_with_its_name_in_the_panel() {
    let body = LandlordPeriodBody {
        period: 4,
        label: named().label,
        landlord: landlord(0, 0),
        taken_by_lender: true,
    };
    let event = body.event(1).expect("a valid act").expect("an act");
    assert_eq!(
        tenants::landlord_words(&event).as_deref(),
        Some("files for eviction on 2, has the court's officers empty 1, loses its rents to its lender")
    );
    let decision = EventDecision::from_body(body.digest(), DecisionKind::LandlordDecision, &body)
        .expect("a body");
    let panel = tenants::landlord_panel(&decision).expect("the landlord's panel");
    assert!(panel.contains("Linwood Avenue Apartments"), "{panel}");
}
