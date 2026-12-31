//! What a page of the full view shows of one business, saved beside the view (ADR399).
//!
//! Each reading comes from the authenticated close that the view is of. A page opens the one it shows, so the client
//! holds neither the campaign's founding nor the period's registers.

use super::bills;
use super::came_over::{self, EveryGroup, Remembered};
use super::company_decision::{self, CompanyDecisionReport, CompanyFounding, DecisionSubject};
use super::county_books::{self, CountyBooks};
use super::hours::{self, Hours, PlaceDay};
use super::household;
use super::money_use;
use super::saved_hours::{Page, Places, Work};
use super::site_procurement;
use super::{
    AllBillsReading, HouseholdPeriodReport, MoneyUseReading, SiteBillsReading,
    SiteProcurementReading,
};
use super::{ObserverEconomyError, ObserverMaterialCursor};
use crate::company_statements::{
    self, CompanyBalance, CompanyOpening, CompanyOpeningReport, CompanyStatementsError,
    EliminatedMember,
};
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::economic_flows::FoundingAccounts;
use crate::identity::CampaignId;
use crate::national_economy::companies::{CensusDivision, CompanyBand, CompanyKey};
use crate::observer_material::ClosedFrame;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    CompanyId, CompanyPortfolioEvidence, CompanyProcessEvidence, FinalDemandPrincipalId,
    MaterialCircuitState, ProcessId, SiteId,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{
    Error as IoError, ErrorKind, Read as _, Result as IoResult, Seek as _, SeekFrom, Write,
};
use std::num::NonZeroU16;
use std::result::Result as StdResult;
use std::sync::{Arc, Mutex};
use zstd::bulk::Compressor;

type Result<T> = StdResult<T, ObserverEconomyError>;

/// Designed: small records pack little better at a higher level.
const LEVEL: i32 = 3;

/// Identities as hexadecimal text and money as whole micros.
pub(super) mod wire {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    /// The 32 bytes that `text` spells in hexadecimal.
    pub(in crate::observer_reader) fn digest(text: &str) -> Option<[u8; 32]> {
        let mut bytes = [0; 32];
        let (pairs, rest) = text.as_bytes().as_chunks::<2>();
        if pairs.len() != bytes.len() || !rest.is_empty() {
            return None;
        }
        for (byte, pair) in bytes.iter_mut().zip(pairs) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        Some(bytes)
    }

    fn bytes<'de, D: Deserializer<'de>>(source: D) -> Result<[u8; 32], D::Error> {
        digest(&String::deserialize(source)?)
            .ok_or_else(|| D::Error::custom("an identity is 32 bytes"))
    }

    macro_rules! identity {
        ($name:ident, $id:ty) => {
            pub(in crate::observer_reader) mod $name {
                use super::{bytes, Deserializer, Serializer};
                pub(in crate::observer_reader) fn serialize<S: Serializer>(
                    id: &$id,
                    sink: S,
                ) -> Result<S::Ok, S::Error> {
                    sink.serialize_str(&crate::michigan_economy::digest_hex(&id.as_bytes()))
                }
                pub(in crate::observer_reader) fn deserialize<'de, D: Deserializer<'de>>(
                    source: D,
                ) -> Result<$id, D::Error> {
                    bytes(source).map(<$id>::from_bytes)
                }
            }
        };
    }
    identity!(site, babylon_material_circuit::SiteId);
    identity!(order, babylon_material_circuit::OrderId);

    pub(in crate::observer_reader) mod micros {
        use babylon_kernel::currency::Currency;
        use serde::{Deserialize, Deserializer, Serializer};
        pub(in crate::observer_reader) fn serialize<S: Serializer>(
            amount: &Currency,
            sink: S,
        ) -> Result<S::Ok, S::Error> {
            sink.serialize_i128(amount.micro_units())
        }
        pub(in crate::observer_reader) fn deserialize<'de, D: Deserializer<'de>>(
            source: D,
        ) -> Result<Currency, D::Error> {
            i128::deserialize(source).map(Currency::from_micro_units)
        }
    }
}

/// What one business asked for and owes, and the company that owns it.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteReadings {
    pub procurement: SiteProcurementReading,
    pub bills: SiteBillsReading,
    /// What it did with its money (ADR463).
    pub money_use: Vec<MoneyUseReading>,
    company: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Subject {
    /// Every business's bills together.
    Bills,
    /// The companies as the campaign founded them.
    Companies,
    Site,
    Company,
    Household,
    /// Which counties keep one set of books.
    Counties,
    /// How everybody on Earth spent the period.
    Everybody,
    /// How the people of one county did.
    CountyDay,
    /// What brought people to the movement.
    CameOver,
    /// What the hours of every place, company and workplace got in money.
    Prices,
}

/// The key of a county's page of hours.
fn page_of(county: CountyGeoid) -> Key {
    let mut key = [0; 32];
    for (place, letter) in key.iter_mut().zip(county.as_str().bytes()) {
        *place = letter;
    }
    (Subject::CountyDay, key)
}

type Key = (Subject, [u8; 32]);

/// Where each reading stands in the file.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Index(Vec<(Key, u64, u64)>);

/// The readings of one saved view, read from its file as pages ask. Clones share the open file.
#[derive(Clone)]
pub struct SavedReadings {
    // STYLE-EXCEPTION(EXC-04): the window and a page it composes elsewhere read one open file.
    records: Arc<OpenRecords>,
    frame: Frame,
}

struct OpenRecords {
    file: Mutex<File>,
    index: BTreeMap<Key, (u64, u64)>,
}

/// What the client's full view reads one subject from: the evidence of a full read, or what was saved from one.
#[derive(Clone, Copy)]
pub enum FrameEvidence<'a> {
    Cursor(&'a ObserverMaterialCursor),
    Saved(&'a SavedReadings),
}

/// Each reading is of exactly the committed period asked for.
///
/// # Errors
/// Every reading refuses a changed frame, a subject the campaign does not hold, inconsistent evidence and a damaged
/// file.
#[allow(
    clippy::missing_errors_doc,
    reason = "one paragraph above states the refusals that every reading shares"
)]
impl FrameEvidence<'_> {
    pub fn site_procurement_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        buyer: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<SiteProcurementReading> {
        match self {
            Self::Cursor(cursor) => {
                cursor.site_procurement_for_frame(campaign, tick, buyer, foundation, tick_hash)
            }
            Self::Saved(saved) => Ok(saved
                .of(campaign, tick, foundation, tick_hash)?
                .site(buyer)?
                .procurement),
        }
    }

    pub fn site_bills_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<SiteBillsReading> {
        match self {
            Self::Cursor(cursor) => {
                cursor.site_bills_for_frame(campaign, tick, site, foundation, tick_hash)
            }
            Self::Saved(saved) => Ok(saved
                .of(campaign, tick, foundation, tick_hash)?
                .site(site)?
                .bills),
        }
    }

    pub fn site_money_use_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Vec<MoneyUseReading>> {
        match self {
            Self::Cursor(cursor) => {
                cursor.site_money_use_for_frame(campaign, tick, site, foundation, tick_hash)
            }
            Self::Saved(saved) => Ok(saved
                .of(campaign, tick, foundation, tick_hash)?
                .site(site)?
                .money_use),
        }
    }

    pub fn all_bills_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<AllBillsReading> {
        match self {
            Self::Cursor(cursor) => {
                cursor.all_bills_for_frame(campaign, tick, foundation, tick_hash)
            }
            Self::Saved(saved) => saved.of(campaign, tick, foundation, tick_hash)?.all_bills(),
        }
    }

    pub fn company_decision_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        company: CompanyId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<CompanyDecisionReport> {
        match self {
            Self::Cursor(cursor) => {
                cursor.company_decision_for_frame(campaign, tick, company, foundation, tick_hash)
            }
            Self::Saved(saved) => saved
                .of(campaign, tick, foundation, tick_hash)?
                .company_decision(company),
        }
    }

    pub fn site_company_decision_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<CompanyDecisionReport>> {
        match self {
            Self::Cursor(cursor) => {
                cursor.site_company_decision_for_frame(campaign, tick, site, foundation, tick_hash)
            }
            Self::Saved(saved) => saved
                .of(campaign, tick, foundation, tick_hash)?
                .site_company_decision(site),
        }
    }

    pub fn household_period_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        household: FinalDemandPrincipalId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<HouseholdPeriodReport> {
        match self {
            Self::Cursor(cursor) => {
                cursor.household_period_for_frame(campaign, tick, household, foundation, tick_hash)
            }
            Self::Saved(saved) => saved
                .of(campaign, tick, foundation, tick_hash)?
                .household(household),
        }
    }

    /// `None` where the view was saved without the hours.
    pub fn county_day_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<PlaceDay>> {
        match self {
            Self::Cursor(cursor) => cursor
                .county_day_for_frame(campaign, tick, county, foundation, tick_hash)
                .map(Some),
            Self::Saved(saved) => saved
                .of(campaign, tick, foundation, tick_hash)?
                .county_day(county),
        }
    }

    /// What brought each group's people to the movement; `None` where the turn's memory of it is gone.
    pub(super) fn came_over_for_frame(
        self,
        campaign: CampaignId,
        tick: u64,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<EveryGroup>> {
        match self {
            Self::Cursor(cursor) => {
                let (admission, close) =
                    cursor.displayed_frame(campaign, tick, foundation, tick_hash)?;
                Ok(came_over::read(close.frame(&admission).register))
            }
            Self::Saved(saved) => saved.of(campaign, tick, foundation, tick_hash)?.came_over(),
        }
    }
}

/// The committed period the readings are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Frame {
    pub(super) campaign: CampaignId,
    pub(super) period: u64,
    pub(super) foundation: [u8; 32],
    pub(super) tick_hash: [u8; 32],
}

fn malformed() -> IoError {
    IoError::from(ErrorKind::InvalidData)
}

/// Counts what is written, so that each record knows where it stands.
pub(super) struct Records<W> {
    sink: W,
    at: u64,
    index: Index,
    packer: Compressor<'static>,
}

impl<W: Write> Records<W> {
    pub(super) fn after(sink: W, at: u64) -> IoResult<Self> {
        Ok(Self {
            sink,
            at,
            index: Index::default(),
            packer: Compressor::new(LEVEL)?,
        })
    }

    fn add(&mut self, key: Key, reading: &impl Serialize) -> IoResult<()> {
        let packed = self.packer.compress(&serde_json::to_vec(reading)?)?;
        self.sink.write_all(&packed)?;
        let length = u64::try_from(packed.len()).map_err(|_| malformed())?;
        self.index.0.push((key, self.at, length));
        self.at = self.at.checked_add(length).ok_or_else(malformed)?;
        Ok(())
    }

    /// The writer, where the index has to stand, and the index.
    pub(super) fn finish(self) -> (W, u64, Index) {
        (self.sink, self.at, self.index)
    }
}

/// The readings of every business at one displayed close.
pub(super) struct FrameReadings {
    bills: AllBillsReading,
    /// `None` where the campaign was founded without companies.
    companies: Option<Companies>,
    sites: BTreeMap<SiteId, SiteReadings>,
    decisions: BTreeMap<CompanyId, Decision>,
    households: Vec<(FinalDemandPrincipalId, HouseholdPeriodReport)>,
    /// `None` where the campaign counts no groups of counties.
    counties: Option<Counties>,
    /// `None` where the campaign counts nobody's hours, or counts them wrong. A page of the hours reads the save itself
    /// then, which says why there are none.
    hours: Option<Hours>,
    /// `None` where the turn's memory of it is gone.
    came_over: Option<EveryGroup>,
}

impl FrameReadings {
    pub(super) fn write(&self, records: &mut Records<impl Write>) -> IoResult<()> {
        records.add((Subject::Bills, [0; 32]), &self.bills)?;
        if let Some(companies) = &self.companies {
            records.add((Subject::Companies, [0; 32]), companies)?;
        }
        for (site, readings) in &self.sites {
            records.add((Subject::Site, site.as_bytes()), readings)?;
        }
        for (company, decision) in &self.decisions {
            records.add((Subject::Company, company.as_bytes()), decision)?;
        }
        for (household, report) in &self.households {
            records.add((Subject::Household, household.as_bytes()), report)?;
        }
        if let Some(counties) = &self.counties {
            records.add((Subject::Counties, [0; 32]), counties)?;
        }
        if let Some(hours) = &self.hours {
            let places = Places::of(&hours.everybody).ok_or_else(malformed)?;
            records.add((Subject::Everybody, [0; 32]), &places)?;
            if let Some(prices) = &hours.everybody.prices {
                records.add((Subject::Prices, [0; 32]), &Work::from(prices))?;
            }
            for (county, day) in &hours.counties {
                records.add(page_of(*county), &Page::of(day).ok_or_else(malformed)?)?;
            }
        }
        if let Some(groups) = &self.came_over {
            let groups = Remembered::from(groups);
            records.add((Subject::CameOver, [0; 32]), &groups)?;
        }
        Ok(())
    }
}

impl ObserverMaterialCursor {
    /// Every reading that a page of the displayed close can ask for.
    pub(super) fn readings_for_frame(&self, frame: Frame) -> Result<FrameReadings> {
        let Frame {
            campaign,
            period,
            foundation,
            tick_hash,
        } = frame;
        let (admission, close) = self.displayed_frame(campaign, period, foundation, tick_hash)?;
        let capture = admission.economic_catalog();
        let companies = companies_at_opening(capture, admission.initial_register().state())?;
        readings(
            campaign,
            ReadingsFounding {
                company: CompanyFounding {
                    capture,
                    holds_portfolios: admission.material_catalog().company_portfolios.is_some(),
                    scope: admission.foundation_graph().scenario_scope(),
                },
                accounts: &FoundingAccounts::of(&admission)
                    .map_err(ObserverEconomyError::EconomicFlow)?,
                companies: companies.as_deref(),
            },
            close.frame(&admission),
        )
    }
}

/// What the readings of a close are read with of the campaign's founding.
#[derive(Clone, Copy)]
pub(super) struct ReadingsFounding<'a> {
    pub(super) company: CompanyFounding<'a>,
    pub(super) accounts: &'a FoundingAccounts,
    /// `None` where the campaign was founded without companies.
    pub(super) companies: Option<&'a [CompanyOpening]>,
}

/// The companies as the campaign founded them; `None` where it was founded without any.
pub(super) fn companies_at_opening(
    capture: &CapturedEconomicCatalog,
    opening: &MaterialCircuitState,
) -> Result<Option<Vec<CompanyOpening>>> {
    match company_statements::project_opening(capture, opening) {
        Ok(companies) => Ok(Some(companies)),
        Err(
            CompanyStatementsError::MembershipNotCaptured
            | CompanyStatementsError::TreasuryNotCaptured
            | CompanyStatementsError::MonetaryBooksUnavailable,
        ) => Ok(None),
        Err(_) => Err(ObserverEconomyError::InvalidProjection),
    }
}

/// Every reading that a page of one close can ask for.
pub(super) fn readings(
    campaign: CampaignId,
    founding: ReadingsFounding<'_>,
    close: ClosedFrame<'_>,
) -> Result<FrameReadings> {
    let capture = founding.company.capture;
    let opening = capture.opening();
    let roster = founding.companies.unwrap_or_default();
    let mut procurement = site_procurement::readings(opening, close, |_| true)?;
    let (all, mut owed) = bills::readings(opening, close)?;
    let mut used = money_use::readings(close)?;
    let mut sites = BTreeMap::new();
    for row in &opening.sites {
        let site = row.site_id;
        let company = roster
            .iter()
            .find(|company| company.members.iter().any(|member| member.site == site))
            .map(|company| company.company.as_bytes());
        sites.insert(
            site,
            SiteReadings {
                procurement: procurement.remove(&site).unwrap_or_default(),
                bills: owed.remove(&site).unwrap_or_default(),
                money_use: used.remove(&site).unwrap_or_default(),
                company,
            },
        );
    }
    let mut decisions = BTreeMap::new();
    if close.register.company_portfolios().is_some() {
        for company in roster.iter().map(|company| company.company) {
            let subject = DecisionSubject::Company(company);
            let report = company_decision::decision(campaign, founding.company, close, subject)?
                .ok_or(ObserverEconomyError::CompanyDecisionAbsent)?;
            decisions.insert(company, Decision::from(report));
        }
    }
    Ok(FrameReadings {
        bills: all,
        companies: founding
            .companies
            .map(|companies| Companies(companies.iter().map(SavedCompany::from).collect())),
        sites,
        decisions,
        households: household::readings(campaign, capture, founding.accounts, close)?,
        counties: match county_books::of_opening(capture) {
            Ok(books) => Some(Counties::from(&books)),
            Err(ObserverEconomyError::ScenarioMismatch) => None,
            Err(refusal) => return Err(refusal),
        },
        hours: hours::hours_of(capture, &close, close.identity.resolve_tick(), |_| true).ok(),
        came_over: came_over::read(close.register),
    })
}

impl SavedReadings {
    pub(super) fn over(file: File, index: Index, frame: Frame) -> Self {
        Self {
            // STYLE-EXCEPTION(EXC-04): the first owner of the open file.
            records: Arc::new(OpenRecords {
                file: Mutex::new(file),
                index: index
                    .0
                    .into_iter()
                    .map(|(key, at, length)| (key, (at, length)))
                    .collect(),
            }),
            frame,
        }
    }

    /// Whether the readings are of exactly this committed period.
    #[must_use]
    pub fn are_of(
        &self,
        campaign: CampaignId,
        period: u64,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> bool {
        self.frame
            == Frame {
                campaign,
                period,
                foundation,
                tick_hash,
            }
    }

    fn of(
        &self,
        campaign: CampaignId,
        period: u64,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<&Self> {
        self.are_of(campaign, period, foundation, tick_hash)
            .then_some(self)
            .ok_or(ObserverEconomyError::SourceChanged)
    }

    fn read<T: DeserializeOwned>(&self, key: Key) -> Result<Option<T>> {
        let Some(&(at, length)) = self.records.index.get(&key) else {
            return Ok(None);
        };
        let packed = (|| {
            let mut file = self.records.file.lock().map_err(|_| malformed())?;
            file.seek(SeekFrom::Start(at))?;
            let mut packed = vec![0; usize::try_from(length).map_err(|_| malformed())?];
            file.read_exact(&mut packed)?;
            IoResult::Ok(packed)
        })();
        packed
            .and_then(|packed| zstd::decode_all(packed.as_slice()))
            .and_then(|bytes| Ok(serde_json::from_slice(&bytes)?))
            .map(Some)
            .map_err(|_| ObserverEconomyError::SavedView)
    }

    /// What one business asked for and owes.
    /// # Errors
    /// Refuses a business the campaign did not found and a damaged file.
    pub fn site(&self, site: SiteId) -> Result<SiteReadings> {
        self.read((Subject::Site, site.as_bytes()))?
            .ok_or(ObserverEconomyError::SiteAbsent)
    }

    /// What every business together owes the others.
    /// # Errors
    /// Refuses a damaged file.
    pub fn all_bills(&self) -> Result<AllBillsReading> {
        self.read((Subject::Bills, [0; 32]))?
            .ok_or(ObserverEconomyError::SavedView)
    }

    /// The companies as the campaign founded them; `None` where it was founded without any.
    /// # Errors
    /// Refuses a damaged file.
    pub fn companies(&self) -> Result<Option<CompanyOpeningReport>> {
        let Some(Companies(companies)) = self.read((Subject::Companies, [0; 32]))? else {
            return Ok(None);
        };
        Ok(Some(CompanyOpeningReport {
            campaign: self.frame.campaign,
            foundation: self.frame.foundation,
            companies: companies
                .into_iter()
                .map(SavedCompany::opening)
                .collect::<Option<_>>()
                .ok_or(ObserverEconomyError::SavedView)?,
        }))
    }

    /// The company's investment decision in the period.
    /// # Errors
    /// Refuses a period whose companies rank nothing (ADR463) or that holds no such company, and a damaged file.
    pub fn company_decision(&self, company: CompanyId) -> Result<CompanyDecisionReport> {
        self.read::<Decision>((Subject::Company, company.as_bytes()))?
            .map(|decision| decision.report(self.frame, company))
            .ok_or(ObserverEconomyError::CompanyPortfoliosNotCaptured)
    }

    /// The decision of the company that owns a business; `None` where no company does.
    /// # Errors
    /// Refuses an unknown business and a damaged file.
    pub fn site_company_decision(&self, site: SiteId) -> Result<Option<CompanyDecisionReport>> {
        self.site(site)?
            .company
            .map(|company| self.company_decision(CompanyId::from_bytes(company)))
            .transpose()
    }
}

impl SavedReadings {
    /// One household's closed-period receipt.
    /// # Errors
    /// Refuses a household the campaign did not found and a damaged file.
    pub fn household(&self, household: FinalDemandPrincipalId) -> Result<HouseholdPeriodReport> {
        self.read((Subject::Household, household.as_bytes()))?
            .ok_or(ObserverEconomyError::HouseholdAbsent)
    }
}

impl SavedReadings {
    /// Which counties keep one set of books; `None` where the view was saved without them.
    /// They are the opening's, so the view of any period of the campaign answers.
    /// # Errors
    /// Refuses a damaged file.
    pub fn county_books(&self) -> Result<Option<CountyBooks>> {
        self.read::<Counties>((Subject::Counties, [0; 32]))?
            .map(|counties| counties.books().ok_or(ObserverEconomyError::SavedView))
            .transpose()
    }
}

impl SavedReadings {
    /// How the people of a county spent the period, with everybody's day beside it; `None` where the view was saved
    /// without the hours.
    /// # Errors
    /// Refuses a county whose hours didn't add up, and a damaged file.
    pub fn county_day(&self, county: CountyGeoid) -> Result<Option<PlaceDay>> {
        let Some(places) = self.read::<Places>((Subject::Everybody, [0; 32]))? else {
            return Ok(None);
        };
        let page = self.read::<Page>(page_of(county))?;
        let day = page.map(|page| page.day().ok_or(ObserverEconomyError::SavedView));
        let prices = self
            .read::<Work>((Subject::Prices, [0; 32]))?
            .map(|work| work.prices().ok_or(ObserverEconomyError::SavedView))
            .transpose()?;
        let mut hours = Hours {
            everybody: places.everybody().with_prices(prices),
            counties: BTreeMap::new(),
        };
        if let Some(day) = day {
            hours.counties.insert(county, day?);
        }
        hours.of(county).map(Some)
    }
}

impl SavedReadings {
    /// What brought each group's people to the movement; `None` where the turn's memory of it was gone.
    /// # Errors
    /// Refuses a damaged file.
    pub(crate) fn came_over(&self) -> Result<Option<EveryGroup>> {
        self.read::<Remembered>((Subject::CameOver, [0; 32]))?
            .map(|saved| saved.groups().ok_or(ObserverEconomyError::SavedView))
            .transpose()
    }
}

/// Each county's code with its place's.
#[derive(Serialize, Deserialize)]
struct Counties(Vec<(String, String)>);

impl From<&CountyBooks> for Counties {
    fn from(books: &CountyBooks) -> Self {
        Self(
            books
                .rows()
                .map(|(county, place)| (county.to_string(), place.to_string()))
                .collect(),
        )
    }
}

impl Counties {
    fn books(&self) -> Option<CountyBooks> {
        let county = |code: &String| CountyGeoid::try_from(code.as_str()).ok();
        let rows: Option<Vec<_>> = self
            .0
            .iter()
            .map(|(code, place)| Some((county(code)?, county(place)?)))
            .collect();
        CountyBooks::of(rows?)
    }
}

#[derive(Serialize, Deserialize)]
struct Companies(Vec<SavedCompany>);

#[derive(Serialize, Deserialize)]
struct SavedCompany {
    company: [u8; 32],
    function: String,
    /// The first and the second national company, or a census division's.
    band: Band,
    partition: Option<NonZeroU16>,
    parent: CompanyBalance,
    subsidiaries: CompanyBalance,
    #[serde(with = "wire::micros")]
    eliminated: Currency,
    consolidated: CompanyBalance,
    members: Vec<Member>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Band {
    FirstNational,
    SecondNational,
    Regional(u8),
}

#[derive(Serialize, Deserialize)]
struct Member {
    #[serde(with = "wire::site")]
    site: SiteId,
    name: String,
    #[serde(with = "wire::micros")]
    cash: Currency,
    #[serde(with = "wire::micros")]
    investment: Currency,
}

impl From<&CompanyOpening> for SavedCompany {
    fn from(opening: &CompanyOpening) -> Self {
        Self {
            company: opening.company.as_bytes(),
            function: opening.key.function.source_key().to_owned(),
            band: match opening.key.band {
                CompanyBand::FirstNational => Band::FirstNational,
                CompanyBand::SecondNational => Band::SecondNational,
                CompanyBand::Regional(division) => Band::Regional(division as u8),
            },
            partition: opening.key.experiment_partition,
            parent: opening.parent.clone(),
            subsidiaries: opening.subsidiaries.clone(),
            eliminated: opening.eliminated_member_investment,
            consolidated: opening.consolidated.clone(),
            members: opening
                .members
                .iter()
                .map(|member| Member {
                    site: member.site,
                    name: member.name.clone(),
                    cash: member.cash,
                    investment: member.investment,
                })
                .collect(),
        }
    }
}

impl SavedCompany {
    fn opening(self) -> Option<CompanyOpening> {
        let band = match self.band {
            Band::FirstNational => CompanyBand::FirstNational,
            Band::SecondNational => CompanyBand::SecondNational,
            Band::Regional(code) => CompanyBand::Regional(
                CensusDivision::ALL
                    .into_iter()
                    .find(|division| *division as u8 == code)?,
            ),
        };
        let key = CompanyKey {
            function: EconomicFunction::from_source_key(&self.function)?,
            band,
            experiment_partition: self.partition,
        };
        Some(CompanyOpening {
            company: CompanyId::from_bytes(self.company),
            key,
            parent: self.parent,
            subsidiaries: self.subsidiaries,
            eliminated_member_investment: self.eliminated,
            consolidated: self.consolidated,
            members: self
                .members
                .into_iter()
                .map(|member| EliminatedMember {
                    site: member.site,
                    name: member.name,
                    cash: member.cash,
                    investment: member.investment,
                })
                .collect(),
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Decision {
    label: String,
    /// The least rate of profit the company's script asked for, in millionths a period.
    least_rate_ppm: u64,
    treasury: i128,
    processes: Vec<MeasuredProcess>,
}

#[derive(Serialize, Deserialize)]
struct MeasuredProcess {
    #[serde(with = "wire::site")]
    site: SiteId,
    process: [u8; 32],
    /// Produced, capacity, unmet accepted, used service, replacement and expansion.
    quantities: [u64; 6],
    /// Unit price, free cash, the budget from earnings, income and the money tied up.
    micros: [i128; 5],
}

impl From<CompanyDecisionReport> for Decision {
    fn from(report: CompanyDecisionReport) -> Self {
        let evidence = report.evidence;
        Self {
            label: report.company_label,
            least_rate_ppm: report.least_rate_ppm,
            treasury: evidence.treasury_available.micro_units(),
            processes: evidence
                .processes
                .into_iter()
                .map(|row| MeasuredProcess {
                    site: row.site,
                    process: row.process.as_bytes(),
                    quantities: [
                        row.produced_batches,
                        row.capacity_batches,
                        row.unmet_accepted_units,
                        row.used_service_batches,
                        row.replacement,
                        row.expansion,
                    ],
                    micros: [
                        row.unit_price,
                        row.free_cash,
                        row.earnings_budget,
                        row.income,
                        row.capital,
                    ]
                    .map(Currency::micro_units),
                })
                .collect(),
        }
    }
}

impl Decision {
    fn report(self, frame: Frame, company: CompanyId) -> CompanyDecisionReport {
        CompanyDecisionReport {
            campaign: frame.campaign,
            foundation_sha256: frame.foundation,
            tick_content_hash: frame.tick_hash,
            company_label: self.label,
            evidence: CompanyPortfolioEvidence {
                company,
                period: frame.period,
                treasury_available: Currency::from_micro_units(self.treasury),
                processes: self
                    .processes
                    .into_iter()
                    .map(MeasuredProcess::evidence)
                    .collect(),
            },
            least_rate_ppm: self.least_rate_ppm,
        }
    }
}

impl MeasuredProcess {
    fn evidence(self) -> CompanyProcessEvidence {
        let [produced_batches, capacity_batches, unmet_accepted_units, used_service_batches, replacement, expansion] =
            self.quantities;
        let [unit_price, free_cash, earnings_budget, income, capital] =
            self.micros.map(Currency::from_micro_units);
        CompanyProcessEvidence {
            site: self.site,
            process: ProcessId::from_bytes(self.process),
            produced_batches,
            capacity_batches,
            unmet_accepted_units,
            used_service_batches,
            replacement,
            expansion,
            unit_price,
            free_cash,
            earnings_budget,
            income,
            capital,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_books_of_the_counties_come_back_as_they_were_saved() {
        let county = |code: &str| CountyGeoid::try_from(code).expect("a county");
        let books = CountyBooks::of([
            (county("26163"), county("26163")),
            (county("26045"), county("26065")),
            (county("26065"), county("26065")),
        ])
        .expect("the books");
        let saved = serde_json::to_vec(&Counties::from(&books)).expect("the record");
        let read: Counties = serde_json::from_slice(&saved).expect("the same record");
        assert_eq!(read.books(), Some(books));
        let twice = Counties(vec![("26163".into(), "26163".into()); 2]);
        assert_eq!(twice.books(), None);
    }
}
