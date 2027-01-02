//! The duel: three rounds on three lanes, played from a sealed hand against the State's dice.
//!
//! A duel is a pure function of its setup and the movement's plays. The State's hand and every
//! State play are drawn from the period's dice key, so the same setup and plays replay the same
//! fight byte for byte, in the client's preview and in the tick alike.

use std::cmp::Ordering;
use std::fmt::{Display, Formatter, Result as FormatResult};

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use super::card::{
    EngagementCard, EngagementCardKind, EngagementLane, EngagementSide, EngagementStrength,
};
use crate::ForceKind;

/// The most cards a hand holds, the movement's sealed hand and the State's drawn hand alike.
///
/// Designed (Amendment AO): six cards. A short hand facilitates play (every card matters over
/// three rounds); it does not detract from realism at the catalog stage, where one firing group
/// acts (briefing 30, reading R8); deriving a hand size from cadre-hours would cost far more than
/// it returns while the mesh stage is unbuilt.
pub const ENGAGEMENT_HAND_MAX: usize = 6;

/// The most plays a sealed engagement carries for the movement: more than its hand and a pass a round.
pub const ENGAGEMENT_PLAY_MAX: usize = 24;

/// The most cards the State holds on top of the six it draws ([`super::deck::state_on_top`]): patrols for the cadre it
/// meets, investigators, the file's open cases, its one story, the county's turn against us, and informants.
pub const ENGAGEMENT_ON_TOP_MAX: usize = 2 + 2 + 4 + 1 + 1 + 4;

/// The most turns a duel takes: every card of both sides and a pass a side a round.
pub const ENGAGEMENT_TURN_MAX: usize = 2 * ENGAGEMENT_HAND_MAX + ENGAGEMENT_ON_TOP_MAX + 6;

/// The play byte that passes. Any other byte names a card of the movement's sealed hand by its
/// position.
pub const ENGAGEMENT_PASS: u8 = 0xfe;

/// The play byte that marks an unused slot of a fixed-size play record.
pub const ENGAGEMENT_UNUSED: u8 = 0xff;

/// The Street margin at which a win in Contact annihilates rather than routs.
///
/// Designed (Amendment AO): a margin of three weights, one heavy card more than the State fielded.
/// It facilitates play (annihilation needs real superiority, Mao's concentration of force); it does
/// not detract from realism (a rout leaves the State its materiel); a principled threshold would
/// need a force model the catalog stage does not have.
pub const ENGAGEMENT_DECISIVE_MARGIN: u32 = 3;

/// The rounds of a duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementRound {
    /// Eyes decides it. Its winner acts second in Contact.
    Approach,
    /// Street decides it. A decisive margin annihilates and captures.
    Contact,
    /// Street and Eyes together decide whether the movement gets away.
    Break,
}

impl EngagementRound {
    /// Every round, in order.
    pub const ALL: [Self; 3] = [Self::Approach, Self::Contact, Self::Break];

    /// The lanes whose totals decide the round.
    #[must_use]
    pub const fn deciding_lanes(self) -> &'static [EngagementLane] {
        match self {
            Self::Approach => &[EngagementLane::Eyes],
            Self::Contact => &[EngagementLane::Street],
            Self::Break => &[EngagementLane::Street, EngagementLane::Eyes],
        }
    }

    /// The round's player-facing name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Approach => "Approach",
            Self::Contact => "Contact",
            Self::Break => "Break",
        }
    }
}

/// One act a side takes on its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementAct {
    /// Wait: end the side's plays for the round. Always open.
    Pass,
    /// Play the card at this position of the side's hand.
    Play(u8),
}

/// One act and the weight the State's dice gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementActOdds {
    pub act: EngagementAct,
    /// The act's chance is `weight / total` of its draw.
    pub weight: u32,
}

/// The odds one State decision was drawn from and the act drawn (ADR329: every open act with its
/// recorded odds, waiting always among them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementDraw {
    /// The draw's position in the duel's stream of draws.
    pub slot: u32,
    pub odds: Vec<EngagementActOdds>,
    pub total: u32,
    pub drawn: EngagementAct,
}

/// One turn of the duel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementTurn {
    pub round: EngagementRound,
    pub side: EngagementSide,
    pub act: EngagementAct,
    /// The card played, for a play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<EngagementCard>,
    /// The State's dice, for a State turn the State chose (none for a forced pass).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw: Option<EngagementDraw>,
}

/// What a duel was set up from: the movement's sealed hand, the State's deck and the dice key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementSetup {
    /// The cards loaded out and sealed, in the order the player chose them.
    pub movement_hand: Vec<EngagementCard>,
    /// The officers the State draws its six cards from, in card-identity order.
    pub state_deck: Vec<EngagementCard>,
    /// The cards the State holds on top of the six it draws, in card-identity order: what it knows, and the patrols that
    /// answer the cadre in our hand (ADR504 R1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_on_top: Vec<EngagementCard>,
    /// The period's dice key (`organizer/engagement` stream of the campaign seed).
    pub key: [u8; 32],
}

/// How the movement fared in the Word lane over the whole duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementWord {
    /// The county read the action the movement's way.
    Won,
    /// Neither story carried.
    Even,
    /// The county read the action as the State told it.
    Lost,
}

/// The four outcomes, quantized so the invoice reads at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementOutcome {
    /// The movement held Contact and got away with every card.
    Clean,
    /// The movement won or drew Contact but lost cards in Break.
    Costly,
    /// The movement lost Contact.
    Blown,
    /// The movement passed in Approach: it refused battle.
    Aborted,
}

impl EngagementOutcome {
    /// The outcome's player-facing name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Costly => "Costly",
            Self::Blown => "Blown",
            Self::Aborted => "Aborted",
        }
    }
}

/// What became of a person the movement lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementFate {
    /// Taken: the member enters the carceral pipeline (ruling R3).
    Captured,
    /// Killed: the member is gone for good (ruling R3).
    Killed,
}

/// One card the movement lost in Break.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementLoss {
    pub card: EngagementCard,
    /// The fate drawn for a card that is a person; none for a card that is no one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fate: Option<EngagementFate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw: Option<EngagementFateDraw>,
}

/// The odds a loss's fate was drawn from.
///
/// Designed (Amendment AO): three in four are captured, one in four killed. It facilitates play (a
/// loss usually leaves a way back through the detention pipeline, so a blown fight is a setback,
/// not an ending); it does not detract from realism (arrest, not death, is the common end of an
/// urban engagement for the movement's side); a principled rate would need a casualty model the
/// game does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementFateDraw {
    pub slot: u32,
    pub captured_weight: u32,
    pub killed_weight: u32,
}

/// The fate odds: captured, killed.
pub const ENGAGEMENT_FATE_WEIGHTS: (u32, u32) = (3, 1);

/// The result of a finished duel: what posts back into the sim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementResult {
    pub outcome: EngagementOutcome,
    /// Whether the movement won Approach (held Eyes).
    pub approach_won: bool,
    /// Whether the movement's win in Contact annihilated.
    pub decisive: bool,
    /// Whether the movement got away in Break with every card.
    pub escaped: bool,
    pub word: EngagementWord,
    /// The cards the movement lost, in the order they were played.
    pub lost: Vec<EngagementLoss>,
    /// The State materiel a decisive win captured, as the movement's new cards.
    pub captured: Vec<EngagementCard>,
    /// The forces whose reserve the State committed, in force order: spent for the period.
    pub reserves_spent: Vec<ForceKind>,
    /// The readiness cards the movement played, which use the readiness they stand for.
    pub readiness_played: u32,
}

impl EngagementResult {
    /// Whether the organization came through the State's action: the State failed at Contact
    /// (the movement held or drew it) and the county did not read the action the State's way.
    /// This is what makes the movement's provision proven for the class orientation (the Life
    /// Raft's "tested by the State and survived"); the Word lane decides only whether a survival
    /// the street already showed is read as one, so words alone prove nothing (W5).
    #[must_use]
    pub fn came_through(&self) -> bool {
        matches!(
            self.outcome,
            EngagementOutcome::Clean | EngagementOutcome::Costly
        ) && self.word != EngagementWord::Lost
    }
}

/// Where a duel stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementStatus {
    /// The movement must act in this round. `open` names the hand positions it may play; it may
    /// always pass.
    AwaitingMovement {
        round: EngagementRound,
        open: Vec<u8>,
    },
    /// The duel is over.
    Finished(EngagementResult),
}

/// A duel replayed as far as its plays go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementProgress {
    /// The State's hand: the cards drawn from its deck by the dice, then those it holds on top. Face down to the movement until the
    /// movement holds Eyes.
    pub state_hand: Vec<EngagementCard>,
    pub turns: Vec<EngagementTurn>,
    /// The rounds already decided, with whether the movement won each (Break: got away).
    pub rounds: Vec<(EngagementRound, bool)>,
    pub status: EngagementStatus,
}

impl EngagementProgress {
    /// The finished result, if the duel is over.
    #[must_use]
    pub const fn result(&self) -> Option<&EngagementResult> {
        match &self.status {
            EngagementStatus::Finished(result) => Some(result),
            EngagementStatus::AwaitingMovement { .. } => None,
        }
    }

    /// Whether the movement beat the State's officers on the street: Contact is where the two meet by force.
    #[must_use]
    pub fn beat_the_officers(&self) -> bool {
        self.rounds
            .iter()
            .any(|(round, won)| *round == EngagementRound::Contact && *won)
    }

    /// The cards on the table, by side and lane, in the order they were played.
    pub fn table(
        &self,
        side: EngagementSide,
        lane: EngagementLane,
    ) -> impl Iterator<Item = &EngagementCard> {
        self.turns
            .iter()
            .filter(move |turn| turn.side == side)
            .filter_map(|turn| turn.card.as_ref())
            .filter(move |card| card.lane() == lane)
    }

    /// Whether the movement sees the State's hand: once it holds Eyes after Approach.
    #[must_use]
    pub fn state_hand_visible(&self) -> bool {
        self.rounds
            .iter()
            .any(|(round, won)| *round == EngagementRound::Approach && *won)
    }
}

/// Why a duel cannot be replayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementError {
    /// The sealed hand is empty or holds more than [`ENGAGEMENT_HAND_MAX`] cards.
    HandSize,
    /// A hand card belongs to the State, or a deck card to the movement.
    WrongSide,
    /// A play names a card the hand does not hold or has already played.
    IllegalPlay,
    /// More plays were given than the duel took.
    TrailingPlays,
    /// The engine was asked to play for the movement and plays were given too.
    AutoWithPlays,
    /// The duel ran past [`ENGAGEMENT_TURN_MAX`] turns.
    TooLong,
}

impl Display for EngagementError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        write!(formatter, "engagement: {self:?}")
    }
}

impl std::error::Error for EngagementError {}

/// The duel's dice: uniform draws keyed by the period's key and a slot, rejection-sampled so each
/// recorded fraction is exact.
struct Dice {
    key: [u8; 32],
    slot: u32,
}

impl Dice {
    fn word(&self, slot: u32, attempt: u32) -> u64 {
        let mut input = Vec::with_capacity(72);
        input.extend_from_slice(b"babylon.engagement-draw.v1\0");
        input.extend_from_slice(&self.key);
        input.extend_from_slice(&slot.to_be_bytes());
        input.extend_from_slice(&attempt.to_be_bytes());
        let digest = content_digest::sha256_of(&input);
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&digest[..8]);
        u64::from_be_bytes(bytes)
    }

    /// The next slot and a value uniform in `0..bound`.
    fn below(&mut self, bound: u32) -> (u32, u32) {
        let slot = self.slot;
        self.slot = self.slot.saturating_add(1);
        let bound64 = u64::from(bound.max(1));
        let limit = u64::MAX - (u64::MAX % bound64);
        let mut attempt = 0u32;
        loop {
            let word = self.word(slot, attempt);
            if word < limit {
                let value = u32::try_from(word % bound64).unwrap_or(0);
                return (slot, value);
            }
            attempt = attempt.saturating_add(1);
        }
    }
}

/// The slot of the dice that says whether City PD has a shift on duty for the fight: past any slot a duel reaches.
const SHIFT_SLOT: u32 = u32::MAX;

/// Where the dice of `key` put the shift City PD would send, in `0..bound`.
pub(super) fn shift_draw(key: [u8; 32], bound: u16) -> u16 {
    let mut dice = Dice {
        key,
        slot: SHIFT_SLOT,
    };
    u16::try_from(dice.below(u32::from(bound)).1).unwrap_or(0)
}

/// The duel in motion.
struct Duel<'a> {
    setup: &'a EngagementSetup,
    dice: Dice,
    state_hand: Vec<EngagementCard>,
    movement_used: Vec<bool>,
    state_used: Vec<bool>,
    turns: Vec<EngagementTurn>,
    rounds: Vec<(EngagementRound, bool)>,
}

impl Duel<'_> {
    fn total(&self, side: EngagementSide, lanes: &[EngagementLane]) -> u32 {
        self.turns
            .iter()
            .filter(|turn| turn.side == side)
            .filter_map(|turn| turn.card.as_ref())
            .filter(|card| lanes.contains(&card.lane()))
            .map(|card| card.strength.weight())
            .sum()
    }

    fn movement_open(&self) -> Vec<u8> {
        open_positions(&self.movement_used)
    }

    fn state_open(&self) -> Vec<u8> {
        open_positions(&self.state_used)
    }

    /// The State's turn: its dice among waiting and each card it holds.
    fn state_turn(&mut self, round: EngagementRound) -> EngagementAct {
        let open = self.state_open();
        let lanes = round.deciding_lanes();
        let behind =
            self.total(EngagementSide::State, lanes) <= self.total(EngagementSide::Movement, lanes);
        let mut odds = vec![EngagementActOdds {
            act: EngagementAct::Pass,
            weight: if behind { 1 } else { 4 },
        }];
        for position in open {
            let card = self.state_hand[usize::from(position)];
            let weight = if lanes.contains(&card.lane()) {
                if behind {
                    4
                } else {
                    1
                }
            } else if card.lane() == EngagementLane::Word {
                2
            } else {
                1
            };
            odds.push(EngagementActOdds {
                act: EngagementAct::Play(position),
                weight,
            });
        }
        let total: u32 = odds.iter().map(|row| row.weight).sum();
        let (slot, mut value) = self.dice.below(total);
        let mut drawn = EngagementAct::Pass;
        for row in &odds {
            if value < row.weight {
                drawn = row.act;
                break;
            }
            value -= row.weight;
        }
        let card = match drawn {
            EngagementAct::Play(position) => {
                self.state_used[usize::from(position)] = true;
                Some(self.state_hand[usize::from(position)])
            }
            EngagementAct::Pass => None,
        };
        self.turns.push(EngagementTurn {
            round,
            side: EngagementSide::State,
            act: drawn,
            card,
            draw: Some(EngagementDraw {
                slot,
                odds,
                total,
                drawn,
            }),
        });
        drawn
    }

    /// The engine's own play for the movement: what a handed-over fight plays.
    ///
    /// It plays the strongest card of the round's deciding lanes while the movement is not ahead
    /// in them (in Contact, not ahead by the decisive margin), then its strongest Word card while not ahead in Word, and otherwise waits. In
    /// Approach, with no Eyes card, it commits its weakest card rather than refuse battle.
    fn engine_choice(&self, round: EngagementRound) -> EngagementAct {
        let open = self.movement_open();
        let hand = &self.setup.movement_hand;
        let strongest = |lanes: &[EngagementLane]| {
            open.iter()
                .copied()
                .filter(|position| lanes.contains(&hand[usize::from(*position)].lane()))
                .max_by_key(|position| {
                    (
                        hand[usize::from(*position)].strength,
                        std::cmp::Reverse(*position),
                    )
                })
        };
        let lanes = round.deciding_lanes();
        let lead = i64::from(self.total(EngagementSide::Movement, lanes))
            - i64::from(self.total(EngagementSide::State, lanes));
        // In Contact the engine concentrates force until the margin annihilates.
        let enough = if round == EngagementRound::Contact {
            i64::from(ENGAGEMENT_DECISIVE_MARGIN)
        } else {
            1
        };
        if lead < enough {
            if let Some(position) = strongest(lanes) {
                return EngagementAct::Play(position);
            }
        }
        let word = [EngagementLane::Word];
        if self.total(EngagementSide::Movement, &word) <= self.total(EngagementSide::State, &word) {
            if let Some(position) = strongest(&word) {
                return EngagementAct::Play(position);
            }
        }
        let nothing_played = !self
            .turns
            .iter()
            .any(|turn| turn.side == EngagementSide::Movement);
        if round == EngagementRound::Approach && nothing_played {
            if let Some(position) = open
                .iter()
                .copied()
                .min_by_key(|position| (hand[usize::from(*position)].strength, *position))
            {
                return EngagementAct::Play(position);
            }
        }
        EngagementAct::Pass
    }
}

fn open_positions(used: &[bool]) -> Vec<u8> {
    used.iter()
        .enumerate()
        .filter(|(_, used)| !**used)
        .filter_map(|(position, _)| u8::try_from(position).ok())
        .collect()
}

/// The movement's next act: the engine's own, or the next play the player gave.
enum Next {
    Act(EngagementAct),
    Await,
}

/// Replay a duel from its setup and the movement's plays.
///
/// With `auto`, the engine plays the movement's sealed hand by its own rule (a fight handed to the
/// engine, decision 3 of the Contact design) and `plays` must be empty. Without it, each play is a
/// hand position or [`ENGAGEMENT_PASS`]; when the plays run out before the duel ends, the progress
/// awaits the movement's next act.
///
/// # Errors
///
/// Returns [`EngagementError`] for a malformed hand, an illegal play, plays past the end, or plays
/// given with `auto`.
#[allow(
    clippy::too_many_lines,
    reason = "the three rounds and their turn order read as one loop; splitting it would scatter the rules of a turn"
)]
pub fn replay_engagement(
    setup: &EngagementSetup,
    plays: &[u8],
    auto: bool,
) -> Result<EngagementProgress, EngagementError> {
    if setup.movement_hand.is_empty() || setup.movement_hand.len() > ENGAGEMENT_HAND_MAX {
        return Err(EngagementError::HandSize);
    }
    if setup
        .movement_hand
        .iter()
        .any(|card| card.side() != EngagementSide::Movement)
        || setup
            .state_deck
            .iter()
            .chain(&setup.state_on_top)
            .any(|card| card.side() != EngagementSide::State)
    {
        return Err(EngagementError::WrongSide);
    }
    if auto && !plays.is_empty() {
        return Err(EngagementError::AutoWithPlays);
    }
    let mut dice = Dice {
        key: setup.key,
        slot: 0,
    };
    // The State draws its hand from its deck without replacement.
    let mut deck: Vec<EngagementCard> = setup.state_deck.clone();
    let mut state_hand = Vec::with_capacity(ENGAGEMENT_HAND_MAX);
    while state_hand.len() < ENGAGEMENT_HAND_MAX && !deck.is_empty() {
        let bound = u32::try_from(deck.len()).unwrap_or(u32::MAX);
        let (_, index) = dice.below(bound);
        state_hand.push(deck.remove(usize::try_from(index).unwrap_or(0)));
    }
    state_hand.extend(setup.state_on_top.iter().copied());
    let mut duel = Duel {
        setup,
        dice,
        movement_used: vec![false; setup.movement_hand.len()],
        state_used: vec![false; state_hand.len()],
        state_hand,
        turns: Vec::new(),
        rounds: Vec::new(),
    };
    let mut plays = plays.iter().copied();
    let mut contact_margin: i64 = 0;
    let mut escaped = true;
    let mut aborted = false;
    'rounds: for round in EngagementRound::ALL {
        let movement_first = match round {
            EngagementRound::Approach => true,
            EngagementRound::Contact => !duel.rounds.iter().any(|(_, won)| *won),
            EngagementRound::Break => contact_margin <= 0,
        };
        let mut movement_passed = false;
        let mut state_passed = false;
        let mut movement_turn = movement_first;
        while !(movement_passed && state_passed) {
            if duel.turns.len() >= ENGAGEMENT_TURN_MAX {
                return Err(EngagementError::TooLong);
            }
            if movement_turn {
                if !movement_passed {
                    let open = duel.movement_open();
                    let next = if open.is_empty() {
                        Next::Act(EngagementAct::Pass)
                    } else if auto {
                        Next::Act(duel.engine_choice(round))
                    } else {
                        match plays.next() {
                            None => Next::Await,
                            Some(ENGAGEMENT_PASS) => Next::Act(EngagementAct::Pass),
                            Some(position) if open.contains(&position) => {
                                Next::Act(EngagementAct::Play(position))
                            }
                            Some(_) => return Err(EngagementError::IllegalPlay),
                        }
                    };
                    let act = match next {
                        Next::Await => {
                            return Ok(EngagementProgress {
                                state_hand: duel.state_hand,
                                turns: duel.turns,
                                rounds: duel.rounds,
                                status: EngagementStatus::AwaitingMovement { round, open },
                            });
                        }
                        Next::Act(act) => act,
                    };
                    let first_act = !duel
                        .turns
                        .iter()
                        .any(|turn| turn.side == EngagementSide::Movement);
                    let card = match act {
                        EngagementAct::Play(position) => {
                            duel.movement_used[usize::from(position)] = true;
                            Some(setup.movement_hand[usize::from(position)])
                        }
                        EngagementAct::Pass => None,
                    };
                    duel.turns.push(EngagementTurn {
                        round,
                        side: EngagementSide::Movement,
                        act,
                        card,
                        draw: None,
                    });
                    if act == EngagementAct::Pass {
                        movement_passed = true;
                        if round == EngagementRound::Approach && first_act {
                            aborted = true;
                            break 'rounds;
                        }
                    }
                }
            } else if !state_passed {
                if duel.state_open().is_empty() {
                    duel.turns.push(EngagementTurn {
                        round,
                        side: EngagementSide::State,
                        act: EngagementAct::Pass,
                        card: None,
                        draw: None,
                    });
                    state_passed = true;
                } else if duel.state_turn(round) == EngagementAct::Pass {
                    state_passed = true;
                }
            }
            movement_turn = !movement_turn;
        }
        let lanes = round.deciding_lanes();
        let movement = i64::from(duel.total(EngagementSide::Movement, lanes));
        let state = i64::from(duel.total(EngagementSide::State, lanes));
        let won = match round {
            EngagementRound::Approach | EngagementRound::Break => movement >= state,
            EngagementRound::Contact => {
                contact_margin = movement - state;
                movement > state
            }
        };
        if round == EngagementRound::Break {
            escaped = won;
        }
        duel.rounds.push((round, won));
    }
    if plays.next().is_some() {
        return Err(EngagementError::TrailingPlays);
    }
    let result = settle(&mut duel, aborted, contact_margin, escaped);
    Ok(EngagementProgress {
        state_hand: duel.state_hand,
        turns: duel.turns,
        rounds: duel.rounds,
        status: EngagementStatus::Finished(result),
    })
}

fn settle(duel: &mut Duel<'_>, aborted: bool, margin: i64, escaped: bool) -> EngagementResult {
    let word_lanes = [EngagementLane::Word];
    let word_lead = i64::from(duel.total(EngagementSide::Movement, &word_lanes))
        - i64::from(duel.total(EngagementSide::State, &word_lanes));
    let word = match word_lead.cmp(&0) {
        Ordering::Greater => EngagementWord::Won,
        Ordering::Equal => EngagementWord::Even,
        Ordering::Less => EngagementWord::Lost,
    };
    let approach_won = duel
        .rounds
        .iter()
        .any(|(round, won)| *round == EngagementRound::Approach && *won);
    let played = |side: EngagementSide| -> Vec<EngagementCard> {
        duel.turns
            .iter()
            .filter(|turn| turn.side == side)
            .filter_map(|turn| turn.card)
            .collect()
    };
    let movement_played = played(EngagementSide::Movement);
    let state_played = played(EngagementSide::State);
    let mut reserves_spent: Vec<ForceKind> = state_played
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Qrf)
        .filter_map(|card| card.force)
        .collect();
    reserves_spent.sort_unstable();
    reserves_spent.dedup();
    let readiness_played = u32::try_from(
        movement_played
            .iter()
            .filter(|card| card.kind == EngagementCardKind::Readiness)
            .count(),
    )
    .unwrap_or(u32::MAX);
    if aborted {
        return EngagementResult {
            outcome: EngagementOutcome::Aborted,
            approach_won: false,
            decisive: false,
            escaped: true,
            word: EngagementWord::Even,
            lost: Vec::new(),
            captured: Vec::new(),
            reserves_spent,
            readiness_played,
        };
    }
    let decisive = margin >= i64::from(ENGAGEMENT_DECISIVE_MARGIN);
    let captured = if decisive {
        state_played
            .iter()
            .filter(|card| {
                matches!(
                    card.kind,
                    EngagementCardKind::Patrol | EngagementCardKind::Qrf
                )
            })
            .map(|card| {
                EngagementCard::derive(
                    EngagementCardKind::Captured,
                    &card.id,
                    card.strength.weaker(),
                    0,
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let lost = if escaped {
        Vec::new()
    } else {
        losses(&mut duel.dice, movement_played)
    };
    let outcome = if margin < 0 {
        EngagementOutcome::Blown
    } else if escaped {
        EngagementOutcome::Clean
    } else {
        EngagementOutcome::Costly
    };
    EngagementResult {
        outcome,
        approach_won,
        decisive,
        escaped,
        word,
        lost,
        captured,
        reserves_spent,
        readiness_played,
    }
}

/// The strongest grade among cards, for a display that shows one word for a lane.
#[must_use]
pub fn strongest(cards: &[EngagementCard]) -> Option<EngagementStrength> {
    cards.iter().map(|card| card.strength).max()
}

/// The cards the movement left on the table when it failed to get away, each person with a fate
/// drawn by the dice.
fn losses(dice: &mut Dice, played: Vec<EngagementCard>) -> Vec<EngagementLoss> {
    played
        .into_iter()
        .map(|card| {
            // The organizer always slips away: a lost organizer card costs the organization the
            // card's play, never the organizer (City PD never detains the organizer).
            if card.member.is_none() || card.kind == EngagementCardKind::Organizer {
                return EngagementLoss {
                    card,
                    fate: None,
                    draw: None,
                };
            }
            let (captured_weight, killed_weight) = ENGAGEMENT_FATE_WEIGHTS;
            let (slot, value) = dice.below(captured_weight + killed_weight);
            let fate = if value < captured_weight {
                EngagementFate::Captured
            } else {
                EngagementFate::Killed
            };
            EngagementLoss {
                card,
                fate: Some(fate),
                draw: Some(EngagementFateDraw {
                    slot,
                    captured_weight,
                    killed_weight,
                }),
            }
        })
        .collect()
}
