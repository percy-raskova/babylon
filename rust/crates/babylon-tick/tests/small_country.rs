//! The rules of the national game on a country small enough to play on every pull request.

#[allow(dead_code, reason = "reuse the checked Michigan foundation loader")]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;
#[allow(
    dead_code,
    reason = "the organizer and the period's rules of the shared aid fixture"
)]
#[path = "support/organizer_aid_fixture.rs"]
mod organizer_aid_fixture;
#[path = "support/small_country.rs"]
mod support;

#[path = "small_country/homes.rs"]
mod homes;
#[path = "small_country/landlords.rs"]
mod landlords;
#[path = "small_country/region.rs"]
mod region;
#[path = "small_country/strikes.rs"]
mod strikes;
#[path = "small_country/workforce.rs"]
mod workforce;
