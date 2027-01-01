//! The figures a modder changes in a new national game: the `.toml` files of a mods folder (ADR460). They follow
//! the game's own defines in the captured policy, each under its file's name, so an opened campaign and its replay
//! read the captured figures, never what the folder holds later.
use super::mods::ModFolderError;
use crate::national_economy::{self, StockTable};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The extension of a mod's file of figures.
pub const MOD_FIGURES_EXTENSION: &str = "toml";

/// One file of figures: its name in the folder and the tables it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModFigures {
    name: String,
    tables: Tables,
}

/// The tables a mod may change. A table joins this list with its own checks, so a mod's mistake is told by its
/// file and its row.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tables {
    stocks_by_trade: Stocks,
}

/// The rows of `[stocks_by_trade]` a mod changes; a trade left out keeps the game's figure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
struct Stocks {
    supplies_bps: BTreeMap<String, u64>,
    finished_bps: BTreeMap<String, u64>,
}

/// A file as the captured policy holds it: a row of `[[mod_figures]]`.
#[derive(Serialize)]
struct Captured<'a> {
    mod_figures: [CapturedFile<'a>; 1],
}
#[derive(Serialize)]
struct CapturedFile<'a> {
    file: &'a str,
    #[serde(flatten)]
    tables: &'a Tables,
}

impl ModFigures {
    /// Read one file.
    ///
    /// # Errors
    /// `Content` for text that is not TOML, a table a mod may not change, no figure at all, an unknown trade and a
    /// figure out of its bounds.
    pub(super) fn read(name: String, text: &str) -> Result<Self, ModFolderError> {
        let refused = |name: &str, detail: String| ModFolderError::Content {
            name: name.to_owned(),
            detail,
        };
        let tables: Tables = match toml::from_str(text) {
            Ok(tables) => tables,
            Err(error) => return Err(refused(&name, error.message().to_owned())),
        };
        let figures = Self { name, tables };
        if figures.rows().next().is_none() {
            return Err(refused(&figures.name, "changes no figure".to_owned()));
        }
        let wrong = figures
            .rows()
            .find_map(|(table, trade, bps)| national_economy::refused_stock(table, trade, bps));
        match wrong {
            Some(detail) => Err(refused(&figures.name, detail)),
            None => Ok(figures),
        }
    }

    /// The file's name in the mods folder.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    fn rows(&self) -> impl Iterator<Item = (StockTable, &str, u64)> {
        let stocks = &self.tables.stocks_by_trade;
        [
            (StockTable::Supplies, &stocks.supplies_bps),
            (StockTable::Finished, &stocks.finished_bps),
        ]
        .into_iter()
        .flat_map(|(table, rows)| {
            rows.iter()
                .map(move |(trade, bps)| (table, trade.as_str(), *bps))
        })
    }
}

/// Refuse two files that change one figure: neither could be told from the other's.
///
/// # Errors
/// `Content`, on the later file.
pub(super) fn refuse_shared_rows(files: &[ModFigures]) -> Result<(), ModFolderError> {
    let mut seen = BTreeSet::new();
    for file in files {
        for (table, trade, _) in file.rows() {
            if !seen.insert((table, trade)) {
                return Err(ModFolderError::Content {
                    name: file.name.clone(),
                    detail: format!("{}.{trade} is changed by another mod too", table.key()),
                });
            }
        }
    }
    Ok(())
}

/// The game's defines with every file of figures after them.
///
/// # Errors
/// `Content` for a file that does not write back as TOML.
pub(super) fn compose(files: &[ModFigures], defines: &[u8]) -> Result<Vec<u8>, ModFolderError> {
    let mut captured = defines.to_vec();
    for file in files {
        let row = Captured {
            mod_figures: [CapturedFile {
                file: &file.name,
                tables: &file.tables,
            }],
        };
        let text = toml::to_string(&row).map_err(|error| ModFolderError::Content {
            name: file.name.clone(),
            detail: error.to_string(),
        })?;
        captured.push(b'\n');
        captured.extend_from_slice(text.as_bytes());
    }
    Ok(captured)
}
