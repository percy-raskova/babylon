//! The money map's query and the ledger agree on which losses stay in their county.
use babylon_recorded_labor::{LossPlace, LOSSES};
use std::collections::BTreeSet;

const GROUPS_SQL: &str = include_str!("groups.sql");

/// The stored name of a value the records hold.
fn stored(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("a stored value")
        .as_str()
        .expect("a stored name")
        .to_owned()
}

#[test]
fn the_query_keeps_in_a_county_exactly_the_losses_that_end_where_they_were_held() {
    let (_, list) = GROUPS_SQL
        .split_once("(r.purpose,l.kind,m.receipt_family) IN (")
        .expect("the query's list of losses");
    let (list, _) = list.split_once(") AS at_source").expect("the list's end");
    let placed: Vec<Vec<String>> = list
        .lines()
        .filter_map(|line| line.trim().strip_prefix("('"))
        .map(|line| {
            let names = line.trim_end_matches(|end| "'),".contains(end));
            names.split("','").map(str::to_owned).collect()
        })
        .collect();
    let known: BTreeSet<Vec<String>> = LOSSES
        .iter()
        .filter(|(_, place)| *place == LossPlace::AtSource)
        .map(|((end, held, receipt), _)| vec![stored(end), (*held).to_owned(), stored(receipt)])
        .collect();
    assert_eq!(placed.len(), known.len(), "no loss stands twice");
    assert_eq!(placed.into_iter().collect::<BTreeSet<_>>(), known);
}
