//! A parsed view of the workspace's Rust modules, built with `syn` and no
//! build: which files a crate root reaches through non-test `mod`
//! declarations, and, per file, the identifiers and string literals its
//! non-test code names and the public free functions that build causal
//! events.
//!
//! "Non-test" drops every item, module and impl function carrying a
//! `#[cfg(test)]` attribute (but not `#[cfg(not(test))]`), so an
//! `include_str!` inside a `#[cfg(test)] mod tests` never counts as wiring.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::TokenStream;
use proc_macro2::TokenTree;
use syn::visit;
use syn::visit::Visit;
use syn::{
    Attribute, Ident, ImplItemFn, Item, ItemFn, ItemMod, LitStr, Macro, Meta, ReturnType,
    Visibility,
};

/// The type that marks a free function as a causal-event producer (ADR340)
/// when it returns it; so does any type whose name ends `Events`
/// (`ActEvents`, `PeriodEvents`, `CityPdPeriodEvents`, ...).
pub const EVENT_TYPE: &str = "CausalEvent";
const EVENT_BUNDLE_SUFFIX: &str = "Events";

/// What one file's non-test code names.
#[derive(Debug, Default, Clone)]
pub struct FileSummary {
    pub idents: BTreeSet<String>,
    pub literals: Vec<String>,
    /// Public free functions whose return type names [`EVENT_TYPE`] or an `...Events` bundle,
    /// except decoders (`decode*`), which rebuild stored events.
    pub event_fns: Vec<String>,
    mods: Vec<ModDecl>,
}

impl FileSummary {
    /// Whether the non-test code names `symbol`: every `::` segment of an
    /// identifier-like symbol as an identifier (or a whole string literal),
    /// or a path-like symbol inside a string literal.
    #[must_use]
    pub fn names(&self, symbol: &str) -> bool {
        if is_identifier_path(symbol) {
            symbol.split("::").all(|segment| {
                self.idents.contains(segment) || self.literals.iter().any(|lit| lit == segment)
            })
        } else {
            self.literals.iter().any(|lit| lit.contains(symbol))
        }
    }
}

/// Whether `symbol` is `ident` or `ident::ident...`.
#[must_use]
pub fn is_identifier_path(symbol: &str) -> bool {
    !symbol.is_empty()
        && symbol.split("::").all(|segment| {
            !segment.is_empty()
                && segment
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || character == '_')
        })
}

/// Where a file sits in its crate's module tree, which decides where its
/// `mod child;` declarations resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModuleFile {
    /// `lib.rs`, `main.rs` or a `src/bin/` root: children sit beside it.
    CrateRoot,
    /// Any other module file: children sit in the directory named after it.
    Nested,
}

#[derive(Debug, Clone)]
struct ModDecl {
    name: String,
    path_attribute: Option<String>,
    inline: Vec<String>,
}

/// Parsed files keyed by their path relative to the checked root.
pub struct SourceIndex {
    root: PathBuf,
    files: BTreeMap<String, FileSummary>,
}

impl SourceIndex {
    #[must_use]
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: BTreeMap::new(),
        }
    }

    /// The summary of a file a tree walk already parsed.
    #[must_use]
    pub fn summary(&self, relative: &str) -> Option<&FileSummary> {
        self.files.get(relative)
    }

    /// Parse `relative` on its own (outside any tree walk) and return it.
    ///
    /// # Errors
    /// A string when the file cannot be read or parsed.
    pub fn file(&mut self, relative: &str) -> Result<&FileSummary, String> {
        if !self.files.contains_key(relative) {
            let summary = self.parse(relative)?;
            self.files.insert(relative.to_owned(), summary);
        }
        self.files
            .get(relative)
            .ok_or_else(|| format!("{relative}: parsed file vanished from the index"))
    }

    /// Every file the crate root `entry` reaches through non-test `mod`
    /// declarations, `entry` included. A missing `entry` reaches nothing.
    ///
    /// # Errors
    /// A string when a reached file cannot be read or parsed.
    pub fn tree(&mut self, entry: &str) -> Result<BTreeSet<String>, String> {
        let mut reached = BTreeSet::new();
        if !self.root.join(entry).is_file() {
            return Ok(reached);
        }
        let mut pending = vec![(entry.to_owned(), ModuleFile::CrateRoot)];
        while let Some((file, place)) = pending.pop() {
            if !reached.insert(file.clone()) {
                continue;
            }
            let mods = self.file(&file)?.mods.clone();
            for decl in &mods {
                if let Some(child) = self.resolve_child(&file, place, decl) {
                    pending.push((child, ModuleFile::Nested));
                }
            }
        }
        Ok(reached)
    }

    fn parse(&self, relative: &str) -> Result<FileSummary, String> {
        let text = std::fs::read_to_string(self.root.join(relative))
            .map_err(|error| format!("{relative}: {error}"))?;
        let file = syn::parse_file(&text).map_err(|error| format!("{relative}: {error}"))?;
        let mut scan = Scan::default();
        scan.visit_file(&file);
        Ok(scan.summary)
    }

    fn resolve_child(&self, file: &str, place: ModuleFile, decl: &ModDecl) -> Option<String> {
        let file_path = Path::new(file);
        let parent = file_path.parent().unwrap_or_else(|| Path::new(""));
        let mut base = if place == ModuleFile::CrateRoot
            || file_path.file_name().is_some_and(|name| name == "mod.rs")
        {
            parent.to_path_buf()
        } else {
            parent.join(file_path.file_stem().unwrap_or_default())
        };
        if let Some(explicit) = &decl.path_attribute {
            let mut target = parent.to_path_buf();
            for segment in &decl.inline {
                target.push(segment);
            }
            target.push(explicit);
            return self.existing(&target);
        }
        for segment in &decl.inline {
            base.push(segment);
        }
        self.existing(&base.join(format!("{}.rs", decl.name)))
            .or_else(|| self.existing(&base.join(&decl.name).join("mod.rs")))
    }

    fn existing(&self, relative: &Path) -> Option<String> {
        self.root
            .join(relative)
            .is_file()
            .then(|| relative.to_string_lossy().replace('\\', "/"))
    }
}

#[derive(Default)]
struct Scan {
    summary: FileSummary,
    inline: Vec<String>,
}

impl<'ast> Visit<'ast> for Scan {
    fn visit_item(&mut self, item: &'ast Item) {
        if has_cfg_test(item_attributes(item)) {
            return;
        }
        visit::visit_item(self, item);
    }

    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        let name = item.ident.to_string();
        if item.content.is_none() {
            self.summary.mods.push(ModDecl {
                name,
                path_attribute: path_attribute(&item.attrs),
                inline: self.inline.clone(),
            });
            return;
        }
        self.inline.push(name);
        visit::visit_item_mod(self, item);
        self.inline.pop();
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if has_cfg_test(&item.attrs) {
            return;
        }
        visit::visit_impl_item_fn(self, item);
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        let name = item.sig.ident.to_string();
        if matches!(item.vis, Visibility::Public(_))
            && !name.starts_with("decode")
            && returns_events(&item.sig.output)
        {
            self.summary.event_fns.push(name);
        }
        visit::visit_item_fn(self, item);
    }

    fn visit_ident(&mut self, ident: &'ast Ident) {
        self.summary.idents.insert(ident.to_string());
    }

    fn visit_lit_str(&mut self, literal: &'ast LitStr) {
        self.summary.literals.push(literal.value());
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        visit::visit_macro(self, mac);
        scan_tokens(mac.tokens.clone(), &mut self.summary);
    }
}

/// Macro bodies are opaque to the AST: record their identifiers and the
/// text inside their string literals, so `include_bytes!("…/x.bsl")` and a
/// call inside `format!` both count.
fn scan_tokens(tokens: TokenStream, summary: &mut FileSummary) {
    for token in tokens {
        match token {
            TokenTree::Ident(ident) => {
                summary.idents.insert(ident.to_string());
            }
            TokenTree::Literal(literal) => {
                let text = literal.to_string();
                if let (Some(start), Some(end)) = (text.find('"'), text.rfind('"')) {
                    if end > start {
                        summary.literals.push(text[start + 1..end].to_owned());
                    }
                }
            }
            TokenTree::Group(group) => scan_tokens(group.stream(), summary),
            TokenTree::Punct(_) => {}
        }
    }
}

fn returns_events(output: &ReturnType) -> bool {
    struct Names(BTreeSet<String>);
    impl<'ast> Visit<'ast> for Names {
        fn visit_ident(&mut self, ident: &'ast Ident) {
            self.0.insert(ident.to_string());
        }
    }
    let ReturnType::Type(_, ty) = output else {
        return false;
    };
    let mut names = Names(BTreeSet::new());
    names.visit_type(ty);
    names
        .0
        .iter()
        .any(|name| name == EVENT_TYPE || name.ends_with(EVENT_BUNDLE_SUFFIX))
}

fn has_cfg_test(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        if !attribute.path().is_ident("cfg") {
            return false;
        }
        let Meta::List(list) = &attribute.meta else {
            return false;
        };
        let text = list.tokens.to_string();
        let words: Vec<&str> = text
            .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
            .collect();
        words.contains(&"test") && !words.contains(&"not")
    })
}

fn path_attribute(attributes: &[Attribute]) -> Option<String> {
    attributes.iter().find_map(|attribute| {
        if !attribute.path().is_ident("path") {
            return None;
        }
        let Meta::NameValue(pair) = &attribute.meta else {
            return None;
        };
        let syn::Expr::Lit(expression) = &pair.value else {
            return None;
        };
        match &expression.lit {
            syn::Lit::Str(text) => Some(text.value()),
            _ => None,
        }
    })
}

fn item_attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(inner) => &inner.attrs,
        Item::Enum(inner) => &inner.attrs,
        Item::ExternCrate(inner) => &inner.attrs,
        Item::Fn(inner) => &inner.attrs,
        Item::ForeignMod(inner) => &inner.attrs,
        Item::Impl(inner) => &inner.attrs,
        Item::Macro(inner) => &inner.attrs,
        Item::Mod(inner) => &inner.attrs,
        Item::Static(inner) => &inner.attrs,
        Item::Struct(inner) => &inner.attrs,
        Item::Trait(inner) => &inner.attrs,
        Item::TraitAlias(inner) => &inner.attrs,
        Item::Type(inner) => &inner.attrs,
        Item::Union(inner) => &inner.attrs,
        Item::Use(inner) => &inner.attrs,
        _ => &[],
    }
}
