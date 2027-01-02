//! The odds of coming through a fight (ADR504): played out with the game's own rule, at every step of the police file
//! and for nobody up to four cadre beside the organizer.
//!
//! Each figure is the best of the hands a player could load, each fought `FIGHTS` times by the engine on both sides.
//! The seeds are fixed, so the figures never move unless the rule does.

use std::thread;

use babylon_practice_contract::{
    EngagementCard, EngagementCardKind, EngagementFileCase, EngagementInformant, EngagementSetup,
    EngagementStateSide, EngagementStrength, ForceKind, OrganizationMemberId,
    ENGAGEMENT_PAID_WHOLE_BPS,
};

/// The fights each hand is played in. At this count a figure is good to about 2 points.
const FIGHTS: u32 = 1_500;

/// How far a figure may move the wrong way before it counts, in tenths of a point: two standard errors of the difference
/// between two figures of [`FIGHTS`] fights at even odds, and what choosing the best hand of many adds.
const NOISE: i64 = 40;

const COUNTY: [u8; 5] = *b"26163";
const PERIOD: u64 = 20;

/// The police file and pay of one situation.
#[derive(Clone, Copy, Debug)]
struct File {
    /// Fights and called strikes of ours documented within the year, `closed` of them on closed cases.
    acts: u8,
    closed: u8,
    /// Talks at work and agitation documented within the year. Each visit that finds one closes the case it was on, so
    /// all but the last are closed, and so is the opening notice.
    talks: u8,
    informants: bool,
    paid_bps: u16,
}

impl File {
    const fn of(acts: u8) -> Self {
        Self {
            acts,
            closed: 0,
            talks: 0,
            informants: false,
            paid_bps: ENGAGEMENT_PAID_WHOLE_BPS,
        }
    }

    /// The State's side: the opening notice every campaign starts with, and the acts.
    fn side(self) -> EngagementStateSide {
        let case = |id: u8, observed_receipt, brings_officers, open| EngagementFileCase {
            case_id: [id; 32],
            observed_receipt,
            brings_officers,
            open,
            observed_period: PERIOD - 1,
        };
        let mut cases = vec![case(90, false, false, self.talks == 0)];
        cases.extend((0..self.acts).map(|act| case(act + 1, true, true, act >= self.closed)));
        cases.extend(
            (0..self.talks).map(|talk| case(talk + 30, true, false, talk + 1 == self.talks)),
        );
        EngagementStateSide {
            county: COUNTY,
            period: PERIOD,
            investigators: 1,
            cases,
            outside: babylon_practice_contract::outside_forces(
                &[(ForceKind::StatePolice, 3_856), (ForceKind::Federal, 900)],
                usize::from(self.acts),
                |_| 0,
            ),
            paid_bps: self.paid_bps,
            faction: None,
            patrols_away: 0,
            ultra_left: false,
            informants: (0..if self.informants { 4 } else { 0 })
                .map(|pool| EngagementInformant {
                    household: [100 + pool; 32],
                    persons: 40,
                    of: 100,
                    county: COUNTY,
                })
                .collect(),
        }
    }
}

fn person(
    kind: EngagementCardKind,
    strength: EngagementStrength,
    tag: u8,
    people: u64,
) -> EngagementCard {
    let mut card = EngagementCard::derive(kind, &[tag], strength, people);
    card.member = Some(OrganizationMemberId::from_bytes([tag; 32]));
    card
}

/// The hand of the organizer, `cadre` cadre, `eyes` cards that see and `word` cards that speak. An `established`
/// organization sees through crews of forty; a new one has only what it investigated.
fn hand(cadre: u8, eyes: u8, word: u8, established: bool) -> Vec<EngagementCard> {
    use EngagementCardKind as Kind;
    use EngagementStrength::{Heavy, Solid};
    let mut hand = vec![person(Kind::Organizer, Solid, 1, 1)];
    hand.extend((0..cadre).map(|tag| person(Kind::Cadre, Heavy, 10 + tag, 1)));
    hand.extend((0..eyes).map(|tag| {
        if established {
            person(Kind::Workplace, Heavy, 30 + tag, 40)
        } else {
            EngagementCard::derive(Kind::Investigation, &[30 + tag], Solid, 0)
        }
    }));
    hand.extend(
        (0..word).map(|tag| EngagementCard::derive(Kind::Readiness, &[50 + tag], Solid, 0)),
    );
    hand
}

/// How often `movement_hand` comes through against `side`, in tenths of a percent.
fn odds(movement_hand: &[EngagementCard], side: &EngagementStateSide, cadre: u8) -> i64 {
    let through = (0..FIGHTS)
        .filter(|fight| {
            let mut key = [0; 32];
            key[..4].copy_from_slice(&fight.to_be_bytes());
            let side = side.answering(key);
            babylon_practice_contract::replay_engagement(
                &EngagementSetup {
                    movement_hand: movement_hand.to_vec(),
                    state_deck: babylon_practice_contract::state_deck(&side),
                    state_on_top: babylon_practice_contract::state_on_top(&side, u64::from(cadre)),
                    key,
                },
                &[],
                true,
            )
            .expect("a fight the engine plays finishes")
            .result()
            .expect("finished")
            .came_through()
        })
        .count();
    i64::try_from(through).expect("small") * 1_000 / i64::from(FIGHTS)
}

/// The best odds with `cadre` cadre against `file`, in tenths of a percent.
fn best(cadre: u8, file: File, established: bool) -> i64 {
    let side = file.side();
    let room = 5 - cadre;
    let most = if established { room } else { room.min(2) };
    (0..=most)
        .flat_map(|eyes| (0..=most.min(room - eyes)).map(move |word| (eyes, word)))
        .map(|(eyes, word)| odds(&hand(cadre, eyes, word, established), &side, cadre))
        .max()
        .expect("a hand of the organizer alone")
}

/// [`best`] for nobody up to four cadre, side by side.
fn row(file: File, established: bool) -> [i64; 5] {
    thread::scope(|scope| {
        [0, 1, 2, 3, 4]
            .map(|cadre| scope.spawn(move || best(cadre, file, established)))
            .map(|figure| figure.join().expect("the odds"))
    })
}

/// The table the Director was shown, with the odds each file and number of cadre were put at (17, 65 and 26 in 100 among
/// them): the built rule gives the same.
#[test]
fn the_odds_are_those_the_rule_was_chosen_on() {
    let shown = [
        [166, 335, 650, 913, 913],
        [82, 262, 423, 643, 851],
        [46, 171, 316, 478, 615],
        [32, 128, 256, 392, 507],
    ];
    for (acts, shown) in (0..).zip(shown) {
        let played = row(File::of(acts), true);
        for (cadre, (played, shown)) in played.iter().zip(shown).enumerate() {
            assert!(
                (played - shown).abs() <= NOISE,
                "{acts} acts on file, {cadre} cadre: {played} against {shown}, in tenths of a percent"
            );
        }
    }
}

/// A year of talks and agitation tells the police who the movement is and brings nobody from outside; a fight or a
/// strike on top of it does. These are the figures the Director was shown (15 in 100 alone and 63 with two cadre).
#[test]
fn a_year_of_organizing_leaves_a_fight_winnable() {
    let shown = [
        [150, 310, 630, 870],
        [90, 230, 380, 580],
        [40, 180, 290, 450],
    ];
    for (acts, shown) in (0..).zip(shown) {
        let played = row(
            File {
                talks: 13,
                ..File::of(acts)
            },
            true,
        );
        println!("{acts} fights: {played:?}");
        for (played, shown) in played.iter().zip(shown) {
            assert!(
                (played - shown).abs() <= NOISE,
                "{acts} fights: {played} against {shown}, in tenths of a percent"
            );
        }
    }
}

/// A thicker file never helps the movement: not one more fight, not a year of talks, not informants.
#[test]
fn a_thicker_file_never_raises_the_odds() {
    for (informants, talks) in [(false, 0), (true, 0), (false, 13)] {
        let files: Vec<File> = (0..=4)
            .map(|acts| File {
                talks,
                informants,
                ..File::of(acts)
            })
            .collect();
        let rows: Vec<[i64; 5]> = files.iter().map(|file| row(*file, true)).collect();
        for pair in rows.windows(2) {
            for (thin, thick) in pair[0].iter().zip(pair[1]) {
                assert!(thick - thin <= NOISE, "{rows:?}");
            }
        }
    }
}

/// Bringing one more of the first three cadre never lowers the odds, whatever the file.
#[test]
fn one_more_of_the_first_three_cadre_never_lowers_the_odds() {
    let mut files: Vec<File> = (0..=4).map(File::of).collect();
    files.extend((1..=4).map(|acts| File {
        closed: acts,
        ..File::of(acts)
    }));
    files.extend([1, 3].map(|acts| File {
        informants: true,
        ..File::of(acts)
    }));
    for file in files {
        let figures = row(file, true);
        for pair in figures[..4].windows(2) {
            assert!(pair[0] - pair[1] <= NOISE, "{file:?}: {figures:?}");
        }
    }
}

/// A county that pays its police for a part of their hours makes every fight easier in even steps, and none a sure one:
/// each figure lies as far between police paid whole and police paid nothing as the hours they are not paid. One more of
/// the first three cadre never costs the movement then.
#[test]
fn police_paid_in_part_make_a_fight_easier_in_even_steps_and_never_sure() {
    for acts in [0, 1, 3] {
        let paid = |paid_bps| {
            row(
                File {
                    paid_bps,
                    ..File::of(acts)
                },
                true,
            )
        };
        let (whole, nothing) = (paid(ENGAGEMENT_PAID_WHOLE_BPS), paid(0));
        println!("{acts} acts: whole {whole:?}, nothing {nothing:?}");
        for paid_bps in [7_500, 5_000, 3_334] {
            let figures = paid(paid_bps);
            println!("{acts} acts, {paid_bps}: {figures:?}");
            for ((figure, whole), nothing) in figures.iter().zip(whole).zip(nothing) {
                let unpaid = i64::from(ENGAGEMENT_PAID_WHOLE_BPS - paid_bps);
                let even =
                    whole + (nothing - whole) * unpaid / i64::from(ENGAGEMENT_PAID_WHOLE_BPS);
                assert!(
                    (figure - even).abs() <= NOISE,
                    "{acts} acts, {paid_bps}: {figures:?}, {even} for {figure}"
                );
                assert!(*figure < 980, "{acts} acts, {paid_bps}: {figures:?}");
            }
            for pair in figures[..4].windows(2) {
                assert!(
                    pair[0] - pair[1] <= NOISE,
                    "{acts} acts, {paid_bps}: {figures:?}"
                );
            }
        }
    }
}

/// A new player's first fight stays winnable: alone about one time in five, with a first cadre about one in three.
#[test]
fn a_first_fight_is_winnable() {
    let [alone, one_cadre, ..] = row(File::of(0), false);
    assert!(alone >= 150, "alone: {alone}");
    assert!(one_cadre >= 280, "with one cadre: {one_cadre}");
}
