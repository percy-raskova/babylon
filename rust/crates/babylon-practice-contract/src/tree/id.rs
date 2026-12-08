//! Tree kinds, validated slugs, and the node identity an adoption act carries.

use std::fmt::{Display, Formatter, Result as FormatResult};
use std::str::FromStr;

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

/// Domain of the content digest that names a tree node.
pub const TREE_NODE_DOMAIN_BYTES: &[u8] = b"babylon.tree-node.v1";

/// Which tree a node belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeKind {
    /// An organization's doctrine tree.
    Doctrine,
    /// The State's tree.
    State,
}

impl TreeKind {
    /// The byte that names the kind inside a node identity.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Doctrine => 0,
            Self::State => 1,
        }
    }
}

/// Why a string is not a slug.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlugError {
    /// The slug is empty.
    Empty,
    /// The slug is longer than [`TreeNodeId::MAX_LEN`] bytes.
    TooLong,
    /// A character is not a lowercase ASCII letter, a digit or a hyphen.
    InvalidCharacter,
    /// The slug does not start with a lowercase letter.
    LeadingNonLetter,
    /// The slug ends with a hyphen or holds two hyphens in a row.
    MisplacedHyphen,
}

impl Display for SlugError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "tree slug: {self:?}")
    }
}

impl std::error::Error for SlugError {}

/// The longest slug, in bytes.
const SLUG_MAX_LEN: usize = 64;

/// Check the slug form: a lowercase letter, then lowercase letters, digits and
/// single inner hyphens, at most [`SLUG_MAX_LEN`] bytes.
fn validate_slug(slug: &str) -> Result<(), SlugError> {
    if slug.is_empty() {
        return Err(SlugError::Empty);
    }
    if slug.len() > SLUG_MAX_LEN {
        return Err(SlugError::TooLong);
    }
    if !slug
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(SlugError::InvalidCharacter);
    }
    if !slug.as_bytes()[0].is_ascii_lowercase() {
        return Err(SlugError::LeadingNonLetter);
    }
    if slug.ends_with('-') || slug.contains("--") {
        return Err(SlugError::MisplacedHyphen);
    }
    Ok(())
}

/// A tree node's id: a validated slug, unique within a catalog.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TreeNodeId(String);

impl TreeNodeId {
    /// The longest id, in bytes.
    pub const MAX_LEN: usize = SLUG_MAX_LEN;

    /// A node id from its slug.
    ///
    /// # Errors
    ///
    /// Returns the [`SlugError`] for a string that is not a slug.
    pub fn new(slug: &str) -> Result<Self, SlugError> {
        validate_slug(slug)?;
        Ok(Self(slug.to_owned()))
    }

    /// The slug.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The node's 32-byte identity in the given tree, which
    /// `EventPractice::TreeNode` carries.
    ///
    /// The digest covers [`TREE_NODE_DOMAIN_BYTES`], a zero separator, the
    /// tree kind's code and the slug bytes, so a doctrine node and a State
    /// node with one slug never share an identity.
    #[must_use]
    pub fn identity(&self, tree: TreeKind) -> [u8; 32] {
        let mut bytes = Vec::from(TREE_NODE_DOMAIN_BYTES);
        bytes.push(0);
        bytes.push(tree.code());
        bytes.extend_from_slice(self.0.as_bytes());
        content_digest::sha256_of(&bytes)
    }
}

impl FromStr for TreeNodeId {
    type Err = SlugError;

    fn from_str(slug: &str) -> Result<Self, Self::Err> {
        Self::new(slug)
    }
}

impl TryFrom<String> for TreeNodeId {
    type Error = SlugError;

    fn try_from(slug: String) -> Result<Self, Self::Error> {
        validate_slug(&slug)?;
        Ok(Self(slug))
    }
}

impl From<TreeNodeId> for String {
    fn from(id: TreeNodeId) -> Self {
        id.0
    }
}

impl Display for TreeNodeId {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.write_str(&self.0)
    }
}

/// A tag a node sets on its holder: a validated slug that later content and
/// rules read by name. A tag carries no number.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct NodeTag(String);

impl NodeTag {
    /// A tag from its slug.
    ///
    /// # Errors
    ///
    /// Returns the [`SlugError`] for a string that is not a slug.
    pub fn new(slug: &str) -> Result<Self, SlugError> {
        validate_slug(slug)?;
        Ok(Self(slug.to_owned()))
    }

    /// The slug.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for NodeTag {
    type Err = SlugError;

    fn from_str(slug: &str) -> Result<Self, Self::Err> {
        Self::new(slug)
    }
}

impl TryFrom<String> for NodeTag {
    type Error = SlugError;

    fn try_from(slug: String) -> Result<Self, Self::Error> {
        validate_slug(&slug)?;
        Ok(Self(slug))
    }
}

impl From<NodeTag> for String {
    fn from(tag: NodeTag) -> Self {
        tag.0
    }
}

impl Display for NodeTag {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.write_str(&self.0)
    }
}
