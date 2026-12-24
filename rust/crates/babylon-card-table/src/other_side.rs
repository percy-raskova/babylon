//! The State and the fascists: each picks its next step a turn ahead, and we see it.

use crate::board::{Board, Facing, Group, Stand, TieId, TieKind, PAY_CAP, RECRUIT_CAP};
use crate::cards::Lost;
use crate::dice::Stream;
use crate::game::{EventKind, Game, Mover, Source};

/// What the State does when the turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateStep {
    /// The file on us grows by 1.
    Watch,
    /// A group is paid 1 more.
    Grant(Group),
    /// A tie of solidarity slips to fair trade.
    Divide(TieId),
    /// A group leaves the assembly and is paid 1 more.
    Peel(Group),
    /// A member and a program there.
    Raid(Group),
    /// A member each, and an hour of the next turn.
    RoundUp(Group, Option<Group>),
}

/// What the fascists do when the turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FashStep {
    /// Sign people up: two where the pay was cut.
    Recruit(Group),
    /// Take a member of ours.
    Jump(Group),
    /// Turn a group to face them.
    Preach(Group),
    /// Set two groups against each other.
    Poison(TieId),
    /// End a program of ours.
    Burn(Group),
}

/// The next steps of both, as we see them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The State's.
    pub state: StateStep,
    /// The fascists'.
    pub fash: FashStep,
    /// The fascists' second step, late in a game.
    pub fash_too: Option<FashStep>,
}

/// What was called off this turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalledOff {
    /// The State's step.
    pub state: bool,
    /// Every step of the fascists.
    pub fash: bool,
    /// The groups we ran the fascists out of: no step they aimed there happens.
    pub at: Vec<Group>,
}

impl Plan {
    /// How many steps it holds.
    #[must_use]
    pub const fn steps(&self) -> usize {
        if self.fash_too.is_some() {
            3
        } else {
            2
        }
    }
}

impl StateStep {
    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Watch => "Open a file",
            Self::Grant(_) => "A grant",
            Self::Divide(_) => "Send a letter",
            Self::Peel(_) => "A seat at the table",
            Self::Raid(_) => "Raid",
            Self::RoundUp(..) => "Round-up",
        }
    }

    /// What it does.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::Watch => "The file on you grows by 1.".to_owned(),
            Self::Grant(group) => format!("{} get paid 1 more.", group.name()),
            Self::Divide(tie) => {
                format!("Splits {} from {}.", tie.ends().0.low(), tie.ends().1.low())
            }
            Self::Peel(group) => {
                format!("{} leave the assembly and get paid 1 more.", group.name())
            }
            Self::Raid(group) => format!("{}: a member and a program.", group.name()),
            Self::RoundUp(first, second) => {
                let second = second.map_or_else(String::new, |group| format!(", {}", group.low()));
                format!("A member each: {}{second}. You lose an hour.", first.low())
            }
        }
    }

    /// Whether it comes for people, who can be gone when it does.
    #[must_use]
    pub const fn takes_people(self) -> bool {
        matches!(self, Self::Raid(_) | Self::RoundUp(..))
    }

    /// The groups it falls on.
    #[must_use]
    pub fn aimed_at(self) -> Vec<Group> {
        match self {
            Self::Watch => Vec::new(),
            Self::Grant(group) | Self::Peel(group) | Self::Raid(group) => vec![group],
            Self::Divide(tie) => vec![tie.ends().0, tie.ends().1],
            Self::RoundUp(first, second) => std::iter::once(first).chain(second).collect(),
        }
    }
}

impl FashStep {
    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Recruit(_) => "Sign people up",
            Self::Jump(_) => "Jump an organizer",
            Self::Preach(_) => "Preach at them",
            Self::Poison(_) => "Spread a story",
            Self::Burn(_) => "Burn it down",
        }
    }

    /// What it does on this board.
    #[must_use]
    pub fn text(self, board: &Board) -> String {
        match self {
            Self::Recruit(group) => {
                let many = if fallen(board, group) {
                    "Two recruits"
                } else {
                    "One recruit"
                };
                format!("{many} from the {}.", group.low())
            }
            Self::Jump(group) => format!("Takes a member from the {}.", group.low()),
            Self::Preach(group) => format!("Turns the {} to face the fascists.", group.low()),
            Self::Poison(tie) => format!(
                "Sets {} against {}.",
                tie.ends().0.low(),
                tie.ends().1.low()
            ),
            Self::Burn(group) => format!("Ends a program with the {}.", group.low()),
        }
    }

    /// The groups it falls on.
    #[must_use]
    pub fn aimed_at(self) -> Vec<Group> {
        match self {
            Self::Recruit(group) | Self::Jump(group) | Self::Preach(group) | Self::Burn(group) => {
                vec![group]
            }
            Self::Poison(tie) => vec![tie.ends().0, tie.ends().1],
        }
    }
}

/// Whether they are paid less than when the game opened.
fn fallen(board: &Board, group: Group) -> bool {
    board.at(group).pay < group.opening_pay()
}

/// What we hold with a group, as the State counts it.
fn presence(board: &Board, group: Group) -> f64 {
    let state = board.at(group);
    f64::from(state.members + state.programs)
        + f64::from(board.count(group, TieKind::Solidarity)) * 0.5
        + f64::from(u8::from(board.meets(group)))
}

fn ends_presence(board: &Board, tie: TieId) -> f64 {
    presence(board, tie.ends().0) + presence(board, tie.ends().1)
}

fn filtered(of: impl Fn(Group) -> bool) -> Vec<Group> {
    Group::ALL.into_iter().filter(|group| of(*group)).collect()
}

#[derive(Clone, Copy)]
enum Kind {
    Watch,
    Grant,
    Divide,
    Peel,
    Raid,
    RoundUp,
    Recruit,
    Poison,
    Preach,
    Burn,
    Jump,
}

impl Game {
    /// Whether a step of the fascists won't happen.
    #[must_use]
    pub fn is_called_off(&self, step: FashStep) -> bool {
        self.off.fash
            || step
                .aimed_at()
                .iter()
                .any(|group| self.off.at.contains(group))
    }

    pub(crate) fn plan_state(&mut self) -> StateStep {
        let board = &self.board;
        let file = f64::from(self.exposure);
        let bridges = self.bridges();
        let hubs = filtered(|group| board.at(group).members + board.at(group).programs > 0);
        let soft = filtered(|group| board.pull(group).us() > 0 && board.at(group).pay < PAY_CAP);
        let mut can = vec![(Kind::Watch, if self.exposure <= 2 { 3.0 } else { 1.0 })];
        if !soft.is_empty() && self.turn > 1 {
            can.push((Kind::Grant, 2.0));
        }
        if !bridges.is_empty() && self.exposure >= 1 {
            can.push((Kind::Divide, 1.5));
        }
        if !board.assemblies.is_empty() && self.exposure >= 2 {
            can.push((Kind::Peel, 1.0));
        }
        if !hubs.is_empty() && self.exposure >= 3 {
            can.push((Kind::Raid, file));
        }
        if !hubs.is_empty() && self.exposure >= 6 {
            can.push((Kind::RoundUp, file - 2.0));
        }
        let kind = self.dice.pick(Stream::State, &can, |found| found.1);
        let board = &self.board;
        let step = match kind.map_or(Kind::Watch, |found| found.0) {
            Kind::Grant => self
                .dice
                .pick(Stream::State, &soft, |group| {
                    f64::from(board.pull(group).us())
                })
                .map(StateStep::Grant),
            // The bridge that carries the most.
            Kind::Divide => self
                .dice
                .pick(Stream::State, &bridges, |tie| ends_presence(board, tie))
                .map(StateStep::Divide),
            Kind::Peel => self
                .dice
                .pick(Stream::State, &board.assemblies[0], |group| {
                    f64::from(1 + board.at(group).pay)
                })
                .map(StateStep::Peel),
            kind @ (Kind::Raid | Kind::RoundUp) => {
                let mut hubs = hubs;
                hubs.sort_by(|a, b| presence(board, *b).total_cmp(&presence(board, *a)));
                let main = if self.dice.roll(Stream::State) < 0.7 {
                    hubs[0]
                } else {
                    *hubs.get(1).unwrap_or(&hubs[0])
                };
                Some(if matches!(kind, Kind::Raid) {
                    StateStep::Raid(main)
                } else {
                    let second = hubs.into_iter().find(|group| *group != main);
                    StateStep::RoundUp(main, second)
                })
            }
            _ => None,
        };
        step.unwrap_or(StateStep::Watch)
    }

    pub(crate) fn plan_fash(&mut self) -> FashStep {
        let board = &self.board;
        let open = filtered(|group| group.has_to_lose() && board.at(group).recruits < RECRUIT_CAP);
        let want = |group: Group| -> f64 {
            let state = board.at(group);
            let cut = f64::from(group.opening_pay().saturating_sub(state.pay));
            0.5 + 2.0 * cut
                + f64::from(board.count(group, TieKind::SetAgainst))
                + f64::from(state.recruits)
                - 0.7 * f64::from(board.pull(group).us())
        };
        let soft: Vec<TieId> = TieId::ALL
            .into_iter()
            .filter(|tie| {
                let (a, b) = tie.ends();
                board.tie(*tie) == TieKind::FairTrade
                    && (board.pull(a).fash() > 0 || board.pull(b).fash() > 0)
            })
            .collect();
        let lost = filtered(|group| {
            group.has_to_lose()
                && board.at(group).facing == Facing::Order
                && (fallen(board, group)
                    || board.count(group, TieKind::Solidarity) > 0
                    || board.pull(group).fash() > 0)
        });
        let near = filtered(|group| {
            board.at(group).programs > 0
                && board
                    .ties_of(group)
                    .any(|tie| board.stand(tie.other) == Stand::Fash)
        });
        let mixed = filtered(|group| board.ours(group) && board.pull(group).fash() > 0);
        let mut can = Vec::new();
        if open.iter().any(|group| want(*group) > 0.0) {
            can.push((Kind::Recruit, 3.0));
        }
        if !soft.is_empty() {
            can.push((Kind::Poison, 2.0));
        }
        if !lost.is_empty() && self.turn > 1 {
            can.push((Kind::Preach, 1.0));
        }
        if !near.is_empty() {
            can.push((Kind::Burn, 2.5));
        }
        if !mixed.is_empty() && self.turn > 1 {
            can.push((Kind::Jump, 1.5));
        }
        let fash = Stream::Fash;
        if can.is_empty() {
            let group = if open.is_empty() {
                self.dice.any(fash, &[Group::Homeowners])
            } else {
                self.dice.any(fash, &open)
            };
            return FashStep::Recruit(group.unwrap_or(Group::Homeowners));
        }
        let kind = self.dice.pick(fash, &can, |found| found.1);
        let step = match kind.map_or(Kind::Recruit, |found| found.0) {
            Kind::Poison => self
                .dice
                .pick(fash, &soft, |tie| 1.0 + ends_presence(board, tie))
                .map(FashStep::Poison),
            Kind::Preach => self
                .dice
                .pick(fash, &lost, |group| {
                    1.0 + 2.0 * f64::from(board.count(group, TieKind::Solidarity))
                        + f64::from(board.pull(group).fash())
                })
                .map(FashStep::Preach),
            Kind::Burn => self.dice.any(fash, &near).map(FashStep::Burn),
            Kind::Jump => self
                .dice
                .pick(fash, &mixed, |group| f64::from(board.pull(group).fash()))
                .map(FashStep::Jump),
            _ => self
                .dice
                .pick(fash, &open, |group| {
                    let want = want(group).max(0.0);
                    want * want
                })
                .map(FashStep::Recruit),
        };
        step.unwrap_or(FashStep::Recruit(Group::Homeowners))
    }

    pub(crate) fn do_state(&mut self) {
        let step = self.plan.state;
        let order = Mover::Order;
        self.source = Source::State(step);
        if self.off.state {
            self.say(order, EventKind::CalledOff, &[], None, || {
                format!("{}: called off.", step.name())
            });
            return;
        }
        match step {
            StateStep::Watch => {
                self.expose(1);
                self.say(order, EventKind::File, &[], None, || {
                    "The State opened another page on you.".to_owned()
                });
            }
            StateStep::Grant(group) => {
                self.add_pay(group, 1);
                self.say(order, EventKind::Pay, &[group], None, || {
                    format!(
                        "A grant for the {}. It pulls them toward the order.",
                        group.low()
                    )
                });
            }
            StateStep::Divide(tie) => {
                if self.board.tie(tie) == TieKind::Solidarity {
                    self.board.set_tie(tie, TieKind::FairTrade);
                    self.say(order, EventKind::Cut, &[], Some(tie), || {
                        format!(
                            "A forged letter. {} don't trust each other now.",
                            tie.name()
                        )
                    });
                } else {
                    self.say(order, EventKind::CalledOff, &[], Some(tie), || {
                        "The letter came, and there was nothing left to break.".to_owned()
                    });
                }
            }
            StateStep::Peel(group) => {
                let met = self.board.meets(group);
                for roof in &mut self.board.assemblies {
                    roof.retain(|found| *found != group);
                }
                self.board.assemblies.retain(|roof| roof.len() >= 3);
                self.add_pay(group, 1);
                self.say(order, EventKind::Cut, &[group], None, || {
                    let low = group.low();
                    if met {
                        format!("The county hired their speaker. The {low} left the assembly.")
                    } else {
                        format!("The county offered the {low} a seat.")
                    }
                });
            }
            StateStep::Raid(group) => {
                let shut = self.board.at(group).programs > 0;
                let words = self.taken(group);
                self.drop_programs(group);
                self.cool(self.numbers.raid_cools);
                self.say(order, EventKind::Raid, &[group], None, || {
                    let shut = if shut { " A program is shut." } else { "" };
                    format!("Raid. {words}{shut}")
                });
            }
            StateStep::RoundUp(first, second) => {
                let groups: Vec<Group> = std::iter::once(first).chain(second).collect();
                let words: Vec<String> = groups.iter().map(|group| self.taken(*group)).collect();
                self.hour_lost = true;
                self.cool(self.numbers.raid_cools + 1);
                self.say(order, EventKind::Raid, &groups, None, || {
                    format!("Round-up. {}", words.join(" "))
                });
            }
        }
    }

    /// The police take a member of a group, and everyone tied to them sees it.
    fn taken(&mut self, group: Group) -> String {
        let lost = self.lose_member(group);
        self.prove(group);
        let saw: Vec<Group> = self
            .board
            .ties_of(group)
            .filter(|tie| tie.kind == TieKind::Solidarity)
            .map(|tie| tie.other)
            .collect();
        for other in &saw {
            self.prove(*other);
        }
        let lost = match lost {
            Lost::Gone => "One of ours is taken",
            Lost::Bailed => "The bail fund gets ours home",
            Lost::Nobody => "They find nobody",
        };
        let saw = if saw.is_empty() {
            ""
        } else {
            " People tied to them saw it."
        };
        format!("{lost} at the {}.{saw}", group.low())
    }

    pub(crate) fn do_fash(&mut self, step: FashStep) {
        let fash = Mover::Fash;
        self.source = Source::Fash(step);
        if self.is_called_off(step) {
            self.say(fash, EventKind::CalledOff, &step.aimed_at(), None, || {
                format!("{}: called off.", step.name())
            });
            return;
        }
        match step {
            FashStep::Recruit(group) => {
                let cut = fallen(&self.board, group);
                let many = if cut { self.numbers.fallen_recruit } else { 1 };
                self.add_recruits(group, many);
                self.say(fash, EventKind::Recruit, &[group], None, || {
                    let low = group.low();
                    if many > 1 {
                        format!("The {low} had lost pay, so the fascists signed up two.")
                    } else {
                        format!("The fascists signed up one of the {low}.")
                    }
                });
            }
            FashStep::Preach(group) => {
                let low = group.low();
                if self.board.at(group).facing == Facing::Us {
                    self.say(fash, EventKind::CalledOff, &[group], None, || {
                        format!("They preached at the {low}, who had already studied with you.")
                    });
                    return;
                }
                self.face(group, Facing::Fash);
                let tied = self.board.count(group, TieKind::Solidarity) > 0;
                self.say(fash, EventKind::Turned, &[group], None, || {
                    let tied = if tied {
                        " Their solidarity carries that along."
                    } else {
                        ""
                    };
                    format!("{} turn to face the fascists.{tied}", group.name())
                });
            }
            FashStep::Jump(group) => {
                let low = group.low();
                if !self.board.ours(group) {
                    self.say(fash, EventKind::CalledOff, &[group], None, || {
                        "They came looking for your organizer and found nobody.".to_owned()
                    });
                    return;
                }
                let kept = self.lose_member(group) == Lost::Bailed;
                self.prove(group);
                self.say(fash, EventKind::Raid, &[group], None, || {
                    if kept {
                        format!("They jumped your organizer with the {low}. The fund covered it.")
                    } else {
                        format!("They jumped your organizer with the {low}. You lost a member, and everyone there saw who did it.")
                    }
                });
            }
            FashStep::Poison(tie) => {
                if self.board.tie(tie) == TieKind::FairTrade {
                    self.board.set_tie(tie, TieKind::SetAgainst);
                    self.say(fash, EventKind::Cut, &[], Some(tie), || {
                        format!(
                            "A story went round. {} are set against each other.",
                            tie.name()
                        )
                    });
                } else {
                    self.say(fash, EventKind::CalledOff, &[], Some(tie), || {
                        format!(
                            "A story went round about the {} and the {}. Nobody bought it.",
                            tie.ends().0.low(),
                            tie.ends().1.low()
                        )
                    });
                }
            }
            FashStep::Burn(group) => {
                let low = group.low();
                let burned = self.drop_programs(group);
                let kind = if burned {
                    EventKind::Raid
                } else {
                    EventKind::CalledOff
                };
                self.say(fash, kind, &[group], None, || {
                    if burned {
                        format!("They burned your program with the {low}.")
                    } else {
                        "They came to burn it, and it wasn't there.".to_owned()
                    }
                });
            }
        }
    }

    /// Whose pay is cut when the turn ends: nobody's on the first turn, and two late in a game.
    pub(crate) fn plan_falls(&mut self) -> Vec<Group> {
        let many = match self.turn {
            0 | 1 => 0,
            turn if turn >= self.numbers.two_falls_from => 2,
            _ => 1,
        };
        let mut falls = Vec::new();
        for _ in 0..many {
            let board = &self.board;
            let paid = filtered(|group| board.at(group).pay > 0 && !falls.contains(&group));
            if paid.is_empty() {
                continue;
            }
            let fallen = self
                .dice
                .pick(Stream::Fall, &paid, |group| f64::from(board.at(group).pay));
            falls.extend(fallen);
        }
        falls
    }
}
