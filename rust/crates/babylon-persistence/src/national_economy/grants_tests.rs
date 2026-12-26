//! Funding identities do not depend on closing receipts or the ordinal of a
//! place's account. Exercise the national catalog and the stored material frame.
use crate::economic_catalog::{self, CapturedEconomicCatalog, EconomicOpening};
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::national_economy::{self, tiers};
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::{CountyGeoid, CountyJurisdiction};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, GrantOpening, GrantOrigin, GrantPopulation, PublicAccountId,
    PublicTransferTreatment, SiteId, TaxBasis,
};
use babylon_tick::material_world::MaterialWorldRegister;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

type Recipients = BTreeMap<AccountId, PublicAccountId>;
type Origins = BTreeMap<(PublicAccountId, SiteId), GrantOrigin>;

/// Count each affiliation independently of income, job or rate. Only the
/// non-national row can say which part of a split place a payer belongs to.
fn local_taxes(opening: &EconomicOpening) -> Recipients {
    let fund = national_economy::fund_account();
    let mut parts = BTreeMap::new();
    let mut national = 0;
    let mut zero = 0;
    let mut duplicates = 0;
    let mut wrong_basis = 0;
    for row in &opening.institutions.taxes {
        if row.public_recipient == fund {
            national += 1;
            continue;
        }
        if !matches!(
            (row.payer, row.basis),
            (AccountId::Household(_), TaxBasis::WageIncome)
                | (AccountId::Site(_), TaxBasis::PositiveOperatingIncome)
        ) {
            wrong_basis += 1;
            continue;
        }
        if row.rate_bps == 0 {
            zero += 1;
        }
        if parts.insert(row.payer, row.public_recipient).is_some() {
            duplicates += 1;
        }
    }
    let missing_homes = opening
        .households
        .iter()
        .filter(|h| !parts.contains_key(&AccountId::Household(h.principal_id)))
        .count();
    eprintln!("grant taxes local={} national={national} zero_local={zero} duplicates={duplicates} wrong_basis={wrong_basis} missing_homes={missing_homes}", parts.len());
    assert_eq!((duplicates, wrong_basis, missing_homes), (0, 0, 0));
    parts
}

fn resident_parts(opening: &EconomicOpening, taxes: &Recipients) -> Vec<GrantPopulation> {
    let fund = national_economy::fund_account();
    let mut parts = BTreeMap::new();
    let mut by_place = BTreeMap::<CountyGeoid, u64>::new();
    for row in &opening.institutions.locations {
        if let (AccountId::Public(account), EconomicLocation::County(county)) =
            (row.account, row.location)
        {
            if account != fund {
                let part = GrantPopulation {
                    account,
                    place: county.geoid(),
                    persons: 0,
                };
                assert!(parts.insert(account, part).is_none());
            }
        }
    }
    let mut abroad = 0_u64;
    for seed in &opening.households {
        let EconomicLocation::County(county) = seed.location else {
            abroad += seed.persons;
            continue;
        };
        let payer = AccountId::Household(seed.principal_id);
        let part = parts.get_mut(&taxes[&payer]).expect("a domestic part");
        assert_eq!(part.place, county.geoid());
        part.persons += seed.persons;
        *by_place.entry(part.place).or_default() += seed.persons;
    }
    let mut splits = BTreeMap::<CountyGeoid, Vec<u64>>::new();
    for row in parts.values() {
        splits.entry(row.place).or_default().push(row.persons);
    }
    for (place, shares) in &splits {
        assert_eq!(
            shares.iter().sum::<u64>(),
            by_place.get(place).copied().unwrap_or(0)
        );
        if place.state_fips() == *b"26"
            || place.jurisdiction() == CountyJurisdiction::DistrictOfColumbia
        {
            eprintln!("grant residents place={place} part_people={shares:?}");
        }
    }
    let states: BTreeSet<_> = splits.keys().map(|c| c.state_fips()).collect();
    let split = splits.values().filter(|rows| rows.len() > 1).count();
    let total = by_place.values().sum::<u64>();
    let empty = parts.values().filter(|p| p.persons == 0).count();
    eprintln!("grant residents states_including_dc={} places={} accounts={} split={split} empty={empty} people={total} outside={abroad}", states.len(), splits.len(), parts.len());
    assert_eq!(states.len(), 51);
    assert!(split > 0);
    assert!(!parts.contains_key(&fund));
    parts.into_values().collect()
}

fn expected_origins(opening: &EconomicOpening, taxes: &Recipients) -> Origins {
    let fund = national_economy::fund_account();
    let sites: BTreeMap<_, _> = opening.sites.iter().map(|s| (s.site_id, s)).collect();
    let mut direct = BTreeSet::new();
    let mut domestic = BTreeSet::new();
    let mut owners = BTreeMap::new();
    let mut dc = BTreeMap::new();
    let mut fallback = BTreeMap::new();
    let mut treatments = BTreeMap::new();
    let mut outside = 0;
    let mut missing = 0;
    let mut origins = BTreeMap::new();
    for line in &opening.institutions.public_allocations {
        *treatments.entry(line.treatment).or_insert(0_u64) += 1;
        if line.treatment != PublicTransferTreatment::ProviderOperatingGrant {
            continue;
        }
        let AccountId::Site(site) = line.recipient else {
            panic!("provider without a site")
        };
        let payer = line.public_account;
        if payer == fund {
            assert!(direct.insert(site));
            continue;
        }
        let seed = sites.get(&site).expect("provider seeded");
        assert_eq!(seed.function, EconomicFunction::PublicProvisioning);
        let EconomicLocation::County(county) = seed.location else {
            outside += 1;
            continue;
        };
        assert!(domestic.insert(site));
        let owner = super::owner(seed);
        *owners.entry(owner).or_insert(0_u64) += 1;
        if tiers::source_owner(&seed.source).is_none() {
            *fallback.entry(owner).or_insert(0_u64) += 1;
        }
        if county.geoid().jurisdiction() == CountyJurisdiction::DistrictOfColumbia {
            *dc.entry(owner).or_insert(0_u64) += 1;
        }
        if taxes.get(&line.recipient) != Some(&payer)
            || matches!(owner, None | Some(QcewOwnership::Private))
        {
            missing += 1;
            if missing <= 5 {
                eprintln!(
                    "grant unresolved site={site:?} place={} source={:?} payer_matches={}",
                    county.geoid(),
                    seed.source,
                    taxes.get(&line.recipient) == Some(&payer)
                );
            }
            continue;
        }
        if let Some(owner @ (QcewOwnership::FederalGovernment | QcewOwnership::StateGovernment)) =
            owner
        {
            let origin = GrantOrigin {
                payer,
                site,
                owner,
                place: county.geoid(),
            };
            assert!(origins.insert((payer, site), origin).is_none());
        }
    }
    eprintln!("grant rows {treatments:?} funded_by_place={owners:?} dc={dc:?} designed_without_observation={fallback:?} outside={outside} fund_place={} shared={} unresolved={missing}", direct.len(), direct.intersection(&domestic).count());
    assert_eq!(missing, 0);
    for owner in [
        QcewOwnership::FederalGovernment,
        QcewOwnership::StateGovernment,
        QcewOwnership::LocalGovernment,
    ] {
        assert!(owners.contains_key(&Some(owner)));
    }
    origins
}

fn check_frame(
    frame: &MaterialWorldRegister,
    roster: &GrantOpening,
    expected: &Origins,
    parts: &[GrantPopulation],
) {
    let CircuitAccounting::Monetary(economy) = &frame.state().accounting else {
        panic!("national money")
    };
    let cohorts = &economy.recurring.as_ref().expect("residents").households;
    let populations = roster
        .populations(cohorts)
        .expect("each cohort placed once");
    assert_eq!(populations, parts);
    let mut seen = 0;
    for row in &economy.financial.public_allocations {
        let wanted = match (row.recipient, row.treatment) {
            (AccountId::Site(site), PublicTransferTreatment::ProviderOperatingGrant) => {
                expected.get(&(row.public_account, site)).copied()
            }
            _ => None,
        };
        assert_eq!(
            roster.origin(row.public_account, row.recipient, row.treatment),
            wanted
        );
        if wanted.is_some() {
            seen += 1;
        }
    }
    assert_eq!(seen, expected.len());
}

#[test]
fn national_grants_keep_the_same_owner_and_residents_on_restore() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures");
    let opening = catalog.opening();
    let taxes = local_taxes(opening);
    let parts = resident_parts(opening, &taxes);
    let targets = expected_origins(opening, &taxes);
    drop(taxes);
    let roster = super::capture(opening).expect("every funded office is classified");
    let bytes = catalog.canonical_bytes().to_vec();
    let digest = catalog.digest();
    drop(catalog);
    let decoded = CapturedEconomicCatalog::decode(&bytes, digest).expect("authenticated sources");
    drop(bytes);
    let rebuilt = super::capture(decoded.opening()).expect("rebuild from authenticated sources");
    assert!(
        roster == rebuilt,
        "the authenticated sources reproduce every identity"
    );
    let foundation = decoded
        .create_foundation(
            ReplaySessionId::try_from("national/grant-opening").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the national game founds");
    let admission = EconomicContentAdmission::from_foundation(foundation).expect("admitted");
    let register = admission.initial_register();
    check_frame(register, &roster, &targets, &parts);
    let reopened = MaterialWorldRegister::decode_stored_form(
        admission.material_catalog(),
        register.stored_form().expect("stored form").into_owned(),
        register.digest(),
        Some(admission.stable_resolver()),
    )
    .expect("the stored register reopens with its own resolver");
    assert_eq!(reopened.digest(), register.digest());
    check_frame(&reopened, &rebuilt, &targets, &parts);
}
