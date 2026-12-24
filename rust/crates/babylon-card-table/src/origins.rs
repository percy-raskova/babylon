//! How we started: dealt at random, it sets the first group, three cards and the first problem.

use crate::board::{Facing, Group, TieId, TieKind};
use crate::cards::CardId;
use crate::game::Game;

/// The cards every start has.
pub(crate) const CORE: [CardId; 9] = [
    CardId::Doors,
    CardId::Breakfast,
    CardId::Study,
    CardId::Truce,
    CardId::Ask,
    CardId::Walkout,
    CardId::Refuse,
    CardId::March,
    CardId::RunOut,
];

/// The deck of a game with no start of its own.
pub(crate) const PLAIN: [CardId; 12] = [
    CardId::Doors,
    CardId::Doors,
    CardId::Breakfast,
    CardId::Study,
    CardId::Study,
    CardId::Truce,
    CardId::Hat,
    CardId::Ask,
    CardId::Walkout,
    CardId::Refuse,
    CardId::March,
    CardId::March,
];

/// How we started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// A tenants' union that won a repair.
    TenantsUnion,
    /// A free clinic.
    Clinic,
    /// Two crews that walk out together.
    ShopCommittee,
    /// People who read, and fed nobody.
    ReadingCircle,
    /// People who walk others home.
    BlockPatrol,
}

impl Origin {
    /// Every start.
    pub const ALL: [Self; 5] = [
        Self::TenantsUnion,
        Self::Clinic,
        Self::ShopCommittee,
        Self::ReadingCircle,
        Self::BlockPatrol,
    ];

    /// Its short name in a record of a game.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::TenantsUnion => "union",
            Self::Clinic => "clinic",
            Self::ShopCommittee => "shop",
            Self::ReadingCircle => "reading",
            Self::BlockPatrol => "patrol",
        }
    }

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TenantsUnion => "Tenants' union",
            Self::Clinic => "Free clinic",
            Self::ShopCommittee => "Shop committee",
            Self::ReadingCircle => "Reading circle",
            Self::BlockPatrol => "Block patrol",
        }
    }

    /// What it means for the first turns.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::TenantsUnion => {
                "You won a repair together last winter. The tenants have seen you fight."
            }
            Self::Clinic => "You opened a free clinic before you had a name.",
            Self::ShopCommittee => {
                "Two crews already walk out together. Nobody has studied yet, so the tie pulls for nobody."
            }
            Self::ReadingCircle => {
                "You've read everything and fed nobody. They face you, and they'll face the order again in two turns."
            }
            Self::BlockPatrol => {
                "You walk people home at night. The State has a file on you, and the fascists hold a hall nearby."
            }
        }
    }

    /// The groups it can start with.
    pub(crate) const fn groups(self) -> &'static [Group] {
        match self {
            Self::TenantsUnion => &[Group::Tenants],
            Self::Clinic => &[Group::Care, Group::ShutOut],
            Self::ShopCommittee => &[Group::Temps, Group::Care],
            Self::ReadingCircle => &[Group::Tenants, Group::Temps, Group::Care, Group::ShutOut],
            Self::BlockPatrol => &[Group::Tenants, Group::ShutOut],
        }
    }

    /// The cards it adds to [`CORE`].
    pub(crate) const fn cards(self) -> [CardId; 3] {
        match self {
            Self::TenantsUnion => [CardId::Refuse, CardId::Doors, CardId::Bail],
            Self::Clinic => [CardId::Clinic, CardId::Kitchen, CardId::Hat],
            Self::ShopCommittee => [CardId::Walkout, CardId::March, CardId::Bail],
            Self::ReadingCircle => [CardId::School, CardId::TeachIn, CardId::Paper],
            Self::BlockPatrol => [CardId::RunOut, CardId::Leak, CardId::Scatter],
        }
    }

    /// Sets the board for it, once its group has its first member.
    pub(crate) fn set(self, game: &mut Game, group: Group) {
        match self {
            Self::TenantsUnion => {
                game.prove(group);
                game.board.at_mut(group).known = true;
            }
            Self::Clinic => {
                game.add_programs(group, 1);
                game.prove(group);
                game.board.at_mut(group).members = 2;
            }
            Self::ShopCommittee => game.board.set_tie(TieId::CREWS, TieKind::Solidarity),
            Self::ReadingCircle => {
                game.face(group, Facing::Us);
                game.board.at_mut(group).members = 2;
            }
            Self::BlockPatrol => {
                game.board.at_mut(group).known = true;
                game.prove(group);
                game.board.at_mut(group).members = 2;
                game.exposure = 1;
                let near = if group == Group::ShutOut {
                    Group::Temps
                } else {
                    Group::Homeowners
                };
                game.board.at_mut(near).recruits = 3;
            }
        }
    }
}
