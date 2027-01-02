//! Leaf implementation for the parent module; public paths stay on the parent.

use super::{AdmittedReceiptWitness, MaterialStorageWitnesses, OpeningRegister, TypedLookup};
use babylon_graph::stable_element::StableElementResolver;

use super::{descriptors, DescriptorError};

use crate::receipt_storage;

use crate::state_storage::{self, IdentityEntry, StorageError};

use crate::storage_compression::StorageCompressionError;

use crate::storage_compression;
use babylon_kernel::content_digest;
use babylon_material_circuit::MaterialCatalog;
use babylon_tick::material_world::{MaterialReceiptHandle, MaterialWorldRegister};
use receipt_storage::AdmittedReceipts;
use receipt_storage::Error as ReceiptStorageError;
use std::borrow::Cow;
use std::fmt::Formatter;

pub(crate) const LOOKUP_DOMAIN: &[u8] = b"BabylonPeriodLookupV3\0";

pub(crate) const LOOKUP_VERSION: u16 = 3;

/// Designed logical storage limit, matching the current register/lookup allowance.
pub(crate) const MAX_LOOKUP_BYTES: usize = 1_000_000_000;

// Includes zstd's compressBound allowance plus this wrapper's complete metadata.
pub(crate) const MAX_LOOKUP_PACKAGE_BYTES: usize = MAX_LOOKUP_BYTES + MAX_LOOKUP_BYTES / 256 + 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    State(StorageError),
    Receipt(ReceiptStorageError),
    Compression(StorageCompressionError),
    Domain,
    Version,
    Truncated,
    Trailing,
    Bounds,
    LookupPrefix,
    Opening,
    Tick,
    LookupChain,
    Allocation,
    Descriptor(DescriptorError),
    CollectionJoin,
    ReceiptWitness,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "material storage refused: {self:?}")
    }
}

impl std::error::Error for Error {}

impl From<StorageError> for Error {
    fn from(error: StorageError) -> Self {
        Self::State(error)
    }
}

impl From<ReceiptStorageError> for Error {
    fn from(error: ReceiptStorageError) -> Self {
        match error {
            ReceiptStorageError::Tick => Self::Tick,
            ReceiptStorageError::CollectionJoin => Self::CollectionJoin,
            error => Self::Receipt(error),
        }
    }
}

impl From<StorageCompressionError> for Error {
    fn from(error: StorageCompressionError) -> Self {
        Self::Compression(error)
    }
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct EncodedMaterial {
    pub register_storage_bytes: Vec<u8>,
    pub receipt_storage_bytes: Vec<u8>,
    pub lookup_delta_bytes: Vec<u8>,
    pub lookup: TypedLookup,
    pub lookup_chain: [u8; 32],
}

/// Admit and cache the immutable opening once for standalone codec consumers.
/// Production callers use `OpeningRegister::from_opening` on their admitted register.
/// # Errors
/// Refuses invalid or non-opening canonical state and typed identity bounds.
pub fn seed(
    catalog: &MaterialCatalog,
    base: &[u8],
    resolver: Option<&StableElementResolver>,
) -> Result<OpeningRegister> {
    Ok(OpeningRegister::from_canonical(catalog, base, resolver)?)
}

/// Exact identity of the period-local table, independent of historical table ownership.
/// # Errors
/// Refuses unrepresentable counts or invalid prefixes.
pub fn lookup_identity(lookup: &TypedLookup) -> Result<(usize, [u8; 32])> {
    let count = lookup.entries().len();
    Ok((count, lookup.prefix_digest(count)?))
}

/// An anchor from previously authenticated caller state, never an unverified header.
#[derive(Debug, Clone, Copy)]
pub enum LookupAnchor {
    Previous([u8; 32]),
    Current([u8; 32]),
}

#[derive(Debug, Clone)]
pub struct DecodedPeriodLookup {
    pub lookup: TypedLookup,
    pub previous_chain: [u8; 32],
    pub chain: [u8; 32],
}

pub(crate) const INITIAL_CHAIN_DOMAIN: &[u8] = b"BabylonOpeningLookupChainV1\0";

pub(crate) const PERIOD_CHAIN_DOMAIN: &[u8] = b"BabylonPeriodLookupChainV1\0";

/// Constant-size starting attestation derived from the admitted opening and seed.
/// # Errors
/// Refuses an unrepresentable seed count or invalid lookup prefix.
pub fn initial_lookup_chain(opening: &OpeningRegister) -> Result<[u8; 32]> {
    let count = u32::try_from(opening.lookup().entries().len()).map_err(|_| Error::Bounds)?;
    let mut bytes = INITIAL_CHAIN_DOMAIN.to_vec();
    bytes.extend_from_slice(&opening.digest());
    bytes.extend_from_slice(&count.to_be_bytes());
    bytes.extend_from_slice(&opening.lookup().prefix_digest(count as usize)?);
    Ok(content_digest::sha256_of(&bytes))
}

pub(crate) fn period_lookup_chain(
    opening: &OpeningRegister,
    tick: u64,
    previous: [u8; 32],
    packed_digest: [u8; 32],
) -> [u8; 32] {
    let mut bytes = PERIOD_CHAIN_DOMAIN.to_vec();
    bytes.extend_from_slice(&opening.digest());
    bytes.extend_from_slice(&tick.to_be_bytes());
    bytes.extend_from_slice(&previous);
    bytes.extend_from_slice(&packed_digest);
    content_digest::sha256_of(&bytes)
}

pub(crate) fn admitted_count(opening_count: usize, addition_count: usize) -> Result<usize> {
    if addition_count
        .checked_mul(33)
        .and_then(|bytes| bytes.checked_add(4))
        .is_none_or(|bytes| bytes > MAX_LOOKUP_BYTES)
    {
        return Err(Error::Bounds);
    }
    let count = opening_count
        .checked_add(addition_count)
        .ok_or(Error::Bounds)?;
    if count > u32::MAX as usize {
        return Err(Error::Bounds);
    }
    Ok(count)
}

pub(crate) fn appended(prior: &TypedLookup, additions: &[IdentityEntry]) -> Result<TypedLookup> {
    let count = admitted_count(prior.entries().len(), additions.len())?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| Error::Allocation)?;
    entries.extend_from_slice(prior.entries());
    entries.extend_from_slice(additions);
    // Unlike intern(), this refuses any duplicate across prior and appended entries.
    Ok(TypedLookup::from_entries(entries)?)
}

pub(crate) fn encode_period_lookup(
    opening: &OpeningRegister,
    tick: u64,
    previous_chain: [u8; 32],
    additions: &[IdentityEntry],
) -> Result<(Vec<u8>, [u8; 32])> {
    if tick == 0 {
        return Err(Error::Tick);
    }
    admitted_count(opening.lookup().entries().len(), additions.len())?;
    let packed = state_storage::encode_lookup(additions)?;
    let descriptors = descriptors::encode(opening, tick, additions)?;
    let compressed = storage_compression::compress_exact(&descriptors, MAX_LOOKUP_BYTES)?;
    let mut bytes = LOOKUP_DOMAIN.to_vec();
    bytes.extend_from_slice(&LOOKUP_VERSION.to_be_bytes());
    bytes.extend_from_slice(&opening.digest());
    bytes.extend_from_slice(&tick.to_be_bytes());
    bytes.extend_from_slice(&previous_chain);
    bytes.extend_from_slice(&(packed.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&content_digest::sha256_of(&packed));
    bytes.extend_from_slice(&(descriptors.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&content_digest::sha256_of(&descriptors));
    bytes.extend_from_slice(&(compressed.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&compressed);
    if bytes.len() > MAX_LOOKUP_PACKAGE_BYTES {
        return Err(Error::Bounds);
    }
    let chain = period_lookup_chain(
        opening,
        tick,
        previous_chain,
        content_digest::sha256_of(&packed),
    );
    Ok((bytes, chain))
}

/// Stage state additions first, then receipt-only identities, without changing any input owner.
/// # Errors
/// Refuses invalid canonical inputs, lookup prefixes, arithmetic or package bounds.
pub fn encode(
    current: &MaterialWorldRegister,
    receipts: &[u8],
    opening: &OpeningRegister,
    previous_chain: [u8; 32],
) -> Result<EncodedMaterial> {
    if current.completed_tick() == 0 {
        return Err(Error::Tick);
    }
    let admitted_receipts = AdmittedReceipts::new(receipts, Some(current))?;
    encode_admitted(current, &admitted_receipts, opening, previous_chain)
}

/// As [`encode`], for receipts that the caller has decoded and admitted already.
///
/// # Errors
/// The same refusals, but for those of the receipts' own bytes.
pub(crate) fn encode_admitted(
    current: &MaterialWorldRegister,
    admitted_receipts: &AdmittedReceipts<'_>,
    opening: &OpeningRegister,
    previous_chain: [u8; 32],
) -> Result<EncodedMaterial> {
    if current.completed_tick() == 0 {
        return Err(Error::Tick);
    }
    if admitted_receipts.resolve_tick() != current.completed_tick() {
        return Err(Error::Tick);
    }
    let mut state =
        state_storage::encode_register_with_opening(opening, current, opening.lookup())?;
    let mut staged = appended(opening.lookup(), &state.lookup_delta)?;
    let receipt_storage_bytes = receipt_storage::encode(admitted_receipts, &mut staged)?;
    if staged.entries().get(..opening.lookup().entries().len()) != Some(opening.lookup().entries())
    {
        return Err(Error::LookupPrefix);
    }
    let additions = &staged.entries()[opening.lookup().entries().len()..];
    let (lookup_delta_bytes, lookup_chain) =
        encode_period_lookup(opening, current.completed_tick(), previous_chain, additions)?;
    state.bind_lookup_chain(lookup_chain)?;
    Ok(EncodedMaterial {
        register_storage_bytes: state.package,
        receipt_storage_bytes,
        lookup_delta_bytes,
        lookup: staged,
        lookup_chain,
    })
}

pub(crate) struct Cursor<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) position: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self.position.checked_add(count).ok_or(Error::Bounds)?;
        let bytes = self.bytes.get(self.position..end).ok_or(Error::Truncated)?;
        self.position = end;
        Ok(bytes)
    }
    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| Error::Truncated)
    }
    fn number(&mut self) -> Result<usize> {
        usize::try_from(u64::from_be_bytes(self.array()?)).map_err(|_| Error::Bounds)
    }
    pub(super) fn done(&self) -> Result<()> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(Error::Trailing)
        }
    }
}

/// The bytes at the front of a period's lookup that link it to the lookup before it: the domain, the version,
/// the opening's digest, the period, the previous link, and the length and the digest of its own identities.
pub(crate) const LOOKUP_LINK_BYTES: usize = LOOKUP_DOMAIN.len() + 2 + 32 + 8 + 32 + 8 + 32;

/// What the front of a period's lookup says, under the opening and the period it must name.
struct LookupLink {
    previous_chain: [u8; 32],
    /// The length and the digest of the period's packed identities.
    length: usize,
    digest: [u8; 32],
}

impl LookupLink {
    fn read(cursor: &mut Cursor<'_>, opening: &OpeningRegister, tick: u64) -> Result<Self> {
        if tick == 0 {
            return Err(Error::Tick);
        }
        if cursor.take(LOOKUP_DOMAIN.len())? != LOOKUP_DOMAIN {
            return Err(Error::Domain);
        }
        if u16::from_be_bytes(cursor.array()?) != LOOKUP_VERSION {
            return Err(Error::Version);
        }
        if cursor.array::<32>()? != opening.digest() {
            return Err(Error::Opening);
        }
        if u64::from_be_bytes(cursor.array()?) != tick {
            return Err(Error::Tick);
        }
        Ok(Self {
            previous_chain: cursor.array()?,
            length: cursor.number()?,
            digest: cursor.array()?,
        })
    }

    fn follows(&self, previous: [u8; 32]) -> Result<()> {
        if self.previous_chain == previous {
            Ok(())
        } else {
            Err(Error::LookupChain)
        }
    }

    fn chain(&self, opening: &OpeningRegister, tick: u64) -> [u8; 32] {
        period_lookup_chain(opening, tick, self.previous_chain, self.digest)
    }
}

/// The link after `previous`, from the first [`LOOKUP_LINK_BYTES`] of a period's lookup. The identities the link
/// names by their digest are not read here: whoever reads them proves them by [`read_period_lookup`].
/// # Errors
/// Refuses a short front, a wrong opening or period, and a link that does not follow `previous`.
pub(crate) fn follow_period_lookup(
    opening: &OpeningRegister,
    tick: u64,
    front: &[u8],
    previous: [u8; 32],
) -> Result<[u8; 32]> {
    let mut cursor = Cursor {
        bytes: front,
        position: 0,
    };
    let link = LookupLink::read(&mut cursor, opening, tick)?;
    link.follows(previous)?;
    Ok(link.chain(opening, tick))
}

/// Decode one independent period lookup against its immutable opening authority.
/// No preceding or future period entries are admitted or retained.
/// # Errors
/// Refuses wrong opening/tick, framing, bounds, compression, duplicate or unknown identities.
pub fn read_period_lookup(
    opening: &OpeningRegister,
    tick: u64,
    encoded_delta: &[u8],
    anchor: LookupAnchor,
) -> Result<DecodedPeriodLookup> {
    if encoded_delta.len() > MAX_LOOKUP_PACKAGE_BYTES {
        return Err(Error::Bounds);
    }
    let mut cursor = Cursor {
        bytes: encoded_delta,
        position: 0,
    };
    let link = LookupLink::read(&mut cursor, opening, tick)?;
    if let LookupAnchor::Previous(expected) = anchor {
        link.follows(expected)?;
    }
    let (length, digest) = (link.length, link.digest);
    if length > MAX_LOOKUP_BYTES {
        return Err(Error::Bounds);
    }
    if length < 4 || (length - 4) % 33 != 0 {
        return Err(Error::State(StorageError::Framing));
    }
    let expected_count = (length - 4) / 33;
    admitted_count(opening.lookup().entries().len(), expected_count)?;
    let descriptor_length = cursor.number()?;
    if descriptor_length > MAX_LOOKUP_BYTES {
        return Err(Error::Bounds);
    }
    if descriptor_length > length
        || descriptor_length
            < expected_count
                .checked_mul(5)
                .and_then(|n| n.checked_add(4))
                .ok_or(Error::Bounds)?
    {
        return Err(Error::Descriptor(DescriptorError::Framing));
    }
    let descriptor_digest = cursor.array()?;
    let encoded_length = cursor.number()?;
    if encoded_length > MAX_LOOKUP_PACKAGE_BYTES {
        return Err(Error::Bounds);
    }
    let encoded = cursor.take(encoded_length)?;
    cursor.done()?;
    let descriptor_bytes = storage_compression::decompress_exact(
        encoded,
        descriptor_length,
        descriptor_digest,
        MAX_LOOKUP_BYTES,
    )?;
    let additions = descriptors::decode(opening, tick, &descriptor_bytes, expected_count)?;
    let packed = state_storage::encode_lookup(&additions)?;
    if packed.len() != length || content_digest::sha256_of(&packed) != digest {
        return Err(Error::State(StorageError::DigestMismatch));
    }
    let lookup = appended(opening.lookup(), &additions)?;
    let chain = link.chain(opening, tick);
    if let LookupAnchor::Current(expected) = anchor {
        if chain != expected {
            return Err(Error::LookupChain);
        }
    }
    Ok(DecodedPeriodLookup {
        lookup,
        previous_chain: link.previous_chain,
        chain,
    })
}

/// Reconstruct both complete canonical sequences using each codec's exact authenticated prefix.
/// `class_hours` is the ledger frame of a period that keeps it (PER-412); without it a register with the
/// ledger is reconstructed as its stored form.
/// # Errors
/// Refuses invalid base state, package framing, lengths, kinds, references or hashes.
pub fn decode(
    provenance: MaterialProvenance<'_>,
    tick: u64,
    state_package: &[u8],
    receipt_package: &[u8],
    lookup: &TypedLookup,
    lookup_chain: [u8; 32],
    class_hours: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let admitted = decode_typed(
        provenance,
        tick,
        PeriodPackages {
            state: state_package,
            receipts: receipt_package,
            class_hours,
        },
        lookup,
        lookup_chain,
    )?;
    Ok((
        admitted.register.canonical_bytes().to_vec(),
        admitted.receipt_bytes,
    ))
}

/// Typed values produced by complete canonical admission, never by framing alone.
pub(crate) struct DecodedMaterial<R = MaterialWorldRegister> {
    pub(crate) receipt_bytes: Vec<u8>,
    pub(crate) register: R,
    pub(crate) receipts: MaterialReceiptHandle,
    pub(crate) receipt_witness: AdmittedReceiptWitness,
}

/// One period's stored packages: the state's, the receipts' and, where the period keeps it, the class
/// layer's ledger frame (PER-412).
#[derive(Clone, Copy)]
pub(crate) struct PeriodPackages<'a> {
    pub(crate) state: &'a [u8],
    pub(crate) receipts: &'a [u8],
    pub(crate) class_hours: Option<&'a [u8]>,
}

impl<'a> PeriodPackages<'a> {
    /// A period read from its stored form, without any ledger frame: its register carries the digest
    /// its package names, which the period's world hash binds.
    pub(crate) const fn stored_form(state: &'a [u8], receipts: &'a [u8]) -> Self {
        Self {
            state,
            receipts,
            class_hours: None,
        }
    }
}

pub(crate) fn decode_typed(
    provenance: MaterialProvenance<'_>,
    tick: u64,
    packages: PeriodPackages<'_>,
    lookup: &TypedLookup,
    lookup_chain: [u8; 32],
) -> Result<DecodedMaterial> {
    let MaterialProvenance {
        catalog,
        opening,
        resolver,
    } = provenance;
    let PeriodPackages {
        state: state_package,
        receipts: receipt_package,
        class_hours,
    } = packages;
    if tick == 0 {
        return Err(Error::Tick);
    }
    let register = state_storage::decode_admitted_with_resolver(
        catalog,
        opening,
        state_package,
        lookup,
        lookup_chain,
        resolver,
        class_hours,
    )?;
    let (receipt_bytes, receipts) = receipt_storage::decode_admitted(receipt_package, lookup)?;
    if register.completed_tick() != tick || receipts.resolve_tick != tick {
        return Err(Error::Tick);
    }
    babylon_tick::material_world::validate_retained_collection(&register, &receipts)
        .map_err(|_| Error::CollectionJoin)?;
    let receipts = MaterialReceiptHandle::new(receipts);
    let receipt_witness =
        AdmittedReceiptWitness::new(receipts.clone(), receipt_package, lookup, lookup_chain)?;
    Ok(DecodedMaterial {
        receipt_bytes,
        register,
        receipts,
        receipt_witness,
    })
}

/// The immutable authorities that authenticate one stored material package.
///
/// The captured catalog and the admitted opening travel together on every
/// storage read; bundling them keeps the definition set beside the opening it
/// admits instead of trailing two unrelated parameters.
#[derive(Clone, Copy)]
pub struct MaterialProvenance<'a> {
    /// Captured definitions admitting the material state.
    pub catalog: &'a MaterialCatalog,
    /// Authenticated initial register and lookup.
    pub opening: &'a OpeningRegister,
    /// Resolver of the destination graph, required for a bound opponent.
    pub resolver: Option<&'a StableElementResolver>,
}

/// One period's register, decoded whole or proved against the register that is already held.
fn admitted_register<'w>(
    provenance: MaterialProvenance<'_>,
    packages: PeriodPackages<'_>,
    lookup: &TypedLookup,
    lookup_chain: [u8; 32],
    witness: Option<&'w MaterialWorldRegister>,
) -> Result<Cow<'w, MaterialWorldRegister>> {
    let MaterialProvenance {
        catalog,
        opening,
        resolver,
    } = provenance;
    let PeriodPackages {
        state: state_package,
        class_hours,
        ..
    } = packages;
    let Some(witness) = witness else {
        return Ok(Cow::Owned(state_storage::decode_admitted_with_resolver(
            catalog,
            opening,
            state_package,
            lookup,
            lookup_chain,
            resolver,
            class_hours,
        )?));
    };
    if !opening.accepts_authority(witness) {
        return Err(Error::State(state_storage::StorageError::ParentMismatch));
    }
    // A kept ledger frame is the witness's own, which the package is compared with.
    if class_hours.is_some() && class_hours != state_storage::class_hours_frame(witness)? {
        return Err(Error::State(state_storage::StorageError::DigestMismatch));
    }
    state_storage::decode_against_admitted(opening, state_package, lookup, lookup_chain, witness)?;
    Ok(if witness.city_pd().is_some() {
        let resolver = resolver.ok_or(Error::State(state_storage::StorageError::Canonical))?;
        let bytes = witness.canonical_bytes().to_vec();
        Cow::Owned(
            if witness.class_hours_kept() {
                MaterialWorldRegister::decode_external_with_resolver(catalog, bytes, resolver)
            } else {
                MaterialWorldRegister::decode_stored_form(
                    catalog,
                    bytes,
                    witness.digest(),
                    Some(resolver),
                )
            }
            .map_err(|_| Error::State(state_storage::StorageError::Canonical))?,
        )
    } else {
        Cow::Borrowed(witness)
    })
}

/// One period's receipts and their bytes, decoded or restored from the receipts already held.
fn admitted_receipts(
    tick: u64,
    package: &[u8],
    lookup: &TypedLookup,
    lookup_chain: [u8; 32],
    witness: Option<&AdmittedReceiptWitness>,
) -> Result<(Vec<u8>, MaterialReceiptHandle)> {
    if let Some(witness) = witness {
        return witness.restore(tick, package, lookup, lookup_chain);
    }
    let (bytes, receipts) = receipt_storage::decode_admitted(package, lookup)?;
    Ok((bytes, MaterialReceiptHandle::new(receipts)))
}

// Each borrowed owner is usable only after exact storage/component equality.
pub(crate) fn decode_typed_with_witness<'w>(
    provenance: MaterialProvenance<'_>,
    tick: u64,
    packages: PeriodPackages<'_>,
    lookup: &TypedLookup,
    lookup_chain: [u8; 32],
    witnesses: MaterialStorageWitnesses<'w>,
) -> Result<DecodedMaterial<Cow<'w, MaterialWorldRegister>>> {
    if tick == 0 {
        return Err(Error::Tick);
    }
    let receipt_package = packages.receipts;
    // The register and the receipts are two packages of the same period. Neither is read for the
    // other before both are whole, so they are proved at once.
    let (register, receipts) = std::thread::scope(|scope| {
        let receipts = scope.spawn(|| {
            admitted_receipts(
                tick,
                receipt_package,
                lookup,
                lookup_chain,
                witnesses.receipt,
            )
        });
        let register = admitted_register(
            provenance,
            packages,
            lookup,
            lookup_chain,
            witnesses.register,
        );
        let receipts = receipts
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (register, receipts)
    });
    let (register, (receipt_bytes, receipts)) = (register?, receipts?);
    if register.completed_tick() != tick || receipts.resolve_tick != tick {
        return Err(Error::Tick);
    }
    babylon_tick::material_world::validate_retained_collection(&register, &receipts)
        .map_err(|_| Error::CollectionJoin)?;
    let receipt_witness =
        AdmittedReceiptWitness::new(receipts.clone(), receipt_package, lookup, lookup_chain)?;
    Ok(DecodedMaterial {
        receipt_bytes,
        register,
        receipts,
        receipt_witness,
    })
}

/// Derived bound for a stored register, including compression and section framing.
pub const MAX_STORED_MATERIAL_REGISTER_BYTES: usize = state_storage::MAX_STATE_PACKAGE_BYTES;
/// Derived bound for a complete stored receipt package, including its framing.
pub const MAX_STORED_MATERIAL_RECEIPT_BYTES: usize = receipt_storage::MAX_RECEIPT_STORAGE_BYTES;
/// Derived bound for one stored lookup delta, including compression and framing.
pub const MAX_STORED_MATERIAL_LOOKUP_DELTA_BYTES: usize = MAX_LOOKUP_PACKAGE_BYTES;

#[cfg(test)]
mod typed_decode_controls {
    use super::*;
    use crate::organizer_aid_fixture as fixture;
    use babylon_practice_contract::OrganizerChoice;
    use babylon_tick::material_world::decode_material_receipts;
    use std::borrow::Cow;

    #[test]
    fn actual_collection_restarts_through_owned_and_borrowed_storage_with_exact_original_join() {
        use babylon_material_circuit::CircuitAccounting;
        let foundation =
            crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds");
        let base = fixture::authored_session(foundation, fixture::config(), false, false);
        let catalog = base.catalog().clone();
        let mut state = base.material().state().clone();
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            unreachable!()
        };
        e.recurring
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .household_purchases[0]
            .target_closing_stock = 4;
        let aid = &catalog.aid_mandates[0];
        let mut cfg =
            serde_json::to_value(fixture::config()).expect("the value serializes to JSON");
        let babylon_material_circuit::AccountId::Organization(payer) = aid.payer else {
            unreachable!()
        };
        cfg["collection"] = serde_json::json!({
            "mandate_id":([93_u8;32].to_vec()),"source_hash":([94_u8;32].to_vec()),
            "actor_id":aid.donor_actor,"contributor_id":aid.donor_contributor_id,
            "household_principal_id":aid.donor.as_bytes().to_vec(),"organization_account_id":payer.as_bytes().to_vec(),
            "social_class_target":([98_u8;32].to_vec()),"labor_unit_id":aid.labor_unit_id.as_bytes().to_vec(),
            "cash_consent":"accept","initial_cash_micros":"2","maximum_cash_micros":"2","protected_cash_floor_micros":"0","collection_hours":2
        });
        let session = fixture::try_session(
            foundation,
            &format!(
                "{}\n{}\n{}",
                fixture::MATERIAL,
                fixture::PRODUCTS,
                fixture::PRACTICE
            ),
            fixture::Materials {
                catalog: catalog.into_definition(),
                state: state.clone(),
            },
            serde_json::from_value(cfg).expect("the JSON value matches the declared type"),
        )
        .expect("the fixture opens a session");
        let opening = OpeningRegister::from_opening(session.material())
            .expect("the opening register admits its sections");
        let chain = initial_lookup_chain(&opening)
            .expect("the opening register builds its first lookup chain");
        let accepted = fixture::commitment(
            &session,
            serde_json::from_str("\"collect\"")
                .expect("the authored JSON matches the declared schema"),
        );
        let candidate = fixture::prepare(&session, Some(&accepted));
        let current = candidate.material().register();
        let bytes = candidate.material().receipt_bytes();
        let encoded =
            encode(current, bytes, &opening, chain).expect("the fixture value encodes canonically");
        let loaded = read_period_lookup(
            &opening,
            1,
            &encoded.lookup_delta_bytes,
            LookupAnchor::Previous(chain),
        )
        .expect("the committed lookup table reads");
        for witness in [None, Some(current)] {
            let actual = decode_typed_with_witness(
                MaterialProvenance {
                    catalog: session.catalog(),
                    opening: &opening,
                    resolver: Some(session.graph_session().stable_resolver()),
                },
                1,
                crate::material_storage::PeriodPackages {
                    state: &encoded.register_storage_bytes,
                    receipts: &encoded.receipt_storage_bytes,
                    class_hours: None,
                },
                &loaded.lookup,
                loaded.chain,
                MaterialStorageWitnesses {
                    register: witness,
                    receipt: None,
                },
            )
            .expect("the canonical bytes decode into the declared type");
            assert_eq!(actual.register.as_ref(), current);
            assert_eq!(actual.register.canonical_bytes(), current.canonical_bytes());
            assert_eq!(actual.receipt_bytes, bytes);
            assert_eq!(actual.receipts.collections.len(), 1);
            let row = &actual.receipts.collections[0];
            assert_eq!(row.original_commitment_id, accepted.commitment_id);
            assert_eq!(row.command_nonce, accepted.command.nonce);
            assert_eq!(row.collected.micro_units(), 2);
            assert_eq!(row.performed_hours, 2);
        }
        let held = fixture::prepare(&session, None);
        assert!(encode(current, held.material().receipt_bytes(), &opening, chain).is_err());
        assert_eq!(session.material().completed_tick(), 0);
    }

    #[test]
    fn borrowed_register_witness_requires_exact_package_and_keeps_owned_fallback() {
        let session = fixture::authored_session(
            crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
            fixture::config(),
            false,
            false,
        );
        let opening = OpeningRegister::from_opening(session.material())
            .expect("the opening register admits its sections");
        let chain = initial_lookup_chain(&opening)
            .expect("the opening register builds its first lookup chain");
        let accepted = fixture::commitment(&session, OrganizerChoice::LocalAid);
        let candidate = fixture::prepare(&session, Some(&accepted));
        let current = candidate.material().register();
        let encoded = encode(
            current,
            candidate.material().receipt_bytes(),
            &opening,
            chain,
        )
        .expect("the fixture value encodes canonically");
        let loaded = read_period_lookup(
            &opening,
            1,
            &encoded.lookup_delta_bytes,
            LookupAnchor::Previous(chain),
        )
        .expect("the committed lookup table reads");
        let decode = |package: &[u8], witness| {
            decode_typed_with_witness(
                MaterialProvenance {
                    catalog: session.catalog(),
                    opening: &opening,
                    resolver: Some(session.graph_session().stable_resolver()),
                },
                1,
                crate::material_storage::PeriodPackages {
                    state: package,
                    receipts: &encoded.receipt_storage_bytes,
                    class_hours: None,
                },
                &loaded.lookup,
                loaded.chain,
                MaterialStorageWitnesses {
                    register: witness,
                    receipt: None,
                },
            )
        };
        let borrowed = decode(&encoded.register_storage_bytes, Some(current))
            .expect("the committed canonical bytes decode");
        assert!(matches!(borrowed.register, Cow::Borrowed(_)));
        assert!(std::ptr::eq(borrowed.register.as_ref(), current));
        assert_eq!(
            borrowed.register.canonical_bytes(),
            current.canonical_bytes()
        );
        assert!(
            std::ptr::eq(
                borrowed.register.canonical_bytes().as_ptr(),
                current.canonical_bytes().as_ptr()
            ),
            "authenticated immutable register bytes must reuse their admitted owner"
        );
        assert_ne!(borrowed.receipts.aid.len(), 0);
        let owned = decode(&encoded.register_storage_bytes, None)
            .expect("the committed canonical bytes decode");
        assert!(matches!(owned.register, Cow::Owned(_)));
        assert_eq!(owned.register.as_ref(), current);
        assert_eq!(owned.receipt_bytes, borrowed.receipt_bytes);
        assert_eq!(owned.receipts, borrowed.receipts);
        assert_eq!(
            decode(&encoded.register_storage_bytes, Some(session.material())).err(),
            Some(Error::State(StorageError::Canonical))
        );
        let without_gift = fixture::prepare(&session, None);
        assert_eq!(
            decode(
                &encoded.register_storage_bytes,
                Some(without_gift.material().register())
            )
            .err(),
            Some(Error::State(StorageError::Canonical)),
        );
        let mut damaged = encoded.register_storage_bytes.clone();
        // Corrupt the package framing itself, not the borrowed typed witness.
        damaged[0] ^= 1;
        let borrowed_error = decode(&damaged, Some(current))
            .err()
            .expect("the fixture call `err` succeeds for the authored inputs");
        assert_eq!(decode(&damaged, None).err(), Some(borrowed_error));
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "one storage witness asserts the complete canonical inverse in sequence"
    )]
    fn admitted_storage_values_keep_nonempty_aid_and_exact_canonical_inverse() {
        let session = fixture::authored_session(
            crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
            fixture::config(),
            false,
            false,
        );
        let opening = OpeningRegister::from_opening(session.material())
            .expect("the opening register admits its sections");
        let chain = initial_lookup_chain(&opening)
            .expect("the opening register builds its first lookup chain");
        let accepted = fixture::commitment(&session, OrganizerChoice::LocalAid);
        let candidate = fixture::prepare(&session, Some(&accepted));
        let current = candidate.material().register();
        let receipts = candidate.material().receipt_bytes();
        let encoded = encode(current, receipts, &opening, chain)
            .expect("the fixture value encodes canonically");
        let loaded = read_period_lookup(
            &opening,
            1,
            &encoded.lookup_delta_bytes,
            LookupAnchor::Previous(chain),
        )
        .expect("the committed lookup table reads");
        let admitted = decode_typed(
            MaterialProvenance {
                catalog: session.catalog(),
                opening: &opening,
                resolver: Some(session.graph_session().stable_resolver()),
            },
            1,
            crate::material_storage::PeriodPackages {
                state: &encoded.register_storage_bytes,
                receipts: &encoded.receipt_storage_bytes,
                class_hours: None,
            },
            &loaded.lookup,
            loaded.chain,
        )
        .expect("the canonical bytes decode into the declared type");
        assert_eq!(admitted.register, *current);
        assert_eq!(
            admitted.register.canonical_bytes(),
            current.canonical_bytes()
        );
        assert_eq!(admitted.receipt_bytes, receipts);
        assert_eq!(
            *admitted.receipts,
            decode_material_receipts(receipts)
                .expect("the canonical bytes decode into the declared type")
        );
        assert_ne!(admitted.receipts.aid.len(), 0);
        assert_eq!(
            decode(
                MaterialProvenance {
                    catalog: session.catalog(),
                    opening: &opening,
                    resolver: Some(session.graph_session().stable_resolver())
                },
                1,
                &encoded.register_storage_bytes,
                &encoded.receipt_storage_bytes,
                &loaded.lookup,
                loaded.chain,
                None,
            )
            .expect("the committed canonical bytes decode"),
            (
                admitted.register.canonical_bytes().to_vec(),
                admitted.receipt_bytes
            )
        );
        assert!(decode_typed(
            MaterialProvenance {
                catalog: session.catalog(),
                opening: &opening,
                resolver: Some(session.graph_session().stable_resolver())
            },
            2,
            crate::material_storage::PeriodPackages {
                state: &encoded.register_storage_bytes,
                receipts: &encoded.receipt_storage_bytes,
                class_hours: None
            },
            &loaded.lookup,
            loaded.chain,
        )
        .is_err());
        assert!(decode_typed(
            MaterialProvenance {
                catalog: session.catalog(),
                opening: &opening,
                resolver: Some(session.graph_session().stable_resolver())
            },
            1,
            crate::material_storage::PeriodPackages {
                state: &encoded.register_storage_bytes[..encoded.register_storage_bytes.len() - 1],
                receipts: &encoded.receipt_storage_bytes,
                class_hours: None
            },
            &loaded.lookup,
            loaded.chain,
        )
        .is_err());
        assert!(decode_typed(
            MaterialProvenance {
                catalog: session.catalog(),
                opening: &opening,
                resolver: Some(session.graph_session().stable_resolver())
            },
            1,
            crate::material_storage::PeriodPackages {
                state: &encoded.register_storage_bytes,
                receipts: &encoded.receipt_storage_bytes[..encoded.receipt_storage_bytes.len() - 1],
                class_hours: None
            },
            &loaded.lookup,
            loaded.chain,
        )
        .is_err());
        assert!(decode_typed(
            MaterialProvenance {
                catalog: session.catalog(),
                opening: &opening,
                resolver: Some(session.graph_session().stable_resolver())
            },
            1,
            crate::material_storage::PeriodPackages {
                state: &encoded.register_storage_bytes,
                receipts: &encoded.receipt_storage_bytes,
                class_hours: None
            },
            &loaded.lookup,
            [0; 32],
        )
        .is_err());
    }
}
