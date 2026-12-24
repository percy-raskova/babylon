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
    let text = without_homes::figures(&people());
    for words in [
        "3,947 households without a home of their own",
        "With family or friends 3,200 · in shelters 700 · outside 41 · with our members 6",
        "This period 1,300 lost a home and 1,250 found one",
        "found every empty home closed to them · 90",
        "A year or more without a home · 12 · whose pay carries no rent asked · 130",
        "on record, housed or not · 61,000",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    let calm = OrganizerWithoutHomes {
        with_members: 0,
        refused: 0,
        ..people()
    };
    let text = without_homes::figures(&calm);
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
