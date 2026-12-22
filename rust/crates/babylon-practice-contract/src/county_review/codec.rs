//! The county's stored state and the canonical, domain-framed bytes of its values.
//!
//! The bytes are the domain, a zero byte and canonical JSON, as the City PD's are. Money is a
//! decimal string. A value decodes only from its own canonical bytes.
use babylon_kernel::content_digest;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::government::{self, CountyGovernment};
use super::roster;
use super::session::SessionRecord;
use super::types::{
    CountyPeriodFacts, CountyReviewConfig, CountyReviewError, Roster, COUNTY_REVIEW_MAX_ROWS,
    COUNTY_REVIEW_MOVES_SCHEMA_VERSION, COUNTY_REVIEW_SCHEMA_VERSION,
};

/// Largest encoding, in bytes.
const MAX_BYTES: usize = 8 * 1024 * 1024;
const CONFIG_DOMAIN: &[u8] = b"babylon.county-review-config.v1";
const STATE_DOMAIN: &[u8] = b"babylon.county-review-state.v1";
/// The domain of a state with people working away or a close that moved some.
const MOVES_STATE_DOMAIN: &[u8] = b"babylon.county-review-state.v2";

/// What the campaign keeps of the County Review between periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyReviewState {
    /// Wire schema: `county_review_state_schema` of the roster and the facts.
    pub schema_version: u32,
    /// The roster, rolled forward to the next period's opening.
    pub roster: Roster,
    /// The facts of the last close the player has seen.
    pub last_facts: Option<CountyPeriodFacts>,
    /// The last session held. A period before the first session leaves it as it was.
    pub last_session: Option<SessionRecord>,
    /// The county's government once a count has been taken (ADR364): absent, and no field written,
    /// while the Commission stands as it opened, so a state with none keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub government: Option<CountyGovernment>,
}

/// The wire schema a state must carry: the moves schema when its roster holds people working away or
/// its last close moved some, else the current schema, whose bytes are unchanged.
#[must_use]
pub fn county_review_state_schema(roster: &Roster, last_facts: Option<&CountyPeriodFacts>) -> u32 {
    if roster.away.is_empty() && last_facts.is_none_or(|facts| facts.moves.is_empty()) {
        COUNTY_REVIEW_SCHEMA_VERSION
    } else {
        COUNTY_REVIEW_MOVES_SCHEMA_VERSION
    }
}

fn check_schema(state: &CountyReviewState) -> Result<(), CountyReviewError> {
    if state.schema_version == county_review_state_schema(&state.roster, state.last_facts.as_ref())
    {
        Ok(())
    } else {
        Err(CountyReviewError::UnsupportedSchema)
    }
}

fn state_domain(schema_version: u32) -> &'static [u8] {
    if schema_version == COUNTY_REVIEW_MOVES_SCHEMA_VERSION {
        MOVES_STATE_DOMAIN
    } else {
        STATE_DOMAIN
    }
}

/// Checks the stored state against the configuration: the schema, the roster, the facts' shape,
/// the government, if any, and the last session's rows, which must follow one another by key.
///
/// # Errors
///
/// `UnsupportedSchema`, the refusals of the configuration and the roster, `FactsShape`,
/// `GovernmentShape` for a government that is not the county's, `StateShape` for a session with no
/// facts, `SizeLimit` and `RosterNotCanonical` for a session with too many or unsorted rows, and
/// `UnknownGroup` for a row outside the configuration.
pub fn validate_county_review_state(
    config: &CountyReviewConfig,
    state: &CountyReviewState,
) -> Result<(), CountyReviewError> {
    check_schema(state)?;
    roster::validate_county_review_config(config)?;
    roster::validate_roster(config, &state.roster)?;
    if let Some(facts) = &state.last_facts {
        roster::check_facts_shape(config, facts)?;
    }
    if let Some(held) = &state.government {
        government::validate_government(config, held)?;
    }
    let Some(session) = &state.last_session else {
        return Ok(());
    };
    if state.last_facts.is_none() {
        return Err(CountyReviewError::StateShape);
    }
    if session.rows.len() > COUNTY_REVIEW_MAX_ROWS {
        return Err(CountyReviewError::SizeLimit);
    }
    if !session
        .rows
        .windows(2)
        .all(|pair| pair[0].key < pair[1].key)
    {
        return Err(CountyReviewError::RosterNotCanonical);
    }
    let in_range = session
        .rows
        .iter()
        .all(|row| usize::try_from(row.key.group).is_ok_and(|g| g < config.groups.len()));
    if in_range {
        Ok(())
    } else {
        Err(CountyReviewError::UnknownGroup)
    }
}

fn canonical<T: Serialize>(domain: &[u8], value: &T) -> Result<Vec<u8>, CountyReviewError> {
    let mut bytes = domain.to_vec();
    bytes.push(0);
    serde_json::to_writer(&mut bytes, value).map_err(|_| CountyReviewError::Codec)?;
    if bytes.len() > MAX_BYTES {
        return Err(CountyReviewError::SizeLimit);
    }
    Ok(bytes)
}

fn decode<T: Serialize + DeserializeOwned>(
    domain: &[u8],
    bytes: &[u8],
) -> Result<T, CountyReviewError> {
    if bytes.len() > MAX_BYTES {
        return Err(CountyReviewError::SizeLimit);
    }
    let payload = bytes
        .strip_prefix(domain)
        .and_then(|rest| rest.strip_prefix(&[0]))
        .ok_or(CountyReviewError::Codec)?;
    let value: T = serde_json::from_slice(payload).map_err(|_| CountyReviewError::Codec)?;
    if canonical(domain, &value)? != bytes {
        return Err(CountyReviewError::NonCanonical);
    }
    Ok(value)
}

/// The canonical bytes of a validated configuration.
///
/// # Errors
///
/// The refusals of the configuration, `Codec` and `SizeLimit`.
pub fn encode_county_review_config(c: &CountyReviewConfig) -> Result<Vec<u8>, CountyReviewError> {
    roster::validate_county_review_config(c)?;
    canonical(CONFIG_DOMAIN, c)
}

/// Reads a configuration from its canonical bytes.
///
/// # Errors
///
/// `SizeLimit`, `Codec` for another domain or malformed JSON, `NonCanonical` for bytes that are
/// not the canonical form, and the refusals of the configuration.
pub fn decode_county_review_config(bytes: &[u8]) -> Result<CountyReviewConfig, CountyReviewError> {
    let config: CountyReviewConfig = decode(CONFIG_DOMAIN, bytes)?;
    roster::validate_county_review_config(&config)?;
    Ok(config)
}

/// The canonical bytes of a state, under the domain of its schema. Checks the schema only: a state is validated against its
/// configuration by `validate_county_review_state`.
///
/// # Errors
///
/// `UnsupportedSchema`, `Codec` and `SizeLimit`.
pub fn encode_county_review_state(s: &CountyReviewState) -> Result<Vec<u8>, CountyReviewError> {
    check_schema(s)?;
    canonical(state_domain(s.schema_version), s)
}

/// Reads a state from its canonical bytes.
///
/// # Errors
///
/// `SizeLimit`, `Codec` for another domain or malformed JSON, `NonCanonical` for bytes that are
/// not the canonical form, and `UnsupportedSchema`.
pub fn decode_county_review_state(bytes: &[u8]) -> Result<CountyReviewState, CountyReviewError> {
    let moves = bytes
        .strip_prefix(MOVES_STATE_DOMAIN)
        .is_some_and(|rest| rest.first() == Some(&0));
    let domain = if moves {
        MOVES_STATE_DOMAIN
    } else {
        STATE_DOMAIN
    };
    let state: CountyReviewState = decode(domain, bytes)?;
    check_schema(&state)?;
    if state_domain(state.schema_version) == domain {
        Ok(state)
    } else {
        Err(CountyReviewError::UnsupportedSchema)
    }
}

/// The identity of a configuration: the SHA-256 of its canonical bytes.
///
/// # Errors
///
/// The refusals of `encode_county_review_config`.
pub fn county_review_config_digest(c: &CountyReviewConfig) -> Result<[u8; 32], CountyReviewError> {
    Ok(content_digest::sha256_of(&encode_county_review_config(c)?))
}
