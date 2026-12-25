use babylon_practice_contract::{read_action_budget, write_action_budget, PracticeContractError};

#[test]
fn storage_conversion_round_trips_zero_and_u32_max() {
    for value in [0, 1, u32::MAX] {
        assert_eq!(read_action_budget(write_action_budget(value)), Ok(value));
    }
}

#[test]
fn storage_conversion_refusals_pin_codes_28_through_32() {
    for (storage, expected) in [
        (f64::NAN, PracticeContractError::PracticeBudgetNonfinite),
        (
            f64::INFINITY,
            PracticeContractError::PracticeBudgetNonfinite,
        ),
        (-1.0, PracticeContractError::PracticeBudgetNegative),
        (1.5, PracticeContractError::PracticeBudgetFractional),
        (
            f64::from(u32::MAX) + 1.0,
            PracticeContractError::PracticeBudgetRange,
        ),
        (-0.0, PracticeContractError::PracticeBudgetRoundtrip),
    ] {
        assert_eq!(read_action_budget(storage), Err(expected));
        assert_eq!(u16::from(expected), expected as u16);
    }
}
