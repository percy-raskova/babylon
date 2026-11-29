//! Resolve one Archive workplace subject to its economy site.
//!
//! The authored workplace actor id is the first eight bytes of the SHA-256
//! over the canonical stable-element node key — the same derivation the
//! organizer content uses when it binds the Wayne workplace. The resolver
//! recomputes that derivation over subject names the observer snapshot
//! already returns, so the page binds a workplace to its site using only
//! reader-returned data, and refuses to guess when the rows do not name
//! exactly one site.

use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::content_digest;
use babylon_material_circuit::SiteId;

/// The authored workplace actor id for one business subject.
///
/// `None` refuses a noncanonical key or a zero id, exactly like the authored
/// derivation.
#[must_use]
pub(crate) fn workplace_actor_id(scenario: &str, local_name: &str) -> Option<u64> {
    let key = StableElementKey::Node {
        scenario: scenario.to_owned(),
        local_name: local_name.to_owned(),
    };
    let bytes = key.canonical_bytes().ok()?;
    let digest = content_digest::sha256_of(&bytes);
    let prefix: [u8; 8] = digest[..8].try_into().ok()?;
    let id = u64::from_be_bytes(prefix);
    (id != 0).then_some(id)
}

/// How one workplace subject binds to economy sites at a committed period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WorkplaceSiteBinding {
    /// Exactly one site in the returned snapshot belongs to this workplace.
    Bound(SiteId),
    /// No returned site names this workplace.
    Unbound,
    /// More than one returned site names this workplace; one page cannot
    /// bind them.
    Ambiguous,
}

/// Bind a workplace subject to its economy site from the subject rows the
/// observer snapshot already returned.
///
/// Each row is one `(site identity hex, scenario, local name)` triple the
/// snapshot carries, from staffing accounts or designed process
/// attributions; unparseable site identities are skipped rather than
/// guessed.
#[must_use]
pub(crate) fn bind_workplace_site<'a>(
    workplace_id: u64,
    rows: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
) -> WorkplaceSiteBinding {
    let mut bound: Option<SiteId> = None;
    for (site_hex, scenario, local_name) in rows {
        if workplace_actor_id(scenario, local_name) != Some(workplace_id) {
            continue;
        }
        let Some(bytes) = crate::cli::identity_bytes(site_hex) else {
            continue;
        };
        let site = SiteId::from_bytes(bytes);
        if bound.is_some_and(|known| known != site) {
            return WorkplaceSiteBinding::Ambiguous;
        }
        bound = Some(site);
    }
    bound.map_or(WorkplaceSiteBinding::Unbound, WorkplaceSiteBinding::Bound)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed Michigan campaign scenario, as the snapshot rows spell it.
    const MICHIGAN_SCENARIO: &str = "production/michigan-observer-v2";

    fn site_hex(byte: u8) -> String {
        format!("{byte:02x}").repeat(32)
    }

    fn wayne_id() -> u64 {
        workplace_actor_id(MICHIGAN_SCENARIO, "business-26163-31-33")
            .expect("the authored fixture satisfies the derivation")
    }

    fn rows(
        owned: impl IntoIterator<Item = (String, &'static str)>,
    ) -> Vec<(String, String, String)> {
        owned
            .into_iter()
            .map(|(site, name)| (site, MICHIGAN_SCENARIO.to_owned(), name.to_owned()))
            .collect()
    }

    #[test]
    fn the_wayne_business_actor_id_matches_the_authored_organizer_binding() {
        // Pinned against the committed campaign rows: the canonical
        // stable-element bytes of business-26163-31-33 hash to this
        // organizer workplace id.
        assert_eq!(
            workplace_actor_id(MICHIGAN_SCENARIO, "business-26163-31-33"),
            Some(16_469_989_904_028_974_798)
        );
    }

    #[test]
    fn a_workplace_binds_the_single_site_whose_subject_hashes_to_it() {
        let snapshot_rows = rows([
            (site_hex(1), "business-26001-11"),
            (site_hex(4), "business-26163-31-33"),
        ]);
        let bound = bind_workplace_site(
            wayne_id(),
            snapshot_rows
                .iter()
                .map(|(site, scenario, name)| (site.as_str(), scenario.as_str(), name.as_str())),
        );
        assert_eq!(
            bound,
            WorkplaceSiteBinding::Bound(SiteId::from_bytes([4; 32]))
        );
    }

    #[test]
    fn an_unnamed_workplace_stays_unbound_instead_of_guessing_a_site() {
        let snapshot_rows = rows([(site_hex(7), "business-26001-11")]);
        let bound = bind_workplace_site(
            wayne_id(),
            snapshot_rows
                .iter()
                .map(|(site, scenario, name)| (site.as_str(), scenario.as_str(), name.as_str())),
        );
        assert_eq!(bound, WorkplaceSiteBinding::Unbound);
    }

    #[test]
    fn two_sites_for_one_workplace_refuse_to_bind_rather_than_picking_one() {
        let snapshot_rows = rows([
            (site_hex(4), "business-26163-31-33"),
            (site_hex(9), "business-26163-31-33"),
        ]);
        let bound = bind_workplace_site(
            wayne_id(),
            snapshot_rows
                .iter()
                .map(|(site, scenario, name)| (site.as_str(), scenario.as_str(), name.as_str())),
        );
        assert_eq!(bound, WorkplaceSiteBinding::Ambiguous);
    }
}
