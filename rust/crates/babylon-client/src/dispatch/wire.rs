//! Bound a wire brief to exactly one disclosed act. Model output remains untrusted.

use std::env;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use babylon_kernel::content_digest;

use babylon_persistence::OrganizerStoppage;
use bevy::tasks::{self, IoTaskPool, Task};
use serde::{Deserialize, Serialize};

use crate::dossier;
use crate::navigation::Perspective;
use crate::settings::disk;

use super::report::{self, Source};
use crate::local_narrator::{self, Failure, Narrator, Patterns};

const INSTRUCTIONS: &str = "Write a local wire brief. Report only the supplied act. Return JSON with title, narration, flavor. The title is a short headline about the call, in present or passive voice. The narration is one sentence in past tense starting with Organizers or The organization. Say only what they did with the stoppage call. The flavor is one short question about whether anyone stopped work. No quotes, names, counts, dates, motives, outcomes, or claims of participation. Plain English.";

const fn instructions(act: OrganizerStoppage) -> &'static str {
    match act {
        OrganizerStoppage::Called | OrganizerStoppage::Withdrawn => INSTRUCTIONS,
        OrganizerStoppage::RentCalled => concat!(
            "Write a local wire brief about the supplied act. Return JSON with title, narration, flavor. ",
            "Use a three-word passive headline beginning Rent Strike. ",
            "In one past-tense sentence say only that organizers called a rent strike. ",
            "Ask one short question starting Did any tenants about joining. ",
            "No names, dates, numbers, causes, results or claims of participation."
        ),
        OrganizerStoppage::RentEnded => concat!(
            "Write a local wire brief about the supplied act. Return JSON with title, narration, flavor. ",
            "Use a three-word passive headline beginning Rent Strike. ",
            "In one past-tense sentence say only that organizers ended a rent strike. ",
            "Ask one short question starting What comes next for tenants. ",
            "No names, dates, numbers, causes, results or claims of participation."
        ),
    }
}

const fn pattern(act: OrganizerStoppage) -> Patterns {
    let title = match act {
        OrganizerStoppage::Called => {
            "^(Stoppage Call Issued|Organizers Issue Stoppage Call|Organizers Call for a Stoppage|Call to Stop Work Issued)$"
        }
        OrganizerStoppage::Withdrawn => {
            "^(Stoppage Call Withdrawn|Organizers Withdraw Stoppage Call|Call to Stop Work Withdrawn|Organizers Withdraw Call to Stop Work)$"
        }
        OrganizerStoppage::RentCalled => "^Rent Strike (Called|Declared)$",
        OrganizerStoppage::RentEnded => "^Rent Strike (Ended|Called Off)$",
    };
    let flavor = match act {
        OrganizerStoppage::Called | OrganizerStoppage::Withdrawn => {
            "^(Did anyone stop work|Did anyone walk out|Did any workers stop work|Did anyone stop working|Did anyone answer the call)[?]$"
        }
        OrganizerStoppage::RentCalled => {
            "^(Did anyone|Did any tenants|Did tenants) (join|join in|take part|join the strike|join the rent strike)[?]$"
        }
        OrganizerStoppage::RentEnded => {
            "^(What comes next|What happens next|What now)( for tenants| for the tenants)?[?]$"
        }
    };
    Patterns {
        title,
        narration: sentence(act),
        flavor,
    }
}

const fn sentence(act: OrganizerStoppage) -> &'static str {
    match act {
        OrganizerStoppage::Called => {
            "^(Organizers|The organizers|The organization) (issued|made|put out) (a stoppage call|a call to stop work|a call for a stoppage)[.]$"
        }
        OrganizerStoppage::Withdrawn => {
            "^(Organizers|The organizers|The organization) (withdrew|took back) (the stoppage call|the call to stop work|the call for a stoppage)[.]$"
        }
        OrganizerStoppage::RentCalled => {
            "^(Organizers|The organizers|The organization) (called|declared) a rent strike[.]$"
        }
        OrganizerStoppage::RentEnded => {
            "^(Organizers|The organizers|The organization) (ended|called off) (a|the) rent strike[.]$"
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct DispatchCopy {
    pub(super) title: String,
    pub(super) narration: String,
    pub(super) flavor: String,
}

fn follows<'a>(text: &'a str, allowed: &[&str]) -> Option<&'a str> {
    allowed.iter().find_map(|prefix| text.strip_prefix(prefix))
}

fn verified(act: OrganizerStoppage, raw: &str) -> Option<DispatchCopy> {
    checked(act, serde_json::from_str(raw).ok()?)
}

fn checked(act: OrganizerStoppage, copy: DispatchCopy) -> Option<DispatchCopy> {
    let title = copy.title.to_ascii_lowercase();
    let predicate = follows(
        &copy.narration,
        &["Organizers ", "The organizers ", "The organization "],
    )?;
    let subject = match act {
        OrganizerStoppage::RentCalled => {
            let headline = title.strip_prefix("rent strike ")?;
            let verb = predicate.strip_suffix(" a rent strike.")?;
            let question = follows(
                &copy.flavor,
                &["Did anyone ", "Did any tenants ", "Did tenants "],
            )?;
            return (matches!(headline, "called" | "declared")
                && matches!(verb, "called" | "declared")
                && matches!(
                    question,
                    "join?"
                        | "join in?"
                        | "take part?"
                        | "join the strike?"
                        | "join the rent strike?"
                ))
            .then_some(copy);
        }
        OrganizerStoppage::RentEnded => {
            let headline = title.strip_prefix("rent strike ")?;
            let object = follows(predicate, &["ended ", "called off "])?;
            let question = follows(
                &copy.flavor,
                &["What comes next", "What happens next", "What now"],
            )?;
            return (matches!(headline, "ended" | "called off")
                && matches!(object, "a rent strike." | "the rent strike.")
                && matches!(question, "?" | " for tenants?" | " for the tenants?"))
            .then_some(copy);
        }
        OrganizerStoppage::Called => {
            if !matches!(
                title.as_str(),
                "stoppage call issued"
                    | "organizers issue stoppage call"
                    | "organizers call for a stoppage"
                    | "call to stop work issued"
            ) {
                return None;
            }
            follows(predicate, &["issued a ", "made a ", "put out a "])?
        }
        OrganizerStoppage::Withdrawn => {
            if !matches!(
                title.as_str(),
                "stoppage call withdrawn"
                    | "organizers withdraw stoppage call"
                    | "call to stop work withdrawn"
                    | "organizers withdraw call to stop work"
            ) {
                return None;
            }
            follows(predicate, &["withdrew the ", "took back the "])?
        }
    };
    if !matches!(
        subject,
        "stoppage call." | "call to stop work." | "call for a stoppage."
    ) || !matches!(
        copy.flavor.as_str(),
        "Did anyone stop work?"
            | "Did anyone walk out?"
            | "Did any workers stop work?"
            | "Did anyone stop working?"
            | "Did anyone answer the call?"
    ) {
        return None;
    }
    Some(copy)
}

/// A reader's copy is separate from the campaign. A reload changes the request generation,
/// while a different close, viewer or receipt must never hit this file.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Issue {
    edition: String,
    model_sha256: String,
    campaign: String,
    foundation: String,
    close: String,
    period: u64,
    actor: u64,
    authority: [u8; 16],
    receipt: String,
    report: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Publication {
    issue: Issue,
    copy: DispatchCopy,
}

impl Issue {
    fn of(source: &Source) -> Option<Self> {
        let context = &source.turn.context;
        if context.perspective != Perspective::PlayerKnowledge {
            return None;
        }
        let (foundation, close) = source.turn.closed()?;
        Some(Self {
            edition: "organizer-player/en/wire-2".into(),
            model_sha256: local_narrator::MODEL_SHA256.into(),
            campaign: context.campaign.as_uuid().to_string(),
            foundation: foundation.into(),
            close: close.into(),
            period: context.tick,
            actor: source.actor,
            authority: source.authority,
            receipt: dossier::hex_bytes(source.receipt),
            report: report::account(source.act).into(),
        })
    }

    fn path(&self) -> Result<PathBuf, String> {
        let base = disk::base_directory(
            env::var_os("XDG_DATA_HOME"),
            env::var_os("HOME"),
            ".local/share",
        )?;
        let bytes = serde_json::to_vec(self).map_err(|_| "Invalid dispatch identity.")?;
        let key = dossier::hex_bytes(content_digest::sha256_of(&bytes));
        Ok(base.join("dispatches").join(format!("{key}.json")))
    }

    fn load(&self, path: &Path, act: OrganizerStoppage) -> Result<Option<DispatchCopy>, String> {
        let Some(bytes) = disk::read_capped(path, 4096)? else {
            return Ok(None);
        };
        let saved: Publication =
            serde_json::from_slice(&bytes).map_err(|_| "Malformed local dispatch.")?;
        Ok((saved.issue == *self)
            .then(|| checked(act, saved.copy))
            .flatten())
    }

    fn publish(&self, path: &Path, copy: &DispatchCopy) -> Result<(), String> {
        let bytes = serde_json::to_vec(&Publication {
            issue: self.clone(),
            copy: copy.clone(),
        })
        .map_err(|_| "The local dispatch cannot be encoded.")?;
        disk::write_atomic(path, &bytes)
    }
}

/// One bounded, revalidated lookup. A miss never asks the model to rewrite history.
pub(super) fn read_issue(source: &Source) -> Option<DispatchCopy> {
    lookup(source).ok().flatten()
}

fn lookup(source: &Source) -> Result<Option<DispatchCopy>, Failure> {
    let issue = Issue::of(source).ok_or(Failure::Input)?;
    issue
        .path()
        .and_then(|path| issue.load(&path, source.act))
        .map_err(|error| {
            log::warn!("Cannot reopen a local dispatch. {error}");
            Failure::Storage
        })
}

#[derive(Default)]
struct Library {
    source: Option<Source>,
    pending: Option<Task<Result<Option<DispatchCopy>, Failure>>>,
    published: bool,
}

impl Library {
    fn open(&mut self, source: &Source) {
        if self.source.as_ref() == Some(source) {
            return;
        }
        self.source = Some(source.clone());
        self.published = false;
        let key = source.clone();
        self.pending = Some(IoTaskPool::get().spawn(async move { lookup(&key) }));
    }

    /// Show an edition only after the atomic write. Closing the client or turning
    /// the page during this task cannot lose wording the player already saw.
    fn publish(&mut self, source: &Source, copy: DispatchCopy) {
        let Some(issue) = Issue::of(source) else {
            return;
        };
        self.pending = Some(IoTaskPool::get().spawn(async move {
            match issue.path().and_then(|path| issue.publish(&path, &copy)) {
                Ok(()) => Ok(Some(copy)),
                Err(error) => {
                    log::warn!("Cannot retain the local dispatch. {error}");
                    Err(Failure::Storage)
                }
            }
        }));
    }
}

#[derive(Default)]
pub(crate) struct Writer {
    library: Library,
    pub(super) failure: Option<Failure>,
    narrator: Option<Narrator>,
    requested: Option<Source>,
    retry: Option<Instant>,
}

impl Writer {
    pub(super) fn update(&mut self, source: Option<&Source>) -> Option<DispatchCopy> {
        let Some(source) = source else {
            self.failure = None;
            self.library = Library::default();
            self.requested = None;
            self.retry = None;
            if let Some(narrator) = &mut self.narrator {
                let _ = narrator.poll();
            }
            return None;
        };
        if self.narrator.is_none() {
            if !super::enabled() {
                return None;
            }
            self.narrator = Some(Narrator::default());
        }
        if self.library.source.as_ref() != Some(source) {
            self.failure = None;
        }
        self.library.open(source);
        // Reopening the turn starts a fresh lookup. Avoid retrying a full disk on every frame.
        if self.library.published || self.failure == Some(Failure::Storage) {
            return None;
        }
        if let Some(task) = self.library.pending.as_mut() {
            let saved = tasks::block_on(tasks::futures_lite::future::poll_once(task))?;
            self.library.pending = None;
            match saved {
                Ok(Some(copy)) => {
                    self.library.published = true;
                    return Some(copy);
                }
                Ok(None) => {}
                Err(reason) => {
                    self.failure = Some(reason);
                    return None;
                }
            }
        }
        let narrator = self.narrator.as_mut()?;
        if let Some((_, answer)) = narrator.poll() {
            if self.requested.as_ref() == Some(source) {
                match answer {
                    Ok(raw) => {
                        let Some(copy) = verified(source.act, &raw) else {
                            self.failure = Some(Failure::Response);
                            return None;
                        };
                        self.failure = None;
                        self.library.publish(source, copy);
                        return None;
                    }
                    Err(Failure::Unavailable) => {
                        // Provisioning may still be in progress. Never wait on a frame.
                        self.retry = Some(Instant::now() + Duration::from_secs(30));
                    }
                    Err(reason) => {
                        self.failure = Some(reason);
                        log::warn!("Local narration unavailable. {reason}");
                    }
                }
            }
        }
        if self.requested.as_ref() == Some(source)
            && self.retry.is_none_or(|when| Instant::now() < when)
        {
            return None;
        }
        match narrator.submit(
            source.turn.context.generation,
            instructions(source.act).to_owned(),
            report::account(source.act).to_owned(),
            pattern(source.act),
        ) {
            Err(Failure::Busy) => return None,
            Err(reason) => {
                self.failure = Some(reason);
                log::warn!("Local narration could not start. {reason}");
            }
            Ok(()) => {}
        }
        self.requested = Some(source.clone());
        self.retry = None;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unwritable_edition_stays_factual_and_explains_why() {
        use crate::test_support::EnvVarGuard;
        use crate::turn_on_screen::TurnOnScreen;
        use bevy::tasks::TaskPool;

        let data = EnvVarGuard::lock("XDG_DATA_HOME");
        let root = env::temp_dir().join(format!("babylon-publish-{}", uuid::Uuid::new_v4()));
        std::fs::write(&root, b"occupied").expect("block the data directory");
        data.set(root.to_str().expect("scratch path"));
        let mut turn = TurnOnScreen::at(42);
        turn.context.perspective = Perspective::PlayerKnowledge;
        let source = Source {
            turn,
            actor: 43,
            authority: [8; 16],
            receipt: [7; 32],
            act: OrganizerStoppage::Called,
        };
        IoTaskPool::get_or_init(TaskPool::default);
        let mut writer = Writer {
            narrator: Some(Narrator::default()),
            requested: Some(source.clone()),
            ..Writer::default()
        };
        writer.library.source = Some(source.clone());
        writer
            .library
            .publish(&source, verified(source.act, CALL).expect("valid copy"));
        let deadline = Instant::now() + Duration::from_secs(10);
        while writer.library.pending.is_some() {
            assert!(writer.update(Some(&source)).is_none());
            assert!(Instant::now() < deadline, "publication never finished");
            std::thread::yield_now();
        }
        assert_eq!(std::fs::read(&root).expect("intact"), b"occupied");
        std::fs::remove_file(root).expect("remove scratch file");
        assert_eq!(writer.failure, Some(Failure::Storage));
        assert!(writer.update(Some(&source)).is_none());
        assert!(writer.library.pending.is_none());
        assert!(writer.update(None).is_none());
        assert!(writer.failure.is_none());
    }

    #[test]
    fn a_reopened_brief_requires_its_original_disclosure_and_valid_text() {
        use crate::turn_on_screen::TurnOnScreen;
        use babylon_persistence::identity::CampaignId;
        use uuid::Uuid;
        let mut turn = TurnOnScreen::at(42);
        turn.context.perspective = Perspective::PlayerKnowledge;
        let mut original = Source {
            turn,
            actor: 43,
            authority: [8; 16],
            receipt: [7; 32],
            act: OrganizerStoppage::Called,
        };
        let issue = Issue::of(&original).expect("closed turn");
        let copy = verified(original.act, CALL).expect("valid text");
        let dir = std::env::temp_dir().join(format!("babylon-dispatch-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).expect("private scratch directory");
        let path = dir.join("issue.json");
        issue.publish(&path, &copy).expect("published");
        original.turn.context.generation += 1;
        assert_eq!(
            Issue::of(&original)
                .expect("reopened")
                .load(&path, original.act)
                .expect("read"),
            Some(copy)
        );
        let mutations: [fn(&mut Source); 8] = [
            |s| s.turn.context.campaign = CampaignId::from_uuid(Uuid::max()),
            |s| s.turn.context.tick += 1,
            |s| s.turn.foundation.push('a'),
            |s| s.turn.tick_hash = Some("another close".into()),
            |s| s.actor += 1,
            |s| s.authority[0] ^= 1,
            |s| s.receipt[0] ^= 1,
            |s| s.act = OrganizerStoppage::Withdrawn,
        ];
        for mutate in mutations {
            let mut other = original.clone();
            mutate(&mut other);
            assert_eq!(
                Issue::of(&other)
                    .expect("closed turn")
                    .load(&path, other.act)
                    .expect("read"),
                None
            );
        }
        original.turn.context.perspective = Perspective::FullObserver;
        assert!(Issue::of(&original).is_none());
        let data = std::fs::read_to_string(&path).expect("read text");
        std::fs::write(
            &path,
            data.replace("Did anyone stop work?", "The strike won."),
        )
        .expect("tamper");
        assert!(issue.load(&path, original.act).expect("read").is_none());
        std::fs::remove_file(&path).expect("discard scratch file");
        std::fs::remove_dir(&dir).expect("discard scratch directory");
    }

    // The two verified local GPU responses. Only the three display fields can cross this gate.
    const CALL: &str = r#"{"title":"Stoppage Call Issued","narration":"Organizers issued a stoppage call.","flavor":"Did anyone stop work?"}"#;
    const WITHDRAWAL: &str = r#"{"title":"Stoppage Call Withdrawn","narration":"The organizers withdrew the stoppage call.","flavor":"Did anyone stop work?"}"#;

    #[test]
    #[ignore = "requires the verified LFM3 weights, llama.cpp and a hardware Vulkan device"]
    fn all_four_wire_briefs_reach_the_client_from_the_local_model() {
        let mut narrator = Narrator::default();
        for (id, act) in [
            (44, OrganizerStoppage::Called),
            (52, OrganizerStoppage::Withdrawn),
            (56, OrganizerStoppage::RentCalled),
            (58, OrganizerStoppage::RentEnded),
        ] {
            narrator
                .submit(
                    id,
                    instructions(act).into(),
                    report::account(act).into(),
                    pattern(act),
                )
                .expect("one free request slot");
            let end = Instant::now() + Duration::from_secs(180);
            loop {
                if let Some((returned, answer)) = narrator.poll() {
                    assert_eq!(returned, id);
                    let story =
                        verified(act, &answer.expect("GPU answer")).expect("grounded brief");
                    println!(
                        "Period {id} · {}\n{}\n{}",
                        story.title, story.narration, story.flavor
                    );
                    break;
                }
                assert!(
                    Instant::now() < end,
                    "the model exceeded the runtime deadline"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }

    #[test]
    fn rent_copy_cannot_establish_payment_participation_or_a_workplace_act() {
        use OrganizerStoppage::{Called, RentCalled, RentEnded, Withdrawn};

        let call = r#"{"title":"Rent Strike Called","narration":"Organizers declared a rent strike.","flavor":"Did any tenants join?"}"#;
        let end = r#"{"title":"Rent Strike Ended","narration":"The organization ended a rent strike.","flavor":"What comes next for tenants?"}"#;
        for (expected, text) in [
            (RentCalled, call),
            (RentEnded, end),
            (Called, CALL),
            (Withdrawn, WITHDRAWAL),
        ] {
            for act in [RentCalled, RentEnded, Called, Withdrawn] {
                assert_eq!(verified(act, text).is_some(), act == expected);
            }
        }
        let turnout = call.replace("Did any tenants join?", "All tenants joined.");
        assert!(verified(RentCalled, &turnout).is_none());
        assert!(verified(RentEnded, &end.replace("Ended", "Won")).is_none());
        assert!(verified(RentEnded, &end.replace("strike.", "strike and paid rent.")).is_none());
        assert!(verified(RentEnded, &end.replace("for tenants?", "for the winners?")).is_none());
    }

    #[test]
    fn one_act_cannot_supply_another_or_establish_an_outcome() {
        let called = OrganizerStoppage::Called;
        let withdrawn = OrganizerStoppage::Withdrawn;
        assert!(verified(called, CALL).is_some());
        assert!(verified(withdrawn, WITHDRAWAL).is_some());
        assert!(verified(called, WITHDRAWAL).is_none());
        assert!(verified(withdrawn, CALL).is_none());
        assert!(verified(called, &CALL.replace("call.", "call to halt work.")).is_none());
        for forged in [
            WITHDRAWAL.replace("call.", "call during the meeting call."),
            WITHDRAWAL.replace("Did anyone stop work?", "Everyone stopped work."),
            WITHDRAWAL.replace(
                "Stoppage Call Withdrawn",
                "Organizer Call Stopped In Period 44",
            ),
            WITHDRAWAL.replace("The organizers", "The mayor"),
            WITHDRAWAL.replace('}', r#","link":"new source"}"#),
            WITHDRAWAL.replace('}', r#","title":"Stoppage Call Withdrawn"}"#),
        ] {
            assert!(verified(withdrawn, &forged).is_none());
        }
    }
}
