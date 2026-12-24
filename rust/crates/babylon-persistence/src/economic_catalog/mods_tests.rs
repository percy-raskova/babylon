//! Reading a mods folder and composing its files after the shipped rules.
use super::mod_figures::ModFigures;
use super::mods::{ModFolderError, ModRuleFile, ModRules, MAX_MOD_FILE_BYTES};
use super::rule_pack_tests::MOD_RULE;
use std::path::PathBuf;
use toml::Table;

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

/// The refusal of one file of figures, as the player reads it.
fn figures_refused(text: &str) -> String {
    let refused = ModRules::from_files(vec![("stocks.toml".into(), text.into())])
        .expect_err("figures a mod may not write");
    assert!(
        matches!(&refused, ModFolderError::Content { name, .. } if name == "stocks.toml"),
        "{refused}"
    );
    refused.to_string()
}

#[test]
fn the_folder_reads_files_of_figures_beside_the_rules() {
    let folder = Folder::new("figures");
    folder.write(
        "b-food.toml",
        b"[stocks_by_trade]\nsupplies_bps = { food = 20000 }\n",
    );
    folder.write(
        "a-shelves.toml",
        b"[stocks_by_trade.finished_bps]\nfood = 9000\n",
    );
    folder.write("rule.bsl", MOD_RULE.as_bytes());
    let mods = ModRules::read_folder(&folder.0).expect("a rule and two files of figures");
    let names: Vec<&str> = mods.figures().iter().map(ModFigures::name).collect();
    assert_eq!(names, ["a-shelves.toml", "b-food.toml"]);
    assert_eq!(mods.files().len(), 1);
    let defines = mods.compose_figures(b"shipped = 1\n").expect("text");
    let read: Table =
        toml::from_str(std::str::from_utf8(&defines).expect("text")).expect("the defines parse");
    let expected: Table = toml::from_str(
        "shipped = 1\n\
         [[mod_figures]]\nfile = 'a-shelves.toml'\n\
         stocks_by_trade = { supplies_bps = {}, finished_bps = { food = 9000 } }\n\
         [[mod_figures]]\nfile = 'b-food.toml'\n\
         stocks_by_trade = { supplies_bps = { food = 20000 }, finished_bps = {} }\n",
    )
    .expect("the expected defines");
    assert_eq!(read, expected);
}

#[test]
fn a_file_of_figures_is_refused_in_the_players_words() {
    for (text, words) in [
        (
            "[stocks_by_trade]\nsupplies_bps = { food = 9999 }",
            "supplies_bps.food is 9999",
        ),
        (
            "[stocks_by_trade]\nfinished_bps = { food = 130001 }",
            "from 1 to 130000",
        ),
        (
            "[stocks_by_trade]\nsupplies_bps = { fod = 20000 }",
            "no trade fod",
        ),
        // Only a maker of a stored good keeps its own product.
        (
            "[stocks_by_trade]\nfinished_bps = { energy_utilities = 9000 }",
            "finished_bps has no trade energy_utilities",
        ),
        ("[stocks_by_trade]\n", "changes no figure"),
        ("[financial]\nrate = 1", "financial"),
    ] {
        let told = figures_refused(text);
        assert!(told.contains(words), "{text}: {told}");
    }
}

#[test]
fn two_mods_that_change_one_figure_are_refused() {
    let file = |name: &str, bps: u64| {
        let text = format!("[stocks_by_trade]\nsupplies_bps = {{ food = {bps} }}\n");
        (name.to_owned(), text.into_bytes())
    };
    let refused = ModRules::from_files(vec![file("b.toml", 20_000), file("a.toml", 30_000)])
        .expect_err("one figure, two mods");
    assert!(
        matches!(&refused, ModFolderError::Content { name, detail }
            if name == "b.toml" && detail.contains("supplies_bps.food")),
        "{refused}"
    );
}
