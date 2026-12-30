//! One row for each actor of a campaign, and for each workplace its acts can be done to: its id
//! and its name (ADR420 K1, K2, K7).
//!
//! An act names its actor and its target by id. The row is where that id becomes a name, for a
//! person who reads the database and for the game's own pages. The saved foundation holds every
//! name already, so the rows are built from it and never the other way round: a stored row that
//! differs from the foundation's is refused.
//!
//! A company is an actor like any other organization. A workplace no company owns is answered for by
//! its own owners, who are named by their workplace and have no row (ADR420 R1).

use babylon_practice_contract::{
    EventActor, ForceKind, OrganizerConfig, OrganizerPrisonTerms, OrganizerStrikeTerms,
};
use babylon_tick::company_graph;
use postgres::{Error, GenericClient, Row};

use crate::economic_catalog::CapturedEconomicCatalog;
use crate::identity::CampaignId;
use crate::material_runtime::{MaterialRuntimeError, MaterialRuntimeFoundation};

/// The full observer's views of a campaign's names.
pub(crate) const ACTOR_VIEW: &str = "public.v_observer_actor_v1";
pub(crate) const WORKPLACE_VIEW: &str = "public.v_observer_workplace_v1";

const CITY_PD: &str = "City PD";
const STATE_POLICE: &str = "Michigan State Police";
const FEDERAL_FORCE: &str = "Federal force in Michigan";
const COUNTY_INCUMBENTS: &str = "Wayne County incumbents";

const INSERT_ACTOR_SQL: &str = "INSERT INTO babylon_state.actor_v1 \
     (campaign_id,actor_id,actor_kind,name) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING";
const INSERT_WORKPLACE_SQL: &str = "INSERT INTO babylon_state.workplace_v1 \
     (campaign_id,site_id,unit_id,name) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING";
const ACTORS_SQL: &str = "SELECT actor_id,actor_kind,name FROM babylon_state.actor_v1 \
     WHERE campaign_id=$1";
const WORKPLACES_SQL: &str = "SELECT site_id,unit_id,name FROM babylon_state.workplace_v1 \
     WHERE campaign_id=$1";

/// One actor of a campaign and the name people know it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignActor {
    /// An organization or a State apparatus.
    pub actor: EventActor,
    pub name: String,
}

impl CampaignActor {
    fn organization(id: u64, name: &str) -> Self {
        Self {
            actor: EventActor::Organization(id),
            name: name.to_owned(),
        }
    }

    fn agency(id: u64, name: &str) -> Self {
        Self {
            actor: EventActor::StateApparatus(id),
            name: name.to_owned(),
        }
    }

    /// The row's id and kind words, or none for an actor that has no row.
    fn columns(&self) -> Option<(String, &'static str)> {
        match self.actor {
            EventActor::Organization(id) => Some((id.to_string(), "organization")),
            EventActor::StateApparatus(id) => Some((id.to_string(), "state_apparatus")),
            EventActor::Business(_) => None,
        }
    }

    /// The actor a stored row holds, or none for a row that is not canonical.
    fn of_columns(id: &str, kind: &str, name: String) -> Option<Self> {
        let number = id.parse::<u64>().ok()?;
        let actor = match kind {
            "organization" => EventActor::Organization(number),
            "state_apparatus" => EventActor::StateApparatus(number),
            _ => return None,
        };
        (number != 0 && number.to_string() == id).then_some(Self { actor, name })
    }
}

/// One workplace an act can be done to and the name people know it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignWorkplace {
    pub workplace: OrganizerStrikeTerms,
    pub name: String,
}

impl CampaignWorkplace {
    const fn key(&self) -> ([u8; 32], [u8; 32]) {
        (self.workplace.site_id, self.workplace.unit_id)
    }
}

/// The names of a campaign: its actors in id order, and the workplaces its acts can be done to in
/// site and unit order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CampaignNames {
    pub actors: Vec<CampaignActor>,
    pub workplaces: Vec<CampaignWorkplace>,
}

impl CampaignNames {
    /// The name of `actor`, or none for an actor with no row.
    #[must_use]
    pub fn actor(&self, actor: EventActor) -> Option<&str> {
        self.actors
            .iter()
            .find(|row| row.actor == actor)
            .map(|row| row.name.as_str())
    }

    /// The name of the workplace at `site_id`, whatever its unit of hours, or none for a site with
    /// no row.
    #[must_use]
    pub fn site(&self, site_id: [u8; 32]) -> Option<&str> {
        self.workplaces
            .iter()
            .find(|row| row.workplace.site_id == site_id)
            .map(|row| row.name.as_str())
    }

    /// The name of the workplace at `site_id` with the unit of hours `unit_id`, or none for a
    /// workplace with no row.
    #[must_use]
    pub fn workplace(&self, site_id: [u8; 32], unit_id: [u8; 32]) -> Option<&str> {
        self.workplaces
            .iter()
            .find(|row| row.workplace == OrganizerStrikeTerms { site_id, unit_id })
            .map(|row| row.name.as_str())
    }
}

/// Every actor `foundation` holds, in id order.
///
/// # Errors
///
/// Returns [`MaterialRuntimeError::FoundationMismatch`] when two actors share one id.
fn actors_of(
    foundation: &MaterialRuntimeFoundation,
) -> Result<Vec<CampaignActor>, MaterialRuntimeError> {
    let register = &foundation.register;
    let mut actors = Vec::new();
    if let Some(config) = register.organizer_config() {
        actors.push(CampaignActor::organization(
            config.controlled_actor_id,
            &config.organization_label,
        ));
        actors.extend(
            [&config.workplace_partner, &config.neighborhood_partner]
                .into_iter()
                .chain(config.aid_bindings.iter().map(|binding| &binding.partner))
                .map(|partner| CampaignActor::organization(partner.actor_id, &partner.label)),
        );
        actors.extend(
            config
                .county_landlords
                .iter()
                .map(|row| CampaignActor::organization(row.landlord, &row.label)),
        );
        actors.extend(
            config
                .county_lender
                .iter()
                .map(|row| CampaignActor::organization(row.lender, &row.label)),
        );
        if let Some(hearing) = &config.hearing {
            actors.push(CampaignActor::organization(
                hearing.claimant_actor_id,
                &hearing.claimant_label,
            ));
        }
    }
    if let Some(pd) = register.city_pd() {
        actors.push(CampaignActor::agency(pd.config.actor_id, CITY_PD));
    }
    for (kind, name) in [
        (ForceKind::StatePolice, STATE_POLICE),
        (ForceKind::Federal, FEDERAL_FORCE),
    ] {
        if let Some(force) = foundation.forces.get(kind) {
            actors.push(CampaignActor::agency(force.actor_id, name));
        }
    }
    if let Some(county) = register.county_review() {
        let county = county.config();
        actors.push(CampaignActor::agency(
            county.actor_id,
            &county.administration_label,
        ));
    }
    if let Some(terms) = foundation.county_government() {
        actors.push(CampaignActor::organization(
            terms.incumbents,
            COUNTY_INCUMBENTS,
        ));
    }
    actors.extend(companies_of(foundation)?);
    in_id_order(actors)
}

/// Every company of the campaign's captured country, by the id of its node.
///
/// # Errors
///
/// Returns [`MaterialRuntimeError::FoundationMismatch`] for a company whose node gives no id.
fn companies_of(
    foundation: &MaterialRuntimeFoundation,
) -> Result<Vec<CampaignActor>, MaterialRuntimeError> {
    let scope = foundation.graph.stable_resolver().scenario_scope();
    foundation
        .graph_foundation
        .content_bundle()
        .economic_catalog()
        .and_then(CapturedEconomicCatalog::national_companies)
        .map_or(&[][..], |capture| &capture.companies)
        .iter()
        .map(|company| {
            company_graph::company_key(scope, company.key.id())
                .actor_id()
                .map(|id| CampaignActor::organization(id, &company.key.label()))
                .ok_or(MaterialRuntimeError::FoundationMismatch)
        })
        .collect()
}

/// `actors` in id order, each once.
///
/// One actor may be listed twice, as a partner that also gives aid is; two actors may not share
/// an id.
fn in_id_order(mut actors: Vec<CampaignActor>) -> Result<Vec<CampaignActor>, MaterialRuntimeError> {
    let id = |actor: &CampaignActor| actor.columns().map(|(id, _)| id);
    actors.sort_by_key(CampaignActor::columns);
    actors.dedup();
    if actors.windows(2).any(|pair| id(&pair[0]) == id(&pair[1])) {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    Ok(actors)
}

/// Every workplace an act of the campaign can be done to: the organization's own, the others of its
/// county, and the jails and prisons its members can be sent to, in site and unit order. The first
/// two are none in a campaign that weighs no pay fight.
fn workplaces_of(config: &OrganizerConfig) -> Vec<CampaignWorkplace> {
    let own = config.strike.map(|workplace| CampaignWorkplace {
        workplace,
        name: config.workplace_label.clone(),
    });
    let mut workplaces: Vec<_> = own
        .into_iter()
        .chain(
            config
                .county_workplaces
                .iter()
                .map(|row| CampaignWorkplace {
                    workplace: row.workplace,
                    name: row.label.clone(),
                }),
        )
        .chain(
            config
                .prisons
                .iter()
                .flat_map(OrganizerPrisonTerms::workplaces)
                .map(|(workplace, name)| CampaignWorkplace {
                    workplace,
                    name: name.to_owned(),
                }),
        )
        .collect();
    workplaces.sort_by_key(CampaignWorkplace::key);
    workplaces
}

/// Every name `foundation` holds.
fn of_foundation(
    foundation: &MaterialRuntimeFoundation,
) -> Result<CampaignNames, MaterialRuntimeError> {
    Ok(CampaignNames {
        actors: actors_of(foundation)?,
        workplaces: foundation
            .register
            .organizer_config()
            .map(workplaces_of)
            .unwrap_or_default(),
    })
}

/// Write the names of `campaign` with its founding, and refuse any row already there that
/// differs.
pub(crate) fn insert(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    foundation: &MaterialRuntimeFoundation,
) -> Result<(), MaterialRuntimeError> {
    let names = of_foundation(foundation)?;
    for actor in &names.actors {
        let (id, kind) = actor
            .columns()
            .ok_or(MaterialRuntimeError::FoundationMismatch)?;
        client.execute(
            INSERT_ACTOR_SQL,
            &[campaign.as_uuid(), &id, &kind, &actor.name],
        )?;
    }
    for row in &names.workplaces {
        client.execute(
            INSERT_WORKPLACE_SQL,
            &[
                campaign.as_uuid(),
                &&row.workplace.site_id[..],
                &&row.workplace.unit_id[..],
                &row.name,
            ],
        )?;
    }
    if capture(client, campaign)? == names {
        Ok(())
    } else {
        Err(MaterialRuntimeError::FoundationMismatch)
    }
}

/// The stored names of `campaign`.
///
/// # Errors
///
/// Returns [`MaterialRuntimeError::FoundationMismatch`] for a row that is not canonical.
pub(crate) fn capture(
    client: &mut impl GenericClient,
    campaign: CampaignId,
) -> Result<CampaignNames, MaterialRuntimeError> {
    let actors = client.query(ACTORS_SQL, &[campaign.as_uuid()])?;
    let workplaces = client.query(WORKPLACES_SQL, &[campaign.as_uuid()])?;
    decode(&actors, &workplaces)?.ok_or(MaterialRuntimeError::FoundationMismatch)
}

/// Refuse stored names that are not exactly `foundation`'s.
pub(crate) fn validate(
    stored: &CampaignNames,
    foundation: &MaterialRuntimeFoundation,
) -> Result<(), MaterialRuntimeError> {
    if *stored == of_foundation(foundation)? {
        Ok(())
    } else {
        Err(MaterialRuntimeError::FoundationMismatch)
    }
}

/// The names stored rows hold, or none where a row is not canonical.
pub(crate) fn decode(actors: &[Row], workplaces: &[Row]) -> Result<Option<CampaignNames>, Error> {
    let mut names = CampaignNames::default();
    for row in actors {
        let Some(actor) =
            CampaignActor::of_columns(row.try_get(0)?, row.try_get(1)?, row.try_get(2)?)
        else {
            return Ok(None);
        };
        names.actors.push(actor);
    }
    for row in workplaces {
        let (Ok(site_id), Ok(unit_id)) = (
            row.try_get::<_, &[u8]>(0)?.try_into(),
            row.try_get::<_, &[u8]>(1)?.try_into(),
        ) else {
            return Ok(None);
        };
        names.workplaces.push(CampaignWorkplace {
            workplace: OrganizerStrikeTerms { site_id, unit_id },
            name: row.try_get(2)?,
        });
    }
    names.actors.sort_by_key(CampaignActor::columns);
    names.workplaces.sort_by_key(CampaignWorkplace::key);
    Ok(Some(names))
}

#[cfg(test)]
#[path = "campaign_names_tests.rs"]
mod tests;
