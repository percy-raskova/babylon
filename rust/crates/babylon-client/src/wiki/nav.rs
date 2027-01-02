//! Wiki page navigation: one open page with back and forward history.
//!
//! Opening a page pushes the current one back and clears the forward stack,
//! so a fresh subject is never reachable from stale forward history. Going
//! back or forward moves one page at a time and keeps the other direction
//! reachable. The history is plain page identity: a re-read of the same
//! committed period always re-derives its scope from the session, never
//! from the navigation stack.

use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};
use bevy::prelude::{Message, Resource};

/// One wiki page target: the subject identity and its retained label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiPageTarget {
    subject: ArchivePageRef,
    label: Option<String>,
}

impl WikiPageTarget {
    /// Bind one exact subject identity with its optional retained label.
    ///
    /// `None` refuses an invalid subject identity, exactly like the Archive.
    #[must_use]
    pub fn new(
        kind: ArchiveSubjectKind,
        id: impl Into<String>,
        label: Option<String>,
    ) -> Option<Self> {
        ArchivePageRef::try_new(kind, id.into())
            .ok()
            .map(|subject| Self { subject, label })
    }

    /// Bind a subject identity that is already well formed with its optional label.
    #[must_use]
    pub const fn of(subject: ArchivePageRef, label: Option<String>) -> Self {
        Self { subject, label }
    }

    /// The exact subject identity this page is about.
    #[must_use]
    pub const fn subject(&self) -> &ArchivePageRef {
        &self.subject
    }

    /// The retained label the opener carried, when it had one.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }
}

/// A request to open one wiki page: from the dossier card's way-in, from a
/// subject link on an open page, or from the organizer's archive targets.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct WikiPageRequested {
    /// The page to open. Invalid identities are refused at request time,
    /// so a request always carries a well-formed subject.
    pub target: WikiPageTarget,
}

/// The open wiki page with its back and forward history.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct WikiNavigation {
    current: Option<WikiPageTarget>,
    back: Vec<WikiPageTarget>,
    forward: Vec<WikiPageTarget>,
}

impl WikiNavigation {
    /// The page currently open, if any.
    #[must_use]
    pub fn current(&self) -> Option<&WikiPageTarget> {
        self.current.as_ref()
    }

    /// Whether a previous page exists to step back to.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Whether a forward page exists to step to again.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Open one page: the current page goes back, forward history clears,
    /// and opening the page already shown does nothing.
    pub fn open(&mut self, target: WikiPageTarget) {
        if self.current.as_ref() == Some(&target) {
            return;
        }
        if let Some(current) = self.current.take() {
            self.back.push(current);
        }
        self.forward.clear();
        self.current = Some(target);
    }

    /// Step one page back; the current page becomes reachable forward.
    ///
    /// Returns whether a page was actually shown.
    pub fn go_back(&mut self) -> bool {
        let Some(current) = self.current.take() else {
            return false;
        };
        let Some(previous) = self.back.pop() else {
            self.current = Some(current);
            return false;
        };
        self.forward.push(current);
        self.current = Some(previous);
        true
    }

    /// Step one page forward; the current page goes back again.
    ///
    /// Returns whether a page was actually shown.
    pub fn go_forward(&mut self) -> bool {
        let Some(current) = self.current.take() else {
            return false;
        };
        let Some(next) = self.forward.pop() else {
            self.current = Some(current);
            return false;
        };
        self.back.push(current);
        self.current = Some(next);
        true
    }

    /// A label can contain facts disclosed only on the turn that supplied the link.
    pub(super) fn forget_labels(&mut self) {
        for page in self
            .current
            .iter_mut()
            .chain(&mut self.back)
            .chain(&mut self.forward)
        {
            page.label = None;
        }
    }

    /// Close the page view; history is kept for nothing, by design.
    pub fn close(&mut self) {
        self.current = None;
        self.back.clear();
        self.forward.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str) -> WikiPageTarget {
        WikiPageTarget::new(ArchiveSubjectKind::Workplace, id, Some("Wayne shop".into()))
            .expect("the authored fixture satisfies the constructor invariants")
    }

    #[test]
    fn opening_a_page_pushes_the_current_back_and_clears_forward() {
        let mut navigation = WikiNavigation::default();
        navigation.open(page("7"));
        navigation.open(page("9"));
        navigation.go_back();
        navigation.open(page("11"));

        assert_eq!(navigation.current(), Some(&page("11")));
        assert!(navigation.can_go_back());
        assert_eq!(navigation.forward, Vec::new());
    }

    #[test]
    fn back_and_forward_step_one_page_at_a_time_and_keep_both_reachable() {
        let mut navigation = WikiNavigation::default();
        navigation.open(page("7"));
        navigation.open(page("9"));
        navigation.open(page("11"));

        assert!(navigation.go_back());
        assert_eq!(navigation.current(), Some(&page("9")));
        assert!(navigation.can_go_forward());

        assert!(navigation.go_forward());
        assert_eq!(navigation.current(), Some(&page("11")));
        assert!(!navigation.can_go_forward());

        while navigation.go_back() {}
        assert_eq!(navigation.current(), Some(&page("7")));
        assert!(!navigation.can_go_back());
    }

    #[test]
    fn opening_the_page_already_shown_keeps_history_untouched() {
        let mut navigation = WikiNavigation::default();
        navigation.open(page("7"));
        navigation.open(page("9"));
        let before = navigation.clone();
        navigation.open(page("9"));
        assert_eq!(navigation, before);
    }

    #[test]
    fn stepping_without_history_shows_nothing_new() {
        let mut navigation = WikiNavigation::default();
        assert!(!navigation.go_back());
        assert!(!navigation.go_forward());

        navigation.open(page("7"));
        assert!(!navigation.go_forward());
        assert_eq!(navigation.current(), Some(&page("7")));
    }

    #[test]
    fn closing_leaves_no_open_page_and_no_history_to_misread() {
        let mut navigation = WikiNavigation::default();
        navigation.open(page("7"));
        navigation.open(page("9"));
        navigation.close();

        assert_eq!(navigation.current(), None);
        assert!(!navigation.can_go_back());
        assert!(!navigation.can_go_forward());
    }
}
