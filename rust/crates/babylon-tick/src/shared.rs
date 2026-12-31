//! Large immutable parts of a campaign that its session and a reader beside play hold together.

use std::ops::Deref;
// STYLE-EXCEPTION(EXC-04): the last closed period is read beside play from the worlds that play goes on from.
use std::sync::Arc;

/// One immutable part of a campaign, held by its session and by whoever still reads the period that closed with it.
/// Nobody can change it, and it is given back once the last of them lets go.
#[derive(Debug)]
// STYLE-EXCEPTION(EXC-04): a world holds hundreds of megabytes, and play goes on from it while its period is read.
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    #[must_use]
    pub fn of(part: T) -> Self {
        // STYLE-EXCEPTION(EXC-04): the owner adopts the part without a copy.
        Self(Arc::new(part))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        // STYLE-EXCEPTION(EXC-04): another reader of the same part, and no copy of it.
        Self(Arc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::Shared;

    #[test]
    fn readers_hold_the_same_part_and_no_copy_of_it() {
        let first = Shared::of(vec![1, 2, 3]);
        let second = first.clone();
        assert!(std::ptr::eq(first.as_ptr(), second.as_ptr()));
        drop(first);
        assert_eq!(*second, [1, 2, 3]);
    }
}
