//! The six groups, the ties between them, and the count of who pulls on whom.

/// The most members, programs and fascist recruits one group holds, and the most it is paid.
pub const MEMBER_CAP: u8 = 3;
/// See [`MEMBER_CAP`].
pub const PROGRAM_CAP: u8 = 2;
/// See [`MEMBER_CAP`].
pub const RECRUIT_CAP: u8 = 3;
/// See [`MEMBER_CAP`].
pub const PAY_CAP: u8 = 4;

/// A group of households.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// They own the home they live in.
    Homeowners,
    /// They hold the steady jobs at the plant.
    Plant,
    /// They rent.
    Tenants,
    /// They work the same line for less, by the week.
    Temps,
    /// Nobody hires them.
    ShutOut,
    /// They nurse, clean and mind.
    Care,
}

impl Group {
    /// Every group, in the order the board keeps them.
    pub const ALL: [Self; 6] = [
        Self::Homeowners,
        Self::Plant,
        Self::Tenants,
        Self::Temps,
        Self::ShutOut,
        Self::Care,
    ];

    /// What they are called at the head of a sentence.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Homeowners => "Homeowners",
            Self::Plant => "Plant workers",
            Self::Tenants => "Tenants",
            Self::Temps => "Temps",
            Self::ShutOut => "Shut out",
            Self::Care => "Care workers",
        }
    }

    /// What they are called inside a sentence.
    #[must_use]
    pub const fn low(self) -> &'static str {
        match self {
            Self::Homeowners => "homeowners",
            Self::Plant => "plant workers",
            Self::Tenants => "tenants",
            Self::Temps => "temps",
            Self::ShutOut => "shut out",
            Self::Care => "care workers",
        }
    }

    /// What the order pays them when a game opens.
    #[must_use]
    pub const fn opening_pay(self) -> u8 {
        match self {
            Self::Homeowners | Self::Plant | Self::Care => 2,
            Self::Tenants | Self::Temps => 1,
            Self::ShutOut => 0,
        }
    }

    /// Whether they have anything to lose. The fascists recruit nobody who hasn't.
    #[must_use]
    pub const fn has_to_lose(self) -> bool {
        !matches!(self, Self::ShutOut)
    }

    /// Whether they have a boss to walk out on.
    #[must_use]
    pub const fn works(self) -> bool {
        matches!(self, Self::Plant | Self::Temps | Self::Care)
    }
}

/// Which way a group faces: whom a tie of solidarity with them pulls for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Facing {
    /// The order. Every group faces it until somebody turns them.
    #[default]
    Order,
    /// Us.
    Us,
    /// The fascists.
    Fash,
}

/// Where a group stands: with whoever pulls hardest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// With us.
    Us,
    /// With the order.
    Order,
    /// With the fascists.
    Fash,
    /// Two pull as hard as each other.
    Torn,
}

/// What one tie does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TieKind {
    /// The first lives off the second.
    LivesOff,
    /// They are set against each other.
    SetAgainst,
    /// They deal as equals, and no more.
    FairTrade,
    /// They stand with each other.
    Solidarity,
}

impl TieKind {
    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LivesOff => "lives off",
            Self::SetAgainst => "set against",
            Self::FairTrade => "fair trade",
            Self::Solidarity => "solidarity",
        }
    }
}

/// One of the nine ties, by its place on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TieId(u8);

const ENDS: [(Group, Group); 9] = [
    (Group::Homeowners, Group::Tenants),
    (Group::Plant, Group::Temps),
    (Group::Homeowners, Group::Plant),
    (Group::Plant, Group::Care),
    (Group::Tenants, Group::Temps),
    (Group::Tenants, Group::ShutOut),
    (Group::Temps, Group::ShutOut),
    (Group::Temps, Group::Care),
    (Group::ShutOut, Group::Care),
];

impl TieId {
    /// Every tie.
    pub const ALL: [Self; 9] = [
        Self(0),
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
        Self(8),
    ];
    /// The tie of the homeowners and the tenants.
    pub const RENT: Self = Self(0);
    /// The tie of the plant workers and the temps.
    pub const TIERS: Self = Self(1);
    /// The tie of the temps and the care workers.
    pub const CREWS: Self = Self(7);

    /// Its place in [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The two groups it joins. In [`TieKind::LivesOff`] the first lives off the second.
    #[must_use]
    pub const fn ends(self) -> (Group, Group) {
        ENDS[self.0 as usize]
    }

    /// Whether `group` is at one end.
    #[must_use]
    pub fn joins(self, group: Group) -> bool {
        let (a, b) = self.ends();
        a == group || b == group
    }

    /// The end that is not `group`.
    #[must_use]
    pub fn other(self, group: Group) -> Group {
        let (a, b) = self.ends();
        if a == group {
            b
        } else {
            a
        }
    }

    /// Both ends, at the head of a sentence.
    #[must_use]
    pub fn name(self) -> String {
        let (a, b) = self.ends();
        format!("{} and {}", a.name(), b.low())
    }
}

/// A tie as one group finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tied {
    /// Which tie.
    pub id: TieId,
    /// What it does.
    pub kind: TieKind,
    /// The group at its other end.
    pub other: Group,
}

/// What stands with one group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupState {
    /// What the order pays them.
    pub pay: u8,
    /// Our members among them.
    pub members: u8,
    /// Our programs that feed or heal them.
    pub programs: u8,
    /// The fascists' recruits among them.
    pub recruits: u8,
    /// Whether something was shown to them, so that study is more than talk.
    pub proof: bool,
    /// Whether we asked around, so that the odds of a fight there can be read.
    pub known: bool,
    /// Whether a bail fund waits there.
    pub bail: bool,
    /// Which way they face.
    pub facing: Facing,
    /// Turns they have faced that way with nobody to hold them.
    pub alone: u8,
}

/// What each side pulls on one group with, part by part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pull {
    /// Our members.
    pub members: u8,
    /// Our programs.
    pub programs: u8,
    /// Ties of solidarity that face us.
    pub solidarity: u8,
    /// Whether they meet in an assembly: 0 or 1.
    pub assembly: u8,
    /// Whether they face us: 0 or 1.
    pub facing_us: u8,
    /// What the order pays them.
    pub pay: u8,
    /// Those they live off.
    pub living_off: u8,
    /// The fascists' recruits.
    pub recruits: u8,
    /// Those they are set against.
    pub grudges: u8,
    /// Ties of solidarity that face the fascists.
    pub turned: u8,
    /// Whether they face the fascists: 0 or 1.
    pub facing_fash: u8,
}

impl Pull {
    /// All that pulls for us.
    #[must_use]
    pub const fn us(&self) -> u8 {
        self.members + self.programs + self.solidarity + self.assembly + self.facing_us
    }

    /// All that pulls for the order.
    #[must_use]
    pub const fn order(&self) -> u8 {
        self.pay + self.living_off
    }

    /// All that pulls for the fascists.
    #[must_use]
    pub const fn fash(&self) -> u8 {
        self.recruits + self.grudges + self.turned + self.facing_fash
    }
}

/// The groups, their ties and the assemblies, at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    groups: [GroupState; 6],
    ties: [TieKind; 9],
    /// Each assembly: three groups or more under one roof.
    pub assemblies: Vec<Vec<Group>>,
}

impl Board {
    pub(crate) fn opening(sour: [TieKind; 5]) -> Self {
        let mut ties = [TieKind::FairTrade; 9];
        ties[0] = TieKind::LivesOff;
        ties[1] = TieKind::LivesOff;
        ties[4..].copy_from_slice(&sour);
        Self {
            groups: Group::ALL.map(|group| GroupState {
                pay: group.opening_pay(),
                ..GroupState::default()
            }),
            ties,
            assemblies: Vec::new(),
        }
    }

    /// One group.
    #[must_use]
    pub const fn at(&self, group: Group) -> &GroupState {
        &self.groups[group as usize]
    }

    pub(crate) const fn at_mut(&mut self, group: Group) -> &mut GroupState {
        &mut self.groups[group as usize]
    }

    /// What a tie does now.
    #[must_use]
    pub const fn tie(&self, tie: TieId) -> TieKind {
        self.ties[tie.index()]
    }

    pub(crate) const fn set_tie(&mut self, tie: TieId, kind: TieKind) {
        self.ties[tie.index()] = kind;
    }

    /// The ties of a group.
    pub fn ties_of(&self, group: Group) -> impl Iterator<Item = Tied> + '_ {
        TieId::ALL
            .into_iter()
            .filter(move |tie| tie.joins(group))
            .map(move |id| Tied {
                id,
                kind: self.tie(id),
                other: id.other(group),
            })
    }

    /// How many ties of `kind` a group has.
    #[must_use]
    pub fn count(&self, group: Group, kind: TieKind) -> u8 {
        self.ties_of(group)
            .map(|tie| u8::from(tie.kind == kind))
            .sum()
    }

    /// Whether we have a member there.
    #[must_use]
    pub const fn ours(&self, group: Group) -> bool {
        self.at(group).members > 0
    }

    /// Whether they meet in an assembly.
    #[must_use]
    pub fn meets(&self, group: Group) -> bool {
        self.assemblies.iter().any(|roof| roof.contains(&group))
    }

    /// Which way a tie pulls. Living off somebody is the order's, a grudge is the fascists',
    /// and solidarity is whoever's its two ends face: ours once one of them has studied, and
    /// nobody's while both still face the order or they face opposite ways.
    #[must_use]
    pub fn carries(&self, tie: TieId) -> Option<Facing> {
        match self.tie(tie) {
            TieKind::LivesOff => Some(Facing::Order),
            TieKind::SetAgainst => Some(Facing::Fash),
            TieKind::FairTrade => None,
            TieKind::Solidarity => {
                let (a, b) = tie.ends();
                let ends = [self.at(a).facing, self.at(b).facing];
                match (ends.contains(&Facing::Us), ends.contains(&Facing::Fash)) {
                    (true, false) => Some(Facing::Us),
                    (false, true) => Some(Facing::Fash),
                    _ => None,
                }
            }
        }
    }

    /// What each side pulls on a group with.
    #[must_use]
    pub fn pull(&self, group: Group) -> Pull {
        let state = self.at(group);
        let mut pull = Pull {
            members: state.members,
            programs: state.programs,
            assembly: u8::from(self.meets(group)),
            facing_us: u8::from(state.facing == Facing::Us),
            pay: state.pay,
            recruits: state.recruits,
            ..Pull::default()
        };
        for tie in self.ties_of(group) {
            match (tie.kind, self.carries(tie.id)) {
                (TieKind::Solidarity, Some(Facing::Us)) => pull.solidarity += 1,
                (TieKind::Solidarity, Some(Facing::Fash)) => pull.turned += 1,
                (TieKind::LivesOff, _) if tie.id.ends().0 == group => pull.living_off += 1,
                (TieKind::SetAgainst, _) => pull.grudges += 1,
                _ => {}
            }
        }
        if group.has_to_lose() {
            pull.facing_fash = u8::from(state.facing == Facing::Fash);
        } else {
            pull.grudges = 0;
            pull.turned = 0;
        }
        pull
    }

    /// Where a group stands.
    #[must_use]
    pub fn stand(&self, group: Group) -> Stand {
        let pull = self.pull(group);
        let (us, order, fash) = (pull.us(), pull.order(), pull.fash());
        if us > order && us > fash {
            Stand::Us
        } else if fash > order && fash > us {
            Stand::Fash
        } else if order > us && order > fash {
            Stand::Order
        } else {
            Stand::Torn
        }
    }

    /// The largest set of groups that stand with us and hold each other, by solidarity or in an
    /// assembly.
    #[must_use]
    pub fn web(&self) -> Vec<Group> {
        let ours: Vec<Group> = Group::ALL
            .into_iter()
            .filter(|group| self.stand(*group) == Stand::Us)
            .collect();
        let mut seen: Vec<Group> = Vec::new();
        let mut best: Vec<Group> = Vec::new();
        for start in &ours {
            if seen.contains(start) {
                continue;
            }
            let mut piece = vec![*start];
            let mut at = 0;
            while let Some(group) = piece.get(at).copied() {
                at += 1;
                let roofed = self
                    .assemblies
                    .iter()
                    .filter(|roof| roof.contains(&group))
                    .flatten()
                    .copied();
                let tied = self
                    .ties_of(group)
                    .filter(|tie| tie.kind == TieKind::Solidarity)
                    .map(|tie| tie.other);
                let next: Vec<Group> = roofed.chain(tied).collect();
                for found in next {
                    if ours.contains(&found) && !piece.contains(&found) {
                        piece.push(found);
                    }
                }
            }
            seen.extend(&piece);
            if piece.len() > best.len() {
                best = piece;
            }
        }
        best.sort_unstable();
        best
    }

    /// Who would come to an assembly that `group` calls: itself and each neighbour we are in
    /// that doesn't live off it, or it off them, and isn't set against it.
    #[must_use]
    pub fn roof(&self, group: Group) -> Vec<Group> {
        if !self.ours(group) {
            return Vec::new();
        }
        let near = self
            .ties_of(group)
            .filter(|tie| matches!(tie.kind, TieKind::FairTrade | TieKind::Solidarity))
            .map(|tie| tie.other)
            .filter(|other| self.ours(*other));
        std::iter::once(group).chain(near).collect()
    }

    /// Whether something was shown to one side of a tie or the other.
    #[must_use]
    pub fn shown(&self, tie: TieId) -> bool {
        let (a, b) = tie.ends();
        self.at(a).proof || self.at(b).proof
    }
}
