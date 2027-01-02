use babylon_practice_contract::{Detention, ForceKind};

fn held(from_period: u64, force: Option<ForceKind>) -> Detention {
    Detention {
        participant_id: [1; 32],
        organization_id: 7,
        from_period,
        periods: 1,
        supported_at: None,
        force,
    }
}

#[test]
fn a_force_that_acted_within_the_year_still_counts_after_the_member_is_free() {
    let rows = [held(4, None), held(6, Some(ForceKind::StatePolice))];
    let widest = |last| super::widest(rows.iter(), [2].into_iter(), last);
    assert_eq!(widest(1), None, "nobody has acted yet");
    assert_eq!(widest(2), Some(ForceKind::CityPd), "the city visited");
    assert_eq!(widest(6), Some(ForceKind::StatePolice));
    assert_eq!(
        widest(18),
        Some(ForceKind::StatePolice),
        "the thirteenth period with the act in it"
    );
    assert_eq!(widest(19), None, "a year with no act brings it back");
}

#[test]
fn the_city_alone_holds_the_fight_once_a_year_has_passed_since_a_wider_force() {
    let rows = [held(3, Some(ForceKind::Federal)), held(10, None)];
    let widest = |last| super::widest(rows.iter(), std::iter::empty(), last);
    assert_eq!(widest(15), Some(ForceKind::Federal));
    assert_eq!(widest(16), Some(ForceKind::CityPd));
}
