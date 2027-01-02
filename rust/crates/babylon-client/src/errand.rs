//! A read away from the drawing thread (ADR579, UI-07).
//!
//! A loader sends for what it wants by a key, looks each frame whether the answer has come, and
//! throws an answer away whose key is no longer the one it wants. At most one read of a loader is
//! under way, since a read of the store can't be stopped halfway.

use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

/// The one read of a loader that is under way: what it is of, and the answer once it has come.
#[derive(Resource, Debug)]
pub(crate) struct Errand<K: Send + Sync + 'static, T: Send + Sync + 'static> {
    out: Option<(K, Task<T>)>,
    /// When a read that came back with nothing yet may be sent for again, in seconds.
    rests_until: Option<f64>,
}

impl<K: Send + Sync, T: Send + Sync> Default for Errand<K, T> {
    fn default() -> Self {
        Self {
            out: None,
            rests_until: None,
        }
    }
}

impl<K: Clone + Send + Sync, T: Send + Sync> Errand<K, T> {
    /// Sends for `key`. The rest before it is over.
    pub(crate) fn send(&mut self, key: &K, read: impl FnOnce(&K) -> T + Send + 'static) {
        let asked = key.clone();
        let task = IoTaskPool::get_or_init(TaskPool::default).spawn(async move { read(&asked) });
        self.out = Some((key.clone(), task));
        self.rests_until = None;
    }

    /// The answer that has come, with the key it is of. It comes back once.
    pub(crate) fn back(&mut self) -> Option<(K, T)> {
        let (_, task) = self.out.as_mut()?;
        let answer = tasks::block_on(tasks::futures_lite::future::poll_once(task))?;
        self.out.take().map(|(key, _)| (key, answer))
    }

    /// Whether a read is under way.
    pub(crate) const fn is_out(&self) -> bool {
        self.out.is_some()
    }

    /// Waits until `then` before the next read.
    pub(crate) const fn rest_until(&mut self, then: f64) {
        self.rests_until = Some(then);
    }

    /// Another key is wanted, so there is nothing to wait for.
    pub(crate) const fn rouse(&mut self) {
        self.rests_until = None;
    }

    /// Whether the loader may send at `now`: nothing is under way, and no rest is left.
    pub(crate) fn is_free(&self, now: f64) -> bool {
        !self.is_out() && self.rests_until.is_none_or(|then| now >= then)
    }
}

#[cfg(test)]
mod tests {
    use super::Errand;
    use std::thread;
    use std::time::Duration;

    fn wait(errand: &mut Errand<u64, u64>) -> (u64, u64) {
        for _ in 0..2_000 {
            if let Some(answer) = errand.back() {
                return answer;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("the read never came back");
    }

    #[test]
    fn an_answer_comes_back_once_with_the_key_it_is_of() {
        let mut errand = Errand::default();
        assert!(errand.is_free(0.0) && errand.back().is_none());
        errand.send(&4, |period| period * 10);
        assert!(errand.is_out() && !errand.is_free(0.0));
        assert_eq!(wait(&mut errand), (4, 40));
        assert!(!errand.is_out() && errand.back().is_none());
    }

    #[test]
    fn a_loader_rests_until_its_time_or_until_something_else_is_wanted() {
        let mut errand = Errand::<u64, u64>::default();
        errand.rest_until(3.0);
        assert!(!errand.is_free(2.9) && errand.is_free(3.0));
        errand.rouse();
        assert!(errand.is_free(0.0));
        errand.rest_until(3.0);
        errand.send(&1, |period| *period);
        wait(&mut errand);
        assert!(errand.is_free(0.0), "a read that was sent ends the rest");
    }
}
