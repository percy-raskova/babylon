//! The sheet of every organization that decides about the player's organization or its county (ADR420 K5, ADR422),
//! on the organizer's snapshot: who decides, what it could do, what stopped it, and what it chose.
//!
//! A sheet reads the decision the game's own rule just made, as the last period closed. It decides nothing. Every
//! menu opens with a wait, and an act the rule would not take carries the reason. What the police and the owners
//! weigh is not public, so a client shows the sheets in the full view alone.

use std::collections::BTreeMap;
use std::result::Result as StdResult;

use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{
    CompanyId, CompanyPortfolioEvidence, CompanyProcessEvidence, Employer, SiteId,
};
use babylon_practice_contract::{
    CityPdDecision, CityPdDetentionRecord, DetentionWatch, EventCost, ForceKind,
    OrganizerStrikeTerms, PendingDetention, RankedParticipant,
};
use babylon_tick::company_graph;
use babylon_tick::material_world::MaterialWorldRegister;
use serde::{Deserialize, Serialize};

use super::contradictions::{self, StruckWorkplace};
use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// Who decides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetActor {
    /// City PD or a force above it.
    Force(ForceKind),
    /// The owner that answers for these workplaces of the organization's county.
    Owner(Vec<OrganizerStrikeTerms>),
}

/// One thing an organization may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetAct {
    /// Do nothing new. On every menu.
    Wait,
    /// Detain a member the file documents.
    Detain { member: [u8; 32] },
    /// Pay what is asked at a workplace.
    GiveWay(OrganizerStrikeTerms),
    /// Order machines for a workplace that asked for them.
    OrderMachines(OrganizerStrikeTerms),
}

/// Why the organization's own rule would not take an act.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Barred {
    /// Watching the member still leads City PD to people it did not know.
    StillLeadsToPeople,
    /// The force is watching: its file still gains records.
    FileStillGrows,
    /// Another member ranks before them.
    RanksBehind,
    /// Stoppages there have not cost more than a year of what is asked.
    CostsLessThanTheAsk,
    /// The workplace earns less than the owner's least rate.
    EarnsTooLittle,
    /// The owner's money ran out before the workplace's place in line.
    MoneyGone,
}

/// One line of a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetOption {
    pub act: SheetAct,
    /// What it takes, where the rule prices it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<EventCost>,
    /// Why the rule would not take it; none for an act it may take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barred: Option<Barred>,
    /// Whether the organization chose it.
    pub chosen: bool,
}

/// What one organization decided as a period closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSheet {
    pub actor: SheetActor,
    /// The menu, its wait first.
    pub options: Vec<SheetOption>,
}

impl AgentSheet {
    /// A sheet of `acts`, with a wait before them that is chosen where nothing else is.
    fn new(actor: SheetActor, acts: Vec<SheetOption>) -> Self {
        let wait = SheetOption {
            act: SheetAct::Wait,
            price: None,
            barred: None,
            chosen: !acts.iter().any(|option| option.chosen),
        };
        Self {
            actor,
            options: std::iter::once(wait).chain(acts).collect(),
        }
    }
}

/// The sheet of one force, from the watch or the detention it chose at the close of `period`; a force that found
/// nobody to weigh, or no paid time, only waits.
fn force(
    kind: ForceKind,
    watch: Option<&DetentionWatch>,
    pending: Option<&PendingDetention>,
    price: Option<EventCost>,
    period: u64,
) -> AgentSheet {
    let pending = pending.filter(|pending| pending.decision.period == period);
    let (taken, price) = match pending.map(|pending| &pending.decision.decision) {
        Some(CityPdDecision::Detain(intent)) => (
            Some(intent.target_member_id),
            Some(EventCost {
                hours: intent.price_hours,
                money_micros: intent.price_micros,
            }),
        ),
        _ => (None, price),
    };
    let ranking = pending
        .map(|pending| &pending.ranking)
        .or_else(|| {
            watch
                .filter(|watch| watch.period == period)
                .map(|watch| &watch.ranking)
        })
        .map_or(&[][..], Vec::as_slice);
    let barred = |row: &RankedParticipant| {
        if taken == Some(row.participant_id) {
            None
        } else if kind == ForceKind::CityPd && !row.acts_outrun_yield() {
            Some(Barred::StillLeadsToPeople)
        } else if taken.is_none() && kind != ForceKind::CityPd {
            Some(Barred::FileStillGrows)
        } else {
            Some(Barred::RanksBehind)
        }
    };
    AgentSheet::new(
        SheetActor::Force(kind),
        ranking
            .iter()
            .map(|row| SheetOption {
                act: SheetAct::Detain {
                    member: row.participant_id,
                },
                price,
                barred: barred(row),
                chosen: taken == Some(row.participant_id),
            })
            .collect(),
    )
}

fn forces(record: &CityPdDetentionRecord, period: u64) -> Vec<AgentSheet> {
    let city = force(
        ForceKind::CityPd,
        record.watch.as_ref(),
        record.pending.as_ref(),
        Some(record.terms.price),
        period,
    );
    std::iter::once(city)
        .chain(record.forces.iter().map(|row| {
            force(
                row.force,
                row.watch.as_ref(),
                row.pending.as_ref(),
                None,
                period,
            )
        }))
        .collect()
}

/// An owner's answer to the call at one of its workplaces. The call still stands, so it has not given way.
const fn answer(row: &StruckWorkplace) -> SheetOption {
    SheetOption {
        act: SheetAct::GiveWay(row.workplace),
        price: Some(EventCost {
            hours: 0,
            money_micros: row.year_of_ask_micros as i128,
        }),
        barred: Some(Barred::CostsLessThanTheAsk),
        chosen: false,
    }
}

/// The least rate `company` ordered as `period` closed, from its node.
fn least_rate(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    company: CompanyId,
    period: u64,
) -> Option<u64> {
    let key = company_graph::company_key(resolver.scenario_scope(), company);
    let StableElementKey::Node { local_name, .. } = key else {
        return None;
    };
    let node = resolver.node_handle_by_local_name(&local_name).ok()?;
    let read = |field| {
        graph
            .node_attribute(node, field)
            .ok()
            .and_then(company_graph::whole_number)
    };
    read(company_graph::ORDER_PERIOD).filter(|ordered| *ordered == period)?;
    read(company_graph::LEAST_RATE)
}

/// What a company answered its workplaces of the county that asked for machines.
fn orders(
    evidence: &CompanyPortfolioEvidence,
    least_rate_ppm: u64,
    places: &[OrganizerStrikeTerms],
) -> Result<Vec<SheetOption>> {
    let plans = evidence
        .plan(least_rate_ppm)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    let asked = |row: &&&CompanyProcessEvidence| row.replacement > 0 || row.expansion > 0;
    let mut options = Vec::new();
    for terms in places {
        let site = SiteId::from_bytes(terms.site_id);
        let uses: Vec<_> = evidence
            .processes
            .iter()
            .filter(|row| row.site == site)
            .collect();
        if !uses.iter().any(|row| asked(&row)) {
            continue;
        }
        let funding: i128 = plans
            .iter()
            .filter(|plan| plan.site == site && plan.replacement + plan.expansion > 0)
            .map(|plan| plan.funding.micro_units())
            .sum();
        let in_line = uses.iter().filter(asked).any(|row| {
            row.rate_ppm()
                .is_some_and(|rate| rate >= i128::from(least_rate_ppm))
        });
        options.push(SheetOption {
            act: SheetAct::OrderMachines(*terms),
            price: (funding > 0).then_some(EventCost {
                hours: 0,
                money_micros: funding,
            }),
            barred: if funding > 0 {
                None
            } else if in_line {
                Some(Barred::MoneyGone)
            } else {
                Some(Barred::EarnsTooLittle)
            },
            chosen: funding > 0,
        });
    }
    Ok(options)
}

/// Each owner of a workplace of the organization's county that had something to answer, in the order of owners.
fn owners(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    register: &MaterialWorldRegister,
) -> Result<Vec<AgentSheet>> {
    let Some(config) = register.organizer_config() else {
        return Ok(Vec::new());
    };
    let employers = contradictions::employers(register);
    let mut places: BTreeMap<Employer, Vec<OrganizerStrikeTerms>> = BTreeMap::new();
    let county: BTreeMap<_, _> = config
        .strike
        .into_iter()
        .chain(config.county_workplaces.iter().map(|row| row.workplace))
        .map(|terms| ((terms.site_id, terms.unit_id), terms))
        .collect();
    for terms in county.into_values() {
        places
            .entry(employers.at(SiteId::from_bytes(terms.site_id)))
            .or_default()
            .push(terms);
    }
    let struck = contradictions::owners(register)?;
    let period = register.completed_tick();
    let mut sheets = Vec::new();
    for (owner, places) in places {
        let mut options: Vec<_> = struck
            .get(&owner)
            .into_iter()
            .flatten()
            .map(answer)
            .collect();
        if let Employer::Company(company) = owner {
            let evidence = register.company_portfolios().and_then(|book| {
                book.companies
                    .iter()
                    .find(|row| row.company == company && row.period == period)
            });
            if let (Some(evidence), Some(least)) =
                (evidence, least_rate(graph, resolver, company, period))
            {
                options.extend(orders(evidence, least, &places)?);
            }
        }
        if !options.is_empty() {
            sheets.push(AgentSheet::new(SheetActor::Owner(places), options));
        }
    }
    Ok(sheets)
}

/// Read every sheet as the register's period closed: the forces from the city up, then the owners.
///
/// # Errors
/// `StorageRefused` for an amount past the page's range.
pub(crate) fn read(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    register: &MaterialWorldRegister,
) -> Result<Vec<AgentSheet>> {
    let mut sheets = register
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .map_or_else(Vec::new, |record| forces(record, register.completed_tick()));
    sheets.extend(owners(graph, resolver, register)?);
    Ok(sheets)
}
