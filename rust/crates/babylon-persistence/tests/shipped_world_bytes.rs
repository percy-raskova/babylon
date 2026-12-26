//! Today's bytes of the shipped national world, pinned before schema 8 is built.
//!
//! Every path of schema 7 and earlier must keep these values: the catalog digest, the foundation digests,
//! the two State-opponent configs of the campaign, the digests of the two earlier compiler paths, and the
//! counts of the opening's parts. A drift in a count names the part that moved.
use babylon_kernel::content_digest;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{
    CapturedEconomicCatalog, EconomicCatalogInput, SourceArtifact, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::qualification_audit::trade;
use uuid::Uuid;

#[path = "fixtures/national_capture.rs"]
mod national_capture;

// Every digest below but V11_FOUNDATION_DIGEST moved twice by design after #1222 re-pinned them, and
// neither merge re-pinned them (PER-420): #1232 (fd034571e) deleted the flat dues from the shipped
// defines and added organizing at a county workplace (ADR348, ADR360), and #1231 (09215e26b) added
// `[state_police]` and `[federal_force]` (ADR347, PER-411). The schema 6 cut removes the sections both
// changed, so V11_FOUNDATION_DIGEST holds.
// The four foundation digests then moved together: a saved foundation covers the stored bytes of its graph, and the
// stored graph writes each name once (ADR467). The catalogs' and the configs' digests held.
// The Minor Outlying Islands, whose residents nobody has counted, open with nobody (ADR473). That moved every
// digest of an opening and the counts below, V11_FOUNDATION_DIGEST's too: the setting left the schemas they share.
// PER-425 moved the six world digests by design: a company is an organization of kind business (ADR420 R1), so its
// node's type and fields changed in the structure that every compiler captures. It then moved all eight: what a
// company lets its workplaces buy is no longer drawn (ADR421), so the weights of its old draw left the defines, which
// every digest binds, and its node carries what money costs it and its order in their place. The six world digests
// moved once more: the structure declares locals and a coalition, with the room rules have to found them (ADR423), and
// every organization opens with its count of members. The two configs held.
const CATALOG_DIGEST: &str = "873ff486b78686b5bc884b57670a64ba34ed37a2bfc1d0069002b654ebb557e4";
const FOUNDATION_DIGEST: &str = "c1c2fb6aae227447fdfa1f788f96134d05b7b2eb834c64bcc36fa640cd6773bc";
// What our members and the aid partners say of themselves in a campaign, written in plain words (PER-372),
// moved the two campaign digests and nothing else: with the old words put back they hold.
const CAMPAIGN_CATALOG_DIGEST: &str =
    "4dfc4e980d48cfa10dd22925f7f4ec1752b2fb220b426bd73cb4b71330e23377";
// The campaign's City PD opens holding the State's tree (ADR344 R3) and the detention act's authored terms
// (ADR344 R1, PER-385), so its register frame carries the tree and the detention record.
const CAMPAIGN_FOUNDATION_DIGEST: &str =
    "b600bb721c9920a068f4b0645ddf6c4347674d090e0613eade34aca765f38348";
const COUNTY_REVIEW_CONFIG_DIGEST: &str =
    "87dd330c80a29b6b702a40b15a01e3bedeec09956032b817775845cb581fe757";
const CITY_PD_CONFIG_DIGEST: &str =
    "183fb4fe3e85357d91822ea0fcf9b90b9e3b06cf3f729da9fdd3691224472bff";
const V11_FOUNDATION_DIGEST: &str =
    "053c44196218fa3b29b739abf6988d584ab0273faaa1c83c94d36f42da55fe71";
const COMPANY_SCALE_FOUNDATION_DIGEST: &str =
    "011422a7ca3880d42ddc7a8df2682a7c14ffca8a21755ca8c3e625aa0556ccbe";

fn foundation_digest(catalog: CapturedEconomicCatalog) -> String {
    let foundation = catalog
        .create_foundation(
            ReplaySessionId::try_from("shipped-world-bytes")
                .expect("the fixture value fits the target range"),
            ReplaySeed::new(319),
        )
        .expect("the authored catalog builds the foundation");
    trade::hex(&foundation.digest())
}

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036))
}

fn with_policy(mut text_change: impl FnMut(&mut String)) -> EconomicCatalogInput {
    let mut input = national_capture::input();
    let policy = input
        .sources
        .iter_mut()
        .find(|s| s.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the roster holds the policy");
    let mut text = std::str::from_utf8(policy.bytes())
        .expect("the authored policy is text")
        .to_owned();
    text_change(&mut text);
    *policy = SourceArtifact::capture(SourceArtifactKind::NationalGamePolicy, text.into_bytes());
    input
}

#[test]
fn the_shipped_catalog_keeps_its_digest() {
    let catalog = CapturedEconomicCatalog::capture(national_capture::input(), None)
        .expect("the shipped roster captures");
    assert_eq!(catalog.compiler_version(), "national-world-v12");
    assert_eq!(
        catalog.digest(),
        content_digest::sha256_of(catalog.canonical_bytes())
    );
    assert_eq!(trade::hex(&catalog.digest()), CATALOG_DIGEST);
}

#[test]
fn the_shipped_foundations_keep_their_digests() {
    let catalog = CapturedEconomicCatalog::capture(national_capture::input(), None)
        .expect("the shipped roster captures");
    let foundation = foundation_digest(catalog);
    let campaign_catalog =
        CapturedEconomicCatalog::capture_national_campaign(national_capture::input(), campaign())
            .expect("the shipped campaign captures");
    let county_review = content_digest::sha256_of(
        &babylon_practice_contract::encode_county_review_config(
            campaign_catalog
                .county_review_config()
                .expect("the campaign holds the county review"),
        )
        .expect("the county review config encodes"),
    );
    let city_pd = content_digest::sha256_of(
        &babylon_practice_contract::encode_city_pd_config(
            campaign_catalog
                .city_pd_config()
                .expect("the campaign holds the City PD"),
        )
        .expect("the City PD config encodes"),
    );
    let campaign_catalog_digest = trade::hex(&campaign_catalog.digest());
    let campaign_foundation = foundation_digest(campaign_catalog);
    println!(
        "foundation {foundation} campaign {campaign_catalog_digest} {campaign_foundation} county review {} city pd {}",
        trade::hex(&county_review),
        trade::hex(&city_pd)
    );
    assert_eq!(foundation, FOUNDATION_DIGEST);
    assert_eq!(campaign_catalog_digest, CAMPAIGN_CATALOG_DIGEST);
    assert_eq!(campaign_foundation, CAMPAIGN_FOUNDATION_DIGEST);
    assert_eq!(trade::hex(&county_review), COUNTY_REVIEW_CONFIG_DIGEST);
    assert_eq!(trade::hex(&city_pd), CITY_PD_CONFIG_DIGEST);
}

#[test]
fn earlier_compilers_keep_their_digests() {
    // Schema 6 without its City PD and County Review sections: compiler `national-world-v11`.
    let v11 = CapturedEconomicCatalog::capture(
        with_policy(|text| {
            *text = text.replacen("schema_version = 7", "schema_version = 6", 1);
            let cut = text
                .find("[city_pd]")
                .expect("the shipped policy holds [city_pd]");
            // What is cut holds exactly the two sections, the forces above City PD (ADR347,
            // PER-411), the organization's terms (PER-401), agitation's (PER-56) and the doctrine
            // tree's (PER-403), all written after them, so that a section added after them is not
            // cut unseen.
            let sections: Vec<&str> = text[cut..]
                .lines()
                .filter(|line| line.starts_with('['))
                .collect();
            assert_eq!(
                sections,
                [
                    "[city_pd]",
                    "[state_police]",
                    "[federal_force]",
                    "[county_review]",
                    "[organizer.organization]",
                    "[organizer.agitation]",
                    "[organizer.doctrine]"
                ]
            );
            text.truncate(cut);
        }),
        None,
    )
    .expect("the schema 6 policy captures");
    assert_eq!(v11.compiler_version(), "national-world-v11");
    let v11_digest = foundation_digest(v11);

    // The experiment input of the company-scale experiment (300 controllers).
    let mut scale = with_policy(|text| {
        *text = text.replacen(
            "[companies]",
            "[companies]\nexperiment_controller_count = 300",
            1,
        );
    });
    "national-company-scale-experiment".clone_into(&mut scale.preset_id);
    let scale =
        CapturedEconomicCatalog::capture(scale, None).expect("the experiment input captures");
    assert_eq!(scale.compiler_version(), "national-company-scale-v4");
    let scale_digest = foundation_digest(scale);
    println!("v11 {v11_digest} company scale {scale_digest}");
    assert_eq!(v11_digest, V11_FOUNDATION_DIGEST);
    assert_eq!(scale_digest, COMPANY_SCALE_FOUNDATION_DIGEST);
}

#[test]
fn the_shipped_opening_keeps_its_counts() {
    let catalog = CapturedEconomicCatalog::capture(national_capture::input(), None)
        .expect("the shipped roster captures");
    let opening = catalog.opening();
    let members: usize = opening.staffing.iter().map(|p| p.members.len()).sum();
    assert_eq!(opening.sites.len(), 7_453, "sites");
    assert_eq!(opening.households.len(), 1_601, "household rows");
    assert_eq!(members, 21_052, "staffing members");
    assert_eq!(opening.employment.len(), 21_052, "employment terms");
    assert_eq!(
        opening.institutions.ownership.len(),
        7_772,
        "ownership claims"
    );
    assert_eq!(opening.recipes.len(), 9, "recipes");
    assert_eq!(opening.commodities.len(), 10, "commodities");
}
