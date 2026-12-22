//! Page templates: the baseline text of a page kind, with its cards placed in it (PER-413).
//!
//! Each page kind has one template under `templates/`. It is baseline text written once, with
//! `{{ card("<card kind>") }}` where a card's rows go, and three values: `title`, `view` and
//! `period`. `{{ full_view_card("<card kind>") }}` places a card that only the full view reads:
//! the text beside it states that limit, and the known-only page paints nothing in its place. A county page also has `background` and `credit`, and a class page has `tag`, the
//! tag of its class; each is empty on a page of another kind. Rendering is strict: an unknown value, a card the kind does not serve, or a card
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

/// What follows the first [`MARK`] of a card the template keeps for the full view.
const FULL_VIEW: char = '\u{1f}';

/// One block of a rendered page, in page order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageBlock {
    /// A paragraph of baseline text.
    Text(String),
    /// The place of the card of this kind.
    Card(&'static str),
    /// The place of a card of this kind that only the full view reads. The template's own text
    /// states that limit, so the known-only page paints nothing here while the card holds no
    /// rows.
    FullViewCard(&'static str),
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
    /// The subject's id: for a county, its five-digit FIPS code; for a class, the county's code
    /// and the class tag.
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
        ArchiveSubjectKind::Agency => include_str!("templates/agency.md.j2"),
        ArchiveSubjectKind::Class => include_str!("templates/class.md.j2"),
        ArchiveSubjectKind::County => include_str!("templates/county.md.j2"),
        ArchiveSubjectKind::Organization => include_str!("templates/organization.md.j2"),
        ArchiveSubjectKind::Place => include_str!("templates/place.md.j2"),
        ArchiveSubjectKind::Stoppage => include_str!("templates/stoppage.md.j2"),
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
    environment.add_function("card", move |name: String| place(&names, &name, ""));
    let names = served.clone();
    environment.add_function("full_view_card", move |name: String| {
        place(&names, &name, FULL_VIEW.encode_utf8(&mut [0; 4]))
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
    // The one template of the class kind serves every class tag.
    let tag = match kind {
        ArchiveSubjectKind::Class => page.subject_id.split_once('-').map_or("", |(_, tag)| tag),
        _ => "",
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
                tag => tag,
            })
        })
        .map_err(|error| TemplateError(error.to_string()))?;
    let mut blocks = split(&rendered, &served);
    let mut placed = BTreeSet::new();
    for block in &blocks {
        if let PageBlock::Card(name) | PageBlock::FullViewCard(name) = block {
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

/// The marked place of the card `name` in rendered text, or the failure when the page kind
/// serves no such card. `prefix` is empty, or [`FULL_VIEW`] for a card kept for the full view.
fn place(served: &[&'static str], name: &str, prefix: &str) -> Result<String, Error> {
    let Some(found) = served.iter().copied().find(|served| *served == name) else {
        return Err(Error::new(
            ErrorKind::InvalidOperation,
            format!("no card {name:?} serves this page kind"),
        ));
    };
    Ok(format!("{MARK}{prefix}{found}{MARK}"))
}

/// Splits rendered text into paragraphs and card places.
fn split(rendered: &str, served: &[&'static str]) -> Vec<PageBlock> {
    let mut blocks = Vec::new();
    for (index, part) in rendered.split(MARK).enumerate() {
        if index % 2 == 1 {
            let (name, full_view) = part
                .strip_prefix(FULL_VIEW)
                .map_or((part, false), |name| (name, true));
            if let Some(name) = served.iter().copied().find(|served| *served == name) {
                blocks.push(if full_view {
                    PageBlock::FullViewCard(name)
                } else {
                    PageBlock::Card(name)
                });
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

    const KINDS: [ArchiveSubjectKind; 7] = ArchiveSubjectKind::ALL;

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
                    PageBlock::Card(name) | PageBlock::FullViewCard(name) => Some(*name),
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
        let texts = texts(&blocks);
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

    fn texts(blocks: &[PageBlock]) -> Vec<&str> {
        blocks
            .iter()
            .filter_map(|block| match block {
                PageBlock::Text(text) => Some(text.as_str()),
                PageBlock::Card(_) | PageBlock::FullViewCard(_) => None,
            })
            .collect()
    }

    /// The cards a template keeps for the full view, in page order.
    fn full_view_cards(blocks: &[PageBlock]) -> Vec<&'static str> {
        blocks
            .iter()
            .filter_map(|block| match block {
                PageBlock::FullViewCard(name) => Some(*name),
                PageBlock::Text(_) | PageBlock::Card(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_template_that_keeps_a_card_for_the_full_view_states_that_limit_in_its_text() {
        for kind in KINDS {
            let subject_id = match kind {
                ArchiveSubjectKind::Class => "26163-proletariat",
                ArchiveSubjectKind::Stoppage => "90-3",
                _ => "26163",
            };
            let context = PageContext {
                subject_id: subject_id.into(),
                ..page()
            };
            let blocks = render(kind, &context).unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            let kept: &[&str] = match kind {
                ArchiveSubjectKind::Agency => &["agency-acts"],
                ArchiveSubjectKind::Class => &["class-standing", "class-ties"],
                ArchiveSubjectKind::Stoppage => &["stoppage-record"],
                ArchiveSubjectKind::County
                | ArchiveSubjectKind::Organization
                | ArchiveSubjectKind::Place
                | ArchiveSubjectKind::Workplace => &[],
            };
            assert_eq!(full_view_cards(&blocks), kept, "{kind:?}");
            let stated = texts(&blocks)
                .iter()
                .filter(|text| text.contains("in play; the full view does."))
                .count();
            assert_eq!(
                stated,
                usize::from(!kept.is_empty()),
                "{kind:?} states the limit of the known-only view once, where it keeps a card back"
            );
        }
    }

    #[test]
    fn the_class_page_says_that_its_counts_are_of_household_groups() {
        let context = PageContext {
            title: "Ownership of Wayne County".into(),
            subject_id: "26163-ownership".into(),
            ..page()
        };
        let blocks = render(ArchiveSubjectKind::Class, &context).expect("the class page renders");
        let paragraphs = texts(&blocks);
        assert!(
            paragraphs[0].contains("household groups"),
            "the page says what its counts count: {}",
            paragraphs[0]
        );
        for paragraph in &paragraphs[1..] {
            assert!(
                !paragraph
                    .replace("household group", "")
                    .contains("households"),
                "a count of the page is of household groups: {paragraph}"
            );
        }
    }

    #[test]
    fn split_tells_a_card_kept_for_the_full_view_from_a_card() {
        let blocks = split("\u{1e}\u{1f}a\u{1e}\u{1e}b\u{1e}", &["a", "b"]);
        assert_eq!(
            blocks,
            vec![PageBlock::FullViewCard("a"), PageBlock::Card("b")]
        );
    }

    #[test]
    fn the_class_template_serves_every_class_tag_with_its_own_paragraph() {
        use babylon_persistence::observer_reader::ClassRelation;

        let untagged = render(ArchiveSubjectKind::Class, &page()).expect("the class page renders");
        let mut seen = Vec::new();
        for relation in ClassRelation::ALL {
            let tagged = PageContext {
                title: "Labour aristocracy of Wayne County".into(),
                subject_id: format!("26163-{}", relation.tag()),
                ..page()
            };
            let blocks = render(ArchiveSubjectKind::Class, &tagged)
                .unwrap_or_else(|error| panic!("{relation:?}: {error}"));
            let paragraphs = texts(&blocks);
            assert_eq!(
                paragraphs.len(),
                texts(&untagged).len() + 1,
                "{relation:?} adds one paragraph of its own"
            );
            let own = paragraphs[1].to_owned();
            assert!(!seen.contains(&own), "{relation:?} repeats a paragraph");
            seen.push(own);
        }
    }

    #[test]
    fn baseline_text_of_the_live_kinds_states_no_figure() {
        for (kind, subject_id) in [
            (ArchiveSubjectKind::Agency, "77"),
            (ArchiveSubjectKind::Stoppage, "90-3"),
            (ArchiveSubjectKind::Class, "26163-labour-aristocracy"),
        ] {
            let context = PageContext {
                title: "The subject".into(),
                subject_id: subject_id.into(),
                ..page()
            };
            let blocks = render(kind, &context).unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            for text in texts(&blocks) {
                assert!(
                    !text.bytes().any(|byte| byte.is_ascii_digit()),
                    "{kind:?} states a figure: {text}"
                );
            }
        }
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
