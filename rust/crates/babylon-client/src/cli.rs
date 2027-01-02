//! PER-23 Slice 3 headless CLI parser (ADR249 R10): a hand-rolled parser
//! over `std::env::args_os()` — no `clap` dependency exists in this
//! workspace and Slice 3 adds none. Parsing is a pure function over owned
//! words so every refusal is unit-testable without a process spawn; only
//! `main` touches the real argument vector and the environment.

use std::ffi::OsString;
use std::fmt;
use std::path::{Component, PathBuf};

use babylon_persistence::identity::CampaignId;
use babylon_persistence::runtime_session::{RuntimeSessionPreset, RuntimeSessionTarget};

use crate::navigation::GodMode;
use crate::observer::FirstLaunch;
use babylon_material_circuit::SiteId;
use fmt::Formatter;
use fmt::Result as FmtResult;
use uuid::Uuid;

/// The `--headless` flag: run exactly one read command against the
/// command-specific read capability and exit instead of opening the windowed viewer.
pub const HEADLESS_FLAG: &str = "--headless";
/// The canonical campaign identity for the connected window or headless read.
/// Falls back to [`CAMPAIGN_ENV`].
pub const CAMPAIGN_FLAG: &str = "--campaign";
/// Request a new campaign with an explicit identity; never reinterpret an Open.
pub const NEW_CAMPAIGN_FLAG: &str = "--new-campaign";
/// The player has no saved game, so the new campaign is only what the title opens behind it.
pub const FIRST_LAUNCH_FLAG: &str = "--first-launch";
/// The version that holds the player's earlier game, where this one opens none; needs
/// [`FIRST_LAUNCH_FLAG`].
pub const EARLIER_GAME_FLAG: &str = "--earlier-game";
/// Scenario preset, valid only alongside [`NEW_CAMPAIGN_FLAG`].
pub const PRESET_FLAG: &str = "--preset";
/// The number the new campaign's dice are rolled from, valid only alongside [`NEW_CAMPAIGN_FLAG`]. Without it the
/// campaign has the fixed one, so a test or a comparison that names none keeps its game.
pub const SEED_FLAG: &str = "--seed";
/// Explicit local control socket for automated windowed qualification only.
pub const QUALIFICATION_CONTROL_FLAG: &str = "--qualification-control";
/// Environment fallback for the campaign identity when `--campaign` is
/// absent.
pub const CAMPAIGN_ENV: &str = "BABYLON_CAMPAIGN_ID";
/// The global debug setting of the window: `on` (the default) or `off`. Falls back to
/// [`GOD_MODE_ENV`].
pub const GOD_MODE_FLAG: &str = "--god-mode";
/// Environment fallback for [`GOD_MODE_FLAG`].
pub const GOD_MODE_ENV: &str = "BABYLON_GOD_MODE";
/// Retired demo option, recognized only to return an explicit refusal.
pub const STORY_FLAG: &str = "--story";
/// Open the small test economy in this window; no campaign, no runtime, nothing saved.
pub const SMALL_WORLD_FLAG: &str = "--small-world";
/// A file of commands the small world's scene runs by itself; needs [`SMALL_WORLD_FLAG`].
pub const SMALL_WORLD_SCRIPT_FLAG: &str = "--small-world-script";

/// The closed set of command words the parser recognizes. Anything else
/// earns a Levenshtein did-you-mean over exactly this list — never a
/// silent guess, never a prefix abbreviation.
const COMMAND_WORDS: [&str; 8] = [
    "changelog",
    "dossier",
    "economy",
    "help",
    "search",
    "show",
    "status",
    "tick",
];

const TOP_LEVEL_HELP: &str = "\
babylon-client — the Babylon viewer and headless dossier CLI

usage:
  babylon-client --campaign <uuid>
  babylon-client --new-campaign <uuid> [--preset <scenario>] [--seed <number>]
  babylon-client --headless [--campaign <uuid>] <command>

commands:
  dossier show <geoid>
      use this command for the dossier card of one county: title, durable
      and verified ticks, archive freshness, content hash, atoms, and the
      resolved place names its links point at.
  dossier search <query>
      use this command for the known-page search hits of one free-text
      query across the acknowledged Archive.
  tick status
      use this command for the durable committed tick tail of the campaign:
      the resolve tick, layout version, and the committed content and
      envelope hashes.
  economy status
      use this command for an authenticated full-observer economic snapshot summary,
      including exact national county coverage; requires BABYLON_OBSERVER_DSN.
  changelog <geoid>
      use this command for the supersession feed of one county: the
      consecutive atom pairs whose atom identity changed across ticks.
  help [topic]
      use this command for the help text of any command topic, recursively.

options:
  --headless    run one command against its explicit read capability and exit.
  --small-world  open a test economy in this window; not Wayne, not saved.
  --campaign    open an existing canonical campaign UUID; falls back to BABYLON_CAMPAIGN_ID.
  --new-campaign create an absent campaign with this canonical UUID.
  --seed        the whole number the new campaign's dice are rolled from; the
                fixed one of the tests without it.
  --first-launch the player has no saved game: Continue stays closed until one starts.
  --earlier-game the version that holds the player's earlier game; needs --first-launch.
  --god-mode    on or off; falls back to BABYLON_GOD_MODE, then to [debug]
                god_mode in the settings file, then on. On, every campaign
                may switch to the full view, an organizer campaign included.
                Off, an organizer campaign keeps the organization's earned
                knowledge. Presentation only: no campaign, save or hash reads
                it. Windowed mode only.
  --preset      new campaign scenario: standard (default), delayed,
                shared-freight-ample, shared-freight-constrained, statewide-baseline, statewide-freight-constraint, statewide-packaging-shortage, statewide-both, statewide-maintenance-baseline, statewide-maintenance-labor-shortage, statewide-maintenance-parts-shortage, statewide-maintenance-both, organize-in-wayne, national-world, national-world-classes or national-economy.
  Open the connected window with `mise run play`.
";

const DOSSIER_HELP: &str = "\
dossier — county dossier reads through the fog-safe Archive reader

usage:
  dossier show <geoid>
      use this command for the dossier card of one county.
  dossier search <query>
      use this command for the known-page search hits of one query.
";

const DOSSIER_SHOW_HELP: &str = "\
dossier show <geoid> — one county's dossier card

use this command for the decision-ready card: the county title, the
durable committed tick, the archive-verified tick, the freshness state
(archive-current, archive-pending, or no-committed-tick), the exact
content hash of the acknowledged page, the structured atom composition,
and the place names the county's link atoms resolve to. Emits one JSON
object on stdout.

example:
  babylon-client --headless --campaign 00000000-0000-0000-0000-000000000001 \\
      dossier show 26163
";

const DOSSIER_SEARCH_HELP: &str = "\
dossier search <query> — known-page search through the fog-safe reader

use this command for every acknowledged page whose search text matches
the query: one JSON object per hit on stdout, carrying the page identity,
title, verified tick, and atom count.

example:
  babylon-client --headless --campaign 00000000-0000-0000-0000-000000000001 \\
      dossier search Wayne
";

const TICK_HELP: &str = "\
tick — durable committed tick reads

usage:
  tick status
      use this command for the durable committed tick tail of the campaign.
";

const TICK_STATUS_HELP: &str = "\
tick status — the campaign's durable committed tick tail

use this command for the acknowledged resolve tick, the envelope layout
version, and the exact committed tick content and envelope hashes, read
through the fog-safe tick-status view only. Emits one JSON object on
stdout; the durable tick is null when no tick committed yet.

example:
  babylon-client --headless --campaign 00000000-0000-0000-0000-000000000001 \\
      tick status
";

const ECONOMY_HELP: &str = "\
economy status — authenticated full-observer economic snapshot summary

use this command for county scope, household coverage, current accounts and hashes
read through ObserverEconomyReader. Requires BABYLON_OBSERVER_DSN in addition to
the restricted tick-status reader; it grants no writer or organizer authority.

usage:
  babylon-client --headless --campaign <uuid> economy status
  babylon-client --headless --campaign <uuid> economy sites
  babylon-client --headless --campaign <uuid> economy site <64-digit-hex-site-id> <period>

The site commands require only BABYLON_OBSERVER_DSN. `economy sites` lists the
fixed campaign foundation's site IDs and readable labels at period zero.
`economy site` reads the exact period;
period zero has a foundation balance sheet with no period income or cash flow.
All amounts are exact decimal strings in micro-currency. Cash excludes reserves;
named reserve movements are a separate reconciled component. Planning control
is unavailable unless captured. Physical-control campaigns refuse monetary books.
";

const CHANGELOG_HELP: &str = "\
changelog <geoid> — one county's supersession feed

use this command for the atom history of one county as a feed of rows:
every consecutive pair of visible atoms whose atom identity changed, in
signal-key then tick order, plus the initial appearance of each signal.
One JSON object per row on stdout.

example:
  babylon-client --headless --campaign 00000000-0000-0000-0000-000000000001 \\
      changelog 26163
";

const HELP_HELP: &str = "\
help [topic] — recursive help over the command tree

use this command for the help text of any topic: `help`, `help dossier`,
`help dossier show`, `help dossier search`, `help tick`, `help tick
status`, `help changelog`, or `help help`.
";

/// One parsed headless dossier command (ADR249 R9-R11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    /// `dossier show <geoid>` — the county dossier card.
    DossierShow {
        /// Five-digit county GEOID.
        geoid: String,
    },
    /// `dossier search <query>` — known-page search hits.
    DossierSearch {
        /// Free-text query against acknowledged page search text.
        query: String,
    },
    /// `tick status` — the committed durable tick status.
    TickStatus,
    /// `economy status` — authenticated full-observer snapshot scope and identity.
    EconomyStatus,
    /// `economy sites` — discover the authenticated campaign site identities.
    EconomySites,
    /// `economy site <hex-id> <period>` — exact connected site statements.
    EconomySite { site: SiteId, period: u64 },
    /// `changelog <geoid>` — the supersession feed for one county.
    Changelog {
        /// Five-digit county GEOID.
        geoid: String,
    },
}

/// One recursively addressable help topic. Carried as a closed enum rather
/// than text so the value that reaches `print!` is a static page selected
/// by [`render_help`] — no parse-channel data flows to stdout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTopic {
    /// `--headless help` — the top-level command roster.
    Root,
    /// `help dossier`.
    Dossier,
    /// `help dossier show`.
    DossierShow,
    /// `help dossier search`.
    DossierSearch,
    /// `help tick`.
    Tick,
    /// `help tick status`.
    TickStatus,
    /// `help economy` or `help economy status`.
    Economy,
    /// `help changelog`.
    Changelog,
    /// `help help`.
    Help,
}

/// The parsed command line: one windowed viewer run, one headless dossier
/// command, or a help topic that `main` renders and exits 0.
#[derive(Clone, Debug)]
pub enum CliRequest {
    /// Open one persistent observer window with an explicit initial target.
    Windowed {
        /// Submitted through the normal lifecycle Switch path after Hello.
        initial_target: RuntimeSessionTarget,
        /// The player has no saved game in this version, from [`FIRST_LAUNCH_FLAG`].
        first_launch: Option<FirstLaunch>,
        /// Disabled in ordinary play; the owned harness supplies this private socket.
        qualification_control: Option<PathBuf>,
        /// The global debug setting, from [`GOD_MODE_FLAG`] or [`GOD_MODE_ENV`]. `None` when
        /// neither names it: the player's settings file then decides.
        god_mode: Option<GodMode>,
    },
    /// Run exactly one headless dossier command.
    Headless {
        /// The command to run.
        command: CliCommand,
        /// The canonical campaign identity.
        campaign_id: CampaignId,
    },
    /// Open the small test economy: no campaign, no runtime, no database.
    SmallWorld {
        /// A file of commands the scene runs by itself, an absolute normalized path.
        script: Option<PathBuf>,
    },
    /// A help topic; `main` renders it with [`render_help`].
    Help(HelpTopic),
}

/// One loud CLI refusal. Every message carries the `file:line` of the site
/// that raised it, so a bare `eprintln!` in `main` stays diagnosable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliError {
    site: &'static str,
    message: String,
}

impl CliError {
    fn at(site: &'static str, message: String) -> Self {
        Self { site, message }
    }

    /// Borrow the `file:line` site that raised the refusal.
    #[must_use]
    pub const fn site(&self) -> &'static str {
        self.site
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "babylon-client {}: {}", self.site, self.message)
    }
}

impl std::error::Error for CliError {}

/// What a first launch says of the player's saves. It stands only behind the title of a window
/// that founds a campaign, and only it names an earlier game's version.
fn resolve_first_launch(
    named: bool,
    earlier_version: Option<String>,
    founds_in_window: bool,
) -> Result<Option<FirstLaunch>, CliError> {
    if named && !founds_in_window {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{FIRST_LAUNCH_FLAG} needs {NEW_CAMPAIGN_FLAG} and the campaign window"),
        ));
    }
    if earlier_version.is_some() && !named {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{EARLIER_GAME_FLAG} needs {FIRST_LAUNCH_FLAG}"),
        ));
    }
    Ok(named.then_some(FirstLaunch { earlier_version }))
}

/// Parse the full argument vector (already excluding the program name) into one
/// [`CliRequest`]. Refuses loudly — never guesses — on an unknown command
/// word, a malformed campaign identity, a missing value, or a malformed
/// county GEOID.
///
/// # Errors
/// Refuses any argument vector that is not exactly one windowed run, one
/// headless command, or one help topic.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<CliRequest, CliError> {
    let words = into_words(args)?;
    let mut headless = false;
    let mut campaign: Option<String> = None;
    let mut new_campaign: Option<String> = None;
    let mut preset: Option<String> = None;
    let mut seed: Option<String> = None;
    let mut first_launch = false;
    let mut earlier_version: Option<String> = None;
    let mut qualification_control: Option<String> = None;
    let mut god_mode: Option<String> = None;
    let mut small_world = false;
    let mut small_world_script: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut iter = words.into_iter();
    while let Some(word) = iter.next() {
        match word.as_str() {
            HEADLESS_FLAG => headless = true,
            SMALL_WORLD_FLAG => small_world = true,
            FIRST_LAUNCH_FLAG => first_launch = true,
            EARLIER_GAME_FLAG => read_flag_value(&mut earlier_version, &word, &mut iter)?,
            SMALL_WORLD_SCRIPT_FLAG => {
                read_flag_value(&mut small_world_script, &word, &mut iter)?;
            }
            CAMPAIGN_FLAG => read_flag_value(&mut campaign, &word, &mut iter)?,
            NEW_CAMPAIGN_FLAG => read_flag_value(&mut new_campaign, &word, &mut iter)?,
            PRESET_FLAG => read_flag_value(&mut preset, &word, &mut iter)?,
            SEED_FLAG => read_flag_value(&mut seed, &word, &mut iter)?,
            QUALIFICATION_CONTROL_FLAG => {
                read_flag_value(&mut qualification_control, &word, &mut iter)?;
            }
            GOD_MODE_FLAG => read_flag_value(&mut god_mode, &word, &mut iter)?,
            "--" => {
                rest.extend(iter);
                break;
            }
            _ => rest.push(word),
        }
    }
    if god_mode.is_some() && (headless || small_world || small_world_script.is_some()) {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{GOD_MODE_FLAG} applies only to the campaign window"),
        ));
    }
    let founds = !headless && new_campaign.is_some();
    let first_launch = resolve_first_launch(first_launch, earlier_version, founds)?;
    if small_world || small_world_script.is_some() {
        return small_world_request(
            small_world,
            small_world_script,
            headless,
            [
                &campaign,
                &new_campaign,
                &preset,
                &seed,
                &qualification_control,
            ],
            &rest,
        );
    }
    if !headless {
        if !rest.is_empty() {
            return Err(CliError::at(
                concat!(file!(), ":", line!()),
                format!(
                    "windowed mode observes one durable campaign; use {HEADLESS_FLAG} for commands; demo stories are retired"
                ),
            ));
        }
        return Ok(CliRequest::Windowed {
            initial_target: windowed_target(campaign, new_campaign, preset, seed)?,
            first_launch,
            qualification_control: qualification_control
                .map(|raw| control_path(raw, "qualification control socket"))
                .transpose()?,
            god_mode: resolve_god_mode(god_mode, std::env::var_os(GOD_MODE_ENV))?,
        });
    }
    refuse_windowed_flags(
        qualification_control.as_ref(),
        [&new_campaign, &preset, &seed],
    )?;
    if rest.iter().any(|word| word == STORY_FLAG) {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{STORY_FLAG} is retired; the client observes a durable campaign"),
        ));
    }
    if rest.first().is_some_and(|word| word == "help") {
        return Ok(CliRequest::Help(parse_help_topic(&rest[1..])?));
    }
    let campaign_id = resolve_campaign(campaign)?;
    let command = parse_command(&rest)?;
    Ok(CliRequest::Headless {
        command,
        campaign_id,
    })
}

/// Refuses a headless command that names what only a window takes.
fn refuse_windowed_flags(
    qualification_control: Option<&String>,
    new_campaign_flags: [&Option<String>; 3],
) -> Result<(), CliError> {
    if qualification_control.is_some() {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            "qualification controls require the actual windowed client".into(),
        ));
    }
    if new_campaign_flags.iter().any(|flag| flag.is_some()) {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            "New campaign, preset and seed flags require windowed mode".into(),
        ));
    }
    Ok(())
}

/// The small world's request, refused with every flag that belongs to a campaign or a command.
fn small_world_request(
    small_world: bool,
    script: Option<String>,
    headless: bool,
    campaign_flags: [&Option<String>; 5],
    rest: &[String],
) -> Result<CliRequest, CliError> {
    if !small_world {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{SMALL_WORLD_SCRIPT_FLAG} needs {SMALL_WORLD_FLAG}"),
        ));
    }
    if headless || campaign_flags.iter().any(|flag| flag.is_some()) || !rest.is_empty() {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!(
                "{SMALL_WORLD_FLAG} opens a test economy with no campaign; it takes no {HEADLESS_FLAG}, {CAMPAIGN_FLAG}, {NEW_CAMPAIGN_FLAG}, {PRESET_FLAG}, {QUALIFICATION_CONTROL_FLAG} or command word"
            ),
        ));
    }
    Ok(CliRequest::SmallWorld {
        script: script
            .map(|raw| control_path(raw, "small world script"))
            .transpose()?,
    })
}

fn control_path(raw: String, what: &str) -> Result<PathBuf, CliError> {
    let path = PathBuf::from(raw);
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{what} must be an absolute normalized path"),
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod small_world_flag {
    use super::*;
    use std::path::Path;

    fn run(args: &[&str]) -> Result<CliRequest, CliError> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn the_small_world_flag_opens_a_test_economy() {
        assert!(matches!(
            run(&["--small-world"]),
            Ok(CliRequest::SmallWorld { script: None })
        ));
        let with_script = run(&["--small-world", "--small-world-script", "/abs/run.jsonl"]);
        assert!(matches!(
            with_script,
            Ok(CliRequest::SmallWorld { script: Some(path) }) if path.as_path() == Path::new("/abs/run.jsonl")
        ));
    }

    #[test]
    fn the_small_world_refuses_a_campaign() {
        let uuid = "00000000-0000-0000-0000-000000000342";
        for args in [
            vec!["--small-world", "--campaign", uuid],
            vec!["--small-world", "--new-campaign", uuid],
            vec!["--small-world", "--preset", "standard"],
            vec!["--small-world", "--headless"],
            vec!["--small-world", "--qualification-control", "/tmp/c.sock"],
            vec!["--small-world", "tick"],
        ] {
            assert!(run(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn a_script_needs_the_small_world() {
        assert!(run(&["--small-world-script", "/abs/run.jsonl"]).is_err());
    }

    #[test]
    fn a_relative_script_is_refused() {
        assert!(run(&["--small-world", "--small-world-script", "run.jsonl"]).is_err());
        assert!(run(&["--small-world", "--small-world-script", "/a/../run.jsonl"]).is_err());
    }
}

#[cfg(test)]
mod qualification_controls {
    use super::*;

    #[test]
    fn windowed_qualification_channel_is_explicit() {
        let args = [
            "--campaign",
            "00000000-0000-0000-0000-000000000342",
            "--qualification-control",
            "/tmp/babylon-qualification-owned/control.sock",
        ];
        let CliRequest::Windowed {
            qualification_control,
            ..
        } = parse(args.into_iter().map(OsString::from))
            .expect("the authored literal parses as the declared type")
        else {
            panic!("the harness requires the real window");
        };
        assert_eq!(
            qualification_control,
            Some(PathBuf::from(
                "/tmp/babylon-qualification-owned/control.sock"
            ))
        );
    }

    #[test]
    fn qualification_controls_refuse_headless_relative_and_duplicate_flags() {
        for args in [
            vec![
                "--headless",
                "--campaign",
                "00000000-0000-0000-0000-000000000342",
                "--qualification-control",
                "/tmp/owned/control.sock",
                "tick",
                "status",
            ],
            vec![
                "--campaign",
                "00000000-0000-0000-0000-000000000342",
                "--qualification-control",
                "relative.sock",
            ],
            vec![
                "--campaign",
                "00000000-0000-0000-0000-000000000342",
                "--qualification-control",
                "/tmp/one.sock",
                "--qualification-control",
                "/tmp/two.sock",
            ],
        ] {
            assert!(parse(args.into_iter().map(OsString::from)).is_err());
        }
    }
}

fn read_flag_value(
    destination: &mut Option<String>,
    flag: &str,
    words: &mut impl Iterator<Item = String>,
) -> Result<(), CliError> {
    if destination.is_some() {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("{flag} may be specified only once"),
        ));
    }
    *destination = Some(words.next().ok_or_else(|| {
        CliError::at(
            concat!(file!(), ":", line!()),
            format!("{flag} requires a value"),
        )
    })?);
    Ok(())
}

fn seed_number(raw: &str) -> Result<i64, CliError> {
    raw.parse().map_err(|_| {
        CliError::at(
            concat!(file!(), ":", line!()),
            format!("{SEED_FLAG} needs a whole number, not {raw:?}"),
        )
    })
}

fn windowed_target(
    campaign: Option<String>,
    new_campaign: Option<String>,
    preset: Option<String>,
    seed: Option<String>,
) -> Result<RuntimeSessionTarget, CliError> {
    if let Some(raw) = new_campaign {
        if campaign.is_some() {
            return Err(CliError::at(
                concat!(file!(), ":", line!()),
                "New and Open campaign flags are mutually exclusive".into(),
            ));
        }
        let preset = match preset.as_deref() {
            None | Some("standard") => RuntimeSessionPreset::Standard,
            Some("delayed") => RuntimeSessionPreset::Delayed,
            Some("national-world") => RuntimeSessionPreset::NationalWorld,
            Some("national-economy") => RuntimeSessionPreset::NationalEconomy,
            Some("national-world-classes") => RuntimeSessionPreset::NationalWorldClasses,
            Some("organize-in-wayne") => RuntimeSessionPreset::OrganizeInWayne,
            Some("statewide-baseline") => RuntimeSessionPreset::StatewideBaseline,
            Some("statewide-freight-constraint") => RuntimeSessionPreset::StatewideFreightConstraint,
            Some("statewide-packaging-shortage") => RuntimeSessionPreset::StatewidePackagingShortage,
            Some("statewide-both") => RuntimeSessionPreset::StatewideBoth,
            Some("statewide-maintenance-baseline") => RuntimeSessionPreset::StatewideMaintenanceBaseline,
            Some("statewide-maintenance-labor-shortage") => RuntimeSessionPreset::StatewideMaintenanceLaborShortage,
            Some("statewide-maintenance-parts-shortage") => RuntimeSessionPreset::StatewideMaintenancePartsShortage,
            Some("statewide-maintenance-both") => RuntimeSessionPreset::StatewideMaintenanceBoth,
            Some("shared-freight-ample") => RuntimeSessionPreset::SharedFreightAmple,
            Some("shared-freight-constrained") => RuntimeSessionPreset::SharedFreightConstrained,
            Some(_) => {
                return Err(CliError::at(
                    concat!(file!(), ":", line!()),
                    "new campaign preset must be standard, delayed, shared-freight-ample, shared-freight-constrained, statewide-baseline, statewide-freight-constraint, statewide-packaging-shortage, statewide-both, statewide-maintenance-baseline, statewide-maintenance-labor-shortage, statewide-maintenance-parts-shortage, statewide-maintenance-both, organize-in-wayne, national-world, national-world-classes or national-economy".into(),
                ))
            }
        };
        return Ok(RuntimeSessionTarget::New {
            campaign_id: resolve_campaign(Some(raw))?.as_uuid().to_string(),
            preset,
            seed: seed.map(|raw| seed_number(&raw)).transpose()?,
        });
    }
    if seed.is_some() {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            "--seed applies only to --new-campaign".into(),
        ));
    }
    if preset.is_some() {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            "--preset applies only to --new-campaign".into(),
        ));
    }
    Ok(RuntimeSessionTarget::Open {
        campaign_id: resolve_campaign(campaign)?.as_uuid().to_string(),
    })
}

fn into_words(args: impl IntoIterator<Item = OsString>) -> Result<Vec<String>, CliError> {
    args.into_iter()
        .map(|arg| {
            arg.into_string().map_err(|_| {
                CliError::at(
                    concat!(file!(), ":", line!()),
                    "arguments must be valid UTF-8".to_owned(),
                )
            })
        })
        .collect()
}

/// The god mode the flag names, else the one the environment names, else `None`.
fn resolve_god_mode(
    flag: Option<String>,
    env: Option<OsString>,
) -> Result<Option<GodMode>, CliError> {
    let (word, source) = match (flag, env) {
        (Some(word), _) => (word, GOD_MODE_FLAG),
        (None, Some(value)) => (
            value.into_string().map_err(|_| {
                CliError::at(
                    concat!(file!(), ":", line!()),
                    format!("{GOD_MODE_ENV} must be valid UTF-8: on or off"),
                )
            })?,
            GOD_MODE_ENV,
        ),
        (None, None) => return Ok(None),
    };
    GodMode::from_word(&word).map(Some).ok_or_else(|| {
        CliError::at(
            concat!(file!(), ":", line!()),
            format!("{source} must be on or off, got '{word}'"),
        )
    })
}

fn resolve_campaign(flag: Option<String>) -> Result<CampaignId, CliError> {
    let raw = match flag {
        Some(value) => value,
        None => std::env::var(CAMPAIGN_ENV).map_err(|_| {
            CliError::at(
                concat!(file!(), ":", line!()),
                format!("no campaign identity: pass {CAMPAIGN_FLAG} <uuid> or set {CAMPAIGN_ENV}"),
            )
        })?,
    };
    let uuid = Uuid::parse_str(&raw).map_err(|_| {
        CliError::at(
            concat!(file!(), ":", line!()),
            format!("campaign identity must be a canonical UUID, got '{raw}'"),
        )
    })?;
    if uuid.is_nil() || uuid.to_string() != raw {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            "campaign identity must be a nonzero canonical UUID".into(),
        ));
    }
    Ok(CampaignId::from_uuid(uuid))
}

fn parse_site_identity(value: &str) -> Result<[u8; 32], CliError> {
    identity_bytes(value).ok_or_else(|| {
        CliError::at(
            concat!(file!(), ":", line!()),
            "site identity must be 64 lowercase hexadecimal digits; discover it with economy sites"
                .into(),
        )
    })
}

/// Decode a canonical lowercase 32-byte identifier or digest.
pub(crate) fn identity_bytes(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut result = [0; 32];
    for (output, pair) in result.iter_mut().zip(value.as_bytes().as_chunks::<2>().0) {
        let digit = |byte: u8| {
            if byte.is_ascii_digit() {
                byte - b'0'
            } else {
                byte - b'a' + 10
            }
        };
        *output = digit(pair[0]) * 16 + digit(pair[1]);
    }
    Some(result)
}

fn parse_command(words: &[String]) -> Result<CliCommand, CliError> {
    let Some((first, tail)) = words.split_first() else {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!("no command given; try `{HEADLESS_FLAG} help`"),
        ));
    };
    match first.as_str() {
        "dossier" => parse_dossier(tail),
        "economy" => match tail {
            [status] if status == "status" => Ok(CliCommand::EconomyStatus),
            [sites] if sites == "sites" => Ok(CliCommand::EconomySites),
            [command, site, period] if command == "site" => {
                let bytes = parse_site_identity(site)?;
                let period = period.parse::<u64>().map_err(|_| CliError::at(concat!(file!(), ":", line!()), "site statement period must be an unsigned integer".into()))?;
                Ok(CliCommand::EconomySite { site: SiteId::from_bytes(bytes), period })
            },
            _ => Err(CliError::at(
                concat!(file!(), ":", line!()),
                "expected economy status, economy sites, or economy site <64-digit lowercase hex-id> <period>".into(),
            )),
        },
        "tick" => match tail {
            [status] if status == "status" => Ok(CliCommand::TickStatus),
            _ => Err(CliError::at(
                concat!(file!(), ":", line!()),
                format!("expected 'tick status', got '{}'", tail.join(" ")),
            )),
        },
        "changelog" => match tail {
            [geoid] => Ok(CliCommand::Changelog {
                geoid: county_geoid(geoid)?,
            }),
            _ => Err(CliError::at(
                concat!(file!(), ":", line!()),
                format!(
                    "changelog expects one county GEOID, got '{}'",
                    tail.join(" ")
                ),
            )),
        },
        other => Err(unknown_word(other, "command")),
    }
}

fn parse_dossier(words: &[String]) -> Result<CliCommand, CliError> {
    let Some((sub, tail)) = words.split_first() else {
        return Err(CliError::at(
            concat!(file!(), ":", line!()),
            "dossier expects 'show <geoid>' or 'search <query>'".to_owned(),
        ));
    };
    match (sub.as_str(), tail) {
        ("show", [geoid]) => Ok(CliCommand::DossierShow {
            geoid: county_geoid(geoid)?,
        }),
        ("show", _) => Err(CliError::at(
            concat!(file!(), ":", line!()),
            "dossier show expects one county GEOID".to_owned(),
        )),
        ("search", [query]) => Ok(CliCommand::DossierSearch {
            query: query.clone(),
        }),
        ("search", _) => Err(CliError::at(
            concat!(file!(), ":", line!()),
            "dossier search expects one query".to_owned(),
        )),
        (other, _) => Err(unknown_word(other, "dossier subcommand")),
    }
}

fn county_geoid(raw: &str) -> Result<String, CliError> {
    if raw.len() == 5 && raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(raw.to_owned());
    }
    Err(CliError::at(
        concat!(file!(), ":", line!()),
        format!("county GEOID must be exactly five ASCII digits, got '{raw}'"),
    ))
}

fn unknown_word(word: &str, role: &str) -> CliError {
    let suggestions = COMMAND_WORDS
        .iter()
        .filter(|candidate| levenshtein(word, candidate) <= 2)
        .map(|candidate| format!("'{candidate}'"))
        .collect::<Vec<_>>();
    let hint = if suggestions.is_empty() {
        String::new()
    } else {
        format!("; did you mean {}?", suggestions.join(", "))
    };
    CliError::at(
        concat!(file!(), ":", line!()),
        format!("unknown {role} '{word}'{hint}"),
    )
}

/// Parse one help topic address (`help`, `help dossier`, `help dossier
/// show`, ...) into its closed variant.
///
/// # Errors
/// Refuses an unknown topic with a did-you-mean, like any other word.
pub fn parse_help_topic(words: &[String]) -> Result<HelpTopic, CliError> {
    match words {
        [] => Ok(HelpTopic::Root),
        [topic] => match topic.as_str() {
            "dossier" => Ok(HelpTopic::Dossier),
            "tick" => Ok(HelpTopic::Tick),
            "economy" => Ok(HelpTopic::Economy),
            "changelog" => Ok(HelpTopic::Changelog),
            "help" => Ok(HelpTopic::Help),
            other => Err(unknown_word(other, "help topic")),
        },
        [topic, sub] => match (topic.as_str(), sub.as_str()) {
            ("dossier", "show") => Ok(HelpTopic::DossierShow),
            ("dossier", "search") => Ok(HelpTopic::DossierSearch),
            ("tick", "status") => Ok(HelpTopic::TickStatus),
            ("economy", "status") => Ok(HelpTopic::Economy),
            (other, _) => Err(unknown_word(other, "help topic")),
        },
        _ => Err(CliError::at(
            concat!(file!(), ":", line!()),
            format!(
                "help topics are at most two words deep, got '{}'",
                words.join(" ")
            ),
        )),
    }
}

/// Render a help topic. The returned page is always one of the pinned
/// static texts, so nothing from the parse channel reaches stdout.
#[must_use]
pub const fn render_help(topic: HelpTopic) -> &'static str {
    match topic {
        HelpTopic::Root => TOP_LEVEL_HELP,
        HelpTopic::Dossier => DOSSIER_HELP,
        HelpTopic::DossierShow => DOSSIER_SHOW_HELP,
        HelpTopic::DossierSearch => DOSSIER_SEARCH_HELP,
        HelpTopic::Tick => TICK_HELP,
        HelpTopic::TickStatus => TICK_STATUS_HELP,
        HelpTopic::Economy => ECONOMY_HELP,
        HelpTopic::Changelog => CHANGELOG_HELP,
        HelpTopic::Help => HELP_HELP,
    }
}

/// Exact Levenshtein edit distance over Unicode scalar values. Only the
/// did-you-mean uses it, over the closed command words.
fn levenshtein(left: &str, right: &str) -> usize {
    let right_chars = right.chars().collect::<Vec<_>>();
    let mut previous = (0..=right_chars.len()).collect::<Vec<_>>();
    let mut current = vec![0; previous.len()];
    for (row, left_char) in left.chars().enumerate() {
        current[0] = row + 1;
        for (column, right_char) in right_chars.iter().enumerate() {
            let substitution = previous[column] + usize::from(left_char != *right_char);
            current[column + 1] = (previous[column + 1] + 1)
                .min(current[column] + 1)
                .min(substitution);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right_chars.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use std::os::unix::ffi::OsStringExt;

    fn os(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    const CAMPAIGN: &str = "00000000-0000-0000-0000-000000000001";

    fn campaign() -> CampaignId {
        CampaignId::from_uuid(Uuid::parse_str(CAMPAIGN).expect("test campaign parses"))
    }

    #[test]
    fn campaign_flag_opens_the_durable_window() {
        let request = parse(os(&[CAMPAIGN_FLAG, CAMPAIGN])).expect("campaign admits");
        assert!(
            matches!(request, CliRequest::Windowed { initial_target: RuntimeSessionTarget::Open { campaign_id }, qualification_control: None, .. } if campaign_id == CAMPAIGN),
            "the window explicitly opens the existing campaign"
        );
    }

    #[test]
    fn new_campaign_flag_queues_the_exact_uuid_and_selected_preset() {
        for (flags, expected) in [
            (
                vec!["--new-campaign", CAMPAIGN],
                RuntimeSessionPreset::Standard,
            ),
            (
                vec!["--preset", "delayed", "--new-campaign", CAMPAIGN],
                RuntimeSessionPreset::Delayed,
            ),
            (
                vec![
                    "--new-campaign",
                    CAMPAIGN,
                    "--preset",
                    "shared-freight-ample",
                ],
                RuntimeSessionPreset::SharedFreightAmple,
            ),
            (
                vec![
                    "--new-campaign",
                    CAMPAIGN,
                    "--preset",
                    "shared-freight-constrained",
                ],
                RuntimeSessionPreset::SharedFreightConstrained,
            ),
        ] {
            let request = parse(os(&flags)).expect("explicit New target admits");
            assert!(matches!(request,
                CliRequest::Windowed { initial_target: RuntimeSessionTarget::New { campaign_id, preset, seed: None }, qualification_control: None, .. }
                if campaign_id == CAMPAIGN && preset == expected
            ));
        }
    }

    #[test]
    fn a_seed_goes_with_the_new_campaign_that_it_is_for() {
        let request = parse(os(&[NEW_CAMPAIGN_FLAG, CAMPAIGN, SEED_FLAG, "482913"]));
        assert!(matches!(
            request,
            Ok(CliRequest::Windowed {
                initial_target: RuntimeSessionTarget::New {
                    seed: Some(482_913),
                    ..
                },
                ..
            })
        ));
        for refused in [
            vec![SEED_FLAG, "482913"],
            vec![CAMPAIGN_FLAG, CAMPAIGN, SEED_FLAG, "482913"],
            vec![NEW_CAMPAIGN_FLAG, CAMPAIGN, SEED_FLAG],
            vec![NEW_CAMPAIGN_FLAG, CAMPAIGN, SEED_FLAG, "lucky"],
            vec![HEADLESS_FLAG, SEED_FLAG, "482913", "tick", "status"],
            vec![SMALL_WORLD_FLAG, SEED_FLAG, "482913"],
        ] {
            assert!(parse(os(&refused)).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn a_first_launch_is_a_new_campaign_that_the_player_never_started() {
        let request = parse(os(&[NEW_CAMPAIGN_FLAG, CAMPAIGN, FIRST_LAUNCH_FLAG]));
        assert!(matches!(
            request,
            Ok(CliRequest::Windowed {
                first_launch: Some(FirstLaunch {
                    earlier_version: None
                }),
                initial_target: RuntimeSessionTarget::New { .. },
                ..
            })
        ));
        assert!(matches!(
            parse(os(&[NEW_CAMPAIGN_FLAG, CAMPAIGN])),
            Ok(CliRequest::Windowed {
                first_launch: None,
                ..
            })
        ));
        for refused in [
            vec![FIRST_LAUNCH_FLAG],
            vec![CAMPAIGN_FLAG, CAMPAIGN, FIRST_LAUNCH_FLAG],
            vec![SMALL_WORLD_FLAG, FIRST_LAUNCH_FLAG],
            vec![NEW_CAMPAIGN_FLAG, CAMPAIGN, EARLIER_GAME_FLAG, "0.5.0"],
            vec![
                NEW_CAMPAIGN_FLAG,
                CAMPAIGN,
                FIRST_LAUNCH_FLAG,
                EARLIER_GAME_FLAG,
            ],
        ] {
            assert!(parse(os(&refused)).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn a_first_launch_names_the_version_that_holds_an_earlier_game() {
        let request = parse(os(&[
            NEW_CAMPAIGN_FLAG,
            CAMPAIGN,
            FIRST_LAUNCH_FLAG,
            EARLIER_GAME_FLAG,
            "0.5.0",
        ]));
        assert!(matches!(
            request,
            Ok(CliRequest::Windowed {
                first_launch: Some(FirstLaunch { earlier_version: Some(version) }),
                ..
            }) if version == "0.5.0"
        ));
    }

    #[test]
    fn organize_in_wayne_preset_opens_the_selected_campaign() {
        let request = parse(os(&[
            NEW_CAMPAIGN_FLAG,
            CAMPAIGN,
            PRESET_FLAG,
            "organize-in-wayne",
        ]))
        .expect("the native organizer preset must be selectable from the launcher");
        assert!(matches!(
            request,
            CliRequest::Windowed {
                qualification_control: None,
                initial_target: RuntimeSessionTarget::New {
                    campaign_id,
                    preset: RuntimeSessionPreset::OrganizeInWayne, seed: None,
                },
                ..
            } if campaign_id == CAMPAIGN
        ));
        assert!(TOP_LEVEL_HELP.contains("organize-in-wayne"));
        assert!(
            parse(os(&[
                CAMPAIGN_FLAG,
                CAMPAIGN,
                PRESET_FLAG,
                "organize-in-wayne",
            ]))
            .is_err(),
            "the preset cannot replace an existing campaign"
        );
    }

    #[test]
    fn shared_freight_presets_are_available_through_new_campaign() {
        for preset in [
            "shared-freight-ample",
            "shared-freight-constrained",
            "statewide-baseline",
            "statewide-freight-constraint",
            "statewide-packaging-shortage",
            "statewide-both",
            "statewide-maintenance-baseline",
            "statewide-maintenance-labor-shortage",
            "statewide-maintenance-parts-shortage",
            "statewide-maintenance-both",
        ] {
            let request = parse(os(&["--new-campaign", CAMPAIGN, "--preset", preset]));
            assert!(
                request.is_ok(),
                "the {preset} campaign must be selectable: {request:?}"
            );
        }
    }

    #[test]
    fn lifecycle_flags_refuse_ambiguous_or_noncanonical_targets() {
        for flags in [
            vec!["--new-campaign"],
            vec!["--new-campaign", "not-a-uuid"],
            vec!["--new-campaign", "00000000-0000-0000-0000-000000000000"],
            vec!["--new-campaign", CAMPAIGN, "--campaign", CAMPAIGN],
            vec!["--campaign", CAMPAIGN, "--new-campaign", CAMPAIGN],
            vec!["--campaign", CAMPAIGN, "--preset", "standard"],
            vec!["--new-campaign", CAMPAIGN, "--preset"],
            vec!["--new-campaign", CAMPAIGN, "--preset", "guessed"],
            vec!["--new-campaign", CAMPAIGN, "--new-campaign", CAMPAIGN],
            vec!["--campaign", CAMPAIGN, "--campaign", CAMPAIGN],
            vec!["--headless", "--new-campaign", CAMPAIGN, "tick", "status"],
            vec![
                "--headless",
                "--campaign",
                CAMPAIGN,
                "--preset",
                "delayed",
                "tick",
                "status",
            ],
        ] {
            assert!(parse(os(&flags)).is_err(), "must refuse {flags:?}");
        }
    }

    #[test]
    fn story_flag_cannot_open_a_parallel_windowed_simulation() {
        assert!(parse(os(&["--story", "carceral"])).is_err());
    }

    #[test]
    fn unknown_story_refuses_with_a_site_prefixed_error() {
        let error = parse(os(&["--story", "nope"])).expect_err("unknown story refuses");
        let rendered = error.to_string();
        assert!(
            rendered.starts_with("babylon-client ") && rendered.contains("cli.rs:"),
            "errors carry the file:line site prefix, got {rendered}"
        );
    }

    #[test]
    fn headless_tick_status_parses_with_the_campaign_flag() {
        let request = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "tick",
            "status",
        ]))
        .expect("tick status admits");
        assert!(
            matches!(request, CliRequest::Headless { command: CliCommand::TickStatus, campaign_id } if campaign_id == campaign()),
            "the campaign flag pins the campaign identity"
        );
    }

    #[test]
    fn campaign_flag_is_interleavable_with_the_command_words() {
        let request = parse(os(&[
            "tick",
            "status",
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
        ]))
        .expect("flags may follow the command words");
        assert!(matches!(
            request,
            CliRequest::Headless {
                command: CliCommand::TickStatus,
                ..
            }
        ));
    }

    fn god_mode_of(request: CliRequest) -> Option<GodMode> {
        let CliRequest::Windowed { god_mode, .. } = request else {
            panic!("god mode belongs to the campaign window");
        };
        god_mode
    }

    #[test]
    fn god_mode_is_left_to_the_settings_file_unless_the_flag_or_the_environment_names_it() {
        let env = |word: &str| Some(OsString::from(word));
        assert_eq!(
            resolve_god_mode(None, None),
            Ok(None),
            "neither source names it, so the settings file decides"
        );
        assert_eq!(
            resolve_god_mode(Some("off".into()), None),
            Ok(Some(GodMode::Off))
        );
        assert_eq!(
            resolve_god_mode(Some("on".into()), None),
            Ok(Some(GodMode::On))
        );
        assert_eq!(resolve_god_mode(None, env("off")), Ok(Some(GodMode::Off)));
        assert_eq!(resolve_god_mode(None, env("on")), Ok(Some(GodMode::On)));
        assert_eq!(
            resolve_god_mode(Some("on".into()), env("off")),
            Ok(Some(GodMode::On)),
            "the flag outranks the environment"
        );
        assert_eq!(
            resolve_god_mode(Some("off".into()), env("on")),
            Ok(Some(GodMode::Off)),
            "the flag outranks the environment"
        );
    }

    #[test]
    fn a_god_mode_word_that_names_no_value_refuses_loudly() {
        for word in ["", "true", "ON", "1"] {
            let flag = resolve_god_mode(Some(word.into()), None)
                .expect_err("an unknown flag word refuses");
            assert!(flag.to_string().contains(GOD_MODE_FLAG), "{flag}");
            let env = resolve_god_mode(None, Some(OsString::from(word)))
                .expect_err("an unknown environment word refuses");
            assert!(env.to_string().contains(GOD_MODE_ENV), "{env}");
        }
        let unreadable = resolve_god_mode(None, Some(OsString::from_vec(vec![0xff])))
            .expect_err("a non-UTF-8 environment value refuses");
        assert!(
            unreadable.to_string().contains(GOD_MODE_ENV),
            "{unreadable}"
        );
    }

    #[test]
    fn the_god_mode_flag_and_environment_reach_the_window_request() {
        let env = EnvVarGuard::lock(GOD_MODE_ENV);
        env.remove();
        let default = god_mode_of(parse(os(&[CAMPAIGN_FLAG, CAMPAIGN])).expect("window admits"));
        let flag = god_mode_of(
            parse(os(&[CAMPAIGN_FLAG, CAMPAIGN, GOD_MODE_FLAG, "off"])).expect("flag admits"),
        );
        env.set("off");
        let from_env =
            god_mode_of(parse(os(&[CAMPAIGN_FLAG, CAMPAIGN])).expect("environment admits"));
        let flag_over_env = god_mode_of(
            parse(os(&[CAMPAIGN_FLAG, CAMPAIGN, GOD_MODE_FLAG, "on"])).expect("flag admits"),
        );
        drop(env);
        assert_eq!(
            (default, flag, from_env, flag_over_env),
            (
                None,
                Some(GodMode::Off),
                Some(GodMode::Off),
                Some(GodMode::On)
            )
        );
        assert!(TOP_LEVEL_HELP.contains(GOD_MODE_FLAG));
        assert!(TOP_LEVEL_HELP.contains(GOD_MODE_ENV));
    }

    #[test]
    fn god_mode_is_refused_outside_the_campaign_window_and_given_once() {
        for args in [
            vec![
                HEADLESS_FLAG,
                CAMPAIGN_FLAG,
                CAMPAIGN,
                GOD_MODE_FLAG,
                "on",
                "tick",
                "status",
            ],
            vec![SMALL_WORLD_FLAG, GOD_MODE_FLAG, "off"],
            vec![
                CAMPAIGN_FLAG,
                CAMPAIGN,
                GOD_MODE_FLAG,
                "on",
                GOD_MODE_FLAG,
                "off",
            ],
            vec![CAMPAIGN_FLAG, CAMPAIGN, GOD_MODE_FLAG],
        ] {
            assert!(parse(os(&args)).is_err(), "{args:?}");
        }
    }

    #[test]
    fn campaign_falls_back_to_the_environment() {
        let env = EnvVarGuard::lock(CAMPAIGN_ENV);
        env.set(CAMPAIGN);
        let request = parse(os(&[HEADLESS_FLAG, "tick", "status"])).expect("env fallback admits");
        drop(env);
        assert!(
            matches!(request, CliRequest::Headless { campaign_id, .. } if campaign_id == campaign()),
            "BABYLON_CAMPAIGN_ID admits when the flag is absent"
        );
    }

    #[test]
    fn missing_campaign_refuses_loudly() {
        let env = EnvVarGuard::lock(CAMPAIGN_ENV);
        env.remove();
        let error =
            parse(os(&[HEADLESS_FLAG, "tick", "status"])).expect_err("missing campaign refuses");
        assert!(
            error.to_string().contains("BABYLON_CAMPAIGN_ID"),
            "the refusal names both admission paths, got {error}"
        );
    }

    #[test]
    fn retired_story_flag_is_refused_in_headless_mode() {
        let error = parse(os(&[
            HEADLESS_FLAG,
            STORY_FLAG,
            "carceral",
            "tick",
            "status",
        ]))
        .expect_err("a story flag in headless mode refuses");
        let message = error.to_string();
        assert!(
            message.contains(STORY_FLAG) && message.contains("retired"),
            "the refusal identifies the retired flag, got {error}"
        );
    }

    #[test]
    fn malformed_campaign_refuses_loudly() {
        let error = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            "not-a-uuid",
            "tick",
            "status",
        ]))
        .expect_err("malformed campaign refuses");
        assert!(
            error.to_string().contains("canonical UUID"),
            "the refusal names the canonical UUID discipline"
        );
    }

    #[test]
    fn positional_commands_require_headless() {
        let error = parse(os(&[CAMPAIGN_FLAG, CAMPAIGN, "tick", "status"]))
            .expect_err("commands without headless refuse");
        assert!(
            error.to_string().contains(HEADLESS_FLAG),
            "the refusal points at the headless flag"
        );
    }

    #[test]
    fn dossier_show_parses_and_validates_the_geoid() {
        let request = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "dossier",
            "show",
            "26163",
        ]))
        .expect("dossier show admits");
        assert!(
            matches!(request, CliRequest::Headless { command: CliCommand::DossierShow { geoid }, .. } if geoid == "26163")
        );
        let error = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "dossier",
            "show",
            "2616",
        ]))
        .expect_err("a four-digit geoid refuses");
        assert!(error.to_string().contains("five ASCII digits"));
    }

    #[test]
    fn dossier_search_parses_the_query_verbatim() {
        let request = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "dossier",
            "search",
            "Wayne County",
        ]))
        .expect("dossier search admits");
        assert!(
            matches!(request, CliRequest::Headless { command: CliCommand::DossierSearch { query }, .. } if query == "Wayne County")
        );
    }

    #[test]
    fn changelog_parses_the_geoid() {
        let request = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "changelog",
            "26163",
        ]))
        .expect("changelog admits");
        assert!(
            matches!(request, CliRequest::Headless { command: CliCommand::Changelog { geoid }, .. } if geoid == "26163")
        );
    }

    #[test]
    fn site_statements_parse_exact_identity_period_and_discovery() {
        let identity = "01".repeat(32);
        let command = parse_command(&[
            "economy".into(),
            "site".into(),
            identity.clone(),
            "0".into(),
        ])
        .expect("foundation command");
        assert_eq!(
            command,
            CliCommand::EconomySite {
                site: SiteId::from_bytes([1; 32]),
                period: 0
            }
        );
        assert_eq!(
            parse_command(&["economy".into(), "sites".into()]).expect("site discovery"),
            CliCommand::EconomySites
        );
        for (id, period) in [
            ("bad".into(), "1"),
            ("AA".repeat(32), "1"),
            (identity.clone(), "-1"),
            (identity, "18446744073709551616"),
        ] {
            assert!(parse_command(&["economy".into(), "site".into(), id, period.into()]).is_err());
        }
        assert!(render_help(HelpTopic::Economy).contains("economy sites"));
    }

    #[test]
    fn economic_summary_requires_an_explicit_headless_campaign_and_exact_command() {
        let env = EnvVarGuard::lock(CAMPAIGN_ENV);
        env.remove();
        let parsed = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "economy",
            "status",
        ]))
        .expect("the authored literal parses as the declared type");
        assert!(matches!(
            parsed,
            CliRequest::Headless {
                command: CliCommand::EconomyStatus,
                ..
            }
        ));
        for words in [
            vec![HEADLESS_FLAG, "economy", "status"],
            vec![CAMPAIGN_FLAG, CAMPAIGN, "economy", "status"],
            vec![HEADLESS_FLAG, CAMPAIGN_FLAG, CAMPAIGN, "economy"],
            vec![
                HEADLESS_FLAG,
                CAMPAIGN_FLAG,
                CAMPAIGN,
                "economy",
                "status",
                "extra",
            ],
        ] {
            assert!(parse(os(&words)).is_err());
        }
        assert!(render_help(HelpTopic::Economy).contains("BABYLON_OBSERVER_DSN"));
    }

    #[test]
    fn national_presets_are_explicit_new_selections_and_never_open_overrides() {
        for preset in [
            "national-world",
            "national-economy",
            "national-world-classes",
        ] {
            let request = parse(os(&[NEW_CAMPAIGN_FLAG, CAMPAIGN, PRESET_FLAG, preset]))
                .expect("the national preset is an explicit New choice");
            let CliRequest::Windowed {
                initial_target,
                qualification_control: None,
                ..
            } = request
            else {
                panic!("national New must retain the connected window path")
            };
            assert_eq!(
                serde_json::to_value(initial_target).expect("the target serializes")["preset"],
                preset
            );
            assert!(parse(os(&[CAMPAIGN_FLAG, CAMPAIGN, PRESET_FLAG, preset])).is_err());
            assert!(render_help(HelpTopic::Root).contains(preset));
        }
        for invalid in [
            "national",
            "National-world",
            "national-world ",
            "national_world",
            "national-world-class",
        ] {
            assert!(parse(os(&[NEW_CAMPAIGN_FLAG, CAMPAIGN, PRESET_FLAG, invalid])).is_err());
        }
    }

    #[test]
    fn unknown_command_earns_a_did_you_mean() {
        let error = parse(os(&[
            HEADLESS_FLAG,
            CAMPAIGN_FLAG,
            CAMPAIGN,
            "dossiar",
            "show",
            "26163",
        ]))
        .expect_err("a near-miss command refuses");
        assert!(
            error.to_string().contains("did you mean 'dossier'"),
            "the suggestion names the closed word, got {error}"
        );
    }

    #[test]
    fn empty_headless_command_refuses_with_help_hint() {
        let error = parse(os(&[HEADLESS_FLAG, CAMPAIGN_FLAG, CAMPAIGN]))
            .expect_err("a missing command refuses");
        assert!(error.to_string().contains("help"));
    }

    #[test]
    fn help_topics_render_recursively_with_use_this_command_for() {
        for words in [
            vec![],
            vec!["dossier".to_owned()],
            vec!["dossier".to_owned(), "show".to_owned()],
            vec!["dossier".to_owned(), "search".to_owned()],
            vec!["tick".to_owned()],
            vec!["tick".to_owned(), "status".to_owned()],
            vec!["changelog".to_owned()],
            vec!["help".to_owned()],
        ] {
            let text = render_help(parse_help_topic(&words).expect("every topic parses"));
            assert!(
                text.contains("use this command for"),
                "topic '{words:?}' must say what it is for"
            );
        }
        let top = render_help(parse_help_topic(&[]).expect("top-level help parses"));
        for word in COMMAND_WORDS {
            assert!(top.contains(word), "top-level help lists '{word}'");
        }
    }

    #[test]
    fn help_route_parses_through_the_cli() {
        let request =
            parse(os(&[HEADLESS_FLAG, "help", "dossier", "show"])).expect("help route admits");
        let CliRequest::Help(topic) = request else {
            panic!("help routes to the Help request");
        };
        assert!(render_help(topic).contains("dossier show <geoid>"));
    }

    #[test]
    fn unknown_help_topic_earns_a_did_you_mean() {
        let error = parse_help_topic(&["tickk".to_owned()]).expect_err("a near-miss topic refuses");
        assert!(error.to_string().contains("did you mean 'tick'"));
    }

    #[test]
    fn levenshtein_counts_exact_edits() {
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("dossier", "dossier"), 0);
        assert_eq!(levenshtein("tick", "tickk"), 1);
        assert_eq!(levenshtein("", "status"), 6);
    }

    #[test]
    fn non_utf8_arguments_refuse_loudly() {
        let error = parse(vec![OsString::from_vec(vec![0xff])]).expect_err("non-UTF-8 refuses");
        assert!(error.to_string().contains("UTF-8"));
    }
}
