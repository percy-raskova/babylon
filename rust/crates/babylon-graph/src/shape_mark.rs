//! Which shape a graph has: its elements, their types, its edges and its members, without any of their values.
//!
//! A turn asks many times whether the graph still has the shape that its resolver was sealed on, and most turns change
//! nothing but values. A store draws a new mark whenever its shape may have changed, so a resolver that has compared a
//! marked shape once knows the answer the next time.
use std::sync::atomic::{AtomicU64, Ordering};

/// The next mark. 0 is no mark.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// One shape of one store. No two shapes have the same mark, and a copy keeps the mark of its original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeMark(u64);

impl ShapeMark {
    /// A mark that no shape has had yet.
    #[must_use]
    pub fn new() -> Self {
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for ShapeMark {
    fn default() -> Self {
        Self::new()
    }
}

/// The last shape that a resolver found equal to its own.
#[derive(Debug, Default)]
pub(crate) struct SeenShape(AtomicU64);

impl SeenShape {
    pub(crate) fn is(&self, shape: Option<ShapeMark>) -> bool {
        shape.is_some_and(|shape| self.0.load(Ordering::Relaxed) == shape.0)
    }

    pub(crate) fn keep(&self, shape: Option<ShapeMark>) {
        if let Some(shape) = shape {
            self.0.store(shape.0, Ordering::Relaxed);
        }
    }
}

impl Clone for SeenShape {
    fn clone(&self) -> Self {
        Self(AtomicU64::new(self.0.load(Ordering::Relaxed)))
    }
}

/// What a resolver has compared says nothing about what it resolves.
impl PartialEq for SeenShape {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for SeenShape {}
