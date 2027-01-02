use crate::organizer::{tenants, without_homes};
use babylon_practice_contract::{
    self as contract, OrganizerDoorTerms, OrganizerRefusal, OrganizerWithoutHomes,
};

const fn people() -> OrganizerWithoutHomes {
    OrganizerWithoutHomes {
        with_others: 3_200,
        with_members: 6,
        in_shelters: 700,
        outside: 41,
        a_year: 12,
        priced_out: 130,
        put_out: 1_300,
        housed: 1_250,
        refused: 90,
        on_record: 61_000,
    }
}

#[test]
fn the_people_without_a_home_read_in_words() {
    let words = |row| {
        let lines = without_homes::lines(&row).into_iter().map(|(_, line)| line);
        lines.collect::<Vec<_>>().join("\n")
    };
    let text = words(people());
    for words in [
        "3,947 households have no home of their own.",
        "3,200 stay with family or friends, 700 in shelters and 41 outside. 6 households live with our members.",
        "This period 1,300 lost a home and 1,250 found one.",
        "90 households had the money and found every empty home closed to them.",
        "12 households have gone a year or more without one. The pay of 130 carries no rent asked here.",
        "61,000 households have an eviction or a foreclosure on record, housed or not.",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    let calm = OrganizerWithoutHomes {
        with_members: 0,
        refused: 0,
        ..people()
    };
    let text = words(calm);
    assert!(!text.contains("our members") && !text.contains("closed to them"));
}

#[test]
fn people_are_taken_in_once_some_are_outside_or_in_shelters() {
    let terms = OrganizerDoorTerms {
        officer_hours: 4,
        neighbor_hours: 2,
        host_hours: 10,
    };
    let refused = |row| contract::host_refusal(Some(terms), row);
    assert_eq!(refused(Some(people())), None);
    let housed = OrganizerWithoutHomes {
        in_shelters: 0,
        outside: 0,
        ..people()
    };
    for known in [None, Some(housed)] {
        assert_eq!(refused(known), Some(OrganizerRefusal::NobodyToTakeIn));
    }
    assert_eq!(
        tenants::refusal_words(OrganizerRefusal::NobodyToTakeIn),
        "Nobody of the county sleeps outside or in a shelter."
    );
}
