use crate::organizer::{owners, tenants};
use babylon_practice_contract::{
    self as contract, DecisionKind, EventDecision, LenderPeriodBody, OrganizerLender,
    OrganizerTenantActKind,
};

const fn loans() -> OrganizerLender {
    OrganizerLender {
        lender: 7,
        loans: 271_000,
        behind: 4_100,
        noticed: 300,
        foreclosed: 280,
        leaving: 1_900,
        put_out: 150,
        stopped: 3,
        organized: 12,
        under_water: 21_000,
        unsold: 90,
        price_micros: 170_000_000_000,
        owed_micros: 30_000_000_000_000_000,
    }
}

#[test]
fn the_loans_read_in_words() {
    let mut text = String::new();
    owners::append_lender(&mut text, "The lenders", Some(&loans()));
    for words in [
        "A home costs $170,000",
        "271,000 homes with a loan, 21,000 of them owing more than that",
        "Behind on the loan · 4,100 homes · 300 given notice of a sale, 280 sold this period",
        "put out 150 this period",
        "the officers left 3 homes alone",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
}

#[test]
fn owners_are_met_once_some_are_behind_and_doors_held_once_some_must_leave() {
    let open = |row: &OrganizerLender, kind| contract::lender_refusal(Some(row), kind).is_none();
    let (met, doors) = (OrganizerTenantActKind::Met, OrganizerTenantActKind::Doors);
    let calm = OrganizerLender {
        behind: 0,
        leaving: 0,
        ..loans()
    };
    let late = OrganizerLender {
        leaving: 0,
        ..loans()
    };
    assert_eq!((open(&calm, met), open(&calm, doors)), (false, false));
    assert_eq!((open(&late, met), open(&late, doors)), (true, false));
    assert_eq!((open(&loans(), met), open(&loans(), doors)), (true, true));
    assert!(!open(&loans(), OrganizerTenantActKind::Called));
}

#[test]
fn the_lenders_act_reads_in_words_with_its_figures_in_the_panel() {
    let body = LenderPeriodBody {
        period: 14,
        label: "The lenders".into(),
        lender: loans(),
    };
    let event = body.event(1).expect("a valid act").expect("an act");
    assert_eq!(
        tenants::landlord_words(&event).as_deref(),
        Some("gives notice that 300 will be sold, forecloses on 280, has the court's officers empty 150, is kept from 3 by people at the doors")
    );
    let decision = EventDecision::from_body(body.digest(), DecisionKind::LandlordDecision, &body)
        .expect("a body");
    let panel = tenants::landlord_panel(&decision).expect("the lenders' panel");
    assert!(panel.contains("The lenders"), "{panel}");
    assert!(owners::lender_panel(&decision).is_some());
}
