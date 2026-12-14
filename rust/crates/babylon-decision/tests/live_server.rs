//! Live check against a running `llama-server` serving d1-2B. Ignored by
//! default: it needs the weights and the server on this machine.
//! `BABYLON_D1_PORT=8091 cargo test -p babylon-decision -- --ignored`

use std::time::Duration;

use babylon_decision::{
    CityPdCaseView, CityPdSheet, ModelPin, SystemOneServer, CITY_PD_FORM_VERSION,
    CITY_PD_INSTRUCTIONS,
};

fn case(
    id: u64,
    place: &str,
    recent: u32,
    since_contact: u64,
    since_visit: Option<u64>,
) -> CityPdCaseView {
    CityPdCaseView {
        workplace_id: id,
        workplace: place.to_owned(),
        contacts_seen: 3,
        contacts_last_two_periods: recent,
        periods_since_last_contact: since_contact,
        periods_since_last_visit: since_visit,
    }
}

#[test]
#[ignore = "needs a local llama-server with d1-2B; set BABYLON_D1_PORT"]
fn city_pd_leans_to_the_active_fresh_case_and_repeats_exactly() {
    let port: u16 = std::env::var("BABYLON_D1_PORT")
        .expect("BABYLON_D1_PORT names the loopback port")
        .parse()
        .expect("a port number");
    let server = SystemOneServer {
        port,
        timeout: Duration::from_secs(600),
        pin: ModelPin {
            weights_sha256: "073313d92b53b0ac8193db6e906cb3c78a98183d244b15b7b8f5426115c6738c"
                .to_owned(),
            runtime: "llama.cpp b13171 88405c1a".to_owned(),
            form: CITY_PD_FORM_VERSION.to_owned(),
        },
    };
    let sheet = CityPdSheet {
        city: "Detroit, Wayne County, Michigan".to_owned(),
        aim: "the city's appropriation for public-order observation, which the council renews in proportion to the active organizing it can show it has on file; a visit that finds nothing new adds nothing to the file".to_owned(),
        period: 12,
        money_micros: 4_000_000_000,
        visit_cost_micros: 900_000_000,
        cases: vec![
            case(3, "a grocery store in Brightmoor", 0, 6, Some(2)),
            case(8, "a hotel downtown", 2, 0, None),
        ],
    };
    let menu = sheet.menu().expect("valid").expect("affordable");
    let state = sheet.state();
    let first =
        babylon_decision::ask_choice(&server, &state, &menu, CITY_PD_INSTRUCTIONS).expect("answer");
    let again =
        babylon_decision::ask_choice(&server, &state, &menu, CITY_PD_INSTRUCTIONS).expect("answer");
    assert_eq!(first, again, "same sheet, same pin: same masses");
    let mass = |id: &str| first.masses.iter().find(|(a, _)| a == id).expect("act").1;
    eprintln!("{:?}", first.masses);
    assert!(
        mass("visit_8") > mass("visit_3"),
        "the active, never-visited case leads"
    );
}
