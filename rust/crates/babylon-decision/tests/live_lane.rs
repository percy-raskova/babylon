//! Live lane check: start the pinned server on the GPU, then on the CPU, and
//! compare their odds. Ignored by default: it needs the server build and the
//! weights. `BABYLON_LLAMA_SERVER=... BABYLON_D1_WEIGHTS=... cargo test -p
//! babylon-decision --test live_lane -- --ignored --nocapture`

use std::path::PathBuf;
use std::time::{Duration, Instant};

use babylon_decision::{
    CityPdCaseView, CityPdSheet, DecisionDevice, DecisionSettings, Lane, LaneConfig, LaneRunning,
    ModelPin, SystemOneServer, CITY_PD_AIM, CITY_PD_FORM_VERSION, CITY_PD_INSTRUCTIONS,
};

fn sheet() -> CityPdSheet {
    let case = |id: u64, place: &str, recent: u32, since_contact: u64, since_visit: Option<u64>| {
        CityPdCaseView {
            act_id: format!("visit_{id}"),
            workplace: place.to_owned(),
            contacts_seen: 3,
            contacts_last_two_periods: recent,
            periods_since_last_contact: since_contact,
            periods_since_last_visit: since_visit,
            visit_pending: false,
        }
    };
    CityPdSheet {
        city: "Detroit, Wayne County, Michigan".to_owned(),
        aim: CITY_PD_AIM.to_owned(),
        period: 12,
        money_micros: 4_000_000_000,
        visit_cost_micros: 900_000_000,
        cases: vec![
            case(3, "a grocery store in Brightmoor", 0, 6, Some(2)),
            case(8, "a hotel downtown", 2, 0, None),
            case(5, "a nursing home in Rosedale Park", 1, 1, Some(4)),
        ],
    }
}

fn ask(lane: &Lane) -> (Vec<(String, u64)>, Duration) {
    let server = SystemOneServer {
        port: lane.port(),
        timeout: Duration::from_secs(600),
        pin: ModelPin {
            weights_sha256: "073313d92b53b0ac8193db6e906cb3c78a98183d244b15b7b8f5426115c6738c"
                .to_owned(),
            runtime: "llama.cpp b13171 88405c1a vulkan".to_owned(),
            form: CITY_PD_FORM_VERSION.to_owned(),
        },
    };
    let sheet = sheet();
    let menu = sheet.menu().expect("valid").expect("affordable");
    let state = sheet.state();
    let start = Instant::now();
    let odds =
        babylon_decision::ask_choice(&server, &state, &menu, CITY_PD_INSTRUCTIONS).expect("answer");
    (odds.masses, start.elapsed())
}

/// A lane over the installed files on `port`.
fn installed(port: u16, cpu_threads: u32) -> Lane {
    Lane::new(LaneConfig {
        server_binary: PathBuf::from(std::env::var("BABYLON_LLAMA_SERVER").expect("server path")),
        weights: PathBuf::from(std::env::var("BABYLON_D1_WEIGHTS").expect("weights path")),
        port,
        cpu_threads,
        status_file: None,
    })
}

#[test]
#[ignore = "needs the llama-server build and the d1-2B weights"]
fn the_processor_leans_to_the_active_case_and_repeats_exactly() {
    let mut lane = installed(8094, 4);
    let settings = DecisionSettings {
        device: DecisionDevice::Cpu,
        ..DecisionSettings::default()
    };
    let started = Instant::now();
    assert_eq!(lane.ensure(&settings).running, LaneRunning::Cpu);
    eprintln!("started in {:?}", started.elapsed());
    let (first, time) = ask(&lane);
    let (again, _) = ask(&lane);
    eprintln!("cpu {first:?} in {time:?}");
    assert_eq!(first, again, "the same sheet and pin give the same masses");
    let mass = |id: &str| first.iter().find(|(act, _)| act == id).expect("act").1;
    assert!(
        mass("visit_8") > mass("visit_3"),
        "the active, never-visited case leads the quiet, visited one"
    );
}

#[test]
#[ignore = "needs the llama-server build and the d1-2B weights"]
fn gpu_and_cpu_lanes_agree_and_the_gpu_is_fast() {
    let mut lane = installed(8093, 8);
    let gpu = DecisionSettings {
        enabled: true,
        device: DecisionDevice::Gpu,
        ignored: Vec::new(),
    };
    let status = lane.ensure(&gpu);
    eprintln!("{status:?}");
    assert_eq!(status.running, LaneRunning::Gpu);
    let _warm = ask(&lane);
    let (gpu_odds, gpu_time) = ask(&lane);
    let cpu = DecisionSettings {
        device: DecisionDevice::Cpu,
        ..gpu
    };
    assert_eq!(lane.ensure(&cpu).running, LaneRunning::Cpu);
    let (cpu_odds, cpu_time) = ask(&lane);
    eprintln!("gpu {gpu_odds:?} in {gpu_time:?}\ncpu {cpu_odds:?} in {cpu_time:?}");
    for ((act, g), (_, c)) in gpu_odds.iter().zip(&cpu_odds) {
        let gap = g.abs_diff(*c);
        assert!(
            gap < 20_000_000,
            "{act}: gpu and cpu differ by {gap} nanounits"
        );
    }
    assert!(gpu_time < Duration::from_secs(2), "gpu took {gpu_time:?}");
    let off = DecisionSettings {
        enabled: false,
        ..cpu
    };
    assert_eq!(lane.ensure(&off).running, LaneRunning::Off);
}
