//! Runtime versions measured on the image that produced the admitted fresh census.

pub(super) fn observed(field: &str) -> &'static str {
    let marker = format!("# provenance|{field}|");
    include_str!("../../src/fixtures/fresh_schema_census.txt")
        .lines()
        .find_map(|line| line.strip_prefix(marker.as_str()))
        .expect("the fresh census includes the required runtime provenance")
}
