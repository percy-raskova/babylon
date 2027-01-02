use crate::level::{self, Level};

#[test]
fn a_question_is_decided_at_the_smallest_level_from_which_the_answer_holds() {
    for (answers, level) in [
        ([1, 1, 1, 1, 1, 1], Level::Household),
        ([0, 0, 1, 1, 1, 1], Level::County),
        ([0, 0, 0, 0, 1, 1], Level::Country),
        ([0, 0, 0, 0, 0, 1], Level::World),
    ] {
        assert_eq!(level::decided_from(&answers), level);
    }
}

#[test]
fn a_narrow_place_that_agrees_by_chance_does_not_decide() {
    assert_eq!(level::decided_from(&[1, 1, 1, 0, 1, 1]), Level::Country);
}

/// Every set of answers over three values: the place found and every wider one agree with the world, and the next
/// narrower one does not.
#[test]
fn the_level_is_the_smallest_with_everybodys_answer_all_the_way_up() {
    for code in 0..3_u32.pow(6) {
        let answers = [0, 1, 2, 3, 4, 5].map(|place| code / 3_u32.pow(place) % 3);
        let level = level::decided_from(&answers) as usize;
        assert!(answers[level..].iter().all(|answer| *answer == answers[5]));
        assert!(level == 0 || answers[level - 1] != answers[5]);
    }
}
