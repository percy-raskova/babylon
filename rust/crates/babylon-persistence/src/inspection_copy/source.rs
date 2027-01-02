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
const SOURCES: [SourceSchema; 24] = [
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
    // cc38e7366 (dev before PER-410), 256 catalog objects: the wide graph tables, membership
    // money and the version 3 envelope; the last layout before graph digests and keyframes.
    SourceSchema {
        marker: "16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647",
        footprints: [
            "6836bda5dcc1f60ed591e5d831a46bd237591ab39ff9b72ad62acb59fbc70e4b",
            "1dfae6f446e189b7db255e7de7f24503ad8ad561fc5929fe1e0b22de8ad12b38",
            "7c6197eb3384af731ac7ee20c378156c2b53e5d9132a40dd68aef175dead91ae",
            "a125c185d970a04d25f895a183a256d5bbe4900d5b354ef604fe880208ea9db7",
        ],
    },
    // 4273ddec3 (dev after PER-410), 246 catalog objects: graph component digests and keyframes
    // and the version 4 envelope; the last layout before observer history checkpoints.
    SourceSchema {
        marker: "2f9fd18247c97767fca28a29aa68872476a3fa1dc3685a6ffb58dd4bc78593fc",
        footprints: [
            "17282f5a8ff60ace2c6a5147f66f341c7fe75aa41871ac92b87475aabee1f3b5",
            "3add1008299c4006f52765bb50365ee20d8d674bf44c0ce4756a73b7730eb6aa",
            "689165de67799fdf7030bcc38ceadbf6aad5b35b974c13a05802d464c7c185ed",
            "a20c714f0d69c5da92454b07e27172a30c17b8decac0996c4e8c1bd12a20160b",
        ],
    },
    // 3859e23cd (dev before the money purposes check), 248 catalog objects: observer history
    // checkpoints; the last layout whose money journal refused bills, organization payments and
    // public debt.
    SourceSchema {
        marker: "a0bdc08c70f77ce6c0eda3d1d6d34db41c27aec8a8d77a59df64e1611b49d3f1",
        footprints: [
            "d7fdb0d2aa4ba23222f525a1fcb8b303fe204c84707308f4cf9f94b31dfa060c",
            "ef0527e298da065bed0323efd4438132cb57ae39de995f1339d99df854fbae81",
            "8307fd39d831546d356f000ec9a3913f4e240cd1b994bcfdcae1b13da98b7e31",
            "28b13de8982b8f3c17f2ff83941720447ff9d73600c5299c8cada40158a0f513",
        ],
    },
    // 66005bb7c (the money purposes check, PR #1245), 248 catalog objects: the last layout whose
    // stored site statement had sixty lines and whose stored company balance had no line for
    // advances on equipment or public debt held.
    SourceSchema {
        marker: "0182cab12e79f71d78a9ea5247504fb82d382615e4040c00c1cb453875f1ac46",
        footprints: [
            "01ded333950eb16426783e0bc6ca194040f01443f102acbe153b80500dfd8d83",
            "8548bf492baf921fb25a7825a75c854264d7bfec537e3e26ebd76ce447ba7ba4",
            "316ffa8f5e9bd3fe8c19b4604ad378d6c25459a9d76801b0a5622dae5e58a4fa",
            "f500b40a2e3cd7bf3b6e093c7e03bc2253b747aa0cda174e03f02cfd28c1d344",
        ],
    },
    // a6962cab2 (the statement claim lines, PR #1249), 248 catalog objects: the last layout that
    // stored no keyframe of the class layer's ledger of hours.
    SourceSchema {
        marker: "6c969d0c23b8a0feb0895526a52232b53f54d926ef2300586160049665cc5231",
        footprints: [
            "05c45b5a8c1a9ccb9022a680a4beb084b5f9dc950f6e785fb4f206891b15570f",
            "512bd24764e9a6846ef78382535f460c98775296700fa245021c0e3b1880f54d",
            "1541041e3ce9f1403b3686dd3e714199e9d4af4e8d94e3ab1eed8ce14216597e",
            "bed8f00dbbd73bd32c15963c31455c3d72bd5aa00da698f4fa23a8c4b9162aef",
        ],
    },
    // ae446782e (the class-hours keyframe layout), 250 catalog objects: the last layout that
    // stored no player's continuation past the verdict period.
    SourceSchema {
        marker: "68726bba6a5cbda22c5ab3ea94cedd238dcb33c3339f237e7a00576628fa5f47",
        footprints: [
            "f1dff543faa4774cdc800fdd632e762c9411ff7de7bbfc5eb38285d0585c0c06",
            "2edac1c7f23614c4a89d3ec90e984766df194cae6cc5541e93e1c2e77c95fc50",
            "408784b03f20c158452ee572367dfb1ecbaee92e2938df7eef5b0c5c54afbb67",
            "2433eb0523e8922a62387fa01fd04d01c56eb55065bea6f367baacb0c0cdc1e8",
        ],
    },
    // 9e554cf56 (dev before PER-425's first step), 254 catalog objects: the last layout that
    // stored no name for the actors its events name.
    SourceSchema {
        marker: "937df9e3e62da55de0713e7a550ec21569d60b728d0fb3a97b92ab9ceacfb792",
        footprints: [
            "e8e9e9088fb55bc0b1ad7e179cd640eaf98cdfcc7c3722e57146ecd73f47defb",
            "9aed551b3de9fd649fe755c5633060bc6b01185ea49c3500b6c5df541ad64fdd",
            "4915e032ce379d327841963784da1dc17042dc8c047a53160940db9b80fdfcdb",
            "9bd2201e1f280043f015dff87aa19754a6fe6615bb4e34641cc35a4fe7a34878",
        ],
    },
    // a9dcf4ea0 (PER-425's first step, PR #1341): the last layout whose money journal refused rent
    // and what a landlord does with it.
    SourceSchema {
        marker: "dc57902549ef1075767f2fab93b43819aa0feb096b4c0c574f408f5156671e39",
        footprints: [
            "672ef9c13798082fdbd3744aed34ae136fee03f2f65c719673a8a8bbe0143b74",
            "e0b8cfb3890443f975398307451d06a9a2ad24c2e36f4e51b454fda8f419340c",
            "a5585ffe6cfdca5a6f48f130da91a5b3f0ce571f9acec254ff80481857bd16c1",
            "2c7b2023a3c813a7c25ab3a64d00375057339e4aecff41ef568514d9e351f346",
        ],
    },
    // e81758ee0 (homes, landlords and rent, PR #1349): the last layout whose check of a stored labor
    // block read all of the campaign's nodes instead of the block's own.
    SourceSchema {
        marker: "c4774b8d725513205cc7eba978047105c018d6143807b65040fedbc8d06d6552",
        footprints: [
            "2c19c292343a15dd09ba77f8c41b3f379b39994fea2e6021108b56f8c19effcc",
            "cd415f5e4bc2341f960ffa391d0ef772cf325277c136876c5f21d8b2eb50f6a0",
            "3db7775220c0d14902768a8aa50a86b3067648cd22343f555a9bb47af3d95d33",
            "2036bf5d691b0b5e16daaaa628022d36f80a2e9b9c50ddf4ed2cea695bf15d2c",
        ],
    },
    // 887d9c216 (records stored while the game plays, PR #1408): the last layout whose stored graph
    // repeated each name in every row.
    SourceSchema {
        marker: "2d067cabe89ed15d04112844d00c5406b7ccf9591102c96a9df38c5db35e4bae",
        footprints: [
            "2ca63bb62b00745be0c4f6f2fc8ad86a2083f35c9c7123896b80acb278fc6771",
            "c19bc2710fae3bb3f67f85ad9d648553d15e8943c810eab64aba7861cf5c4bad",
            "453900d35d9a59084399db1a11c915145b332ef7818f2a54056d7a9c50cb21c1",
            "9aa8cb579fc9f3368a5c0612c1410b957ca4bfd83d6516b837728ffe621a3861",
        ],
    },
    // cf46d45a9 (ADR322 H2): the last layout before the labor ledger admitted stores_nothing.
    SourceSchema {
        marker: BEFORE_STORES_NOTHING,
        footprints: [
            "01818287f2e641b3fc61c7a2046af33f11c130a41fbac33fad1a1a9861bce65e",
            "c1a420d904deb4d1d197e59b8e913574b0deac644ea7f68783391637d252e8bf",
            "a6828cb2162f7d869180162aec8f938e4d99013e52df7383695f3a146c37a938",
            "d29270a61b8d6f32fedb7ff085a3bf2a35e4fb9e8f4fc2e561b7518549e06eea",
        ],
    },
    // 1f65b6b54 (people who live in one region and work in another, ADR550): the last layout whose money journal refused
    // what is sold and taken on the street.
    SourceSchema {
        marker: BEFORE_STREET,
        footprints: [
            "505f6ad967ec5f86a597183128e7c284175c1d12cf25a73067fab5e030e84d4d",
            "594211e37d1330b65d8c4d1cfe4465a35d552baed4ade80be855dce5a963da22",
            "1f3bfec9562f0957d0ab6dd8baa621e2a4f04ab04d3fc4ab39316957664adf05",
            "11ca1cabb69dded39af6d9688932168ec749c4d3024112594c3f0cc4b29368ff",
        ],
    },
    // The street economy on the national line (ADR490, PR #1495): the last layout without a share market.
    SourceSchema {
        marker: BEFORE_SHARES,
        footprints: [
            "6a8e5fe0b39e5679240ea7953fd53a6f044fce0f6da702a4e218b0eeb52c675f",
            "3a43b94fc75972296965dda1460f2d7ee73830649d1557ff14f42bfae3adf7fa",
            "ec6d3efbe2720a5d7f1c49a1ce147d184be886f90536961210f96d54318babb6",
            "c737116daefdcb469b8a480f59362443b7dff4ed97f5e0018b5ccb25f690d8d4",
        ],
    },
    // Share prices (PR #1495): the last layout whose money journal refused what an owner pays on a home loan and what a
    // home is sold for.
    SourceSchema {
        marker: BEFORE_HOME_LOANS,
        footprints: [
            "a8aa15e83364acd72d16bc35761fd0beb37345d3bc2865249336bec04f6d7687",
            "a42e6e8ce79a291afdb4fe95f73ec25f93cbd0d6033a1294c583e629fa1260ad",
            "4063a4b02936ccbe6a59d8ab10bf30c515b5075e4509ee6da6ab9f7eb2a4e4cc",
            "64d830b8bc29ed972654afbe766d181c535fec67071fa3959278e9be60d61492",
        ],
    },
    // The rare metals and more (PR #1497): the last layout whose labor record refused the members' work at care and on
    // common land.
    SourceSchema {
        marker: BEFORE_COMMON_WORK,
        footprints: [
            "32b8e47b77d00b8876331d08887ed384190f4627420f19cae14157abbd88ffb5",
            "61464bd68f5c323711b8b6fab4f61f3e7a5b6cfc0fd2e3caa0b105e26660bb94",
            "b17efd973084ac7d617f77b6aff2592d25a62898a76e8558b213b97878e57d86",
            "fe0b5564deb88fbd50b6e7b7a9936468b64c230db6ab404b621845dbe8d5834f",
        ],
    },
    // f9f2942b3, the Wayne layout before each installation sealed its raw attribute options.
    SourceSchema {
        marker: BEFORE_ATTRIBUTE_RECEIPT,
        footprints: [
            "624725a8362726d9662226cfa28d5130a054df0f3e8aaa8b4d12d720ef5cdb32",
            "7c24e7443a85c565c59d97b14bacb484e202e997d2ff3cec422c53b1a1449440",
            "9753466f48935017902570e89680bb4bf6c64439aeac6d900c9e482b38701808",
            "05c4095caaf825970aed5a937463bd807582c359e9d624c1af055ead42c4eb37",
        ],
    },
];
/// The marker and the four ACL footprints of the layout this build installs (owner, reader,
/// observer, reader and observer: the order of the fixtures `current_schema` embeds).
///
/// When the stored layout changes, the two tests `the_current_layout_is_the_one_this_file_names`
/// and `the_current_layout_is_not_its_own_predecessor` fail. Then, in this order: take the values
/// these constants held, for they name the layout that has just become a predecessor, and add
/// them to `SOURCES` as a new entry; decide in `carries` below which tables that layout holds and
/// whether a table the new layout adds is carried by the older ones; and only then set these
/// constants to the new layout's values. No live test restores a predecessor any longer: only a
/// campaign at its founding crosses. Run the live focus `money_journal` for any such change.
#[cfg(test)]
const CURRENT_MARKER: &str = "c4c4c69214aed79cf8db85798546957efd6cd0d5f86f35e9c5812ff177faf9db";
#[cfg(test)]
const CURRENT_FOOTPRINTS: [&str; 4] = [
    "c5e371b6114d164def812234722bd30741c67999a7c0737b0617ee0c7e0d8d0e",
    "a9b4fc946851a052d9884769dbe353fd5f69e4445e26a64032a8e5b9f94632ee",
    "b44563d8010054fa1bec36ff5df7f24c7dbaf4f2d5094609e1cadc965521070d",
    "4247518bea023c43f5a58e6a2ed85e01dd590711c6e0c090370a21b45aa6a07f",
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
/// The layout of membership money, the last before graph digests and keyframes (PER-410). It
/// holds membership money and the causal event tables.
const BEFORE_KEYFRAME: &str = "16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647";

/// The table the layout of stored observer history checkpoints added (observer load).
const HISTORY_CHECKPOINT: &str = "babylon_state.history_checkpoint_v1";
/// The layout that table replaced: the graph keyframe layout (PER-410). It holds the causal
/// event tables, and neither membership money nor the wide graph tables.
const BEFORE_HISTORY_CHECKPOINT: &str =
    "2f9fd18247c97767fca28a29aa68872476a3fa1dc3685a6ffb58dd4bc78593fc";
/// The layout of history checkpoints, the last before the stored money journal admitted bills,
/// organization payments and public debt (ADR362). It holds every table the current layout holds:
/// the two differ in the purposes the journal's checks name.
const BEFORE_MONEY_PURPOSES: &str =
    "a0bdc08c70f77ce6c0eda3d1d6d34db41c27aec8a8d77a59df64e1611b49d3f1";
/// The layout of the widened money purposes, the last before the stored statements held the
/// claims the circuit's net-asset law counts (PER-379, PER-393, ADR362). It holds every table the
/// current layout holds: the two differ in the lines of the stored site statement and the
/// columns of the stored company balance, which no inspection copy carries.
const BEFORE_STATEMENT_CLAIM_LINES: &str =
    "0182cab12e79f71d78a9ea5247504fb82d382615e4040c00c1cb453875f1ac46";
/// The layout of the statement claim lines, the last before a register with the class layer's
/// ledger kept the ledger's frame in a stored keyframe (PER-412). It holds every table the current
/// layout holds but that keyframe table, which no inspection copy carries.
const BEFORE_CLASS_HOURS_KEYFRAME: &str =
    "6c969d0c23b8a0feb0895526a52232b53f54d926ef2300586160049665cc5231";
/// The layout of the class-hours keyframe, the last before the player's continuation past the
/// verdict period was stored (ADR370). It holds every table the current layout holds but the
/// continuation table.
const BEFORE_CONTINUATION: &str =
    "68726bba6a5cbda22c5ab3ea94cedd238dcb33c3339f237e7a00576628fa5f47";

/// The layout of the player's continuation, the last before the campaign's actors and
/// workplaces were stored by name (ADR420). It holds every table the current layout holds but
/// theirs.
const BEFORE_NAMES: &str = "937df9e3e62da55de0713e7a550ec21569d60b728d0fb3a97b92ab9ceacfb792";

/// The layout of named actors, the last before the money journal admitted rent (ADR430). It holds
/// every table the current layout holds: the two differ in the purposes the journal's checks name.
const BEFORE_RENT: &str = "dc57902549ef1075767f2fab93b43819aa0feb096b4c0c574f408f5156671e39";

/// The layout of homes and rent, the last before the check of a stored labor block read only the
/// block's own nodes (ADR465). It holds every table the current layout holds.
const BEFORE_BLOCK_NODES: &str = "c4774b8d725513205cc7eba978047105c018d6143807b65040fedbc8d06d6552";
/// The layout of records stored while the game plays, the last before the stored graph wrote each
/// name once (ADR467). It holds every table the current layout holds.
const BEFORE_NAMES_ONCE: &str = "2d067cabe89ed15d04112844d00c5406b7ccf9591102c96a9df38c5db35e4bae";
/// The layout with each graph name stored once, before the ledger gained an end for hours
/// that go into no good (ADR322 H2). It holds every table the current layout holds.
const BEFORE_STORES_NOTHING: &str =
    "859fecb219d6e3c74747797b7f650fd7cb9c204b6a8f695bb584a9c9ca11b31d";
/// The last layout before the money journal admitted what is sold and taken on the street (ADR490). It holds every
/// table an inspection copy can carry: it differs in the purposes the journal's checks name.
const BEFORE_STREET: &str = "48c91f9f2d012b6b2b3d49972472b4bf772448c2a6663ef6e5b9b645b4ac0f0d";
/// The layout with the street in the money journal, the last before the records of the share market. It holds every
/// table the current layout holds but theirs, which no inspection copy carries.
const BEFORE_SHARES: &str = "d83a2c6c5722f3c7f844b2ba2d8d258a828439c469bfee198a9412f8a19ffe6b";
/// The last layout before the money journal admitted what an owner pays on a home loan and what a home is sold for
/// (ADR431). It holds every table the current layout holds.
const BEFORE_HOME_LOANS: &str = "032148887b25384cada132d04d19a4a6e223a33320cc81a21957f4319caeb03b";
/// The last layout before the labor record admitted the members' work at care and on common land (ADR441). It holds
/// every table the current layout holds.
const BEFORE_COMMON_WORK: &str = "69e63e549e2a495e843a2a54ab0c6f0cac9e1afa14bb13151eac759ff882d4a2";
/// The last layout without the installation's own raw attribute receipt.
const BEFORE_ATTRIBUTE_RECEIPT: &str =
    "9bf3de16e935b4c9ac49b0533df99e46fa3d89ab7f8870143d4d1381aa52770d";
/// The predecessors that hold every table an inspection copy can carry.
const WITH_EVERY_TABLE: [&str; 9] = [
    BEFORE_RENT,
    BEFORE_BLOCK_NODES,
    BEFORE_NAMES_ONCE,
    BEFORE_STORES_NOTHING,
    BEFORE_STREET,
    BEFORE_SHARES,
    BEFORE_HOME_LOANS,
    BEFORE_COMMON_WORK,
    BEFORE_ATTRIBUTE_RECEIPT,
];

/// The table the layout of the player's continuation past the verdict period added (ADR370).
const CONTINUATION: &str = "babylon_state.material_campaign_continuation_v1";
/// The tables the layout of named actors added (ADR420); only the last nine admitted predecessors have them.
const NAMES: [&str; 2] = ["babylon_state.actor_v1", "babylon_state.workplace_v1"];

/// Whether the layout an admitted marker names holds the table. Decided by the marker alone.
pub(super) fn carries(marker: &str, table: &str) -> bool {
    if WITH_EVERY_TABLE.contains(&marker) {
        return table != MEMBER_MONEY;
    }
    let predecessor = SOURCES.iter().any(|source| source.marker == marker);
    if NAMES.contains(&table) {
        return !predecessor;
    }
    if table == CONTINUATION {
        return marker == BEFORE_NAMES || !predecessor;
    }
    if table == HISTORY_CHECKPOINT {
        return marker == BEFORE_MONEY_PURPOSES
            || marker == BEFORE_STATEMENT_CLAIM_LINES
            || marker == BEFORE_CLASS_HOURS_KEYFRAME
            || marker == BEFORE_CONTINUATION
            || marker == BEFORE_NAMES
            || !predecessor;
    }
    if table == MEMBER_MONEY {
        return marker == BEFORE_KEYFRAME || !predecessor;
    }
    let lacks_member_values = table == MEMBER_VALUES && WITHOUT_MEMBER_VALUES.contains(&marker);
    let lacks_causal_events = CAUSAL_EVENT_TABLES.contains(&table)
        && predecessor
        && marker != BEFORE_MEMBER_MONEY
        && marker != BEFORE_KEYFRAME
        && marker != BEFORE_HISTORY_CHECKPOINT
        && marker != BEFORE_MONEY_PURPOSES
        && marker != BEFORE_STATEMENT_CLAIM_LINES
        && marker != BEFORE_CLASS_HOURS_KEYFRAME
        && marker != BEFORE_CONTINUATION
        && marker != BEFORE_NAMES;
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
        assert_eq!(WITHOUT_MEMBER_VALUES.len(), SOURCES.len() - 19);
        for marker in WITHOUT_MEMBER_VALUES {
            assert!(SOURCES.iter().any(|s| s.marker == marker));
        }
        assert!(carries(CURRENT_MARKER, MEMBER_VALUES));
        assert!(carries("unknown marker", MEMBER_VALUES));
        assert!(carries("unknown marker", "babylon_state.tick_commit"));
    }

    #[test]
    fn only_the_layouts_of_history_checkpoints_carry_their_table() {
        for source in &SOURCES {
            assert_eq!(
                carries(source.marker, HISTORY_CHECKPOINT),
                source.marker == BEFORE_MONEY_PURPOSES
                    || source.marker == BEFORE_STATEMENT_CLAIM_LINES
                    || source.marker == BEFORE_CLASS_HOURS_KEYFRAME
                    || source.marker == BEFORE_CONTINUATION
                    || source.marker == BEFORE_NAMES
                    || WITH_EVERY_TABLE.contains(&source.marker),
                "only layouts from the history checkpoint change onward stored history checkpoints"
            );
        }
        assert!(!carries(BEFORE_HISTORY_CHECKPOINT, HISTORY_CHECKPOINT));
        assert!(carries(CURRENT_MARKER, HISTORY_CHECKPOINT));
        for marker in [
            BEFORE_MONEY_PURPOSES,
            BEFORE_STATEMENT_CLAIM_LINES,
            BEFORE_CLASS_HOURS_KEYFRAME,
            BEFORE_CONTINUATION,
            BEFORE_NAMES,
            BEFORE_RENT,
            BEFORE_BLOCK_NODES,
            BEFORE_NAMES_ONCE,
            BEFORE_STORES_NOTHING,
            BEFORE_STREET,
            BEFORE_SHARES,
            BEFORE_HOME_LOANS,
            BEFORE_COMMON_WORK,
            BEFORE_ATTRIBUTE_RECEIPT,
        ] {
            assert!(
                !carries(marker, MEMBER_MONEY),
                "the layouts of history checkpoints hold no membership money"
            );
        }
        assert!(carries(
            "the layout of history checkpoints",
            HISTORY_CHECKPOINT
        ));
        for table in CAUSAL_EVENT_TABLES {
            assert!(
                carries(BEFORE_HISTORY_CHECKPOINT, table),
                "the graph keyframe layout holds {table}"
            );
        }
        assert!(
            !carries(BEFORE_HISTORY_CHECKPOINT, MEMBER_MONEY),
            "the graph keyframe layout dropped membership money"
        );
    }

    #[test]
    fn only_the_layout_of_membership_money_carries_its_table() {
        for source in &SOURCES {
            assert_eq!(
                carries(source.marker, MEMBER_MONEY),
                source.marker == BEFORE_KEYFRAME
            );
        }
        assert!(!carries(BEFORE_MEMBER_MONEY, MEMBER_MONEY));
        assert!(carries("the layout of membership money", MEMBER_MONEY));
        assert!(carries(BEFORE_MEMBER_MONEY, MEMBER_VALUES));
    }

    #[test]
    fn only_predecessors_since_the_causal_event_layout_carry_its_tables() {
        for table in CAUSAL_EVENT_TABLES {
            for source in &SOURCES {
                assert_eq!(
                    carries(source.marker, table),
                    source.marker == BEFORE_MEMBER_MONEY
                        || source.marker == BEFORE_KEYFRAME
                        || source.marker == BEFORE_HISTORY_CHECKPOINT
                        || source.marker == BEFORE_MONEY_PURPOSES
                        || source.marker == BEFORE_STATEMENT_CLAIM_LINES
                        || source.marker == BEFORE_CLASS_HOURS_KEYFRAME
                        || source.marker == BEFORE_CONTINUATION
                        || source.marker == BEFORE_NAMES
                        || WITH_EVERY_TABLE.contains(&source.marker),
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
    fn predecessors_carry_names_and_continuation_from_their_respective_introductions() {
        for source in &SOURCES {
            for table in NAMES {
                assert_eq!(
                    carries(source.marker, table),
                    WITH_EVERY_TABLE.contains(&source.marker)
                );
            }
            assert_eq!(
                carries(source.marker, CONTINUATION),
                source.marker == BEFORE_NAMES || WITH_EVERY_TABLE.contains(&source.marker)
            );
        }
        for table in NAMES {
            assert!(carries(CURRENT_MARKER, table));
            assert!(super::super::rows::copies(table));
        }
        assert!(carries(CURRENT_MARKER, CONTINUATION));
        assert!(super::super::rows::copies(CONTINUATION));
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
