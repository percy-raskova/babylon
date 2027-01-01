//! What a modder adds to a new national game: the `.bsl` files of rules and the `.toml` files of figures of a mods
//! folder, read once when the campaign is captured. The rules join the captured rule pack and the figures the
//! captured policy, so an opened campaign and its replay run the captured ones, never what the folder holds later.
use super::mod_figures::{self, ModFigures, MOD_FIGURES_EXTENSION};
use babylon_bsl::rule_pipeline;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;

/// The largest mod file the capture reads.
pub const MAX_MOD_FILE_BYTES: u64 = 1024 * 1024;
/// The most mod files one capture reads, of either kind.
pub const MAX_MOD_FILES: usize = 256;
/// The extension of a mod rule file. Files that are neither rules nor figures, such as a README, are not read.
pub const MOD_FILE_EXTENSION: &str = "bsl";

/// One mod file: its name in the folder and its exact bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModRuleFile {
    name: String,
    text: String,
}

impl ModRuleFile {
    /// The file's name in the mods folder.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    /// The file's exact text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The mod files of one capture, the rules and the figures each in byte order of their names. Empty when the
/// folder is absent or holds neither.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModRules {
    files: Vec<ModRuleFile>,
    figures: Vec<ModFigures>,
}

/// Why a mod file or folder cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModFolderError {
    /// The folder or a file in it cannot be read.
    Read { name: String },
    /// A file name is not UTF-8 or holds a control character.
    Name { name: String },
    /// A file is larger than [`MAX_MOD_FILE_BYTES`].
    TooLarge { name: String },
    /// The folder holds more than [`MAX_MOD_FILES`] rule files.
    TooMany,
    /// Two files share a name.
    Duplicate { name: String },
    /// A file is not UTF-8.
    Encoding { name: String },
    /// A file of rules does not read as BSL rules on its own (a parse error, no rule, a duplicate rule id
    /// or an intrinsic declaration), or a file of figures changes what a mod may not, or by a wrong figure.
    Content { name: String, detail: String },
}

impl std::fmt::Display for ModFolderError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Read { name } => write!(f, "mod file {name} cannot be read"),
            Self::Name { name } => write!(
                f,
                "mod file name {name:?} must be UTF-8 without control characters"
            ),
            Self::TooLarge { name } => write!(
                f,
                "mod file {name} is larger than {MAX_MOD_FILE_BYTES} bytes"
            ),
            Self::TooMany => write!(
                f,
                "the mods folder holds more than {MAX_MOD_FILES} files of rules and figures"
            ),
            Self::Duplicate { name } => write!(f, "mod file {name} is given twice"),
            Self::Encoding { name } => write!(f, "mod file {name} is not UTF-8"),
            Self::Content { name, detail } => write!(f, "mod file {name}: {detail}"),
        }
    }
}

impl std::error::Error for ModFolderError {}

impl ModRules {
    /// No mod: the shipped rules and figures alone.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            files: Vec::new(),
            figures: Vec::new(),
        }
    }

    /// The mod files of a folder: every file named `*.bsl` or `*.toml` directly in it, in byte order of their
    /// names. A folder that does not exist holds no mod.
    ///
    /// # Errors
    /// Refuses an unreadable folder or file, a file name that is not UTF-8, a file over the size
    /// bound, too many files, and a file that does not read as BSL rules or as figures on its own.
    pub fn read_folder(folder: &Path) -> Result<Self, ModFolderError> {
        let folder_name = || folder.display().to_string();
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::none()),
            Err(_) => {
                return Err(ModFolderError::Read {
                    name: folder_name(),
                })
            }
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| ModFolderError::Read {
                name: folder_name(),
            })?;
            let path = entry.path();
            let extension = path.extension().and_then(|extension| extension.to_str());
            if !matches!(extension, Some(MOD_FILE_EXTENSION | MOD_FIGURES_EXTENSION)) {
                continue;
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|raw| ModFolderError::Name {
                    name: raw.to_string_lossy().into_owned(),
                })?;
            let metadata =
                fs::metadata(&path).map_err(|_| ModFolderError::Read { name: name.clone() })?;
            if !metadata.is_file() {
                continue;
            }
            if files.len() == MAX_MOD_FILES {
                return Err(ModFolderError::TooMany);
            }
            let mut bytes = Vec::new();
            File::open(&path)
                .and_then(|file| file.take(MAX_MOD_FILE_BYTES + 1).read_to_end(&mut bytes))
                .map_err(|_| ModFolderError::Read { name: name.clone() })?;
            files.push((name, bytes));
        }
        Self::from_files(files)
    }

    /// The mod files given by name and bytes, put in byte order of their names.
    ///
    /// # Errors
    /// As [`Self::read_folder`], without the folder's own refusals.
    pub fn from_files(files: Vec<(String, Vec<u8>)>) -> Result<Self, ModFolderError> {
        if files.len() > MAX_MOD_FILES {
            return Err(ModFolderError::TooMany);
        }
        let mut admitted = Vec::with_capacity(files.len());
        let mut figures = Vec::new();
        for (name, bytes) in files {
            if name.is_empty() || name.chars().any(char::is_control) {
                return Err(ModFolderError::Name { name });
            }
            if u64::try_from(bytes.len()).map_or(true, |length| length > MAX_MOD_FILE_BYTES) {
                return Err(ModFolderError::TooLarge { name });
            }
            let Ok(text) = String::from_utf8(bytes) else {
                return Err(ModFolderError::Encoding { name });
            };
            let extension = Path::new(&name).extension();
            if extension.is_some_and(|extension| extension == MOD_FIGURES_EXTENSION) {
                figures.push(ModFigures::read(name, &text)?);
                continue;
            }
            match rule_pipeline::split_content(&text) {
                Ok((intrinsics, rules)) if intrinsics.is_empty() && !rules.is_empty() => {}
                Ok((intrinsics, _)) if !intrinsics.is_empty() => {
                    return Err(ModFolderError::Content {
                        name,
                        detail: "declares an intrinsic; a mod adds rules only".to_owned(),
                    })
                }
                Ok(_) => {
                    return Err(ModFolderError::Content {
                        name,
                        detail: "holds no rule".to_owned(),
                    })
                }
                Err(error) => {
                    return Err(ModFolderError::Content {
                        name,
                        detail: error.to_string(),
                    })
                }
            }
            admitted.push(ModRuleFile { name, text });
        }
        admitted.sort_by(|left, right| left.name.as_bytes().cmp(right.name.as_bytes()));
        if let Some(pair) = admitted
            .windows(2)
            .find(|pair| pair[0].name == pair[1].name)
        {
            return Err(ModFolderError::Duplicate {
                name: pair[0].name.clone(),
            });
        }
        figures.sort_by(|left, right| left.name().as_bytes().cmp(right.name().as_bytes()));
        mod_figures::refuse_shared_rows(&figures)?;
        Ok(Self {
            files: admitted,
            figures,
        })
    }

    /// Whether no mod file was read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.figures.is_empty()
    }

    /// The files of figures in capture order.
    #[must_use]
    pub fn figures(&self) -> &[ModFigures] {
        &self.figures
    }

    /// The game's defines with every file of figures after them, each a row of `[[mod_figures]]` that names its
    /// file.
    ///
    /// # Errors
    /// `Content` for a file that does not write back as TOML.
    pub fn compose_figures(&self, defines: &[u8]) -> Result<Vec<u8>, ModFolderError> {
        mod_figures::compose(&self.figures, defines)
    }

    /// The mod files of rules in capture order.
    #[must_use]
    pub fn files(&self) -> &[ModRuleFile] {
        &self.files
    }

    /// The shipped rules with every mod file after them, each opened by a comment that names its
    /// file. The comment is not a rule: the captured bytes keep each mod's file name for a reader.
    #[must_use]
    pub fn compose(&self, shipped: &[u8]) -> Vec<u8> {
        let mut pack = shipped.to_vec();
        for file in &self.files {
            pack.extend_from_slice(b"\n; mod ");
            pack.extend_from_slice(file.name.as_bytes());
            pack.push(b'\n');
            pack.extend_from_slice(file.text.as_bytes());
        }
        pack
    }

    /// The mod file that holds a rule id, when one does.
    #[must_use]
    pub fn file_of(&self, rule_id: &str) -> Option<&str> {
        self.files.iter().find_map(|file| {
            let (_, rules) = rule_pipeline::split_content(&file.text).ok()?;
            rules
                .iter()
                .any(|rule| rule.rule_id == rule_id)
                .then_some(file.name.as_str())
        })
    }
}
