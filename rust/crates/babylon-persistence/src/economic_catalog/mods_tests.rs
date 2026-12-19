//! Reading a mods folder and composing its files after the shipped rules.
use super::mods::{ModFolderError, ModRuleFile, ModRules, MAX_MOD_FILE_BYTES};
use super::rule_pack_tests::MOD_RULE;
use std::path::PathBuf;

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("babylon-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("the fixture folder is creatable");
        Self(path)
    }
    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(name), bytes).expect("the fixture file is writable");
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_absent_folder_holds_no_mod() {
    let mods = ModRules::read_folder(&std::env::temp_dir().join("babylon-mods-never-made"))
        .expect("an absent folder");
    assert!(mods.is_empty());
    assert_eq!(mods.compose(b"shipped"), b"shipped");
}

#[test]
fn the_folder_reads_rule_files_in_name_order_and_skips_the_rest() {
    let folder = Folder::new("order");
    let second = MOD_RULE.replace("organization-period", "second");
    folder.write("b-second.bsl", second.as_bytes());
    folder.write("a-first.bsl", MOD_RULE.as_bytes());
    folder.write("README.md", b"not a rule");
    std::fs::create_dir(folder.0.join("nested.bsl")).expect("a folder named like a file");
    let mods = ModRules::read_folder(&folder.0).expect("two mod files");
    let names = mods
        .files()
        .iter()
        .map(ModRuleFile::name)
        .collect::<Vec<_>>();
    assert_eq!(names, ["a-first.bsl", "b-second.bsl"]);
    let pack = String::from_utf8(mods.compose(b"(shipped)")).expect("text");
    assert_eq!(
        pack,
        format!("(shipped)\n; mod a-first.bsl\n{MOD_RULE}\n; mod b-second.bsl\n{second}")
    );
    assert_eq!(
        mods.file_of("mod-test/second"),
        Some("b-second.bsl"),
        "a refusal can name the file"
    );
}

#[test]
fn a_file_that_is_not_a_rule_is_refused_by_name() {
    let unterminated = ModRules::from_files(vec![("broken.bsl".into(), b"(rule".to_vec())])
        .expect_err("a parse error");
    assert!(
        matches!(&unterminated, ModFolderError::Content { name, .. } if name == "broken.bsl"),
        "{unterminated}"
    );
    let empty = ModRules::from_files(vec![("empty.bsl".into(), b"; nothing\n".to_vec())])
        .expect_err("no rule");
    assert!(matches!(empty, ModFolderError::Content { .. }));
    let encoding =
        ModRules::from_files(vec![("latin.bsl".into(), vec![0xff])]).expect_err("not UTF-8");
    assert_eq!(
        encoding,
        ModFolderError::Encoding {
            name: "latin.bsl".into()
        }
    );
    let large = usize::try_from(MAX_MOD_FILE_BYTES).expect("small bound") + 1;
    let too_large =
        ModRules::from_files(vec![("large.bsl".into(), vec![b' '; large])]).expect_err("too large");
    assert_eq!(
        too_large,
        ModFolderError::TooLarge {
            name: "large.bsl".into()
        }
    );
    let name = ModRules::from_files(vec![("bad\nname.bsl".into(), MOD_RULE.into())])
        .expect_err("a control character in a name");
    assert!(matches!(name, ModFolderError::Name { .. }));
}
