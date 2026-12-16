//! Page templates: the baseline text of a page kind, with its cards placed in it (PER-413).
//!
//! Each page kind has one template under `templates/`. It is baseline text written once, with
//! `{{ card("<card kind>") }}` where a card's rows go, and three values: `title`, `view` and
//! `period`. Rendering is strict: an unknown value, a card the kind does not serve, or a card
//! placed twice fails loudly. A card a template does not place follows the text, in registry
//! order, so no card is lost when a card is added and the template is not yet updated.

use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_persistence::observer_reader::ObserverVisibility;
use babylon_persistence::ArchiveSubjectKind;
use minijinja::{context, Environment, Error, ErrorKind, UndefinedBehavior};

use super::background::{self, Article};
use super::card;

/// The separator around a card's place in rendered text. It cannot appear in authored text.
const MARK: char = '\u{1e}';

/// One block of a rendered page, in page order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageBlock {
    /// A paragraph of baseline text.
    Text(String),
    /// The place of the card of this kind.
    Card(&'static str),
}

/// What a page template is rendered with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageContext {
    /// The page's title, as the Archive page names its subject.
    pub title: String,
    /// The view the page shows.
    pub visibility: ObserverVisibility,
    /// The committed period the page reads.
    pub period: u64,
    /// The subject's id: for a county, its five-digit FIPS code.
    pub subject_id: String,
}

/// Why a page template did not render.
#[derive(Debug)]
pub struct TemplateError(String);

impl Display for TemplateError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "page template failed: {}", self.0)
    }
}

impl std::error::Error for TemplateError {}

/// The template source of a page kind.
const fn source(kind: ArchiveSubjectKind) -> &'static str {
    match kind {
        ArchiveSubjectKind::County => include_str!("templates/county.md.j2"),
        ArchiveSubjectKind::Organization => include_str!("templates/organization.md.j2"),
        ArchiveSubjectKind::Place => include_str!("templates/place.md.j2"),
        ArchiveSubjectKind::Workplace => include_str!("templates/workplace.md.j2"),
    }
}

/// Renders the page of `kind` into blocks: the template's text and card places, then every card
/// of the kind the template did not place.
///
/// # Errors
///
/// When the template names an unknown value, names a card the kind does not serve, or places a
/// card twice.
pub fn render(
    kind: ArchiveSubjectKind,
    page: &PageContext,
) -> Result<Vec<PageBlock>, TemplateError> {
    let served: Vec<&'static str> = card::cards_for(kind)
        .map(|spec| spec.kind.as_str())
        .collect();
    let mut environment = Environment::empty();
    environment.set_undefined_behavior(UndefinedBehavior::Strict);
    let names = served.clone();
    environment.add_function("card", move |name: String| -> Result<String, Error> {
        let Some(found) = names.iter().copied().find(|served| *served == name) else {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                format!("no card {name:?} serves this page kind"),
            ));
        };
        Ok(format!("{MARK}{found}{MARK}"))
    });
    environment
        .add_template(kind.as_str(), source(kind))
        .map_err(|error| TemplateError(error.to_string()))?;
    let view = match page.visibility {
        ObserverVisibility::FullObserver => "full observer view",
        ObserverVisibility::KnownPreview => "known-only view",
    };
    let background = match kind {
        ArchiveSubjectKind::County => background::county(&page.subject_id),
        _ => None,
    };
    let rendered = environment
        .get_template(kind.as_str())
        .and_then(|template| {
            template.render(context! {
                title => page.title.as_str(),
                view => view,
                period => page.period,
                background => background.map_or("", |article| article.text.as_str()),
                credit => background.map(Article::credit).unwrap_or_default(),
            })
        })
        .map_err(|error| TemplateError(error.to_string()))?;
    let mut blocks = split(&rendered, &served);
    let mut placed = BTreeSet::new();
    for block in &blocks {
        if let PageBlock::Card(name) = block {
            if !placed.insert(*name) {
                return Err(TemplateError(format!("card {name:?} is placed twice")));
            }
        }
    }
    blocks.extend(
        served
            .iter()
            .filter(|name| !placed.contains(*name))
            .map(|name| PageBlock::Card(name)),
    );
    Ok(blocks)
}

/// Splits rendered text into paragraphs and card places.
fn split(rendered: &str, served: &[&'static str]) -> Vec<PageBlock> {
    let mut blocks = Vec::new();
    for (index, part) in rendered.split(MARK).enumerate() {
        if index % 2 == 1 {
            if let Some(name) = served.iter().copied().find(|served| *served == part) {
                blocks.push(PageBlock::Card(name));
            }
            continue;
        }
        blocks.extend(
            part.split("\n\n")
                .map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|paragraph| !paragraph.is_empty())
                .map(PageBlock::Text),
        );
    }
    blocks
}

#[cfg(test)]
mod tests {
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchiveSubjectKind;

    use super::{render, split, PageBlock, PageContext};
    use crate::wiki::card;

    const KINDS: [ArchiveSubjectKind; 4] = [
        ArchiveSubjectKind::County,
        ArchiveSubjectKind::Organization,
        ArchiveSubjectKind::Place,
        ArchiveSubjectKind::Workplace,
    ];

    fn page() -> PageContext {
        PageContext {
            title: "Wayne County".into(),
            visibility: ObserverVisibility::KnownPreview,
            period: 4,
            subject_id: "26163".into(),
        }
    }

    #[test]
    fn every_kind_renders_its_text_and_every_card_it_serves_exactly_once() {
        for kind in KINDS {
            let blocks = render(kind, &page()).unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            assert!(
                matches!(blocks.first(), Some(PageBlock::Text(text)) if text.starts_with("Wayne County")),
                "{kind:?} opens with baseline text naming the subject"
            );
            let mut cards: Vec<&str> = blocks
                .iter()
                .filter_map(|block| match block {
                    PageBlock::Card(name) => Some(*name),
                    PageBlock::Text(_) => None,
                })
                .collect();
            let mut served: Vec<&str> = card::cards_for(kind)
                .map(|spec| spec.kind.as_str())
                .collect();
            cards.sort_unstable();
            served.sort_unstable();
            assert_eq!(cards, served, "{kind:?}");
        }
    }

    #[test]
    fn the_county_page_carries_its_wikipedia_background_and_its_credit() {
        let blocks = render(ArchiveSubjectKind::County, &page()).expect("the county page renders");
        let texts: Vec<&str> = blocks
            .iter()
            .filter_map(|block| match block {
                PageBlock::Text(text) => Some(text.as_str()),
                PageBlock::Card(_) => None,
            })
            .collect();
        assert!(texts
            .iter()
            .any(|text| text.starts_with("Adapted from the Wikipedia article")));
        assert!(
            texts.iter().any(|text| text.contains("Detroit")),
            "{texts:?}"
        );
    }

    #[test]
    fn the_county_page_names_its_view_and_period() {
        let blocks = render(ArchiveSubjectKind::County, &page()).expect("the county page renders");
        let PageBlock::Text(first) = &blocks[0] else {
            panic!("text first");
        };
        assert!(
            first.contains("known-only view shows of it in period 4"),
            "{first}"
        );
    }

    #[test]
    fn split_keeps_text_and_card_places_in_order() {
        let blocks = split(
            "Opening words.\n\n\u{1e}a\u{1e}\n\nClosing words.",
            &["a", "b"],
        );
        assert_eq!(
            blocks,
            vec![
                PageBlock::Text("Opening words.".into()),
                PageBlock::Card("a"),
                PageBlock::Text("Closing words.".into()),
            ]
        );
    }
}
