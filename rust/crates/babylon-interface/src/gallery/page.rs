//! The gallery's pages: which there are, how to open one, how to leave it.

use std::error::Error;
use std::fmt::{Display, Formatter, Result as FmtResult};

use bevy::prelude::{Commands, Component, Entity};

use super::{cards, dialogs, menus, parts, rent, tables};
use crate::theme::{InterfaceFonts, Theme};

/// One page of the gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GalleryPage {
    /// The small parts: the HUD bar, the cards, the wells, the keys and the hints.
    Parts,
    /// A plate and a card in each state, and a menu list.
    Menus,
    /// A menu dialog over a scrim, and a critical statement dialog in its place.
    Dialogs,
    /// A card of every kind, the backs and the glyphs.
    Cards,
    /// Φ, the sign of imperial rent, in made-up readings and at every size.
    Rent,
    /// A table with rows to press, and a figure over time.
    Tables,
}

/// The name of a page that does not exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownPage(String);

impl Display for UnknownPage {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(
            formatter,
            "unknown page {}: the pages are {}",
            self.0,
            GalleryPage::names().join(", ")
        )
    }
}

impl Error for UnknownPage {}

impl GalleryPage {
    /// Every page, in the order of the keys `1` to `6`.
    pub const ALL: [Self; 6] = [
        Self::Parts,
        Self::Menus,
        Self::Dialogs,
        Self::Cards,
        Self::Rent,
        Self::Tables,
    ];

    /// The page's name on the command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Parts => "parts",
            Self::Menus => "menus",
            Self::Dialogs => "dialogs",
            Self::Cards => "cards",
            Self::Rent => "rent",
            Self::Tables => "tables",
        }
    }

    /// The names of every page, in order.
    #[must_use]
    pub fn names() -> Vec<&'static str> {
        Self::ALL.iter().map(|page| page.name()).collect()
    }

    /// The page called `name`.
    ///
    /// # Errors
    ///
    /// Returns [`UnknownPage`] when no page has that name.
    pub fn parse(name: &str) -> Result<Self, UnknownPage> {
        Self::ALL
            .into_iter()
            .find(|page| page.name() == name)
            .ok_or_else(|| UnknownPage(name.to_owned()))
    }
}

/// The marker of every root a page spawns. A page is whatever hangs from the
/// entities that carry it: the page root and, on the dialogs page, the dialog's
/// root, which is a UI root and not a child of the page root.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct PageRoot;

/// Spawns `page` and returns its roots, each marked [`PageRoot`].
pub fn show(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    page: GalleryPage,
) -> Vec<Entity> {
    let roots = match page {
        GalleryPage::Parts => vec![parts::spawn(commands, *theme, fonts)],
        GalleryPage::Menus => vec![menus::spawn(commands, *theme, fonts)],
        GalleryPage::Dialogs => dialogs::spawn(commands, *theme, fonts),
        GalleryPage::Cards => vec![cards::spawn(commands, *theme)],
        GalleryPage::Rent => vec![rent::spawn(commands, *theme, fonts)],
        GalleryPage::Tables => vec![tables::spawn(commands, *theme, fonts)],
    };
    for root in &roots {
        commands.entity(*root).insert(PageRoot);
    }
    roots
}

/// Despawns every root of the page that is shown and spawns `page` in its place.
/// The despawn and the spawn are one command batch, so a dialog is gone before
/// the next one exists.
pub fn replace(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    current: impl IntoIterator<Item = Entity>,
    page: GalleryPage,
) -> Vec<Entity> {
    for root in current {
        commands.entity(root).despawn();
    }
    show(commands, theme, fonts, page)
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{App, Entity, With};

    use super::{GalleryPage, PageRoot};
    use crate::gallery::page;
    use crate::gallery::test_support;
    use crate::kit::test_support as kit_support;
    use crate::kit::DialogRoot;
    use crate::theme::Theme;

    #[test]
    fn the_names_are_the_pages_in_key_order() {
        assert_eq!(
            GalleryPage::names(),
            vec!["parts", "menus", "dialogs", "cards", "rent", "tables"]
        );
        for page in GalleryPage::ALL {
            assert_eq!(GalleryPage::parse(page.name()), Ok(page));
        }
    }

    #[test]
    fn an_unknown_name_is_an_error_that_names_it() {
        let error = GalleryPage::parse("attic").expect_err("there is no such page");
        let message = error.to_string();
        assert!(message.contains("attic"));
        assert!(message.contains("parts, menus, dialogs, cards, rent, tables"));
        assert!(GalleryPage::parse("").is_err());
        assert!(GalleryPage::parse("Parts").is_err());
    }

    /// Every entity of the page: its roots and all they hold.
    fn whole_page(app: &mut App) -> Vec<Entity> {
        let roots: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<PageRoot>>()
            .iter(app.world())
            .collect();
        let mut all = roots.clone();
        for root in roots {
            all.extend(kit_support::descendants(app.world(), root));
        }
        all
    }

    fn switch_to(app: &mut App, page: GalleryPage) {
        let current: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<PageRoot>>()
            .iter(app.world())
            .collect();
        kit_support::spawn_with(app, |commands, theme, fonts| {
            page::replace(commands, theme, fonts, current, page);
        });
        app.update();
    }

    #[test]
    fn the_page_switch_despawns_every_entity_of_the_old_page() {
        for first in GalleryPage::ALL {
            for second in GalleryPage::ALL {
                let mut app = test_support::page_app(Theme::play(), first);
                let old = whole_page(&mut app);
                assert!(old.len() > 1, "the page holds more than its root");
                switch_to(&mut app, second);
                for entity in old {
                    assert!(
                        app.world().get_entity(entity).is_err(),
                        "{entity:?} of {first:?} is left after the switch to {second:?}"
                    );
                }
                let roots = test_support::count::<PageRoot>(&mut app);
                let dialogs = test_support::count::<DialogRoot>(&mut app);
                match second {
                    GalleryPage::Parts
                    | GalleryPage::Menus
                    | GalleryPage::Cards
                    | GalleryPage::Rent
                    | GalleryPage::Tables => {
                        assert_eq!((roots, dialogs), (1, 0));
                    }
                    GalleryPage::Dialogs => assert_eq!((roots, dialogs), (2, 1)),
                }
            }
        }
    }
}
