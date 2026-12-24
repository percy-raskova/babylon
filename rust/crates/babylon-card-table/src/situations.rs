//! The situation of a turn: something happens to somebody, and every side answers it in turn.

use crate::board::{Facing, Group, Stand, TieId, TieKind};
use crate::cards::Cost;
use crate::dice::Stream;
use crate::game::{EventKind, Game, Mover, Source};

/// Whom a situation falls on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// One group.
    Group(Group),
    /// The two groups of a tie.
    Tie(TieId),
}

/// The situation of this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Situation {
    /// Which it is.
    pub sit: Sit,
    /// Whom it falls on.
    pub subject: Subject,
    /// Who has the most at stake with them, and so goes first.
    pub first: Stand,
    /// Whether we answered it.
    pub answered: bool,
    /// Whether the other side had its way.
    pub passed: bool,
}

struct Print {
    key: &'static str,
    name: &'static str,
    by: Mover,
    cost: Cost,
    theirs: &'static str,
    ours: &'static str,
}

macro_rules! situations {
    ($($(#[$doc:meta])* $id:ident $key:literal $by:ident $name:literal ($hours:literal, $money:literal, $exposure:literal) $theirs:literal, $ours:literal;)*) => {
        /// A situation, by what happens.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Sit { $($(#[$doc])* $id,)* }

        impl Sit {
            /// Every situation.
            pub const ALL: &'static [Self] = &[$(Self::$id,)*];

            const fn print(self) -> Print {
                match self {
                    $(Self::$id => Print {
                        key: $key, name: $name, by: Mover::$by,
                        cost: Cost { hours: $hours, money: $money, exposure: $exposure },
                        theirs: $theirs, ours: $ours,
                    },)*
                }
            }
        }
    };
}

situations! {
    /// An eviction.
    Curb "curb" Order "Furniture on the curb" (1, 0, 1)
        "The family goes, and tenants lose pay.", "Carry it back in: a member and proof.";
    /// The plant blames the temps.
    Hate "hate" Fash "White-collar walkout talk" (1, 0, 0)
        "Plant workers blame the temps: one fascist recruit.", "Speak up for the temps: a member and proof with them.";
    /// The union settles.
    Fat "fat" Order "The union calls it early" (1, 0, 0)
        "The union settles. Plant workers get paid 1 more.", "Stay out with the ones who won't go back: a member and proof.";
    /// A flooded basement.
    Flood "flood" Order "The basement floods" (1, 1, 0)
        "The county gets there first, and they get paid 1.", "Pumps and blankets: a program.";
    /// A church for rent.
    Church "church" Fash "The empty church" (1, 0, 1)
        "A fascist club rents it: one recruit.", "Take it for the neighborhood: a program.";
    /// A forged letter.
    Letter "letter" Order "A letter nobody signed" (1, 0, 0)
        "They believe it. Solidarity slips to fair trade.", "Talk it out in person: proof to both sides.";
    /// A fascist rally.
    Rally "rally" Fash "Flags on the overpass" (2, 0, 2)
        "They look strong: one recruit.", "Outnumber them: two recruits gone, and proof.";
    /// A police killing.
    Killing "killing" Order "The police kill someone" (2, 0, 2)
        "The street burns for a night, and the file on you grows by 2.", "Stay when the cameras leave: two members and proof.";
    /// A cut in relief.
    Hearing "hearing" Order "The county cuts relief" (1, 0, 0)
        "They lose pay.", "Pack the hearing: a member and proof.";
    /// An outbreak at work.
    Outbreak "outbreak" Order "Sick on shift" (1, 1, 0)
        "Work through it or lose the job: they lose pay.", "Masks and a sick fund: a program.";
    /// A wildcat strike.
    Wildcat "wildcat" Order "They walk out on their own" (1, 0, 1)
        "They lose alone, and lose pay.", "Back them: a member, proof and $1.";
    /// A rent rise.
    Squeeze "squeeze" Order "The rent goes up" (1, 0, 0)
        "Homeowners live off tenants again.", "Hold the line together: proof to both.";
    /// A country abroad breaks free.
    Goods "goods" Fash "The cheap goods stop" (1, 0, 0)
        "A country abroad broke free. They lose pay here.", "Say whose work it was: a member before it hits.";
    /// Too few beds.
    Grudge "grudge" Fash "Two people, one bed" (1, 0, 0)
        "The shelter is full. They're set against each other.", "Open a second floor: proof to both.";
}

impl Sit {
    /// Its short name in a record of a game.
    #[must_use]
    pub const fn key(self) -> &'static str {
        self.print().key
    }

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.print().name
    }

    /// The side it plays into the hands of.
    #[must_use]
    pub const fn by(self) -> Mover {
        self.print().by
    }

    /// What our answer costs.
    #[must_use]
    pub const fn cost(self) -> Cost {
        self.print().cost
    }

    /// What the other side makes of it.
    #[must_use]
    pub const fn theirs(self) -> &'static str {
        self.print().theirs
    }

    /// What our answer does.
    #[must_use]
    pub const fn ours(self) -> &'static str {
        self.print().ours
    }
}

/// The first of `list` with the least of `of`.
fn least(list: [Group; 3], of: impl Fn(Group) -> i16) -> Group {
    let mut found = list[0];
    for group in list {
        if of(group) < of(found) {
            found = group;
        }
    }
    found
}

impl Game {
    fn sit_can_come(&self, sit: Sit) -> bool {
        let tie = |tie| self.board.tie(tie);
        match sit {
            Sit::Hate => tie(TieId::TIERS) != TieKind::Solidarity,
            Sit::Fat => self.board.at(Group::Plant).pay > 0,
            Sit::Letter => !self.bridges().is_empty(),
            Sit::Squeeze => matches!(tie(TieId::RENT), TieKind::FairTrade | TieKind::SetAgainst),
            Sit::Goods => {
                self.turn >= 3
                    && (self.board.at(Group::Homeowners).pay > 0
                        || self.board.at(Group::Plant).pay > 0)
            }
            Sit::Grudge => !self.shelters().is_empty(),
            _ => true,
        }
    }

    /// Every tie of solidarity.
    pub(crate) fn bridges(&self) -> Vec<TieId> {
        TieId::ALL
            .into_iter()
            .filter(|tie| self.board.tie(*tie) == TieKind::Solidarity)
            .collect()
    }

    fn shelters(&self) -> Vec<TieId> {
        TieId::ALL
            .into_iter()
            .filter(|tie| tie.joins(Group::ShutOut) && self.board.tie(*tie) == TieKind::FairTrade)
            .collect()
    }

    fn subject_of(&mut self, sit: Sit) -> Subject {
        let board = &self.board;
        let pay = |group: Group| i16::from(board.at(group).pay);
        let programs = |group: Group| i16::from(board.at(group).programs);
        let fash = |group: Group| -i16::from(board.pull(group).fash());
        Subject::Group(match sit {
            Sit::Curb => Group::Tenants,
            Sit::Fat | Sit::Hate => Group::Plant,
            Sit::Flood => least([Group::Tenants, Group::ShutOut, Group::Care], |group| {
                pay(group) + programs(group)
            }),
            Sit::Church => least([Group::Tenants, Group::Care, Group::Homeowners], fash),
            Sit::Rally => least([Group::Homeowners, Group::Plant, Group::Care], fash),
            Sit::Killing => Group::ShutOut,
            Sit::Hearing => least([Group::Tenants, Group::Tenants, Group::Care], |group| {
                -pay(group)
            }),
            Sit::Outbreak => least([Group::Care, Group::Care, Group::Temps], programs),
            Sit::Wildcat => Group::Temps,
            Sit::Goods => {
                if pay(Group::Homeowners) >= pay(Group::Plant) {
                    Group::Homeowners
                } else {
                    Group::Plant
                }
            }
            Sit::Squeeze => return Subject::Tie(TieId::RENT),
            Sit::Letter | Sit::Grudge => {
                let ties = if sit == Sit::Letter {
                    self.bridges()
                } else {
                    self.shelters()
                };
                let tie = self.dice.any(Stream::Sit, &ties);
                return Subject::Tie(tie.unwrap_or(TieId::RENT));
            }
        })
    }

    /// Turns the situation of the turn face up. None of the last six comes back.
    pub(crate) fn deal_situation(&mut self) {
        let recent = self.seen.len().saturating_sub(6);
        let can: Vec<Sit> = Sit::ALL
            .iter()
            .copied()
            .filter(|sit| !self.seen[recent..].contains(sit) && self.sit_can_come(*sit))
            .collect();
        let sit = self.dice.any(Stream::Sit, &can).unwrap_or(Sit::Killing);
        let subject = self.subject_of(sit);
        self.seen.push(sit);
        // Whoever pulls hardest on these people has the most at stake, and goes first.
        let groups = match (sit, subject) {
            (_, Subject::Group(group)) => vec![group],
            (_, Subject::Tie(tie)) => vec![tie.ends().0, tie.ends().1],
        };
        let sum = |side: fn(&crate::board::Pull) -> u8| -> u8 {
            groups
                .iter()
                .map(|group| side(&self.board.pull(*group)))
                .sum()
        };
        let us = sum(crate::board::Pull::us);
        let theirs = sum(crate::board::Pull::order).max(sum(crate::board::Pull::fash));
        let first = if us > 0 && us >= theirs {
            Stand::Us
        } else if sit.by() == Mover::Fash {
            Stand::Fash
        } else {
            Stand::Order
        };
        self.situation = Situation {
            sit,
            subject,
            first,
            answered: false,
            passed: false,
        };
    }

    /// The other side has its way with the situation.
    pub(crate) fn pass_situation(&mut self) {
        self.situation.passed = true;
        let Situation { sit, subject, .. } = self.situation;
        self.source = Source::Situation(sit);
        match subject {
            Subject::Group(group) => self.pass_on_group(sit, group),
            Subject::Tie(tie) => self.pass_on_tie(sit, tie),
        }
        self.source = Source::Rules;
    }

    fn pass_on_group(&mut self, sit: Sit, group: Group) {
        let (name, low) = (group.name(), group.low());
        let on = &[group];
        let (order, fash) = (Mover::Order, Mover::Fash);
        // A pay cut, and what is said where there was no pay left to cut.
        let cut = match sit {
            Sit::Curb => Some((" to the eviction", "Another family is out on the street.")),
            Sit::Hearing => Some((" to the county", "There was nothing left to cut.")),
            Sit::Outbreak => Some((
                " to the outbreak",
                "They worked through it. Some didn't get better.",
            )),
            Sit::Wildcat => Some((" in the walkout", "The temps lost alone.")),
            Sit::Goods => Some((" to the shortage", "")),
            _ => None,
        };
        if let Some((why, otherwise)) = cut {
            if !self.fall(group, why) && !otherwise.is_empty() {
                self.say(order, EventKind::Passed, on, None, || otherwise.to_owned());
            }
            return;
        }
        match sit {
            Sit::Hate => {
                self.add_recruits(group, 1);
                self.say(fash, EventKind::Passed, on, None, || {
                    "Plant workers blamed the temps, and the fascists signed one up.".to_owned()
                });
            }
            Sit::Fat => {
                self.add_pay(group, 1);
                self.say(order, EventKind::Passed, on, None, || {
                    "The union settled. Plant workers have one more reason to go along.".to_owned()
                });
            }
            Sit::Flood => {
                self.add_pay(group, 1);
                self.say(order, EventKind::Passed, on, None, || {
                    format!("The county pumped out the {low}. It gets the credit.")
                });
            }
            Sit::Church => {
                self.add_recruits(group, 1);
                self.say(fash, EventKind::Passed, on, None, || {
                    format!("The fascists rented the church by the {low}.")
                });
            }
            Sit::Rally => {
                self.add_recruits(group, 1);
                self.say(fash, EventKind::Passed, on, None, || {
                    format!("Nobody stood in their way, and the {low} saw it.")
                });
            }
            Sit::Killing => {
                self.expose(2);
                self.say(order, EventKind::Passed, on, None, || {
                    format!("{name}: the street burned and went quiet. They added you to the file anyway.")
                });
            }
            _ => {}
        }
    }

    fn pass_on_tie(&mut self, sit: Sit, tie: TieId) {
        let name = tie.name();
        let kind = self.board.tie(tie);
        let (mover, next, words) = match sit {
            Sit::Letter => (
                Mover::Order,
                (kind == TieKind::Solidarity).then_some(TieKind::FairTrade),
                format!("{name} believed the letter. The solidarity is gone."),
            ),
            Sit::Squeeze => (
                Mover::Order,
                (kind != TieKind::Solidarity).then_some(TieKind::LivesOff),
                "The rent went up. Homeowners live off tenants again.".to_owned(),
            ),
            _ => (
                Mover::Fash,
                match kind {
                    TieKind::FairTrade => Some(TieKind::SetAgainst),
                    TieKind::Solidarity => Some(TieKind::FairTrade),
                    _ => None,
                },
                format!("{name} fought over the last bed."),
            ),
        };
        if let Some(next) = next {
            self.board.set_tie(tie, next);
        }
        self.say(mover, EventKind::Passed, &[], Some(tie), || words);
    }

    /// What our answer changes.
    pub(crate) fn answer_situation(&mut self) {
        let Situation { sit, subject, .. } = self.situation;
        self.source = Source::Situation(sit);
        match subject {
            Subject::Group(subject) => {
                // Those we speak up for are not those who blame them.
                let group = if sit == Sit::Hate {
                    Group::Temps
                } else {
                    subject
                };
                match sit {
                    Sit::Flood | Sit::Church | Sit::Outbreak => self.add_programs(group, 1),
                    Sit::Rally => {
                        self.drop_recruits(group, 2);
                    }
                    Sit::Killing => self.add_members(group, 2),
                    _ => self.add_members(group, 1),
                }
                self.prove(group);
                if sit == Sit::Wildcat {
                    self.earn(1);
                }
                if sit == Sit::Goods {
                    self.fall(group, " to the shortage");
                }
            }
            Subject::Tie(tie) => {
                self.prove(tie.ends().0);
                self.prove(tie.ends().1);
                if sit == Sit::Letter && self.board.tie(tie) == TieKind::FairTrade {
                    self.turn_tie(tie, TieKind::Solidarity);
                }
            }
        }
        let (groups, tie) = match subject {
            Subject::Group(group) => (vec![group], None),
            Subject::Tie(tie) => (Vec::new(), Some(tie)),
        };
        self.say(Mover::Us, EventKind::Answer, &groups, tie, || {
            format!("{}: you answered.", sit.name())
        });
        self.source = Source::Rules;
    }

    /// The groups whose needle is held by nobody face the order again.
    pub(crate) fn settle(&mut self) {
        let mut back = Vec::new();
        for group in Group::ALL {
            let facing = self.board.at(group).facing;
            if facing == Facing::Order {
                continue;
            }
            let held = self.board.ties_of(group).any(|tie| {
                tie.kind == TieKind::Solidarity && self.board.at(tie.other).facing == facing
            }) || (facing == Facing::Us && self.board.meets(group));
            let state = self.board.at_mut(group);
            state.alone = if held { 0 } else { state.alone + 1 };
            if state.alone >= self.numbers.alone {
                back.push(group);
            }
        }
        if back.is_empty() {
            return;
        }
        for group in &back {
            self.face(*group, Facing::Order);
        }
        self.say(Mover::Order, EventKind::SwungBack, &back, None, || {
            let names: Vec<&str> = back.iter().map(|group| group.name()).collect();
            format!(
                "Nobody was holding them. {} face the order again.",
                names.join(" and ")
            )
        });
    }
}
