//! The player's cards: what each costs, where it can go, and what it changes.

use crate::board::{Board, Facing, Group, TieId, TieKind, MEMBER_CAP, PROGRAM_CAP};
use crate::game::{EventKind, Game, Mover, Source};

/// The kind of act a card is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Act {
    /// Win something from the county or in public.
    Campaign,
    /// Feed, heal and bail out.
    Aid,
    /// Study together.
    Educate,
    /// Stop work, stop paying, march.
    Mobilize,
    /// Go at the other side.
    Attack,
    /// Send people, or hide them.
    Move,
    /// Find out.
    Investigate,
    /// Keep ourselves going.
    Reproduce,
    /// Settle something between others.
    Negotiate,
}

impl Act {
    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Campaign => "Campaign",
            Self::Aid => "Aid",
            Self::Educate => "Educate",
            Self::Mobilize => "Mobilize",
            Self::Attack => "Attack",
            Self::Move => "Move",
            Self::Investigate => "Investigate",
            Self::Reproduce => "Reproduce",
            Self::Negotiate => "Negotiate",
        }
    }
}

/// What a card is aimed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Nothing: it just happens.
    Nowhere,
    /// One group.
    Group,
    /// One tie.
    Tie,
}

/// Where a card goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// Nowhere in particular.
    Nowhere,
    /// At a group.
    Group(Group),
    /// At a tie.
    Tie(TieId),
}

/// What a card or an answer costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// Organizer hours.
    pub hours: u8,
    /// Dollars.
    pub money: u8,
    /// How much the State's file on us grows.
    pub exposure: u8,
}

const fn hours(hours: u8) -> Cost {
    Cost {
        hours,
        money: 0,
        exposure: 0,
    }
}

const fn cost(hours: u8, money: u8, exposure: u8) -> Cost {
    Cost {
        hours,
        money,
        exposure,
    }
}

/// What is printed on a card.
struct Print {
    key: &'static str,
    act: Act,
    name: &'static str,
    cost: Cost,
    aim: Aim,
    text: &'static str,
    more: &'static str,
}

macro_rules! cards {
    ($($(#[$doc:meta])* $id:ident $key:literal $act:ident $name:literal $cost:expr, $aim:ident, $text:literal, $more:literal;)*) => {
        /// A card, by what it does.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum CardId { $($(#[$doc])* $id,)* }

        impl CardId {
            /// Every card.
            pub const ALL: &'static [Self] = &[$(Self::$id,)*];

            const fn print(self) -> Print {
                match self {
                    $(Self::$id => Print {
                        key: $key, act: Act::$act, name: $name, cost: $cost, aim: Aim::$aim,
                        text: $text, more: $more,
                    },)*
                }
            }
        }
    };
}

cards! {
    /// One more member, next to a group we are in.
    Doors "doors" Campaign "Knock on doors" hours(1), Group,
        "One more member in a group next to one of yours. An hour more where nobody knows you.",
        "You have to be in that group already, or in one it isn't set against. Ask around first, or feed them, and it goes faster.";
    /// Stops a pay cut.
    Relief "relief" Campaign "Win county relief" hours(1), Group,
        "Stop this turn's pay cut there. They thank the county.",
        "The cut marked on that group doesn't happen. It keeps them from the fascists, and it keeps them with the order.";
    /// Peels recruits off everywhere.
    Paper "paper" Campaign "Put out a paper" cost(1, 1, 0), Nowhere,
        "One less fascist recruit in every group you're in.",
        "It reaches everyone you have a member with, except where the fascists hold the hall.";
    /// A program where we have a member.
    Breakfast "breakfast" Aid "Free breakfast" cost(1, 1, 0), Group,
        "Start a program where you have a member.",
        "It pulls every turn and it's proof. People it feeds can lose a strike without leaving.";
    /// A program anywhere.
    Clinic "clinic" Aid "Street clinic" cost(1, 2, 0), Group,
        "Start a program anywhere, even with nobody there.",
        "It opens a door where you have no member.";
    /// Ends a grudge by feeding both sides.
    Kitchen "kitchen" Aid "One kitchen" cost(2, 1, 0), Tie,
        "Set against each other becomes fair trade, and proof to both.",
        "Feed two groups at one table and the grudge between them goes. It works with nobody of yours there.";
    /// Saves the next member we would lose.
    Bail "bail" Aid "Bail fund" cost(0, 1, 0), Group,
        "The next member you'd lose there comes home.",
        "It stays until it's used, against a raid or a lost strike.";
    /// Turns one group to face us.
    Study "study" Educate "Study circle" hours(1), Group,
        "Turn a group that has proof to face you.",
        "Alone, they face the order again after two turns. Groups in solidarity hold each other, and then the tie carries your pull.";
    /// Peels recruits off one group.
    TeachIn "teachin" Educate "Name the thief" hours(1), Group,
        "One less fascist recruit there, two with proof. They stop facing the fascists.",
        "Say whose work pays for what. It needs a member there to say it.";
    /// Turns a group and all in solidarity with it.
    School "school" Educate "Freedom school" hours(2), Group,
        "Turn a group that has proof to face you, and every group in solidarity with it.",
        "One school turns the whole line.";
    /// A strike for a raise.
    Walkout "walkout" Mobilize "Walkout" cost(2, 0, 1), Group,
        "Strike for a raise. The boss gives in once the walkout costs as much as the raise: $3, 2 members, and their fair trades with other workers become solidarity.",
        "A strike ties people to each other. They hear you only once they've studied too. The empire pays for a won raise, so it also gives them a reason to go along. If they live off other workers, it comes out of those workers and sets the two against each other. Lose, and a member walks unless a program feeds them.";
    /// A rent strike, or one against two-tier pay.
    Refuse "refuse" Mobilize "Refuse to pay" cost(1, 0, 1), Tie,
        "One lives off the other: win, and it's fair trade, with $2 and 2 members with the ones below.",
        "A rent strike, or a strike against two-tier pay. You need a member with the ones below. It takes the order's hold off the ones on top.";
    /// Ties two groups together.
    March "march" Mobilize "Side by side" cost(2, 0, 1), Tie,
        "Fair trade becomes solidarity, and it's proof to both. You need members on both sides.",
        "It ties them to each other. They hear you once they've studied too: turn one of them and the tie carries your pull to both.";
    /// Every fair trade we are on both sides of.
    General "general" Mobilize "General strike" cost(3, 0, 3), Nowhere,
        "Every fair trade between two groups you're in becomes solidarity.",
        "Every one of those groups has proof afterward. The State will notice.";
    /// One tie that holds three groups or more.
    Assembly "assembly" Mobilize "Assembly" hours(3), Group,
        "Bring this group and every neighbor you're in under one roof: three groups or more.",
        "It pulls on each of them, and cutting one tie can't break it. Groups set against this one stay away.";
    /// Clears the fascists out of a group.
    RunOut "runoff" Attack "Run them out" cost(1, 0, 2), Group,
        "Break their meeting: their recruits there are gone, and it's proof. A step they aimed there doesn't happen.",
        "The only card that opens a hall they hold. Force clears the room, and only organizing fills it: go in and study with them before the fascists come back. Lose, and a member is hurt and gone.";
    /// Calls the State's step off.
    Leak "leak" Attack "Take the files" hours(1), Nowhere,
        "The State's next step is called off, and 2 pages of its file on you go cold.",
        "It has copies, and it takes a turn to get back to each page. The file never shrinks.";
    /// Cuts what the empire pays the best paid.
    Blockade "blockade" Attack "Stop the goods" cost(2, 0, 2), Nowhere,
        "Every group paid 2 or more loses 1. From turn 7 on, the crisis breaks when this turn ends.",
        "It cuts what the empire sends home, so it hits the best paid. Groups you've met turn to you. Groups you haven't turn to the fascists.";
    /// A member anywhere.
    Send "send" Move "Send an organizer" hours(2), Group,
        "One more member in any group, wherever they stand.",
        "No tie needed. Somebody moves there and stays.";
    /// Nobody is home for a raid.
    Scatter "scatter" Move "Scatter" hours(0), Nowhere,
        "The State's raid or round-up finds nobody home.",
        "It only works on a raid or a round-up, and you see which is coming.";
    /// Sends the file cold.
    Quiet "quiet" Move "Safe houses" hours(1), Nowhere,
        "3 pages of the State's file on you go cold: it can't act on them.",
        "Meet in kitchens for a while. The State keeps the pages, and gets back to one of them each turn.";
    /// Shows the odds in one group for good.
    Ask "ask" Investigate "Ask around" hours(0), Group,
        "You know them for good: a walkout costs their boss 1 more, and other fights go 15% better.",
        "You learn where stopping work hurts most. You also see the odds of a fight there.";
    /// Calls the fascists' step off.
    Inside "inside" Investigate "On the inside" hours(1), Nowhere,
        "Whatever the fascists do next is called off.",
        "You hear it before it happens.";
    /// Money.
    Hat "hat" Reproduce "Pass the hat" hours(1), Nowhere,
        "$2, and $1 more from every group you're in.",
        "The more places you are, the more it brings.";
    /// One more hour a turn.
    Raise "raise" Reproduce "New organizer" hours(2), Nowhere,
        "One more hour every turn. The card leaves your deck.",
        "Somebody you organized starts organizing.";
    /// Two hours now.
    Childcare "childcare" Reproduce "Childcare night" cost(0, 1, 0), Nowhere,
        "Two more hours, right now.",
        "Somebody watches the kids so that somebody else can go.";
    /// Ends a grudge by talking.
    Truce "truce" Negotiate "Sit them down" hours(1), Tie,
        "Set against each other becomes fair trade. One side needs proof, and you need a member on one side.",
        "It takes the fascists' hold off both of them.";
    /// Ends a hold by paying for it.
    Deal "deal" Negotiate "Cut a deal" hours(1), Tie,
        "One lives off the other becomes fair trade with no fight. Both get paid 1 more.",
        "No risk, and no proof either. The county pays for it, so both lean to the order.";
    /// Hours now for a member.
    Favors "favors" Negotiate "Call in favors" hours(0), Group,
        "Lose a member there, and get 2 hours and $1 now.",
        "They came through for you. They won't again soon.";
}

/// Why nobody can be talked to where the fascists hold the hall.
const SHUT: &str = "The fascists hold the hall there. Nobody gets to talk until they're out of it.";

type Verdict = Result<(), String>;

fn unless(allowed: bool, why: &str) -> Verdict {
    if allowed {
        Ok(())
    } else {
        Err(why.to_owned())
    }
}

/// What a boss weighs when a group walks out: what the walkout costs against what the raise does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weighs {
    /// Our members, who stay out.
    pub members: u8,
    /// Programs that feed them while they are out.
    pub programs: u8,
    /// Those in solidarity with them, and their assembly.
    pub beside: u8,
    /// 1 where we know the place, and so where stopping hurts.
    pub known: u8,
    /// Those who would cross the line: all that pulls them to the fascists.
    pub crossing: u8,
    /// What the raise would cost the boss.
    pub raise: u8,
}

impl Weighs {
    /// What the walkout would cost the boss.
    #[must_use]
    pub const fn walkout(self) -> u8 {
        (self.members + self.programs + self.beside + self.known).saturating_sub(self.crossing)
    }

    /// Whether the boss gives the raise.
    #[must_use]
    pub const fn gives_in(self) -> bool {
        self.walkout() >= self.raise
    }
}

impl CardId {
    /// Its short name in a record of a game.
    #[must_use]
    pub const fn key(self) -> &'static str {
        self.print().key
    }

    /// The card a record names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|card| card.key() == key)
    }

    /// The kind of act it is.
    #[must_use]
    pub const fn act(self) -> Act {
        self.print().act
    }

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.print().name
    }

    /// What it does, in a line or two.
    #[must_use]
    pub const fn text(self) -> &'static str {
        self.print().text
    }

    /// What more there is to know of it.
    #[must_use]
    pub const fn more(self) -> &'static str {
        self.print().more
    }

    /// What it is aimed at.
    #[must_use]
    pub const fn aim(self) -> Aim {
        self.print().aim
    }

    /// What it costs before it is aimed.
    #[must_use]
    pub const fn printed_cost(self) -> Cost {
        self.print().cost
    }

    /// Whether it leaves the deck once it is played.
    #[must_use]
    pub const fn once(self) -> bool {
        matches!(self, Self::Raise)
    }

    /// Whether it can be lost.
    #[must_use]
    pub const fn rolls(self) -> bool {
        matches!(self, Self::Refuse | Self::RunOut)
    }

    /// What it costs at `target`.
    #[must_use]
    pub fn cost(self, board: &Board, target: Target) -> Cost {
        let mut cost = self.printed_cost();
        if let (Self::Doors, Target::Group(group)) = (self, target) {
            let state = board.at(group);
            if !board.ours(group) && !state.known && !state.proof {
                cost.hours += 1;
            }
        }
        cost
    }
}

impl Game {
    /// Whether the fascists hold the hall of a group: nobody gets to talk there.
    #[must_use]
    pub fn hall(&self, group: Group) -> bool {
        self.numbers.hall > 0 && self.board.at(group).recruits >= self.numbers.hall
    }

    /// What the boss of a group weighs when they walk out: nothing here is rolled.
    #[must_use]
    pub fn weighs(&self, group: Group) -> Weighs {
        let state = self.board.at(group);
        let pull = self.board.pull(group);
        Weighs {
            members: state.members,
            programs: state.programs,
            beside: self.board.count(group, TieKind::Solidarity) + pull.assembly,
            known: u8::from(state.known),
            crossing: pull.fash(),
            raise: state.pay + self.numbers.raise_costs,
        }
    }

    /// The odds that a fight there is won, in percent.
    fn strike_odds(&self, group: Group) -> u8 {
        let state = self.board.at(group);
        let pull = self.board.pull(group);
        let ties = self.board.count(group, TieKind::Solidarity) + pull.assembly;
        percent(
            45 + 15 * i32::from(state.members)
                + 10 * i32::from(state.programs)
                + 10 * i32::from(ties)
                + if state.known { 15 } else { 0 }
                - 10 * i32::from(pull.fash()),
        )
    }

    /// The odds of a card at `target`, in percent; 100 for one that can't be lost.
    #[must_use]
    pub fn odds(&self, card: CardId, target: Target) -> u8 {
        match (card, target) {
            (CardId::Walkout, Target::Group(group)) => {
                if self.weighs(group).gives_in() {
                    100
                } else {
                    0
                }
            }
            (CardId::Refuse, Target::Tie(tie)) => self.strike_odds(tie.ends().1),
            (CardId::RunOut, Target::Group(group)) => {
                let state = self.board.at(group);
                percent(
                    i32::from(self.numbers.run_odds)
                        + 10 * i32::from(state.members)
                        + if state.known { 15 } else { 0 },
                )
            }
            _ => 100,
        }
    }

    /// Whether the odds at `target` can be read: only where we asked around.
    #[must_use]
    pub fn sees_odds(&self, card: CardId, target: Target) -> bool {
        match target {
            _ if !card.rolls() => true,
            Target::Group(group) => self.board.at(group).known,
            Target::Tie(tie) => self.board.at(tie.ends().1).known,
            Target::Nowhere => true,
        }
    }

    /// Whether a card can go at `target`, whatever it costs.
    ///
    /// # Errors
    /// Why it can't, in the player's words.
    pub fn fits(&self, card: CardId, target: Target) -> Verdict {
        match (card.aim(), target) {
            (Aim::Nowhere, Target::Nowhere) => self.fits_nowhere(card),
            (Aim::Group, Target::Group(group)) => self.fits_group(card, group),
            (Aim::Tie, Target::Tie(tie)) => self.fits_tie(card, tie),
            (Aim::Nowhere, _) => Err("It isn't aimed at anyone.".to_owned()),
            (Aim::Group, _) => Err("It goes at a group.".to_owned()),
            (Aim::Tie, _) => Err("It goes at the tie between two groups.".to_owned()),
        }
    }

    fn fits_group(&self, card: CardId, group: Group) -> Verdict {
        let board = &self.board;
        let state = board.at(group);
        let ours = board.ours(group);
        let full = "They're as organized as they can be.";
        match card {
            CardId::Doors if state.members >= MEMBER_CAP => unless(false, full),
            CardId::Doors => unless(
                ours || board
                    .ties_of(group)
                    .any(|tie| tie.kind != TieKind::SetAgainst && board.ours(tie.other)),
                "Nobody of yours is next to them.",
            ),
            CardId::Relief => unless(self.falls.contains(&group), "No cut is coming for them."),
            CardId::Breakfast if state.programs >= PROGRAM_CAP => {
                unless(false, "They have all the programs you can run.")
            }
            CardId::Breakfast => unless(ours, "You need a member there first."),
            CardId::Clinic => unless(
                state.programs < PROGRAM_CAP,
                "They have all the programs you can run.",
            ),
            CardId::Bail if state.bail => unless(false, "A bail fund is already there."),
            CardId::Bail | CardId::Favors => unless(ours, "You have nobody there."),
            CardId::Study | CardId::TeachIn | CardId::School => self.can_teach(card, group),
            CardId::Walkout if !group.works() => unless(false, "They have no boss to walk out on."),
            CardId::Walkout => unless(ours, "You need a member there."),
            CardId::Assembly => {
                let roof = board.roof(group);
                if roof.len() < 3 {
                    let come = match roof.len() {
                        0 => "Nobody".to_owned(),
                        count => format!("Only {count}"),
                    };
                    return Err(format!(
                        "{come} would come. It takes three groups you're in, side by side."
                    ));
                }
                unless(
                    !board
                        .assemblies
                        .iter()
                        .any(|met| roof.iter().all(|group| met.contains(group))),
                    "They already meet.",
                )
            }
            CardId::RunOut if state.recruits == 0 => unless(false, "No fascist recruits there."),
            CardId::RunOut => unless(
                ours || board.ties_of(group).any(|tie| board.ours(tie.other)),
                "Nobody of yours is near.",
            ),
            CardId::Send => unless(state.members < MEMBER_CAP, full),
            CardId::Ask => unless(!state.known, "You already know them."),
            _ => unless(false, "It doesn't go at a group."),
        }
    }

    /// Study, a teach-in and a school each need a room to talk in.
    fn can_teach(&self, card: CardId, group: Group) -> Verdict {
        let board = &self.board;
        let state = board.at(group);
        let ours = board.ours(group);
        let mut line = self.line_of(group);
        match card {
            CardId::Study if state.facing == Facing::Us => unless(false, "They already face you."),
            CardId::TeachIn if state.recruits == 0 && state.facing != Facing::Fash => {
                unless(false, "No fascist recruits there.")
            }
            CardId::School if !state.proof => unless(false, "Nothing has been proven to them yet."),
            _ if self.hall(group) => unless(false, SHUT),
            CardId::Study
                if !ours
                    && !board
                        .ties_of(group)
                        .any(|tie| tie.kind == TieKind::Solidarity && board.ours(tie.other)) =>
            {
                unless(
                    false,
                    "You need a member there, or with a group in solidarity with them.",
                )
            }
            CardId::Study => unless(
                state.proof || !self.numbers.study_needs_proof,
                "It's only talk to them so far. Feed them or fight beside them first.",
            ),
            CardId::School => unless(
                line.any(|group| board.at(group).facing != Facing::Us && !self.hall(group)),
                "They all face you already.",
            ),
            _ => unless(ours, "You need a member there."),
        }
    }

    /// A group and every group in solidarity with it.
    fn line_of(&self, group: Group) -> impl Iterator<Item = Group> + '_ {
        std::iter::once(group).chain(
            self.board
                .ties_of(group)
                .filter(|tie| tie.kind == TieKind::Solidarity)
                .map(|tie| tie.other),
        )
    }

    fn fits_tie(&self, card: CardId, tie: TieId) -> Verdict {
        let board = &self.board;
        let kind = board.tie(tie);
        let (top, below) = tie.ends();
        let (first, second) = (board.ours(top), board.ours(below));
        match (card, kind) {
            (CardId::Kitchen, _) => unless(
                kind == TieKind::SetAgainst,
                "They aren't set against each other.",
            ),
            (CardId::Truce, TieKind::SetAgainst) if !first && !second => {
                unless(false, "You need a member on one side.")
            }
            (CardId::Truce, TieKind::SetAgainst) => unless(
                board.shown(tie) || !self.numbers.study_needs_proof,
                "Neither of them has seen you do anything yet. Feed them or fight beside them first.",
            ),
            (CardId::Truce, _) => unless(false, "They aren't set against each other."),
            (CardId::Refuse, TieKind::LivesOff) if !second => {
                Err(format!("You need a member with the {}.", below.low()))
            }
            (CardId::Refuse, _) => {
                unless(kind == TieKind::LivesOff, "Nobody lives off anybody there.")
            }
            (CardId::Deal, TieKind::LivesOff) => {
                unless(first || second, "You need a member on one side.")
            }
            (CardId::Deal, _) => unless(false, "Nobody lives off anybody there."),
            (CardId::March, TieKind::Solidarity) => unless(false, "Already in solidarity."),
            (CardId::March, TieKind::FairTrade) => {
                unless(first && second, "You need a member on both sides.")
            }
            (CardId::March, _) => unless(false, "It has to be a fair trade first."),
            _ => unless(false, "It doesn't go at a tie."),
        }
    }

    fn fits_nowhere(&self, card: CardId) -> Verdict {
        let board = &self.board;
        match card {
            CardId::Paper => {
                let met = |group: &Group| board.ours(*group) && board.at(*group).recruits > 0;
                if Group::ALL
                    .into_iter()
                    .any(|group| met(&group) && !self.hall(group))
                {
                    Ok(())
                } else if Group::ALL.iter().any(met) {
                    unless(false, SHUT)
                } else {
                    unless(false, "No fascist recruits where you are.")
                }
            }
            CardId::General => unless(
                self.general_ties().next().is_some(),
                "No fair trade joins two groups you're in.",
            ),
            CardId::Leak => unless(!self.off.state, "It's already called off."),
            CardId::Scatter if self.off.state => unless(false, "It's already called off."),
            CardId::Scatter => unless(self.plan.state.takes_people(), "No raid is coming."),
            CardId::Blockade => unless(
                self.turn >= self.numbers.break_from
                    || Group::ALL.into_iter().any(|group| board.at(group).pay >= 2),
                "Nobody is paid that well any more.",
            ),
            CardId::Quiet if self.exposure == 0 => unless(false, "They have nothing on you."),
            CardId::Quiet => unless(self.warm() > 0, "All of it is cold already."),
            CardId::Inside => unless(!self.off.fash, "It's already called off."),
            CardId::Hat => unless(self.money < self.numbers.max_money, "The box is full."),
            CardId::Raise if self.base >= self.numbers.max_hours => {
                unless(false, "You have all the organizers you can keep.")
            }
            CardId::Raise => unless(
                Group::ALL
                    .into_iter()
                    .any(|group| board.stand(group) == crate::board::Stand::Us),
                "A group has to be with you first.",
            ),
            CardId::Childcare => Ok(()),
            _ => unless(false, "It has to be aimed."),
        }
    }

    fn general_ties(&self) -> impl Iterator<Item = TieId> + '_ {
        TieId::ALL.into_iter().filter(|tie| {
            let (a, b) = tie.ends();
            self.board.tie(*tie) == TieKind::FairTrade && self.board.ours(a) && self.board.ours(b)
        })
    }

    /// Carries out a card that was paid for. `won` says how its roll fell; a card that can't be
    /// lost is won.
    pub(crate) fn carry_out(&mut self, card: CardId, target: Target, won: bool) {
        self.source = Source::Ours(card);
        match target {
            Target::Group(group) => self.do_group(card, group, won),
            Target::Tie(tie) => self.do_tie(card, tie, won),
            Target::Nowhere => self.do_nowhere(card),
        }
        self.source = Source::Rules;
    }

    fn do_group(&mut self, card: CardId, group: Group, won: bool) {
        let (name, low) = (group.name(), group.low());
        let us = Mover::Us;
        match card {
            CardId::Doors | CardId::Send => {
                self.add_members(group, 1);
                self.say(us, EventKind::Member, &[group], None, || {
                    if card == CardId::Doors {
                        format!("{name}: one more member.")
                    } else {
                        format!("One of yours moves in with the {low}.")
                    }
                });
            }
            CardId::Relief => {
                self.falls.retain(|fallen| *fallen != group);
                self.prove(group);
                self.say(Mover::Order, EventKind::Pay, &[group], None, || {
                    format!("{name} keep their pay this turn. You proved you can fight for them, and the county gets the thanks.")
                });
            }
            CardId::Breakfast | CardId::Clinic => {
                self.add_programs(group, 1);
                self.prove(group);
                self.say(us, EventKind::Program, &[group], None, || {
                    if card == CardId::Breakfast {
                        format!("{name} eat at your table now.")
                    } else {
                        format!("A clinic opens with the {low}.")
                    }
                });
            }
            CardId::Bail => {
                self.board.at_mut(group).bail = true;
                self.say(us, EventKind::Bail, &[group], None, || {
                    format!("Bail is ready for the {low}.")
                });
            }
            CardId::Study => {
                self.face(group, Facing::Us);
                self.say(us, EventKind::Turned, &[group], None, || {
                    format!("{name} turn to face you.")
                });
            }
            CardId::TeachIn => {
                let most = if self.board.at(group).proof { 2 } else { 1 };
                let left = self.drop_recruits(group, most);
                let turned =
                    self.board.at(group).facing == Facing::Fash && self.face(group, Facing::Order);
                self.say(us, EventKind::Peel, &[group], None, || {
                    let left = match left {
                        0 => "they stopped listening to the fascists".to_owned(),
                        count => format!("{count} left the fascists"),
                    };
                    let turned = if turned {
                        ", and they stopped facing them"
                    } else {
                        ""
                    };
                    format!("{name}: {left}{turned}.")
                });
            }
            CardId::School => self.school(group),
            CardId::Walkout => self.walkout(group, won),
            CardId::Assembly => {
                let roof = self.board.roof(group);
                self.board
                    .assemblies
                    .retain(|met| !met.iter().all(|group| roof.contains(group)));
                self.board.assemblies.push(roof.clone());
                self.won = true;
                self.say(us, EventKind::Assembly, &roof, None, || {
                    let names: Vec<&str> = roof.iter().map(|group| group.name()).collect();
                    format!("{}: one assembly.", names.join(", "))
                });
            }
            CardId::RunOut => self.run_out(group, won),
            CardId::Ask => {
                self.board.at_mut(group).known = true;
                self.say(us, EventKind::Known, &[group], None, || {
                    format!("Now you know how the {low} live.")
                });
            }
            CardId::Favors => {
                self.board.at_mut(group).members -= 1;
                self.hours += 2;
                self.earn(1);
                self.say(us, EventKind::Loss, &[group], None, || {
                    format!("{name} came through for you, and it cost you one of them.")
                });
            }
            _ => {}
        }
    }

    /// Turns the group and everyone in solidarity with it, but not where the fascists hold the hall.
    fn school(&mut self, group: Group) {
        let line: Vec<Group> = self
            .line_of(group)
            .filter(|found| !self.hall(*found))
            .collect();
        let turned: Vec<Group> = line
            .into_iter()
            .filter(|found| self.face(*found, Facing::Us))
            .collect();
        self.say(Mover::Us, EventKind::Turned, &turned, None, || {
            let names: Vec<&str> = turned.iter().map(|group| group.low()).collect();
            format!("The school turns the {}.", names.join(", the "))
        });
    }

    fn walkout(&mut self, group: Group, won: bool) {
        if !won {
            self.lost_fight(group);
            return;
        }
        self.earn(3);
        self.add_members(group, 2);
        self.add_pay(group, 1);
        self.prove(group);
        let mut joined = Vec::new();
        let mut robbed = None;
        let ties: Vec<_> = self
            .board
            .ties_of(group)
            .filter(|tie| tie.other.works())
            .collect();
        for tie in ties {
            match tie.kind {
                TieKind::LivesOff if tie.id.ends().0 == group => {
                    self.turn_tie(tie.id, TieKind::SetAgainst);
                    robbed = Some(tie.other);
                }
                TieKind::FairTrade => {
                    self.turn_tie(tie.id, TieKind::Solidarity);
                    self.prove(tie.other);
                    joined.push(tie.other.low());
                }
                TieKind::Solidarity => self.prove(tie.other),
                TieKind::LivesOff | TieKind::SetAgainst => {}
            }
        }
        self.say(Mover::Us, EventKind::Won, &[group], None, || {
            let mut words = format!("{} won the raise.", group.name());
            if !joined.is_empty() {
                words.push_str(" The ");
                words.push_str(&joined.join(" and the "));
                words.push_str(" came out with them.");
            }
            if let Some(robbed) = robbed {
                words.push_str(" It came out of the ");
                words.push_str(robbed.low());
                words.push_str(", who are set against them now.");
            }
            words
        });
    }

    /// Losing a fight costs a member, unless a program feeds people through it.
    fn lost_fight(&mut self, group: Group) {
        let name = group.name();
        if self.board.at(group).programs > 0 {
            self.prove(group);
            self.say(Mover::Order, EventKind::Held, &[group], None, || {
                format!("They lost, and your program fed them through it. {name} stay with you.")
            });
            return;
        }
        let last = self.down_to_one();
        let kept = !last && self.lose_member(group) == Lost::Bailed;
        self.say(Mover::Order, EventKind::Loss, &[group], None, || {
            if last {
                "They lost. The only one you have went home, and comes back tomorrow.".to_owned()
            } else if kept {
                "They lost, and the fund kept your member.".to_owned()
            } else {
                format!("They lost. {name} lose a member, with nothing to eat on.")
            }
        });
    }

    fn run_out(&mut self, group: Group, won: bool) {
        if won {
            self.drop_recruits(group, self.numbers.run_out);
            self.off.at.push(group);
            if self.numbers.run_proof {
                self.prove(group);
            }
            self.say(Mover::Us, EventKind::Peel, &[group], None, || {
                format!(
                    "The fascists are run out of the {}' hall. People saw who stood up for them.",
                    group.low()
                )
            });
            return;
        }
        let from = if self.board.ours(group) {
            group
        } else {
            self.board
                .ties_of(group)
                .map(|tie| tie.other)
                .find(|other| self.board.ours(*other))
                .unwrap_or(group)
        };
        let last = self.down_to_one();
        let kept = !last && self.lose_member(from) == Lost::Bailed;
        self.say(Mover::Fash, EventKind::Loss, &[from], None, || {
            if last {
                "It went badly. The only one you have got home.".to_owned()
            } else if kept {
                "It went badly, and the fund got your member home.".to_owned()
            } else {
                format!("It went badly. {} lost a member.", from.name())
            }
        });
    }

    fn do_tie(&mut self, card: CardId, tie: TieId, won: bool) {
        let (top, below) = tie.ends();
        let name = tie.name();
        match card {
            CardId::Kitchen | CardId::Truce => {
                self.turn_tie(tie, TieKind::FairTrade);
                if card == CardId::Kitchen {
                    self.prove(top);
                    self.prove(below);
                }
                self.say(Mover::Us, EventKind::Tie, &[], Some(tie), || {
                    if card == CardId::Kitchen {
                        format!("{name} ate at one table. The grudge is gone.")
                    } else {
                        format!("{name} call it off.")
                    }
                });
            }
            CardId::Refuse if !won => self.lost_fight(below),
            CardId::Refuse => {
                self.turn_tie(tie, TieKind::FairTrade);
                self.prove(below);
                self.add_members(below, 2);
                self.earn(2);
                self.say(Mover::Us, EventKind::Won, &[], Some(tie), || {
                    format!(
                        "{} stopped paying up. {} deal with them as equals now.",
                        below.name(),
                        top.name()
                    )
                });
            }
            CardId::March => {
                self.turn_tie(tie, TieKind::Solidarity);
                self.prove(top);
                self.prove(below);
                let faces_us = self.board.carries(tie) == Some(Facing::Us);
                self.say(Mover::Us, EventKind::Tie, &[], Some(tie), || {
                    if faces_us {
                        format!("{name} stood on one line. Solidarity, and it pulls for you.")
                    } else {
                        format!(
                            "{name} stood on one line. Solidarity. Now somebody has to study with them."
                        )
                    }
                });
            }
            CardId::Deal => {
                self.turn_tie(tie, TieKind::FairTrade);
                self.add_pay(top, 1);
                self.add_pay(below, 1);
                self.say(Mover::Order, EventKind::Tie, &[], Some(tie), || {
                    format!("{name} settle. The county pays both to keep it quiet.")
                });
            }
            _ => {}
        }
    }

    fn do_nowhere(&mut self, card: CardId) {
        let us = Mover::Us;
        match card {
            CardId::Paper => {
                let hit: Vec<Group> = Group::ALL
                    .into_iter()
                    .filter(|group| {
                        self.board.ours(*group)
                            && self.board.at(*group).recruits > 0
                            && !self.hall(*group)
                    })
                    .collect();
                for group in &hit {
                    self.drop_recruits(*group, 1);
                }
                self.say(us, EventKind::Peel, &hit, None, || {
                    let many = if hit.len() == 1 { "" } else { "s" };
                    format!("The paper peels people off in {} group{many}.", hit.len())
                });
            }
            CardId::General => {
                let ties: Vec<TieId> = self.general_ties().collect();
                for tie in &ties {
                    self.turn_tie(*tie, TieKind::Solidarity);
                    self.prove(tie.ends().0);
                    self.prove(tie.ends().1);
                }
                self.say(us, EventKind::Won, &[], None, || {
                    let many = if ties.len() == 1 {
                        " turns"
                    } else {
                        "s turn at once"
                    };
                    format!("The county stops. {} tie{many}.", ties.len())
                });
            }
            CardId::Leak => {
                self.off.state = true;
                self.cool(2);
                self.say(us, EventKind::CalledOff, &[], None, || {
                    "The files are out. The State pulls back to see who did it.".to_owned()
                });
            }
            CardId::Scatter => {
                self.off.state = true;
                self.say(us, EventKind::CalledOff, &[], None, || {
                    "By the time they come, nobody is there.".to_owned()
                });
            }
            CardId::Blockade => {
                self.goods_stopped = true;
                self.say(us, EventKind::Pay, &[], None, || {
                    "The trucks stop. The best paid can buy less.".to_owned()
                });
                for group in Group::ALL {
                    if self.board.at(group).pay >= 2 {
                        self.fall(group, "");
                    }
                }
            }
            CardId::Quiet => {
                self.cool(3);
                self.say(us, EventKind::File, &[], None, || {
                    "You go quiet, and part of the file goes cold.".to_owned()
                });
            }
            CardId::Inside => {
                self.off.fash = true;
                self.say(us, EventKind::CalledOff, &[], None, || {
                    "You heard where they'd be. So did everyone else.".to_owned()
                });
            }
            CardId::Hat => {
                let places = Group::ALL.iter().filter(|group| self.board.ours(**group));
                let brought = 2 + u8::try_from(places.count()).unwrap_or(0);
                self.earn(brought);
                self.say(us, EventKind::Money, &[], None, || {
                    format!("The hat comes back with ${brought}.")
                });
            }
            CardId::Raise => {
                self.base += 1;
                self.say(us, EventKind::Hours, &[], None, || {
                    "A new organizer. One more hour from next turn on.".to_owned()
                });
            }
            CardId::Childcare => {
                self.hours += 2;
                self.say(us, EventKind::Hours, &[], None, || {
                    "The kids are looked after. Two more hours tonight.".to_owned()
                });
            }
            _ => {}
        }
    }
}

/// What became of a member we were about to lose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lost {
    /// Nobody was there.
    Nobody,
    /// The bail fund brought them home.
    Bailed,
    /// They are gone.
    Gone,
}

/// Odds between 10 and 95.
fn percent(odds: i32) -> u8 {
    u8::try_from(odds.clamp(10, 95)).unwrap_or(10)
}
