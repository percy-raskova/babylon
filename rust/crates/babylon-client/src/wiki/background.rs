//! County background text adapted from the English Wikipedia (Director ruling of 2026-12-14).
//!
//! The set is CC BY-SA 4.0, kept apart from the game's CC0 content in
//! `wiki-content/counties-wikipedia/`, and every use names its article, its revision and the
//! licence. It is real-world record, never game state: no card reads it and it states no
//! figure of the campaign.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

/// One file of the imported set, as `tools/import_county_wikipedia.py` writes it.
#[derive(Deserialize)]
struct CountySet {
    counties: BTreeMap<String, Article>,
}

/// One county's shortened article lead and what its credit names.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Article {
    /// The article's title.
    pub title: String,
    /// The revision the text was read from.
    pub revision: String,
    /// The article's address.
    pub url: String,
    /// The article's lead, shortened.
    pub text: String,
}

impl Article {
    /// The credit line the page shows under the text.
    #[must_use]
    pub fn credit(&self) -> String {
        format!(
            "Adapted from the Wikipedia article \u{201c}{}\u{201d} (revision {}, {}), shortened. CC BY-SA 4.0.",
            self.title, self.revision, self.url
        )
    }
}

/// The set's two files, split by state code.
const FILES: [&str; 2] = [
    include_str!("../../wiki-content/counties-wikipedia/counties-01-29.json"),
    include_str!("../../wiki-content/counties-wikipedia/counties-30-72.json"),
];

/// Characters of the imported text that draw nothing: a word joiner and a zero-width no-break
/// space, which Wikipedia's pronunciation and coordinate templates leave in four leads. The
/// page's body face lacks the word joiner, so a page would draw an empty box for it. No letter
/// and no accent is among them.
const DRAWS_NOTHING: [char; 2] = ['\u{2060}', '\u{feff}'];

static COUNTIES: LazyLock<BTreeMap<String, Article>> = LazyLock::new(|| {
    FILES
        .iter()
        .flat_map(|file| {
            serde_json::from_str::<CountySet>(file)
                .unwrap_or_else(|error| panic!("a compiled-in county file does not parse: {error}"))
                .counties
        })
        .map(|(fips, mut article)| {
            article
                .text
                .retain(|character| !DRAWS_NOTHING.contains(&character));
            (fips, article)
        })
        .collect()
});

/// The background of the county with this five-digit FIPS code, when the set holds one.
#[must_use]
pub fn county(fips: &str) -> Option<&'static Article> {
    COUNTIES.get(fips)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::county;

    #[test]
    fn wayne_county_has_its_article_and_a_credit_naming_the_licence() {
        let wayne = county("26163").expect("Wayne County, Michigan is in the set");
        assert_eq!(wayne.title, "Wayne County, Michigan");
        assert!(wayne.text.contains("Michigan"), "{}", wayne.text);
        let credit = wayne.credit();
        assert!(credit.contains("CC BY-SA 4.0"), "{credit}");
        assert!(credit.contains(&wayne.revision), "{credit}");
    }

    #[test]
    fn no_county_text_holds_a_character_that_draws_nothing() {
        // Four leads hold a word joiner or a zero-width no-break space, from Wikipedia's
        // pronunciation and coordinate templates. Neither draws anything, and the page's
        // body face lacks the word joiner, so neither reaches a page.
        for (fips, article) in &*super::COUNTIES {
            assert!(
                !article.text.contains(['\u{2060}', '\u{feff}']),
                "{fips} holds a character that draws nothing: {:?}",
                article.text
            );
        }
        let aroostook = county("23003").expect("Aroostook County, Maine is in the set");
        assert!(
            aroostook.text.contains("-RUU-"),
            "the respelling keeps its letters: {}",
            aroostook.text
        );
    }

    #[test]
    fn every_county_on_the_map_has_text() {
        let map: Value = serde_json::from_str(include_str!(
            "../../../../../assets/map/county_palette.json"
        ))
        .expect("the map's county list parses");
        let counties = map["counties"].as_array().expect("a list of counties");
        assert_eq!(counties.len(), 3222);
        for entry in counties {
            let fips = entry["fips"].as_str().expect("a FIPS code");
            let article = county(fips).unwrap_or_else(|| panic!("no background for {fips}"));
            assert!(!article.text.is_empty(), "{fips}");
        }
    }
}
