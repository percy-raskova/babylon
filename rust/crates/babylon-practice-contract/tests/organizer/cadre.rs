//! How a member becomes cadre (ADR503, the Director's pick of 2026-12-25): a year of the organization's work beside
//! someone who already is one, with a strike or a street fight in it.

use std::collections::{BTreeMap, BTreeSet};

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    AgendaItemId, CadreTraining, Detention, EngagementCardKind, EngagementStateSide, MemberRole,
    OffTheJob, OrganizationDetentions, OrganizationMember, OrganizationMemberId,
    OrganizationOffTheJobFacts, OrganizationSliceFacts, OrganizationWorkplace, OrganizerChoice,
    OrganizerCommitment, OrganizerConfig, OrganizerEngagement, OrganizerError, OrganizerLearnerRow,
    OrganizerLearnerTurn, OrganizerMaterialSupport, OrganizerMeetingOrder, OrganizerPeriodJournal,
    OrganizerRefusal, OrganizerState, OrganizerStrikeCall, CADRE_TRAINING_TURNS,
    ENGAGEMENT_HAND_MAX, ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_PLAY_MAX, ENGAGEMENT_UNUSED,
};

use super::slices::{LARGE, PAY_A_HOUSEHOLD};
use super::{growth, organization, support};

/// The hours of one person of the crew on the rolls.
pub(super) const JOB_HOURS: u64 = 160;

/// A campaign played turn by turn from the close in which a crew of five and a crew of one joined.
pub(super) struct Game {
    pub(super) config: OrganizerConfig,
    pub(super) state: OrganizerState,
    pub(super) journal: OrganizerPeriodJournal,
    /// The hours each household of a crew has free a period, but for those in `busy`.
    free: u64,
    /// The members whose households have no hours to give.
    busy: BTreeSet<OrganizationMemberId>,
    /// The members a force holds, from the period to the one they are free in.
    pub(super) held: BTreeMap<OrganizationMemberId, (u64, u64)>,
    /// The members a street fight took, over the same periods.
    pub(super) taken: BTreeMap<OrganizationMemberId, (u64, u64)>,
    /// Money available to keep the organization's full-time cadre in a period, in roster order.
    pub(super) budget: i128,
    /// Whether the call the crews joined for still stands.
    raise_asked: bool,
    /// The members whose hours are withheld where the call stands.
    pub(super) walked_out: Vec<OrganizationMemberId>,
}

impl Game {
    pub(super) fn new() -> Self {
        let config = growth::config(1);
        let (five, journal) = growth::joined(&config);
        Self {
            config,
            state: five.state,
            journal,
            free: 8,
            busy: BTreeSet::new(),
            held: BTreeMap::new(),
            taken: BTreeMap::new(),
            budget: i128::MAX,
            raise_asked: true,
            walked_out: vec![],
        }
    }

    pub(super) fn members(&self) -> impl Iterator<Item = &OrganizationMember> {
        self.state
            .organization
            .as_ref()
            .expect("the book")
            .roster
            .members()
    }

    /// The crew of the large group.
    pub(super) fn crew(&self) -> OrganizationMemberId {
        self.members()
            .find(|member| {
                member.household == LARGE && member.slice.is_some_and(|slice| slice.apart.is_none())
            })
            .expect("the crew")
            .id
    }

    fn training(&self, id: OrganizationMemberId) -> Option<CadreTraining> {
        self.members()
            .find(|member| member.id == id)
            .and_then(|member| member.training)
    }

    pub(super) fn cadre(&self) -> Vec<OrganizationMemberId> {
        self.members()
            .filter(|member| member.role == MemberRole::Cadre)
            .map(|member| member.id)
            .collect()
    }

    /// The order that names `train` and struggles over the whole agenda where `struggles`.
    fn order(&self, train: Option<OrganizationMemberId>, struggles: bool) -> OrganizerMeetingOrder {
        let agenda = &self.state.organization.as_ref().expect("the book").agenda;
        OrganizerMeetingOrder {
            struggle: agenda
                .iter()
                .filter(|_| struggles)
                .map(|item| AgendaItemId::of(&item.key()))
                .collect(),
            train,
            ..OrganizerMeetingOrder::default()
        }
    }

    pub(super) fn admit(
        &self,
        order: OrganizerMeetingOrder,
    ) -> Result<OrganizerCommitment, OrganizerError> {
        self.admit_choice(OrganizerChoice::PauseStanding, order)
    }

    fn admit_choice(
        &self,
        choice: OrganizerChoice,
        order: OrganizerMeetingOrder,
    ) -> Result<OrganizerCommitment, OrganizerError> {
        let mut command = support::command(&self.config, &self.state, choice);
        command.meeting = order;
        practice_contract::admit_organizer(&self.config, &self.state, &command)
    }

    /// Play one period under `order` and return what it did for the learners.
    pub(super) fn play(&mut self, order: OrganizerMeetingOrder) -> Vec<OrganizerLearnerRow> {
        self.play_with(OrganizerChoice::PauseStanding, order)
    }

    pub(super) fn play_with(
        &mut self,
        choice: OrganizerChoice,
        order: OrganizerMeetingOrder,
    ) -> Vec<OrganizerLearnerRow> {
        let accepted = self
            .admit_choice(choice, order)
            .expect("the order is admitted");
        let mut cash = self.budget;
        let period = self.state.period + 1;
        let facts: Vec<OrganizationSliceFacts> = self
            .members()
            .filter_map(|member| {
                let households = member.slice?.households;
                let off = member.off_the_job.filter(|now| now.since() <= period);
                let fed =
                    matches!(off, Some(OffTheJob::FullTime { .. })) && cash >= PAY_A_HOUSEHOLD;
                let keep_micros = if fed { PAY_A_HOUSEHOLD } else { 0 };
                cash -= keep_micros;
                Some(OrganizationSliceFacts {
                    member: member.id,
                    pay_per_period_micros: if off.is_some() {
                        0
                    } else {
                        i128::from(households) * PAY_A_HOUSEHOLD
                    },
                    offered: None,
                    // A call worth staying for, so nobody leaves while it stands.
                    asked_rise_micros_per_hour: (self.raise_asked && off.is_none())
                        .then_some(5_000_000),
                    demand_step_micros_per_hour: None,
                    off_the_job: off.map(|_| OrganizationOffTheJobFacts {
                        hours: JOB_HOURS,
                        keep_micros,
                    }),
                    contact_free_hours: if self.busy.contains(&member.id) {
                        0
                    } else {
                        // A cadre who works for the organization full time has the job's hours free besides.
                        households * self.free + if fed { JOB_HOURS } else { 0 }
                    },
                })
            })
            .collect();
        let [held, taken] = [&self.held, &self.taken].map(|rows| -> Vec<Detention> {
            rows.iter()
                .filter(|(_, (from, until))| (*from..*until).contains(&period))
                .map(|(member, (from, until))| Detention {
                    participant_id: member.to_bytes(),
                    organization_id: organization::ORGANIZATION,
                    from_period: *from,
                    periods: until - from,
                    supported_at: None,
                    force: None,
                })
                .collect()
        });
        let resources = organization::resources(&self.config, period);
        let practice = practice_contract::resolve_organizer_period_with_time(
            &self.config,
            &self.state,
            &support::facts(period, 160),
            Some(&accepted),
            &resources,
            OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: 0,
            },
        )
        .expect("the practice of the period resolves");
        let resolved = practice_contract::resolve_organization_period(
            &self.config,
            &self.state,
            &self.journal,
            Some(&accepted),
            practice,
            &resources,
            &[],
            &OrganizationWorkplace {
                pools: &growth::POOLS,
                slices: &facts,
                strike_pay: &[],
                walked_out: &self.walked_out,
                care: &[],
            },
            &OrganizationDetentions {
                in_force: &held,
                taken_in_fights: &taken,
                ..OrganizationDetentions::none()
            },
            &[],
        )
        .expect("the organization's period resolves");
        self.journal
            .append(resolved.journal.clone())
            .expect("the period extends the journal");
        self.state = resolved.state;
        practice_contract::validate_organizer_journal(&self.config, &self.state, &self.journal)
            .expect("the state and its evidence validate together");
        let bytes = serde_json::to_vec(&self.state).expect("the state is written");
        assert_eq!(
            serde_json::from_slice::<OrganizerState>(&bytes).expect("and read"),
            self.state
        );
        resolved.journal.meeting.expect("met").learners
    }

    /// Restore the books from their canonical bytes. Period facts remain external inputs.
    pub(super) fn reopen(&self) -> Self {
        let config = practice_contract::decode_organizer_config(
            &practice_contract::encode_organizer_config(&self.config).expect("save config"),
        )
        .expect("open config");
        let state = practice_contract::decode_organizer_state(
            &practice_contract::encode_organizer_state(&self.state).expect("save state"),
        )
        .expect("open state");
        let journal = practice_contract::decode_organizer_journal(
            &config,
            &practice_contract::encode_organizer_journal(&config, &self.journal)
                .expect("save journal"),
        )
        .expect("open journal");
        practice_contract::validate_organizer_journal(&config, &state, &journal)
            .expect("the saved books agree");
        Self {
            config,
            state,
            journal,
            free: self.free,
            busy: self.busy.clone(),
            held: self.held.clone(),
            taken: self.taken.clone(),
            budget: self.budget,
            raise_asked: self.raise_asked,
            walked_out: self.walked_out.clone(),
        }
    }

    pub(super) fn quiet_turn(&mut self) -> Vec<OrganizerLearnerRow> {
        self.play(OrganizerMeetingOrder::default())
    }

    /// Name one household out of the crew and return who learns.
    pub(super) fn name_from_the_crew(&mut self) -> OrganizationMemberId {
        let crew = self.crew();
        let rows = self.play(self.order(Some(crew), false));
        rows.iter()
            .find(|row| row.came_out_of == Some(crew))
            .expect("one household came out of the crew")
            .member
    }

    /// Bring one household out of the crew through its year, with a fight in it, and return the new cadre.
    pub(super) fn bring_up_a_cadre(&mut self) -> OrganizationMemberId {
        let learner = self.name_from_the_crew();
        self.fight_with(learner);
        while !self.cadre().contains(&learner) {
            self.quiet_turn();
        }
        learner
    }

    /// Fight on the street with `member` alone in the hand, and post it.
    pub(super) fn fight_with(&mut self, member: OrganizationMemberId) {
        let deck = practice_contract::organizer_movement_deck(
            &self.config,
            &self.state,
            1,
            None,
            &BTreeSet::new(),
        );
        let position = deck
            .iter()
            .position(|card| card.member == Some(member))
            .expect("the member is dealt");
        let mut hand = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
        hand[0] = u8::try_from(position).expect("small");
        let nobody = EngagementStateSide {
            county: [0; 5],
            period: self.state.period,
            investigators: 0,
            cases: vec![],
            outside: vec![],
            paid_bps: 0,
            faction: None,
            patrols_away: 0,
            ultra_left: false,
            informants: vec![],
        };
        assert!(nobody.paid_bps < ENGAGEMENT_PAID_WHOLE_BPS);
        let record = practice_contract::fight_engagement(
            &OrganizerEngagement {
                site: 1,
                deck: practice_contract::engagement_deck_digest(&deck),
                hand,
                plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
                auto: true,
                seeks_faction: false,
            },
            &deck,
            &nobody,
            [7; 32],
            self.state.period,
        );
        assert!(record.result().is_some(), "{:?}", record.refusal);
        practice_contract::apply_engagement(&self.config, &mut self.state, &record)
            .expect("the fight posts");
    }
}

/// The whole road: named in one turn, a year of two hours a turn, a fight in it, and cadre as the thirteenth turn closes.
#[test]
fn a_year_of_work_with_a_fight_in_it_makes_one_household_of_a_crew_cadre() {
    let mut game = Game::new();
    let crew = game.crew();
    let named_in = game.state.period + 1;
    let learner = game.name_from_the_crew();
    let crew_now = game
        .members()
        .find(|member| member.id == crew)
        .expect("the crew stays");
    assert_eq!(
        crew_now.slice_households(),
        Some(4),
        "one household came out"
    );
    assert_eq!(crew_now.training, None);
    assert_eq!(
        game.training(learner),
        Some(CadreTraining {
            began: named_in,
            turns: 1,
            struggle: None
        }),
        "the turn it is named in is its first"
    );
    game.fight_with(learner);
    assert_eq!(
        game.training(learner).expect("learning").struggle,
        Some(named_in)
    );
    for turns in 2..CADRE_TRAINING_TURNS {
        let rows = game.quiet_turn();
        assert_eq!((rows[0].turns, rows[0].became_cadre), (turns, false));
        assert_eq!(rows[0].turn, OrganizerLearnerTurn::Worked);
        assert_eq!(game.cadre(), []);
    }
    let rows = game.quiet_turn();
    assert!(rows[0].became_cadre);
    assert_eq!(game.state.period, named_in + CADRE_TRAINING_TURNS - 1);
    assert_eq!(game.cadre(), vec![learner]);
    assert_eq!(game.training(learner), None);
    let deck = practice_contract::organizer_movement_deck(
        &game.config,
        &game.state,
        1,
        None,
        &BTreeSet::new(),
    );
    assert_eq!(
        deck.iter()
            .filter(|card| card.kind == EngagementCardKind::Cadre)
            .map(|card| card.member)
            .collect::<Vec<_>>(),
        vec![Some(learner)],
        "the new cadre can be brought to a fight"
    );
    // A cadre keeps giving the organization its hours, and brings up someone too.
    let meeting = game.journal.latest().expect("a period").meeting.as_ref();
    assert!(meeting
        .expect("met")
        .assigned_work
        .iter()
        .any(|row| row.member == learner && row.delivered_hours == organization::ASSIGNED_HOURS));
    let first = game.name_from_the_crew();
    let second = game.name_from_the_crew();
    assert_ne!(first, second);
}

/// When the raise a crew joined for is asked no more, the crew weighs its dues and leaves, and so does somebody still
/// learning. A cadre stays, and keeps giving the organization its hours (ADR503 R7, the Director's pick of 2026-12-25).
#[test]
fn a_cadre_stays_when_the_raise_their_crew_joined_for_lapses() {
    let mut game = Game::new();
    let crew = game.crew();
    let cadre = game.name_from_the_crew();
    game.fight_with(cadre);
    for _ in 1..CADRE_TRAINING_TURNS {
        game.quiet_turn();
    }
    assert_eq!(game.cadre(), vec![cadre]);
    let learner = game.name_from_the_crew();
    game.raise_asked = false;
    game.quiet_turn();
    let on_the_roster: Vec<OrganizationMemberId> = game.members().map(|member| member.id).collect();
    assert!(!on_the_roster.contains(&crew), "the crew weighs its dues");
    assert!(
        !on_the_roster.contains(&learner),
        "so does one who is learning"
    );
    assert_eq!(game.cadre(), vec![cadre], "the cadre stays");
    for _ in 0..=CADRE_TRAINING_TURNS {
        game.quiet_turn();
    }
    assert_eq!(game.cadre(), vec![cadre], "and stays after a year of it");
    let meeting = game.journal.latest().expect("a period").meeting.as_ref();
    assert!(meeting
        .expect("met")
        .assigned_work
        .iter()
        .any(|row| row.member == cadre && row.delivered_hours == organization::ASSIGNED_HOURS));
}

/// Work alone makes nobody cadre: the year waits for a strike or a fight, and the first one completes it at once.
#[test]
fn a_year_without_a_strike_or_a_fight_makes_nobody_cadre_until_one_comes() {
    let mut game = Game::new();
    let learner = game.name_from_the_crew();
    for _ in 1..CADRE_TRAINING_TURNS + 3 {
        game.quiet_turn();
    }
    let training = game.training(learner).expect("still learning");
    assert_eq!((training.turns_left(), training.struggle), (0, None));
    assert_eq!(game.cadre(), []);
    game.fight_with(learner);
    assert_eq!(game.cadre(), vec![learner]);
}

/// A fight the learner was not in, or one before it was named, is not its own.
#[test]
fn only_a_fight_the_learner_is_in_counts() {
    let mut game = Game::new();
    let crew = game.crew();
    game.fight_with(crew);
    let learner = game.name_from_the_crew();
    assert_eq!(game.training(learner).expect("learning").struggle, None);
    game.fight_with(crew);
    assert_eq!(game.training(learner).expect("learning").struggle, None);
}

/// Every turn a strike stands at the learner's workplace it is in it; one at the organization's own
/// workplace is not.
#[test]
fn a_strike_at_the_learners_workplace_counts_and_one_elsewhere_does_not() {
    for (workplace, counts) in [(Some(growth::THERE), true), (None, false)] {
        let mut game = Game::new();
        let learner = game.name_from_the_crew();
        game.state.strike_call = Some(OrganizerStrikeCall {
            called_period: game.state.period,
            asked_steps: 1,
            workplace,
            line: None,
        });
        game.quiet_turn();
        let struggle = game.training(learner).expect("learning").struggle;
        assert_eq!(struggle.is_some(), counts, "{workplace:?}");
    }
}

/// A turn whose hours were not there comes to the next meeting: struggled over it counts, let slide it does not.
#[test]
fn a_skipped_turn_counts_only_when_the_meeting_struggles_over_it() {
    for struggles in [true, false] {
        let mut game = Game::new();
        let learner = game.name_from_the_crew();
        game.busy.insert(learner);
        let rows = game.quiet_turn();
        assert_eq!(rows[0].turn, OrganizerLearnerTurn::Skipped);
        assert_eq!(rows[0].turns, 1);
        game.busy.clear();
        let rows = game.play(game.order(None, struggles));
        assert_eq!(rows[0].turn, OrganizerLearnerTurn::Worked);
        assert_eq!(rows[0].struggled, struggles);
        assert_eq!(rows[0].turns, 2 + u64::from(struggles));
    }
}

/// One place beside the organizer: a second name is refused while it is taken, and so is anyone who cannot learn.
#[test]
fn each_teacher_brings_up_one_member_at_a_time() {
    let mut game = Game::new();
    let organizer = game
        .members()
        .find(|member| member.role == MemberRole::Organizer)
        .expect("the organizer")
        .id;
    let refused = |game: &Game, member| {
        assert_eq!(
            game.admit(game.order(Some(member), false)),
            Err(practice_contract::OrganizerError::Refused(
                OrganizerRefusal::InvalidCommand
            ))
        );
    };
    refused(&game, organizer);
    refused(&game, OrganizationMemberId::from_bytes([9; 32]));
    let notice = |game: &Game| {
        practice_contract::organizer_view(
            &game.config,
            &game.state,
            &game.journal,
            organization::ORGANIZATION,
        )
        .expect("the view")
        .meeting
        .expect("a notice")
    };
    assert_eq!(notice(&game).can_learn.len(), 2);
    let learner = game.name_from_the_crew();
    let shown = notice(&game);
    assert!(shown.can_learn.is_empty(), "the one place is taken");
    assert_eq!(shown.learners.len(), 1);
    assert_eq!(shown.learners[0].member, learner);
    assert_eq!(shown.learners[0].turns_left(), CADRE_TRAINING_TURNS - 1);
    refused(&game, learner);
    let crew = game.crew();
    refused(&game, crew);
}

/// Whoever is in jail gives no hours, so the year waits and goes on from where it stood.
#[test]
fn a_held_learners_year_waits() {
    let mut game = Game::new();
    let learner = game.name_from_the_crew();
    let from = game.state.period + 1;
    game.held.insert(learner, (from, from + 2));
    for _ in 0..2 {
        let rows = game.quiet_turn();
        assert_eq!(
            (rows[0].turn, rows[0].turns),
            (OrganizerLearnerTurn::Held, 1)
        );
    }
    let rows = game.quiet_turn();
    assert_eq!(
        (rows[0].turn, rows[0].turns),
        (OrganizerLearnerTurn::Worked, 2)
    );
}

/// Someone a street fight took is held like anyone else: they give no hours, so the year waits, and a cadre taken there
/// teaches nobody. No meeting answers for them, since no force decided it.
#[test]
fn whoever_a_fight_took_neither_works_nor_teaches_until_they_are_free() {
    let mut game = Game::new();
    let cadre = game.name_from_the_crew();
    game.fight_with(cadre);
    for _ in 1..CADRE_TRAINING_TURNS {
        game.quiet_turn();
    }
    let first = game.name_from_the_crew();
    let second = game.name_from_the_crew();
    let from = game.state.period + 1;
    game.taken.insert(cadre, (from, from + 1));
    game.taken.insert(first, (from, from + 2));
    let turns = |rows: Vec<OrganizerLearnerRow>| {
        [first, second].map(|member| {
            rows.iter()
                .find(|row| row.member == member)
                .expect("a row")
                .turn
        })
    };
    assert_eq!(
        turns(game.quiet_turn()),
        [OrganizerLearnerTurn::Held, OrganizerLearnerTurn::Worked]
    );
    assert_eq!(
        turns(game.quiet_turn()),
        [OrganizerLearnerTurn::Held, OrganizerLearnerTurn::Worked]
    );
    assert_eq!(
        turns(game.quiet_turn()),
        [OrganizerLearnerTurn::Worked, OrganizerLearnerTurn::Worked]
    );
    let book = game.state.organization.as_ref().expect("an organization");
    assert!(
        book.detentions.is_empty(),
        "nothing for the meeting to answer"
    );
}

/// A cadre in jail teaches nobody: the longest learning keeps the organizer, and the other's year waits.
#[test]
fn a_held_teacher_leaves_the_newest_learner_waiting() {
    let mut game = Game::new();
    let cadre = game.name_from_the_crew();
    game.fight_with(cadre);
    for _ in 1..CADRE_TRAINING_TURNS {
        game.quiet_turn();
    }
    assert_eq!(game.cadre(), vec![cadre]);
    let first = game.name_from_the_crew();
    let second = game.name_from_the_crew();
    let from = game.state.period + 1;
    game.held.insert(cadre, (from, from + 1));
    let turn_of = |rows: &[OrganizerLearnerRow], member| {
        rows.iter()
            .find(|row| row.member == member)
            .expect("a row")
            .turn
    };
    let rows = game.quiet_turn();
    assert_eq!(turn_of(&rows, first), OrganizerLearnerTurn::Worked);
    assert_eq!(turn_of(&rows, second), OrganizerLearnerTurn::NoTeacher);
    let rows = game.quiet_turn();
    assert_eq!(turn_of(&rows, second), OrganizerLearnerTurn::Worked);
}

/// The learner's two hours go to the organization's work and nowhere else: it makes no contacts, and its crew makes
/// one household's fewer.
#[test]
fn a_learner_gives_its_hours_once() {
    let mut game = Game::new();
    let learner = game.name_from_the_crew();
    game.quiet_turn();
    let meeting = game
        .journal
        .latest()
        .expect("a period")
        .meeting
        .clone()
        .expect("met");
    let given: BTreeMap<_, _> = meeting
        .member_contacts
        .iter()
        .flat_map(|row| &row.hours)
        .map(|row| (row.member, row.hours))
        .collect();
    assert!(!given.contains_key(&learner));
    // Five households are left to give an hour each, and two whole contacts take four of them.
    assert_eq!(given.values().sum::<u64>(), 4);
    let worked: Vec<_> = meeting
        .assigned_work
        .iter()
        .map(|row| (row.member, row.delivered_hours))
        .collect();
    assert_eq!(worked, vec![(learner, organization::ASSIGNED_HOURS)]);
}

/// An order that names nobody is written as it was before anyone could learn.
#[test]
fn an_order_that_names_nobody_keeps_its_bytes() {
    let order = serde_json::to_string(&OrganizerMeetingOrder::default()).expect("written");
    assert_eq!(order, r#"{"struggle":[]}"#);
}
