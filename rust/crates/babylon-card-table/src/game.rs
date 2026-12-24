//! One game: the hand, the turn, and what happens when a turn ends.

use crate::board::{
    Board, Facing, Group, Stand, TieId, TieKind, MEMBER_CAP, PAY_CAP, PROGRAM_CAP, RECRUIT_CAP,
};
use crate::cards::{CardId, Cost, Lost, Target};
use crate::dice::{Dice, Stream};
use crate::origins::{self, Origin};
use crate::other_side::{CalledOff, FashStep, Plan, StateStep};
use crate::situations::{Sit, Situation, Subject};

/// The numbers to argue with. Every one is made up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a rule that a bot can play without, and no two make a state"
)]
pub struct Numbers {
    /// Organizer hours of a turn at the start, and the most a turn can have.
    pub hours: u8,
    /// See [`Self::hours`].
    pub max_hours: u8,
    /// Dollars at the start, and the most the box holds.
    pub money: u8,
    /// See [`Self::money`].
    pub max_money: u8,
    /// Cards drawn at the start of a turn, in a drawn game.
    pub hand: usize,
    /// Turns a played card rests, in a loaded game.
    pub rest: u8,
    /// The first turn the crisis can break.
    pub break_from: u8,
    /// The first turn that cuts the pay of two groups.
    pub two_falls_from: u8,
    /// The first turn the fascists take two steps.
    pub second_step_from: u8,
    /// Recruits the fascists sign up where the pay was cut.
    pub fallen_recruit: u8,
    /// Recruits that hold a hall; 0 for never.
    pub hall: u8,
    /// Recruits that leave when they are run out, and the odds of it with nobody there.
    pub run_out: u8,
    /// See [`Self::run_out`].
    pub run_odds: u8,
    /// Whether running them out is proof.
    pub run_proof: bool,
    /// Whether a lost fight of yours sends your very last member home, and doesn't end the game.
    pub last_goes_home: bool,
    /// Whether study needs something shown first.
    pub study_needs_proof: bool,
    /// Turns a group faces a way with nobody to hold it.
    pub alone: u8,
    /// Groups that must hold each other for the State to see it.
    pub seen_web: usize,
    /// Pages of the file that go cold after a raid: the State has used them.
    pub raid_cools: u8,
    /// Cold pages the State gets back to each turn.
    pub thaw: u8,
    /// What a raise costs a boss over the pay it starts from.
    pub raise_costs: u8,
    /// Groups holding each other that make the crisis break our way.
    pub web_to_win: usize,
    /// Groups with the fascists that we can still win beside.
    pub them_max: usize,
    /// Groups with the fascists that make it break theirs.
    pub them_win: usize,
    /// Whether a game has one of the five starts.
    pub origins: bool,
}

impl Default for Numbers {
    fn default() -> Self {
        Self {
            hours: 4,
            max_hours: 7,
            money: 3,
            max_money: 9,
            hand: 6,
            rest: 4,
            break_from: 7,
            two_falls_from: 5,
            second_step_from: 4,
            fallen_recruit: 2,
            hall: 3,
            run_out: 3,
            run_odds: 65,
            run_proof: true,
            last_goes_home: true,
            study_needs_proof: true,
            alone: 2,
            seen_web: 4,
            raid_cools: 2,
            thaw: 1,
            raise_costs: 2,
            web_to_win: 4,
            them_max: 1,
            them_win: 3,
            origins: true,
        }
    }
}

/// How cards come to the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hand {
    /// A fresh hand is drawn each turn.
    #[default]
    Drawn,
    /// Every card is in hand, and a played one rests.
    Loaded,
}

/// What a game opens with.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    /// How cards come to the hand.
    pub hand: Hand,
    /// The start; dealt where it is `None`.
    pub origin: Option<Origin>,
    /// Cards on top of the start's own.
    pub extra: Vec<CardId>,
    /// The numbers.
    pub numbers: Numbers,
}

/// One card of a deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    /// Its number in this game.
    pub number: u16,
    /// What it is.
    pub id: CardId,
}

/// Who moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    /// We did.
    Us,
    /// The order did.
    Order,
    /// The fascists did.
    Fash,
    /// Nobody: a turn began, the crisis broke, or the game ended.
    Turn,
}

/// What kind of thing happened, for the picture and the sound of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// A turn began.
    Turn,
    /// A member joined.
    Member,
    /// A program opened.
    Program,
    /// A bail fund waits.
    Bail,
    /// A group turned to face somebody.
    Turned,
    /// Recruits left the fascists.
    Peel,
    /// A tie changed.
    Tie,
    /// A fight was won.
    Won,
    /// A member was lost.
    Loss,
    /// A fight was lost, and nobody left.
    Held,
    /// Groups met in an assembly.
    Assembly,
    /// We know a group now.
    Known,
    /// A step was called off.
    CalledOff,
    /// The State's file on us changed.
    File,
    /// Money came in.
    Money,
    /// Hours came in.
    Hours,
    /// Pay changed.
    Pay,
    /// A pay cut landed.
    Fell,
    /// A tie or an assembly was cut.
    Cut,
    /// A raid, a beating or a fire.
    Raid,
    /// The fascists signed somebody up.
    Recruit,
    /// The other side had its way with the situation.
    Passed,
    /// We answered the situation.
    Answer,
    /// Groups face the order again.
    SwungBack,
    /// The crisis broke.
    Broke,
    /// The game ended.
    Over,
}

/// Whose card is speaking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The rules of the turn.
    Rules,
    /// A card of ours.
    Ours(CardId),
    /// Legwork.
    Legwork,
    /// The situation.
    Situation(Sit),
    /// The State's step.
    State(StateStep),
    /// The fascists' step.
    Fash(FashStep),
}

/// One thing that happened, and the board as it stood then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// The turn.
    pub turn: u8,
    /// Whose card did it.
    pub source: Source,
    /// Who moved.
    pub mover: Mover,
    /// What kind of thing it was.
    pub kind: EventKind,
    /// The groups it touched.
    pub groups: Vec<Group>,
    /// The tie it touched.
    pub tie: Option<TieId>,
    /// What happened, in words.
    pub words: String,
    /// The board after it.
    pub board: Board,
}

/// How the crisis broke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum End {
    /// It breaks our way.
    Ours,
    /// We hold ground, and no more.
    Ground,
    /// The order patches itself up.
    Patched,
    /// It breaks the fascists' way.
    Theirs,
    /// We have nobody left.
    Broken,
}

impl End {
    /// Every end, best first.
    pub const ALL: [Self; 5] = [
        Self::Ours,
        Self::Ground,
        Self::Patched,
        Self::Theirs,
        Self::Broken,
    ];

    /// Its short name in a record of a game.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Ours => "ours",
            Self::Ground => "ground",
            Self::Patched => "patched",
            Self::Theirs => "theirs",
            Self::Broken => "broken",
        }
    }
}

/// The end of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending {
    /// How it broke.
    pub end: End,
    /// The turn.
    pub turn: u8,
    /// The groups that hold each other with us.
    pub web: Vec<Group>,
}

/// One choice of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Play the card of this number at a target.
    Play(u16, Target),
    /// Put a card down as legwork: a member where we have one.
    Legwork(u16, Group),
    /// Answer the situation.
    Answer,
    /// End the turn.
    End,
    /// Take one of the cards offered, or none.
    Take(Option<CardId>),
}

/// How a played card fell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Played {
    /// Whether it came good.
    pub won: bool,
    /// The roll and the odds it had to stay within; `None` for a sure thing.
    pub roll: Option<(u8, u8)>,
}

/// One game.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each records one thing that happened, and no two make a state"
)]
pub struct Game {
    /// The numbers it runs on.
    pub numbers: Numbers,
    /// How cards come to the hand.
    pub mode: Hand,
    /// How we started.
    pub origin: Option<Origin>,
    /// The turn, from 1.
    pub turn: u8,
    /// The board.
    pub board: Board,
    /// Organizer hours left this turn.
    pub hours: u8,
    /// Organizer hours of a full turn.
    pub base: u8,
    /// Dollars.
    pub money: u8,
    /// The State's file on us, in pages. It never shrinks (the Director's ruling of 17 December
    /// 2026).
    pub exposure: u8,
    /// Pages of it that have gone cold: the State has them, and isn't working from them now.
    pub cold: u8,
    /// The cards in hand.
    pub hand: Vec<Card>,
    /// The cards still to be drawn.
    pub deck: Vec<Card>,
    /// The cards played or thrown away, in a drawn game.
    pub gone: Vec<Card>,
    /// The cards that rest, each with the turn it comes back, in a loaded game.
    pub resting: Vec<(Card, u8)>,
    /// The next step of each other side.
    pub plan: Plan,
    /// What was called off this turn.
    pub off: CalledOff,
    /// Whose pay is cut when the turn ends.
    pub falls: Vec<Group>,
    /// The situation of the turn.
    pub situation: Situation,
    /// Three cards to take one of, after a win.
    pub reward: Option<Vec<CardId>>,
    /// The end, once the game is over.
    pub over: Option<Ending>,
    /// Whether something was won this turn.
    pub won: bool,
    /// Whether we stopped the goods this turn: the crisis breaks when it ends, if it can.
    pub goods_stopped: bool,
    /// What happened, in order. A game that isn't recorded keeps none.
    pub events: Vec<Event>,
    /// Every choice made, with its turn and the card or the situation it was.
    pub record: Vec<(u8, Move, &'static str)>,
    pub(crate) dice: Dice,
    pub(crate) seen: Vec<Sit>,
    pub(crate) source: Source,
    pub(crate) hour_lost: bool,
    spark: bool,
    stood: [Stand; 6],
    dealt: u16,
    keeps_events: bool,
}

impl Game {
    /// Opens a game and its first turn.
    #[must_use]
    pub fn new(seed: &str, setup: &Setup) -> Self {
        let mut dice = Dice::new(seed);
        let mut sour = [
            TieKind::FairTrade,
            TieKind::FairTrade,
            TieKind::SetAgainst,
            TieKind::SetAgainst,
            TieKind::SetAgainst,
        ];
        dice.shuffle(Stream::Setup, &mut sour);
        let origin = setup.numbers.origins.then(|| {
            setup
                .origin
                .or_else(|| dice.any(Stream::Origin, &Origin::ALL))
                .unwrap_or(Origin::TenantsUnion)
        });
        let begins = origin.map_or(
            [Group::Tenants, Group::Temps, Group::Care, Group::ShutOut].as_slice(),
            Origin::groups,
        );
        let start = dice.any(Stream::Setup, begins).unwrap_or(Group::Tenants);
        let numbers = setup.numbers;
        let mut game = Self {
            numbers,
            mode: setup.hand,
            origin,
            turn: 0,
            board: Board::opening(sour),
            hours: 0,
            base: numbers.hours,
            money: numbers.money,
            exposure: 0,
            cold: 0,
            hand: Vec::new(),
            deck: Vec::new(),
            gone: Vec::new(),
            resting: Vec::new(),
            plan: Plan {
                state: StateStep::Watch,
                fash: FashStep::Recruit(Group::Homeowners),
                fash_too: None,
            },
            off: CalledOff::default(),
            falls: Vec::new(),
            situation: Situation {
                sit: Sit::Curb,
                subject: Subject::Group(Group::Tenants),
                first: Stand::Order,
                answered: false,
                passed: false,
            },
            reward: None,
            over: None,
            won: false,
            goods_stopped: false,
            events: Vec::new(),
            record: Vec::new(),
            dice,
            seen: Vec::new(),
            source: Source::Rules,
            hour_lost: false,
            spark: false,
            stood: [Stand::Order; 6],
            dealt: 0,
            keeps_events: true,
        };
        game.board.at_mut(start).members = 1;
        if let Some(origin) = origin {
            origin.set(&mut game, start);
        }
        let own: Vec<CardId> = match origin {
            Some(origin) => origins::CORE.into_iter().chain(origin.cards()).collect(),
            None => origins::PLAIN.to_vec(),
        };
        let mut cards: Vec<Card> = own
            .into_iter()
            .chain(setup.extra.iter().copied())
            .map(|id| game.print_card(id))
            .collect();
        match setup.hand {
            Hand::Loaded => game.hand = cards,
            Hand::Drawn => {
                game.dice.shuffle(Stream::Deck, &mut cards);
                game.deck = cards;
            }
        }
        game.plan.fash = game.plan_fash();
        game.start_turn();
        game
    }

    /// The seed.
    #[must_use]
    pub fn seed(&self) -> &str {
        self.dice.seed()
    }

    /// Stops keeping events, for a game that nobody watches.
    pub fn stop_recording(&mut self) {
        self.keeps_events = false;
        self.events.clear();
    }

    /// Whether the player can choose: the game isn't over and no card waits to be taken.
    #[must_use]
    pub const fn takes_moves(&self) -> bool {
        self.over.is_none() && self.reward.is_none()
    }

    fn print_card(&mut self, id: CardId) -> Card {
        self.dealt += 1;
        Card {
            number: self.dealt,
            id,
        }
    }

    // ---------- what changes the board ----------

    pub(crate) fn say(
        &mut self,
        mover: Mover,
        kind: EventKind,
        groups: &[Group],
        tie: Option<TieId>,
        words: impl FnOnce() -> String,
    ) {
        if self.keeps_events {
            self.events.push(Event {
                turn: self.turn,
                source: self.source,
                mover,
                kind,
                groups: groups.to_vec(),
                tie,
                words: words(),
                board: self.board.clone(),
            });
        }
    }

    pub(crate) fn add_members(&mut self, group: Group, count: u8) {
        let state = self.board.at_mut(group);
        state.members = (state.members + count).min(MEMBER_CAP);
    }

    pub(crate) fn add_programs(&mut self, group: Group, count: u8) {
        let state = self.board.at_mut(group);
        state.programs = (state.programs + count).min(PROGRAM_CAP);
    }

    /// Ends a program, and says whether there was one.
    pub(crate) fn drop_programs(&mut self, group: Group) -> bool {
        let state = self.board.at_mut(group);
        let ran = state.programs > 0;
        state.programs = state.programs.saturating_sub(1);
        ran
    }

    pub(crate) fn add_recruits(&mut self, group: Group, count: u8) {
        let state = self.board.at_mut(group);
        state.recruits = (state.recruits + count).min(RECRUIT_CAP);
    }

    /// Takes up to `most` recruits off the fascists, and says how many left.
    pub(crate) fn drop_recruits(&mut self, group: Group, most: u8) -> u8 {
        let state = self.board.at_mut(group);
        let left = state.recruits.min(most);
        state.recruits -= left;
        left
    }

    pub(crate) fn add_pay(&mut self, group: Group, count: u8) {
        let state = self.board.at_mut(group);
        state.pay = (state.pay + count).min(PAY_CAP);
    }

    pub(crate) fn earn(&mut self, dollars: u8) {
        self.money = (self.money + dollars).min(self.numbers.max_money);
    }

    /// The State's file on us grows.
    pub(crate) fn expose(&mut self, pages: u8) {
        self.exposure = self.exposure.saturating_add(pages);
    }

    /// Pages of the file go cold. The State keeps them, and gets back to them later.
    pub(crate) fn cool(&mut self, pages: u8) {
        self.cold = (self.cold + pages).min(self.exposure);
    }

    /// The pages the State is working from now: what it does next goes by these.
    #[must_use]
    pub fn warm(&self) -> u8 {
        (self.exposure - self.cold).min(MOST_WARM)
    }

    pub(crate) fn prove(&mut self, group: Group) {
        self.board.at_mut(group).proof = true;
    }

    /// Turns a group to face a side, and says whether it turned.
    pub(crate) fn face(&mut self, group: Group, facing: Facing) -> bool {
        let state = self.board.at_mut(group);
        state.alone = 0;
        let turned = state.facing != facing;
        state.facing = facing;
        turned
    }

    /// Changes what a tie does. Solidarity comes only out of a fair trade, and the first of a
    /// turn brings an hour.
    pub(crate) fn turn_tie(&mut self, tie: TieId, kind: TieKind) {
        let now = self.board.tie(tie);
        if now == kind || (kind == TieKind::Solidarity && now != TieKind::FairTrade) {
            return;
        }
        self.board.set_tie(tie, kind);
        if kind == TieKind::Solidarity {
            self.won = true;
            if !self.spark {
                self.spark = true;
                self.hours += 1;
            }
        }
    }

    pub(crate) fn lose_member(&mut self, group: Group) -> Lost {
        let state = self.board.at_mut(group);
        if state.members == 0 {
            Lost::Nobody
        } else if state.bail {
            state.bail = false;
            Lost::Bailed
        } else {
            state.members -= 1;
            Lost::Gone
        }
    }

    /// Whether one member is all there is, and no program: a lost fight would end the game.
    pub(crate) fn down_to_one(&self) -> bool {
        let count = |of: fn(&crate::board::GroupState) -> u8| -> u8 {
            Group::ALL
                .iter()
                .map(|group| of(self.board.at(*group)))
                .sum()
        };
        self.numbers.last_goes_home && count(|at| at.members) == 1 && count(|at| at.programs) == 0
    }

    /// Cuts a group's pay by 1, and says whether there was any. Whoever met them first decides
    /// which way they go.
    pub(crate) fn fall(&mut self, group: Group, why: &str) -> bool {
        let state = *self.board.at(group);
        if state.pay == 0 {
            return false;
        }
        self.board.at_mut(group).pay -= 1;
        let name = group.name();
        let met = state.facing == Facing::Us
            || (state.facing != Facing::Fash && (state.members > 0 || self.board.meets(group)));
        if met {
            self.add_members(group, 1);
            self.say(Mover::Us, EventKind::Fell, &[group], None, || {
                let knew = if state.facing == Facing::Us {
                    "They were facing you"
                } else {
                    "They already knew you"
                };
                format!("{name} lost pay{why}. {knew}, so they came your way.")
            });
        } else if group.has_to_lose() {
            self.add_recruits(group, 1);
            self.say(Mover::Fash, EventKind::Fell, &[group], None, || {
                let because = if state.facing == Facing::Fash {
                    "They were facing the fascists already."
                } else {
                    "You weren't there, so they want the old deal back."
                };
                format!("{name} lost pay{why}. {because}")
            });
        }
        true
    }

    // ---------- the player's choices ----------

    /// Whether we can pay `cost` now.
    ///
    /// # Errors
    /// What we lack.
    pub fn can_pay(&self, cost: Cost) -> Result<(), String> {
        if self.hours < cost.hours {
            Err("Not enough hours left.".to_owned())
        } else if self.money < cost.money {
            Err("Not enough money.".to_owned())
        } else {
            Ok(())
        }
    }

    /// Whether a card can be played at a target now.
    ///
    /// # Errors
    /// Why it can't, in the player's words.
    pub fn can_play(&self, card: CardId, target: Target) -> Result<(), String> {
        self.can_pay(card.cost(&self.board, target))?;
        self.fits(card, target)
    }

    /// Everywhere a card can go now.
    #[must_use]
    pub fn targets(&self, card: CardId) -> Vec<Target> {
        let all: Vec<Target> = match card.aim() {
            crate::cards::Aim::Nowhere => vec![Target::Nowhere],
            crate::cards::Aim::Group => Group::ALL.map(Target::Group).to_vec(),
            crate::cards::Aim::Tie => TieId::ALL.map(Target::Tie).to_vec(),
        };
        all.into_iter()
            .filter(|target| self.can_play(card, *target).is_ok())
            .collect()
    }

    /// Whether a card can be put down as legwork with a group.
    ///
    /// # Errors
    /// Why it can't.
    pub fn can_do_legwork(&self, group: Group) -> Result<(), String> {
        if self.hours < 1 {
            Err("Not enough hours left.".to_owned())
        } else if self.board.at(group).members >= MEMBER_CAP {
            Err("They're as organized as they can be.".to_owned())
        } else if self.board.ours(group) {
            Ok(())
        } else {
            Err("Legwork only grows a group you're in.".to_owned())
        }
    }

    /// Whether we can answer the situation now.
    ///
    /// # Errors
    /// Why we can't.
    pub fn can_answer(&self) -> Result<(), String> {
        if self.situation.answered {
            return Err("Already answered.".to_owned());
        }
        self.can_pay(self.situation.sit.cost())
    }

    fn pay(&mut self, cost: Cost) {
        self.hours -= cost.hours;
        self.money -= cost.money;
        self.expose(cost.exposure);
    }

    fn put_down(&mut self, number: u16) -> Option<Card> {
        let at = self.hand.iter().position(|card| card.number == number)?;
        let card = self.hand.remove(at);
        if !card.id.once() {
            match self.mode {
                Hand::Loaded => self.resting.push((card, self.turn + self.numbers.rest)),
                Hand::Drawn => self.gone.push(card),
            }
        }
        Some(card)
    }

    fn holds(&self, number: u16) -> Option<Card> {
        self.hand.iter().copied().find(|card| card.number == number)
    }

    /// Makes one choice. A choice the rules don't allow changes nothing.
    ///
    /// # Errors
    /// Why it isn't allowed.
    pub fn choose(&mut self, choice: Move) -> Result<Played, String> {
        const SURE: Played = Played {
            won: true,
            roll: None,
        };
        const NOT_HELD: &str = "That card isn't in your hand.";
        if let Move::Take(card) = choice {
            return self.take(card).map(|()| SURE);
        }
        if !self.takes_moves() {
            return Err("Not now.".to_owned());
        }
        match choice {
            Move::Play(number, target) => {
                let card = self.holds(number).ok_or(NOT_HELD)?;
                self.can_play(card.id, target)?;
                self.record.push((self.turn, choice, card.id.key()));
                Ok(self.play(card, target))
            }
            Move::Legwork(number, group) => {
                self.can_do_legwork(group)?;
                self.holds(number).ok_or(NOT_HELD)?;
                self.record.push((self.turn, choice, "legwork"));
                self.hours -= 1;
                self.put_down(number);
                self.source = Source::Legwork;
                self.add_members(group, 1);
                self.say(Mover::Us, EventKind::Member, &[group], None, || {
                    format!("Legwork. One more member with the {}.", group.low())
                });
                self.source = Source::Rules;
                self.see_who_came();
                Ok(SURE)
            }
            Move::Answer => {
                self.can_answer()?;
                let sit = self.situation.sit;
                self.record.push((self.turn, choice, sit.key()));
                self.pay(sit.cost());
                self.situation.answered = true;
                self.answer_situation();
                self.see_who_came();
                Ok(SURE)
            }
            Move::End | Move::Take(_) => {
                self.record.push((self.turn, choice, "end"));
                self.end_turn();
                Ok(SURE)
            }
        }
    }

    fn play(&mut self, card: Card, target: Target) -> Played {
        let odds = self.odds(card.id, target);
        self.pay(card.id.cost(&self.board, target));
        self.put_down(card.number);
        // Odds of 0 or 100 are no roll: what it comes to could be seen before.
        let roll = (odds > 0 && odds < 100).then(|| {
            let rolled = (self.dice.roll(Stream::Play) * 100.0).ceil();
            (whole(rolled), odds)
        });
        let won = roll.map_or(odds > 0, |(rolled, odds)| rolled <= odds);
        self.carry_out(card.id, target, won);
        self.see_who_came();
        Played { won, roll }
    }

    /// The game as it would stand if a card came good or went badly: the same rules on a copy.
    #[must_use]
    pub fn preview(&self, number: u16, target: Target, won: bool) -> Option<Self> {
        let card = self.holds(number)?;
        let mut game = self.clone_to_try();
        game.pay(card.id.cost(&game.board, target));
        game.put_down(number);
        game.carry_out(card.id, target, won);
        Some(game)
    }

    /// The game as it would stand once the situation is answered.
    #[must_use]
    pub fn preview_answer(&self) -> Self {
        let mut game = self.clone_to_try();
        game.pay(game.situation.sit.cost());
        game.situation.answered = true;
        game.answer_situation();
        game
    }

    /// A copy that keeps no events and forgets the ones it had.
    #[must_use]
    pub fn clone_to_try(&self) -> Self {
        Self {
            numbers: self.numbers,
            mode: self.mode,
            origin: self.origin,
            turn: self.turn,
            board: self.board.clone(),
            hours: self.hours,
            base: self.base,
            money: self.money,
            exposure: self.exposure,
            cold: self.cold,
            hand: self.hand.clone(),
            deck: self.deck.clone(),
            gone: self.gone.clone(),
            resting: self.resting.clone(),
            plan: self.plan,
            off: self.off.clone(),
            falls: self.falls.clone(),
            situation: self.situation,
            reward: self.reward.clone(),
            over: self.over.clone(),
            won: self.won,
            goods_stopped: self.goods_stopped,
            events: Vec::new(),
            record: Vec::new(),
            dice: self.dice.clone(),
            seen: self.seen.clone(),
            source: self.source,
            hour_lost: self.hour_lost,
            spark: self.spark,
            stood: self.stood,
            dealt: self.dealt,
            keeps_events: false,
        }
    }

    /// A group that comes over to us is a win.
    fn see_who_came(&mut self) {
        for group in Group::ALL {
            let stood = &mut self.stood[group as usize];
            if *stood != Stand::Us && self.board.stand(group) == Stand::Us {
                *stood = Stand::Us;
                self.won = true;
            }
        }
    }

    // ---------- the turn ----------

    fn draw(&mut self, count: usize) {
        for _ in 0..count {
            if self.deck.is_empty() {
                if self.gone.is_empty() {
                    return;
                }
                self.deck = std::mem::take(&mut self.gone);
                self.dice.shuffle(Stream::Deck, &mut self.deck);
            }
            self.hand.push(self.deck.remove(0));
        }
    }

    fn start_turn(&mut self) {
        self.turn += 1;
        self.cold = self.cold.saturating_sub(self.numbers.thaw);
        self.hours = (self.base - u8::from(self.hour_lost)).max(1);
        self.hour_lost = false;
        self.off = CalledOff::default();
        self.goods_stopped = false;
        self.won = false;
        self.spark = false;
        self.stood = Group::ALL.map(|group| self.board.stand(group));
        match self.mode {
            Hand::Loaded => {
                let turn = self.turn;
                let (back, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.resting)
                    .into_iter()
                    .partition(|(_, back)| *back <= turn);
                self.resting = rest;
                self.hand.extend(back.into_iter().map(|(card, _)| card));
            }
            Hand::Drawn => {
                self.gone.append(&mut self.hand);
                self.draw(self.numbers.hand);
            }
        }
        self.falls = self.plan_falls();
        self.deal_situation();
        let turn = self.turn;
        self.say(Mover::Turn, EventKind::Turn, &[], None, || {
            format!("Turn {turn}")
        });
        if self.situation.first != Stand::Us {
            self.pass_situation();
        }
    }

    fn end_turn(&mut self) {
        if !self.situation.answered && !self.situation.passed {
            self.pass_situation();
        }
        self.do_state();
        self.do_fash(self.plan.fash);
        if let Some(step) = self.plan.fash_too.filter(|_| !self.off.fash) {
            self.do_fash(step);
        }
        self.source = Source::Rules;
        for group in std::mem::take(&mut self.falls) {
            self.fall(group, "");
        }
        self.settle();
        if self.board.web().len() >= self.numbers.seen_web {
            self.expose(1);
        }
        for group in Group::ALL {
            if self.stood[group as usize] != Stand::Us && self.board.stand(group) == Stand::Us {
                self.won = true;
            }
        }
        if !Group::ALL.iter().any(|group| {
            let state = self.board.at(*group);
            state.members > 0 || state.programs > 0
        }) {
            self.finish(Some(End::Broken));
            return;
        }
        if self.with_them() >= 4 {
            self.finish(Some(End::Theirs));
            return;
        }
        if self.turn >= self.numbers.break_from
            && (self.goods_stopped || self.dice.roll(Stream::Break) < break_odds(self.turn))
        {
            self.break_now();
            return;
        }
        self.plan.state = self.plan_state();
        self.plan.fash = self.plan_fash();
        self.plan.fash_too =
            (self.turn + 1 >= self.numbers.second_step_from).then(|| self.plan_fash());
        if self.won {
            self.offer_cards();
        } else {
            self.start_turn();
        }
    }

    fn with_them(&self) -> usize {
        Group::ALL
            .iter()
            .filter(|group| self.board.stand(**group) == Stand::Fash)
            .count()
    }

    fn offer_cards(&mut self) {
        let held = |id: CardId| {
            let rest = self.resting.iter().map(|(card, _)| card);
            [&self.hand, &self.gone, &self.deck]
                .into_iter()
                .flatten()
                .chain(rest)
                .filter(|card| card.id == id)
                .count()
        };
        let mut pool: Vec<CardId> = POOL
            .into_iter()
            .filter(|id| {
                let most = match id {
                    CardId::Study | CardId::March => 3,
                    CardId::Doors | CardId::Breakfast => 2,
                    _ => 1,
                };
                held(*id) < most && !(*id == CardId::Raise && self.base >= self.numbers.max_hours)
            })
            .collect();
        self.dice.shuffle(Stream::Reward, &mut pool);
        pool.truncate(3);
        self.reward = Some(pool);
    }

    fn take(&mut self, card: Option<CardId>) -> Result<(), String> {
        let offered = self.reward.as_ref().ok_or("No card is offered.")?;
        if let Some(id) = card {
            if !offered.contains(&id) {
                return Err("That card isn't offered.".to_owned());
            }
            let card = self.print_card(id);
            match self.mode {
                Hand::Loaded => self.hand.push(card),
                Hand::Drawn => self.deck.insert(0, card),
            }
        }
        self.record.push((
            self.turn,
            Move::Take(card),
            card.map_or("none", CardId::key),
        ));
        self.reward = None;
        self.start_turn();
        Ok(())
    }

    /// The crisis breaks: the order's hold lets go of everyone at once, and nothing is rolled.
    fn break_now(&mut self) {
        for group in Group::ALL {
            self.board.at_mut(group).pay = 0;
        }
        for tie in TieId::ALL {
            if self.board.tie(tie) == TieKind::LivesOff {
                self.board.set_tie(tie, TieKind::FairTrade);
            }
        }
        self.say(Mover::Turn, EventKind::Broke, &[], None, || {
            "The crisis breaks. The order stops paying anyone.".to_owned()
        });
        self.finish(None);
    }

    fn finish(&mut self, forced: Option<End>) {
        let them = self.with_them();
        let web = self.board.web();
        let end = forced.unwrap_or_else(|| {
            if web.len() >= self.numbers.web_to_win && them <= self.numbers.them_max {
                End::Ours
            } else if them >= self.numbers.them_win.max(web.len()) {
                End::Theirs
            } else if web.len() >= 3 {
                End::Ground
            } else {
                End::Patched
            }
        });
        self.over = Some(Ending {
            end,
            turn: self.turn,
            web,
        });
        self.say(Mover::Turn, EventKind::Over, &[], None, || {
            end.key().to_owned()
        });
    }
}

/// The cards that can be offered after a win.
const POOL: [CardId; 24] = [
    CardId::Relief,
    CardId::Paper,
    CardId::Clinic,
    CardId::Kitchen,
    CardId::Bail,
    CardId::Study,
    CardId::March,
    CardId::TeachIn,
    CardId::School,
    CardId::General,
    CardId::Assembly,
    CardId::RunOut,
    CardId::Leak,
    CardId::Blockade,
    CardId::Send,
    CardId::Scatter,
    CardId::Quiet,
    CardId::Inside,
    CardId::Raise,
    CardId::Childcare,
    CardId::Deal,
    CardId::Favors,
    CardId::Doors,
    CardId::Breakfast,
];

/// The most pages the State can work from at once.
const MOST_WARM: u8 = 10;

/// The odds that the crisis breaks at the end of a turn.
fn break_odds(turn: u8) -> f64 {
    match turn {
        0..=7 => 1.0 / 3.0,
        8 => 0.5,
        _ => 1.0,
    }
}

/// A roll of a hundred as a whole number.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the roll was rounded up from a number between 0 and 100"
)]
fn whole(rolled: f64) -> u8 {
    rolled as u8
}
