//! The gallery example's command line.
//!
//! It lives in the library so its rules are tested by `cargo test`, which does
//! not run the tests of an example.

use super::GalleryPage;
use crate::theme::Theme;

/// The command line of the example.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The theme to start in.
    pub theme: Theme,
    /// The page to open.
    pub page: GalleryPage,
    /// Seconds after which the example quits by itself.
    pub exit_after: Option<f32>,
    /// Whether to run the scripted tour of the page.
    pub tour: bool,
}

/// The usage line, with the page names the gallery has.
#[must_use]
pub fn usage() -> String {
    format!(
        "usage: gallery [--theme play|observer] [--page {}] [--exit-after <seconds> | --tour]",
        GalleryPage::names().join("|")
    )
}

/// Reads the command line, or names what was wrong with it.
///
/// # Errors
///
/// Returns a message that names the argument when it is unknown, when its value
/// is missing or wrong, or when `--tour` and `--exit-after` are combined.
pub fn parse_options(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options {
        theme: Theme::play(),
        page: GalleryPage::Parts,
        exit_after: None,
        tour: false,
    };
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        if argument == "--tour" {
            options.tour = true;
            continue;
        }
        let value = rest.next().map(String::as_str);
        match (argument.as_str(), value) {
            ("--theme", Some("observer")) => options.theme = Theme::observer(),
            ("--theme", Some("play")) => options.theme = Theme::play(),
            ("--theme", _) => return Err("--theme needs play or observer".to_owned()),
            ("--page", Some(name)) => {
                options.page = GalleryPage::parse(name).map_err(|error| error.to_string())?;
            }
            ("--page", None) => {
                return Err(format!(
                    "--page needs one of {}",
                    GalleryPage::names().join(", ")
                ))
            }
            ("--exit-after", value) => {
                let seconds = value
                    .and_then(|text| text.parse::<f32>().ok())
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
                options.exit_after = Some(seconds.ok_or_else(|| {
                    "--exit-after needs a finite number of seconds, zero or more".to_owned()
                })?);
            }
            _ => return Err(format!("unknown argument {argument}")),
        }
    }
    if options.tour && options.exit_after.is_some() {
        return Err("--tour ends by itself: do not combine it with --exit-after".to_owned());
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::Options;
    use crate::gallery::options;
    use crate::gallery::GalleryPage;
    use crate::theme::ThemeId;

    fn parse(arguments: &[&str]) -> Result<Options, String> {
        let owned: Vec<String> = arguments.iter().map(|text| (*text).to_owned()).collect();
        options::parse_options(&owned)
    }

    #[test]
    fn no_arguments_open_the_parts_page_in_play() {
        let options = parse(&[]).expect("no arguments are valid");
        assert_eq!(options.page, GalleryPage::Parts);
        assert_eq!(options.theme.id(), ThemeId::Play);
        assert!(!options.tour);
        assert_eq!(options.exit_after, None);
    }

    #[test]
    fn a_tour_with_no_page_tours_the_parts_page() {
        let options = parse(&["--tour"]).expect("--tour alone is valid");
        assert!(options.tour);
        assert_eq!(options.page, GalleryPage::Parts);
    }

    #[test]
    fn each_page_name_is_accepted() {
        for page in GalleryPage::ALL {
            let options = parse(&["--page", page.name(), "--tour"]).expect("a page name");
            assert_eq!(options.page, page);
        }
    }

    #[test]
    fn an_unknown_page_is_an_error_that_names_it_and_the_pages() {
        let message = parse(&["--page", "attic"]).expect_err("an unknown page is an error");
        assert!(message.contains("attic"), "{message}");
        for page in GalleryPage::ALL {
            assert!(message.contains(page.name()), "{message}");
        }
    }

    #[test]
    fn a_page_with_no_name_is_an_error() {
        assert!(parse(&["--page"]).is_err());
    }

    #[test]
    fn the_other_arguments_keep_their_rules() {
        assert_eq!(
            parse(&["--theme", "observer"]).expect("a theme").theme.id(),
            ThemeId::Observer
        );
        assert!(parse(&["--theme", "dusk"]).is_err());
        assert!(parse(&["--exit-after", "-1"]).is_err());
        assert_eq!(
            parse(&["--exit-after", "2"]).expect("seconds").exit_after,
            Some(2.0)
        );
        assert!(parse(&["--tour", "--exit-after", "2"]).is_err());
        assert!(parse(&["--colour", "red"]).is_err());
    }

    #[test]
    fn the_usage_lists_every_page() {
        let text = options::usage();
        for page in GalleryPage::ALL {
            assert!(text.contains(page.name()), "{text}");
        }
    }
}
