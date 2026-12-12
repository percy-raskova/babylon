//! Exact PG17 predecessor catalog admission for the read-only inspection source.
use super::InspectionCopyError;
use crate::current_schema;
use crate::postgres_catalog::{self, CatalogCensusEntry, CatalogObjectKind};
use postgres::Transaction;
use sha2::{Digest as _, Sha256};

// Marker and four PG17 owner/reader/observer ACL footprints must identify the same pinned layout.
struct SourceSchema {
    marker: &'static str,
    footprints: [&'static str; 4],
}
const SOURCES: [SourceSchema; 9] = [
    // 2824cf38eb5c26fd721f1bf28c50989091448491, 155 catalog objects.
    SourceSchema {
        marker: "f984e7ee59fa650fc470f884b4663a6fc773c44ed4494254727273e50093d071",
        footprints: [
            "c38af76bf59866d6675eb56e1f8673ecc33ff883016202030c938307b123071f",
            "881d134225636629defdb4fb06cdc4b91ab1c5acedd833290c735f816df2c836",
            "613d4b07f48678df360a228b9cd79d7d9fd8a1e5f6d004e817c86b7ee4593dd8",
            "16a87359b6ad125a622c45bde75ce039497fff9ae79b7a44fc057a49282e08d4",
        ],
    },
    // dccef45d6, 204 catalog objects.
    SourceSchema {
        marker: "a8e623cb0f0a414e1bfebe808ae2f6631798070810f679bf8dca14198c4f9e69",
        footprints: [
            "f3796d7d4ecdc3a9afb5a90df21648d52c7364fd8019e9a344221769c5a04e89",
            "239da0c94f1335d02420cf370c6c471e2f51a94a82a1e687bc8e6df1162d3817",
            "4b95c3623343aaff76e6de458fa2f93fe71a715645e269a53ff8712a8c3ee997",
            "e672d7a3026cd7b3c0beacccd4d6774a5c0cbe5446fcfa94025cb4e28a0402f5",
        ],
    },
    // 3db768eeb, 207 catalog objects.
    SourceSchema {
        marker: "27a833249a240ffdb2e524a45905f77b19dadb7dd05cf5db2e1c59d83318396b",
        footprints: [
            "9ef76248952dd552ea86cdba24b21c27a00d188d74925e517518501c23968bb6",
            "7bc8db465b231b6363a86585a9f898f2d4d33c15233d6986bb822b51fa416a82",
            "1e54dab3af3df74ad252d7eb87fe675ea4e7d7e4925d65b3d8885a72ad7693b7",
            "d15e5c8745c5682d1d8920741dcfc30aceb0779c631fd46547246e9ec6397b1d",
        ],
    },
    // bfa871b08, 248 catalog objects.
    SourceSchema {
        marker: "85346ef39af0c28ce6455ab60fb2f2abb2f39b7f23bbbf07ad5ab4afd1013ba3",
        footprints: [
            "3e8df25ec079f7200370ca587237dd1f9575d4ec890f647d11d2f4e8e7ace929",
            "71e2f20dd8e61a0122c5b0b273bb35a076f07e3d531ff2d86664b108bbde3b99",
            "73b9e867afbc830f8a68b3207c52b0d7742c34303cf888c6b26e4c9a4cfe346f",
            "bc983e892397c35f9963550f817a6610288977df85eee63830580c9851642c9b",
        ],
    },
    // e16170cf0^ (dev at 56483608e), 248 catalog objects.
    SourceSchema {
        marker: "928796a327c81ef7b0bb716a2afddfd8cb761b1a4adf69e8edff3dbf11aa3f7b",
        footprints: [
            "a404e8d7e51a8d4f90bc63c06e446541a824ac07f9bfeb3f57dee5bda74b353f",
            "6bee3b53a7da970c346fc1bbf8561045253e3637cd7b7fd660c37476deb7a250",
            "a4e4ef6bb96deed6fcc1aab2f61fe2b86216efe9d938d9895d11ec22ca45d9b4",
            "ba17ca78f45f140f9257f8a3ac1f13e2b80b2cbfce55d896294a984127bc5a4d",
        ],
    },
    // de3690398^, 250 catalog objects: the receipt package bound before every installed cohort's
    // wear receipts were stored.
    SourceSchema {
        marker: "39e625875539577ccce7d0768d20f01c6084aa08d56df890dcd26486369afedb",
        footprints: [
            "3f39105e7b8a6c43926deb5677ddd034a23353239d7e11615c0b0a4c9d1e2742",
            "5e2c844d50a0cbc9b6736cc1c39eb2362f3323ed2c30eb9cfd0da7e99225302d",
            "b755f50de4c1864c4bdf41f2558295cdeb02f637ddbbf361f8cdc20feb7758ec",
            "eb616d229236bfc5173dadd4ce7d28470e63ebbe4397bba87e35e9b2acd2e100",
        ],
    },
    // e458015ae^, 250 catalog objects: the layout before the causal event store.
    SourceSchema {
        marker: "054466c710ca4a34b98c33b3b677ceed72e622775d612753a916cc58fb95b942",
        footprints: [
            "dea51ef2d59e521d004fb0336a6fa1dd0e04327a67faccb7ff6c166b6c034289",
            "b80862c6e67e2f64b86a6463ab24639b3e512467dd11dfe00d3870f159f46c44",
            "e67f2354159cfed6fe6357303e4d1239427ede9431821f6f8d05a01406b09862",
            "5d8f34f8988ebe71b6129ffb930a7bc74e0f6e8a81f0612ff25cd15221499d76",
        ],
    },
    // b53ed504^, 254 catalog objects: the layout before membership money and the 128 MiB
    // checkpoint section.
    SourceSchema {
        marker: "b7ea01e5ed0d203c1d686cee4ede541077325dd628bf59d4b0995c97c45addb9",
        footprints: [
            "52d9c916c52a6ae2454240531f3f39398847f9d569e1ca9072f2d2953d2e0299",
            "e622ff0b93b89ac657f91cc603572e09d753942f108934a83b194da790be08b0",
            "7893dc099e92c5f35c7205644ba52db315e2d72468a751dfcf37fd9124397dfd",
            "e9c24a4dfb4f7cec2d3b5cd39040575ea80abc805c2e102c1cb229c236d5c119",
        ],
    },
    // The layout before observer history checkpoints, 256 catalog objects: membership money and
    // the 128 MiB checkpoint section.
    SourceSchema {
        marker: "16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647",
        footprints: [
            "6836bda5dcc1f60ed591e5d831a46bd237591ab39ff9b72ad62acb59fbc70e4b",
            "1dfae6f446e189b7db255e7de7f24503ad8ad561fc5929fe1e0b22de8ad12b38",
            "7c6197eb3384af731ac7ee20c378156c2b53e5d9132a40dd68aef175dead91ae",
            "a125c185d970a04d25f895a183a256d5bbe4900d5b354ef604fe880208ea9db7",
        ],
    },
];
/// The marker and the four ACL footprints of the layout this build installs (owner, reader,
/// observer, reader and observer: the order of the fixtures `current_schema` embeds).
///
/// When the stored layout changes, the two tests `the_current_layout_is_the_one_this_file_names`
/// and `the_current_layout_is_not_its_own_predecessor` fail. Then, in this order: take the values
/// these constants held, for they name the layout that has just become a predecessor, and add
/// them to `SOURCES` as a new entry; make the live test
/// `predecessor_inspection_copies_only_the_named_campaign_without_adopting_its_database` restore
/// that layout in its private source and copy from it; decide in `rows.rs` (`carries`) whether a
/// table the new layout adds is carried by the older ones; and only then set these constants to
/// the new layout's values. Run the live focus `money_journal` for any such change.
#[cfg(test)]
const CURRENT_MARKER: &str = "3c1aaf55e0704da72fe4c500586b30b48917a00121953d08f69e47485970dd27";
#[cfg(test)]
const CURRENT_FOOTPRINTS: [&str; 4] = [
    "f8060bdf5ed17113f9624f8058d0e565e101ad4e4713a9bfadd1b48a7f499d68",
    "a95a7466da6688912e42ef2c0520964b0d6d870b68be92572ab165e3eb05c516",
    "ed48c49b4232ffc114e594c4b9ed5c2b5a24ed0e44bf91db980ee1d6c005ed42",
    "cd6a3a90be58bb85bd9c3ada1fe84b409cea26337e402e372e3793283624627f",
];
const INTEL: &str = "c3eac28a2cc8dcc019a4d1158d1e22c79737113927816086ca7d268f7ad77184";

/// The table the layout of memberships carrying a value added; no admitted predecessor has it.
const MEMBER_VALUES: &str = "babylon_state.graph_hyperedge_member_f64_v1";
/// Markers of the admitted layouts that lack `MEMBER_VALUES`: the five oldest predecessors.
const WITHOUT_MEMBER_VALUES: [&str; 5] = [
    "f984e7ee59fa650fc470f884b4663a6fc773c44ed4494254727273e50093d071",
    "a8e623cb0f0a414e1bfebe808ae2f6631798070810f679bf8dca14198c4f9e69",
    "27a833249a240ffdb2e524a45905f77b19dadb7dd05cf5db2e1c59d83318396b",
    "85346ef39af0c28ce6455ab60fb2f2abb2f39b7f23bbbf07ad5ab4afd1013ba3",
    "928796a327c81ef7b0bb716a2afddfd8cb761b1a4adf69e8edff3dbf11aa3f7b",
];

/// The tables of the causal event layout (PER-381); no admitted predecessor has them.
pub(super) const CAUSAL_EVENT_TABLES: [&str; 2] = [
    "babylon_state.causal_event_v1",
    "babylon_state.event_decision_v1",
];

/// The table the layout of memberships carrying money added (PER-405).
const MEMBER_MONEY: &str = "babylon_state.graph_hyperedge_member_currency_v1";
/// The layout that table replaced: the causal event layout, which holds every other table.
const BEFORE_MEMBER_MONEY: &str =
    "b7ea01e5ed0d203c1d686cee4ede541077325dd628bf59d4b0995c97c45addb9";

/// The table the layout of stored observer history checkpoints added (observer load).
const HISTORY_CHECKPOINT: &str = "babylon_state.history_checkpoint_v1";
/// The layout that table replaced: the membership money layout, which holds every other table.
const BEFORE_HISTORY_CHECKPOINT: &str =
    "16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647";

/// Whether the layout an admitted marker names holds the table. Decided by the marker alone.
pub(super) fn carries(marker: &str, table: &str) -> bool {
    let predecessor = SOURCES.iter().any(|source| source.marker == marker);
    if table == HISTORY_CHECKPOINT {
        return !predecessor && marker != BEFORE_HISTORY_CHECKPOINT;
    }
    if table == MEMBER_MONEY {
        return !predecessor || marker == BEFORE_HISTORY_CHECKPOINT;
    }
    let lacks_member_values = table == MEMBER_VALUES && WITHOUT_MEMBER_VALUES.contains(&marker);
    let lacks_causal_events = CAUSAL_EVENT_TABLES.contains(&table)
        && predecessor
        && marker != BEFORE_MEMBER_MONEY
        && marker != BEFORE_HISTORY_CHECKPOINT;
    !(lacks_member_values || lacks_causal_events)
}

fn admit(marker: &str, footprint: &str) -> Result<&'static str, InspectionCopyError> {
    SOURCES
        .iter()
        .find(|s| s.marker == marker && s.footprints.contains(&footprint))
        .map(|s| s.marker)
        .ok_or(InspectionCopyError::SourceSchema)
}

/// The digest of the admitted census entries, each as kind, schema, name and digest with a
/// little-endian `u64` length before its bytes; the `babylon_intel` role is the one entry skipped.
fn footprint(entries: &[CatalogCensusEntry]) -> Result<String, InspectionCopyError> {
    let mut hash = Sha256::new();
    for entry in entries {
        let key = entry.key();
        let kind = match key.kind() {
            CatalogObjectKind::Database => "database",
            CatalogObjectKind::Domain => "domain",
            CatalogObjectKind::Extension => "extension",
            CatalogObjectKind::Relation => "relation",
            CatalogObjectKind::Routine => "routine",
            CatalogObjectKind::Schema => "schema",
            CatalogObjectKind::SchemaGrant => "schema_grant",
            CatalogObjectKind::UserType => "user_type",
            CatalogObjectKind::View => "view",
            CatalogObjectKind::Role
                if key.schema() == "pg_roles"
                    && key.name() == "babylon_intel"
                    && entry.digest_hex() == INTEL =>
            {
                continue
            }
            _ => return Err(InspectionCopyError::SourceSchema),
        };
        for field in [kind, key.schema(), key.name(), entry.digest_hex()] {
            let len = u64::try_from(field.len()).map_err(|_| InspectionCopyError::SourceSchema)?;
            hash.update(len.to_le_bytes());
            hash.update(field.as_bytes());
        }
    }
    Ok(crate::qualification_audit::trade::hex(&hash.finalize()))
}

pub(super) fn check(tx: &mut Transaction<'_>) -> Result<&'static str, InspectionCopyError> {
    current_schema::verify_owner_and_server(tx)
        .and_then(|()| current_schema::verify_sentinels(tx))
        .map_err(|_| InspectionCopyError::SourceSchema)?;
    let entries =
        postgres_catalog::read_census_rows(tx).map_err(|_| InspectionCopyError::SourceSchema)?;
    let actual = footprint(&entries)?;
    let row=tx.query_one("SELECT current_setting('transaction_read_only')='on',singleton,encode(schema_sha256,'hex') FROM babylon_meta.current_schema",&[]).map_err(|_|InspectionCopyError::SourceSchema)?;
    if !row
        .try_get::<_, bool>(0)
        .map_err(|_| InspectionCopyError::SourceSchema)?
        || !row
            .try_get::<_, bool>(1)
            .map_err(|_| InspectionCopyError::SourceSchema)?
    {
        return Err(InspectionCopyError::SourceSchema);
    }
    admit(
        row.try_get::<_, &str>(2)
            .map_err(|_| InspectionCopyError::SourceSchema)?,
        &actual,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_before_membership_values_is_admitted() {
        let marker = "928796a327c81ef7b0bb716a2afddfd8cb761b1a4adf69e8edff3dbf11aa3f7b";
        for footprint in [
            "a404e8d7e51a8d4f90bc63c06e446541a824ac07f9bfeb3f57dee5bda74b353f",
            "6bee3b53a7da970c346fc1bbf8561045253e3637cd7b7fd660c37476deb7a250",
            "a4e4ef6bb96deed6fcc1aab2f61fe2b86216efe9d938d9895d11ec22ca45d9b4",
            "ba17ca78f45f140f9257f8a3ac1f13e2b80b2cbfce55d896294a984127bc5a4d",
        ] {
            assert_eq!(admit(marker, footprint), Ok(marker));
        }
    }

    #[test]
    fn only_the_five_oldest_predecessors_lack_the_membership_value_table() {
        for source in &SOURCES {
            assert_eq!(
                carries(source.marker, MEMBER_VALUES),
                !WITHOUT_MEMBER_VALUES.contains(&source.marker)
            );
            assert!(carries(
                source.marker,
                "babylon_state.graph_hyperedge_member_v1"
            ));
        }
        assert_eq!(WITHOUT_MEMBER_VALUES.len(), SOURCES.len() - 4);
        for marker in WITHOUT_MEMBER_VALUES {
            assert!(SOURCES.iter().any(|s| s.marker == marker));
        }
        assert!(carries(CURRENT_MARKER, MEMBER_VALUES));
        assert!(carries("unknown marker", MEMBER_VALUES));
        assert!(carries("unknown marker", "babylon_state.tick_commit"));
    }

    #[test]
    fn only_the_layout_of_history_checkpoints_carries_their_table() {
        for source in &SOURCES {
            assert!(
                !carries(source.marker, HISTORY_CHECKPOINT),
                "no admitted predecessor stored history checkpoints"
            );
        }
        assert!(!carries(BEFORE_HISTORY_CHECKPOINT, HISTORY_CHECKPOINT));
        assert!(carries(
            "the layout of history checkpoints",
            HISTORY_CHECKPOINT
        ));
        for table in [MEMBER_MONEY, MEMBER_VALUES, CAUSAL_EVENT_TABLES[0]] {
            assert!(
                carries(BEFORE_HISTORY_CHECKPOINT, table),
                "the membership money layout holds {table}"
            );
        }
    }

    #[test]
    fn only_the_layout_of_membership_money_carries_its_table() {
        for source in &SOURCES {
            assert_eq!(
                carries(source.marker, MEMBER_MONEY),
                source.marker == BEFORE_HISTORY_CHECKPOINT,
                "only the membership money layout, once a predecessor, holds its table"
            );
        }
        assert!(!carries(BEFORE_MEMBER_MONEY, MEMBER_MONEY));
        assert!(carries("the layout of membership money", MEMBER_MONEY));
        assert!(carries(BEFORE_MEMBER_MONEY, MEMBER_VALUES));
    }

    #[test]
    fn no_predecessor_but_the_last_carries_the_causal_event_tables() {
        for table in CAUSAL_EVENT_TABLES {
            for source in &SOURCES {
                assert_eq!(
                    carries(source.marker, table),
                    source.marker == BEFORE_MEMBER_MONEY
                        || source.marker == BEFORE_HISTORY_CHECKPOINT,
                    "{table} came with the causal event layout"
                );
            }
            assert!(
                carries(CURRENT_MARKER, table),
                "the current layout holds {table}"
            );
        }
    }

    #[test]
    fn the_current_layout_is_the_one_this_file_names() {
        assert_eq!(
            crate::qualification_audit::trade::hex(&current_schema::current_schema_sha256()),
            CURRENT_MARKER
        );
        let actual: Vec<String> = current_schema::current_census_fixtures()
            .iter()
            .map(|text| {
                let census = postgres_catalog::parse_catalog_census(text).expect("fixture parses");
                footprint(census.entries()).expect("fixture entries are admitted kinds")
            })
            .collect();
        assert_eq!(actual, CURRENT_FOOTPRINTS);
    }

    #[test]
    fn the_current_layout_is_not_its_own_predecessor() {
        for source in &SOURCES {
            assert_ne!(source.marker, CURRENT_MARKER);
            for footprint in CURRENT_FOOTPRINTS {
                assert!(!source.footprints.contains(&footprint));
            }
        }
    }

    #[test]
    fn inspection_requires_marker_and_role_footprint_from_the_same_layout() {
        let archive_marker = "27a833249a240ffdb2e524a45905f77b19dadb7dd05cf5db2e1c59d83318396b";
        let reader_observer = "d15e5c8745c5682d1d8920741dcfc30aceb0779c631fd46547246e9ec6397b1d";
        assert_eq!(admit(archive_marker, reader_observer), Ok(archive_marker));

        for source in &SOURCES {
            for candidate in &SOURCES {
                for footprint in candidate.footprints {
                    let expected = if candidate.marker == source.marker {
                        Ok(source.marker)
                    } else {
                        Err(InspectionCopyError::SourceSchema)
                    };
                    assert_eq!(admit(source.marker, footprint), expected);
                }
            }
            assert_eq!(
                admit(source.marker, "unknown footprint"),
                Err(InspectionCopyError::SourceSchema)
            );
        }
        assert_eq!(
            admit("unknown marker", reader_observer),
            Err(InspectionCopyError::SourceSchema)
        );
    }
}
