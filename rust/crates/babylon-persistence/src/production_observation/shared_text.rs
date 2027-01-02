//! The names that many rows of a view carry: an identity, a good, a unit.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Borrow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display, Formatter, Result as FmtResult};
use std::ops::Deref;
use std::sync::Arc;

/// One text that rows hold together. A country's view names the same businesses, goods and orders in millions of
/// places, so a copy in each place would be most of what the view weighs.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
// STYLE-EXCEPTION(EXC-04): the rows of an immutable view share one allocation of each name.
pub struct SharedText(Arc<str>);

impl SharedText {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl Deref for SharedText {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}
impl AsRef<str> for SharedText {
    fn as_ref(&self) -> &str {
        self
    }
}
impl Borrow<str> for SharedText {
    fn borrow(&self) -> &str {
        self
    }
}
impl From<&str> for SharedText {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}
impl From<String> for SharedText {
    fn from(text: String) -> Self {
        Self(text.into())
    }
}
impl From<&String> for SharedText {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}
impl From<SharedText> for String {
    fn from(text: SharedText) -> Self {
        text.as_ref().to_owned()
    }
}
impl PartialEq<str> for SharedText {
    fn eq(&self, other: &str) -> bool {
        self.as_ref() == other
    }
}
impl PartialEq<&str> for SharedText {
    fn eq(&self, other: &&str) -> bool {
        self.as_ref() == *other
    }
}
impl PartialEq<String> for SharedText {
    fn eq(&self, other: &String) -> bool {
        self.as_ref() == other
    }
}
impl PartialEq<SharedText> for String {
    fn eq(&self, other: &SharedText) -> bool {
        self == other.as_ref()
    }
}
impl PartialEq<SharedText> for &str {
    fn eq(&self, other: &SharedText) -> bool {
        *self == other.as_ref()
    }
}
impl Debug for SharedText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Debug::fmt(self.as_ref(), f)
    }
}
impl Display for SharedText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(self.as_ref(), f)
    }
}
impl Serialize for SharedText {
    fn serialize<S: Serializer>(&self, sink: S) -> Result<S::Ok, S::Error> {
        sink.serialize_str(self)
    }
}

thread_local! {
    /// The texts of the view that this thread is reading. `None` while it reads none.
    static READING: RefCell<Option<HashSet<SharedText>>> = const { RefCell::new(None) };
}

impl<'de> Deserialize<'de> for SharedText {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let text = String::deserialize(source)?;
        Ok(READING.with_borrow_mut(|known| match known {
            Some(known) => shared(known, &text),
            None => text.into(),
        }))
    }
}

/// `known` is only ever asked, never walked, so the order it keeps its texts in reaches no row.
fn shared(known: &mut HashSet<SharedText>, text: &str) -> SharedText {
    if let Some(known) = known.get(text) {
        return known.clone();
    }
    let new = SharedText::from(text);
    known.insert(new.clone());
    new
}

/// Read a view whose rows share the texts they name.
pub(crate) fn reading_shared<T>(read: impl FnOnce() -> T) -> T {
    let outer = READING.replace(Some(HashSet::new()));
    let value = read();
    READING.set(outer);
    value
}

/// The names given to the rows that are being made, each made once. They are only ever asked for, never walked.
#[derive(Default)]
pub(crate) struct Names {
    identities: HashMap<[u8; 32], SharedText>,
    texts: HashSet<SharedText>,
}

impl Names {
    /// The hexadecimal text of an identity.
    pub(crate) fn id(&mut self, identity: [u8; 32]) -> SharedText {
        self.identities
            .entry(identity)
            .or_insert_with(|| crate::michigan_economy::digest_hex(&identity).into())
            .clone()
    }
    pub(crate) fn text(&mut self, text: &str) -> SharedText {
        shared(&mut self.texts, text)
    }
}

#[cfg(test)]
mod tests {
    use super::{reading_shared, Names, SharedText};
    use std::sync::Arc;

    #[test]
    fn rows_that_name_one_thing_hold_one_text() {
        let mut names = Names::default();
        let [first, again, other] = [[7; 32], [7; 32], [8; 32]].map(|id| names.id(id));
        assert!(Arc::ptr_eq(&first.0, &again.0));
        assert_ne!(first, other);
        assert_eq!(first, crate::michigan_economy::digest_hex(&[7; 32]));
        assert!(Arc::ptr_eq(&names.text("bread").0, &names.text("bread").0));
    }

    #[test]
    fn a_view_that_is_read_shares_its_texts_and_one_text_alone_reads_the_same() {
        let stored = r#"["wayne","cook","wayne"]"#;
        let read: Vec<SharedText> =
            reading_shared(|| serde_json::from_str(stored)).expect("three texts");
        assert!(Arc::ptr_eq(&read[0].0, &read[2].0));
        let alone: Vec<SharedText> = serde_json::from_str(stored).expect("three texts");
        assert!(!Arc::ptr_eq(&alone[0].0, &alone[2].0));
        assert_eq!(read, alone);
        assert_eq!(
            serde_json::to_string(&read).expect("texts are written as text"),
            stored
        );
    }
}
