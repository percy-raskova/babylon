//! Governed replay-identity discriminants and scalar codecs.

use std::collections::TryReserveError;

use babylon_graph::stable_element::{StableElementKey, StableElementResolver, StableIdentityError};

use crate::causal_contract::{EffectSignature, EvidenceClass, RuleRole, ShapeVerb};
use crate::evaluator::Value;
use crate::types::{BslType, EnumRegistry, EnumTypeId, FieldDecl, FieldKind};
use crate::vocabulary::EnumKind;
use babylon_kernel::scalars::Ratio;
use babylon_practice_contract::OrganizerError;

/// Maximum bytes one BSL-owned identity section may contain.
pub const MAX_IDENTITY_SECTION_BYTES: usize = 67_108_864;
/// Maximum exact UTF-8 bytes in one governance string without a narrower grammar.
pub const MAX_GOVERNANCE_UTF8_BYTES: usize = 4_194_304;
/// Maximum bytes in one intrinsic identity shared by fuel and replay identity.
pub(crate) const MAX_INTRINSIC_IDENTITY_BYTES: usize = 96;
pub(crate) const MAX_EXACT_BINARY64_INTEGER: f64 = 9_007_199_254_740_992.0;

/// One grammar violation in the shared intrinsic identity validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntrinsicIdentityViolation {
    Empty,
    TooLong { actual: usize },
    NonAscii { index: usize },
    Delimiter { index: usize },
}

/// Validate the one canonical intrinsic identity grammar.
pub(crate) fn validate_intrinsic_identity(value: &str) -> Result<(), IntrinsicIdentityViolation> {
    if value.is_empty() {
        return Err(IntrinsicIdentityViolation::Empty);
    }
    if value.len() > MAX_INTRINSIC_IDENTITY_BYTES {
        return Err(IntrinsicIdentityViolation::TooLong {
            actual: value.len(),
        });
    }
    for (index, byte) in value.bytes().enumerate().take(MAX_INTRINSIC_IDENTITY_BYTES) {
        if !byte.is_ascii() {
            return Err(IntrinsicIdentityViolation::NonAscii { index });
        }
        if matches!(byte, b'|' | b'\n' | b'\r') {
            return Err(IntrinsicIdentityViolation::Delimiter { index });
        }
    }
    Ok(())
}

/// A governed BSL identity-codec refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityCodecError {
    /// A connected organizer receipt violates its canonical typed contract.
    OrganizerReceipt(OrganizerError),
    /// A graph reference did not resolve through the sealed stable resolver.
    StableIdentity(StableIdentityError),
    /// A binary64 value was NaN or infinite.
    NonFiniteValue,
    /// A stable ratio component was zero or negative.
    NonPositiveRatio,
    /// A stable ratio component was not already on the kernel ratio grid.
    NonCanonicalRatio,
    /// Stable ratio bounds did not contain the value in `(floor, cap]`.
    InvalidRatioBounds,
    /// A stable graph-value tag carried a different stable-element kind.
    StableKeyKindMismatch,
    /// A stored graph lane did not match the field's declared BSL type.
    StoredLaneMismatch,
    /// A stored binary64 value was not an exact governed `Int`.
    NonCanonicalStoredInt {
        /// Supplied binary64 bits.
        bits: u64,
    },
    /// A stored unit-interval scalar fell outside `[0, 1]`.
    StoredUnitInterval {
        /// Supplied binary64 bits.
        bits: u64,
    },
    /// A stored enum ordinal was fractional, negative, or outside its registry.
    InvalidStoredEnumOrdinal {
        /// Supplied binary64 bits.
        bits: u64,
    },
    /// A field type has no scalar graph-storage projection.
    UnsupportedStoredFieldType,
    /// A constant used a runtime enum or graph-reference form.
    InvalidConstantKind,
    /// An option byte was neither absent nor present.
    InvalidOptionByte {
        /// Invalid byte.
        value: u8,
    },
    /// An enum id did not belong to the supplied registry.
    UnknownEnumType {
        /// Foreign or missing enum id.
        id: EnumTypeId,
    },
    /// A governed string failed its grammar or length limit.
    InvalidString {
        /// Semantic field name.
        field: &'static str,
        /// Offending byte position or received length boundary.
        index: usize,
    },
    /// A governed section exceeded its row ceiling.
    RowLimit {
        /// Section name.
        section: &'static str,
        /// Received rows.
        actual: usize,
        /// Governed maximum.
        maximum: usize,
    },
    /// Aggregate rows exceeded their governed ceiling.
    AggregateRowLimit {
        /// Received aggregate rows.
        actual: usize,
        /// Governed maximum.
        maximum: usize,
    },
    /// Checked size arithmetic overflowed.
    CapacityOverflow {
        /// Object being sized.
        field: &'static str,
    },
    /// A checked integer conversion failed.
    IntegerConversion {
        /// Converted field.
        field: &'static str,
        /// Unrepresentable value.
        value: usize,
    },
    /// A governed byte ceiling was exceeded.
    ByteLimit {
        /// Encoded object name.
        field: &'static str,
        /// Received byte count.
        actual: usize,
        /// Governed maximum.
        maximum: usize,
    },
    /// A bounded allocation failed.
    Allocation {
        /// Allocated object name.
        field: &'static str,
        /// Requested capacity.
        requested: usize,
    },
    /// A fired count could not fit the governed u64 lane.
    FiredCountOverflow {
        /// Unrepresentable fired count.
        value: usize,
    },
    /// A stable-value frame ended before its declared width.
    TruncatedValue {
        /// Semantic field name.
        field: &'static str,
    },
    /// A stable-value frame carried bytes after its exact encoding.
    TrailingValueBytes {
        /// First trailing byte position.
        index: usize,
    },
    /// A stable-value discriminant is outside the closed registry.
    InvalidValueTag {
        /// Rejected discriminant.
        tag: u8,
    },
    /// A boolean byte was neither zero nor one.
    InvalidBoolByte {
        /// Rejected byte.
        value: u8,
    },
    /// A decoded scalar was representable but not already canonical.
    NonCanonicalValue {
        /// Semantic field name.
        field: &'static str,
    },
    /// A canonical string was not valid UTF-8.
    NonUtf8String {
        /// Semantic field name.
        field: &'static str,
    },
}

/// A BSL value projected onto stable, persistence-safe identities.
///
/// Numeric values carry their canonical scalar representation, and graph
/// references carry sealed [`StableElementKey`] values rather than runtime
/// allocation handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StableBslValue {
    /// Signed integer.
    Int(i64),
    /// Currency micro-units.
    CurrencyMicroUnits(i128),
    /// Canonical finite binary64 bits.
    RealBits(u64),
    /// Canonical positive ratio bits and its optional declared bounds.
    RatioBits {
        /// Ratio value bits.
        value: u64,
        /// Optional exclusive floor bits.
        floor: Option<u64>,
        /// Optional inclusive cap bits.
        cap: Option<u64>,
    },
    /// Boolean.
    Bool(bool),
    /// Closed enum identity.
    Enum {
        /// Enum type name.
        enum_type: String,
        /// Enum member name.
        member: String,
    },
    /// Stable node identity.
    Node(StableElementKey),
    /// Stable hyperedge identity.
    Hyperedge(StableElementKey),
    /// Stable dyadic-edge identity.
    Edge(StableElementKey),
}

/// Project one runtime BSL value through the sealed stable-element resolver.
///
/// # Errors
/// Returns the same numeric or stable-reference refusal used by
/// [`encode_runtime_value`].
pub fn project_stable_value(
    value: &Value,
    resolver: &StableElementResolver,
) -> Result<StableBslValue, IdentityCodecError> {
    Ok(match value {
        Value::Mass(_) => return Err(IdentityCodecError::InvalidConstantKind),
        Value::Int(value) => StableBslValue::Int(*value),
        Value::Currency(value) => StableBslValue::CurrencyMicroUnits(value.micro_units()),
        Value::Real(value) => StableBslValue::RealBits(canonical_f64_bits(*value)?),
        Value::Ratio { value, floor, cap } => StableBslValue::RatioBits {
            value: canonical_f64_bits(value.get())?,
            floor: floor
                .map(|bound| canonical_f64_bits(bound.get()))
                .transpose()?,
            cap: cap
                .map(|bound| canonical_f64_bits(bound.get()))
                .transpose()?,
        },
        Value::Bool(value) => StableBslValue::Bool(*value),
        Value::Enum { enum_type, member } => {
            validate_enum_type("ValueV1 enum type", enum_type)?;
            validate_enum_member("ValueV1 enum member", member)?;
            StableBslValue::Enum {
                enum_type: copy_identity_string("stable enum type", enum_type)?,
                member: copy_identity_string("stable enum member", member)?,
            }
        }
        Value::NodeRef(node) => StableBslValue::Node(resolver.node_key(*node)?.try_owned()?),
        Value::HyperedgeRef(hyperedge) => {
            StableBslValue::Hyperedge(resolver.hyperedge_key(*hyperedge)?.try_owned()?)
        }
        Value::EdgeRef(edge) => {
            StableBslValue::Edge(resolver.edge_key(&edge.edge_type, edge.source, edge.target)?)
        }
    })
}

/// Reconstruct one declared BSL field from the graph's typed storage lanes.
///
/// This is the sole read-side inverse for material projections from stable
/// graph rows. Binary64 and Currency remain disjoint lanes: the declaration
/// selects exactly one, and a missing, duplicated, or mismatched lane refuses.
/// Stored `Int` values are accepted only inside the exact binary64 integer
/// interval `[-2^53, +2^53]`; a larger integral-looking `f64` may already be
/// a rounded runtime integer and therefore cannot be reconstructed honestly.
///
/// # Errors
/// Returns a lane, numeric-domain, enum-registry, or checked-allocation
/// refusal without producing a partial stable value.
pub fn project_stored_field_value(
    declaration: &FieldDecl,
    binary64_bits: Option<u64>,
    currency_micro_units: Option<i128>,
    enums: &EnumRegistry,
) -> Result<StableBslValue, IdentityCodecError> {
    match (&declaration.ty, binary64_bits, currency_micro_units) {
        (BslType::Mass, _, _) => Err(IdentityCodecError::UnsupportedStoredFieldType),
        (BslType::Currency, None, Some(value)) => Ok(StableBslValue::CurrencyMicroUnits(value)),
        (BslType::Probability | BslType::Intensity | BslType::Coefficient, Some(bits), None) => {
            let value = f64::from_bits(canonical_f64_bits(f64::from_bits(bits))?);
            if !(0.0..=1.0).contains(&value) {
                return Err(IdentityCodecError::StoredUnitInterval { bits });
            }
            Ok(StableBslValue::RealBits(value.to_bits()))
        }
        (BslType::Real, Some(bits), None) => Ok(StableBslValue::RealBits(canonical_f64_bits(
            f64::from_bits(bits),
        )?)),
        (BslType::Int, Some(bits), None) => {
            let value = f64::from_bits(bits);
            if !value.is_finite()
                || value.fract() != 0.0
                || value.abs() > MAX_EXACT_BINARY64_INTEGER
            {
                return Err(IdentityCodecError::NonCanonicalStoredInt { bits });
            }
            #[allow(
                clippy::cast_possible_truncation,
                reason = "the bounded fixture index is range-checked before narrowing"
            )]
            let value = value as i64;
            Ok(StableBslValue::Int(value))
        }
        (BslType::Enum(enum_type), Some(bits), None) => {
            let value = f64::from_bits(bits);
            if !value.is_finite()
                || value.fract() != 0.0
                || value < 0.0
                || value > f64::from(u32::MAX)
            {
                return Err(IdentityCodecError::InvalidStoredEnumOrdinal { bits });
            }
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the bounded fixture index is range-checked before narrowing; the value is non-negative before the unsigned cast"
            )]
            let ordinal = value as u32;
            let declaration = enums
                .declaration(*enum_type)
                .ok_or(IdentityCodecError::UnknownEnumType { id: *enum_type })?;
            let ordinal_index = usize::try_from(ordinal)
                .map_err(|_| IdentityCodecError::InvalidStoredEnumOrdinal { bits })?;
            let member = declaration
                .members
                .get(ordinal_index)
                .ok_or(IdentityCodecError::InvalidStoredEnumOrdinal { bits })?;
            Ok(StableBslValue::Enum {
                enum_type: copy_identity_string("stable enum type", &declaration.name)?,
                member: copy_identity_string("stable enum member", member)?,
            })
        }
        (BslType::Bool | BslType::NodeSet(_) | BslType::EdgeSet(_), Some(_), None) => {
            Err(IdentityCodecError::UnsupportedStoredFieldType)
        }
        (
            BslType::Currency
            | BslType::Probability
            | BslType::Intensity
            | BslType::Coefficient
            | BslType::Real
            | BslType::Int
            | BslType::Enum(_)
            | BslType::Bool
            | BslType::NodeSet(_)
            | BslType::EdgeSet(_),
            _,
            _,
        ) => Err(IdentityCodecError::StoredLaneMismatch),
    }
}

/// Copy one already-stable BSL value through checked owned allocations.
///
/// This is the sole deep-copy boundary for detached persistence-facing BSL
/// values. It preserves the governed scalar semantics and recursively copies
/// graph identities through [`StableElementKey::try_owned`].
///
/// # Errors
/// Returns the same numeric, enum, stable-key, or allocation refusal used by
/// the canonical stable-value encoder before exposing a partial value.
pub fn try_owned_stable_bsl_value(
    value: &StableBslValue,
) -> Result<StableBslValue, IdentityCodecError> {
    Ok(match value {
        StableBslValue::Int(value) => StableBslValue::Int(*value),
        StableBslValue::CurrencyMicroUnits(value) => StableBslValue::CurrencyMicroUnits(*value),
        StableBslValue::RealBits(value) => {
            StableBslValue::RealBits(canonical_f64_bits(f64::from_bits(*value))?)
        }
        StableBslValue::RatioBits { value, floor, cap } => {
            validate_stable_ratio(*value, *floor, *cap)?;
            StableBslValue::RatioBits {
                value: *value,
                floor: *floor,
                cap: *cap,
            }
        }
        StableBslValue::Bool(value) => StableBslValue::Bool(*value),
        StableBslValue::Enum { enum_type, member } => {
            validate_enum_type("StableBslValueV1 enum type", enum_type)?;
            validate_enum_member("StableBslValueV1 enum member", member)?;
            StableBslValue::Enum {
                enum_type: copy_identity_string("stable enum type", enum_type)?,
                member: copy_identity_string("stable enum member", member)?,
            }
        }
        StableBslValue::Node(key @ StableElementKey::Node { .. }) => {
            StableBslValue::Node(key.try_owned()?)
        }
        StableBslValue::Hyperedge(key @ StableElementKey::Hyperedge { .. }) => {
            StableBslValue::Hyperedge(key.try_owned()?)
        }
        StableBslValue::Edge(key @ StableElementKey::Edge { .. }) => {
            StableBslValue::Edge(key.try_owned()?)
        }
        StableBslValue::Node(_) | StableBslValue::Hyperedge(_) | StableBslValue::Edge(_) => {
            return Err(IdentityCodecError::StableKeyKindMismatch)
        }
    })
}

fn copy_identity_string(field: &'static str, source: &str) -> Result<String, IdentityCodecError> {
    let mut output = String::new();
    output
        .try_reserve_exact(source.len())
        .map_err(|_: TryReserveError| IdentityCodecError::Allocation {
            field,
            requested: source.len(),
        })?;
    output.push_str(source);
    Ok(output)
}

impl From<StableIdentityError> for IdentityCodecError {
    fn from(value: StableIdentityError) -> Self {
        Self::StableIdentity(value)
    }
}

/// A bounded, allocation-aware identity byte writer.
pub(crate) struct IdentityWriter {
    field: &'static str,
    bytes: Vec<u8>,
}

impl IdentityWriter {
    pub(crate) const fn new(field: &'static str) -> Self {
        Self {
            field,
            bytes: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, value: u8) -> Result<(), IdentityCodecError> {
        self.extend(&[value])
    }

    pub(crate) fn extend(&mut self, value: &[u8]) -> Result<(), IdentityCodecError> {
        let requested = checked_add(self.field, self.bytes.len(), value.len())?;
        if requested > MAX_IDENTITY_SECTION_BYTES {
            return Err(IdentityCodecError::ByteLimit {
                field: self.field,
                actual: requested,
                maximum: MAX_IDENTITY_SECTION_BYTES,
            });
        }
        self.bytes
            .try_reserve_exact(value.len())
            .map_err(|_: TryReserveError| IdentityCodecError::Allocation {
                field: self.field,
                requested,
            })?;
        self.bytes.extend_from_slice(value);
        Ok(())
    }

    pub(crate) fn str32(
        &mut self,
        field: &'static str,
        value: &str,
    ) -> Result<(), IdentityCodecError> {
        self.extend(&checked_u32(field, value.len())?.to_be_bytes())?;
        self.extend(value.as_bytes())
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Encode one exact `ValueV1` into `output`.
///
/// # Errors
/// Returns a semantic, stable-reference, numeric, arithmetic, byte-limit,
/// conversion, or allocation error without modifying `output`.
pub fn encode_runtime_value(
    value: &Value,
    resolver: &StableElementResolver,
    output: &mut Vec<u8>,
) -> Result<(), IdentityCodecError> {
    let mut writer = IdentityWriter::new("ValueV1");
    encode_value(value, resolver, &mut writer)?;
    append_checked(output, "ValueV1 output", &writer.finish())
}

/// Encode one persistence-safe BSL value without reintroducing runtime handles.
///
/// # Errors
/// Returns a semantic, stable-key-kind, numeric, arithmetic, byte-limit, or
/// allocation error without modifying `output`.
pub fn encode_stable_bsl_value(
    value: &StableBslValue,
    output: &mut Vec<u8>,
) -> Result<(), IdentityCodecError> {
    let mut writer = IdentityWriter::new("StableBslValueV1");
    match value {
        StableBslValue::Int(value) => encode_int(*value, &mut writer)?,
        StableBslValue::CurrencyMicroUnits(value) => encode_currency(*value, &mut writer)?,
        StableBslValue::RealBits(value) => encode_real(f64::from_bits(*value), &mut writer)?,
        StableBslValue::RatioBits { value, floor, cap } => {
            let (value, floor, cap) = validate_stable_ratio(*value, *floor, *cap)?;
            writer.push(0x04)?;
            writer.extend(&value.get().to_bits().to_be_bytes())?;
            encode_ratio_option(floor, &mut writer)?;
            encode_ratio_option(cap, &mut writer)?;
        }
        StableBslValue::Bool(value) => {
            writer.push(0x05)?;
            writer.push(u8::from(*value))?;
        }
        StableBslValue::Enum { enum_type, member } => {
            validate_enum_type("ValueV1 enum type", enum_type)?;
            validate_enum_member("ValueV1 enum member", member)?;
            writer.push(0x06)?;
            writer.str32("ValueV1 enum type", enum_type)?;
            writer.str32("ValueV1 enum member", member)?;
        }
        StableBslValue::Node(key @ StableElementKey::Node { .. }) => {
            append_stable_key(0x07, key, &mut writer)?;
        }
        StableBslValue::Hyperedge(key @ StableElementKey::Hyperedge { .. }) => {
            append_stable_key(0x08, key, &mut writer)?;
        }
        StableBslValue::Edge(key @ StableElementKey::Edge { .. }) => {
            append_stable_key(0x09, key, &mut writer)?;
        }
        StableBslValue::Node(_) | StableBslValue::Hyperedge(_) | StableBslValue::Edge(_) => {
            return Err(IdentityCodecError::StableKeyKindMismatch)
        }
    }
    append_checked(output, "StableBslValueV1 output", &writer.finish())
}

/// Decode one exact canonical `StableBslValueV1` frame.
///
/// This is the read-side inverse of [`encode_stable_bsl_value`]. A frame must
/// consume all its bytes, use a closed discriminant, and carry values the
/// encoder could have produced; a non-canonical scalar or trailing byte refuses
/// rather than being normalized.
///
/// # Errors
/// Returns a framing, discriminant, numeric-domain, enum, stable-value, or
/// checked-allocation refusal without producing a partial value.
pub fn decode_stable_bsl_value(bytes: &[u8]) -> Result<StableBslValue, IdentityCodecError> {
    let mut cursor = IdentityCursor { bytes, position: 0 };
    let tag = cursor.byte()?;
    let value = match tag {
        0x01 => StableBslValue::Int(cursor.i64()?),
        0x02 => StableBslValue::CurrencyMicroUnits(cursor.i128()?),
        0x03 => StableBslValue::RealBits(canonical_decoded_bits(cursor.u64()?)?),
        0x04 => {
            let value = cursor.u64()?;
            let floor = cursor.ratio_option()?;
            let cap = cursor.ratio_option()?;
            validate_stable_ratio(value, floor, cap)?;
            StableBslValue::RatioBits { value, floor, cap }
        }
        0x05 => StableBslValue::Bool(cursor.boolean()?),
        0x06 => {
            let enum_type = cursor.string("ValueV1 enum type")?;
            validate_enum_type("ValueV1 enum type", &enum_type)?;
            let member = cursor.string("ValueV1 enum member")?;
            validate_enum_member("ValueV1 enum member", &member)?;
            StableBslValue::Enum { enum_type, member }
        }
        0x07..=0x09 => {
            let key = StableElementKey::from_canonical_bytes(cursor.rest())?;
            match (tag, &key) {
                (0x07, StableElementKey::Node { .. }) => StableBslValue::Node(key),
                (0x08, StableElementKey::Hyperedge { .. }) => StableBslValue::Hyperedge(key),
                (0x09, StableElementKey::Edge { .. }) => StableBslValue::Edge(key),
                _ => return Err(IdentityCodecError::StableKeyKindMismatch),
            }
        }
        other => return Err(IdentityCodecError::InvalidValueTag { tag: other }),
    };
    cursor.done()?;
    Ok(value)
}

fn canonical_decoded_bits(bits: u64) -> Result<u64, IdentityCodecError> {
    let canonical = canonical_f64_bits(f64::from_bits(bits))?;
    if canonical == bits {
        Ok(canonical)
    } else {
        Err(IdentityCodecError::NonCanonicalValue {
            field: "stable value",
        })
    }
}

struct IdentityCursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl IdentityCursor<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], IdentityCodecError> {
        let end = self
            .position
            .checked_add(count)
            .ok_or(IdentityCodecError::CapacityOverflow {
                field: "stable value offset",
            })?;
        let slice =
            self.bytes
                .get(self.position..end)
                .ok_or(IdentityCodecError::TruncatedValue {
                    field: "stable value",
                })?;
        self.position = end;
        Ok(slice)
    }

    fn byte(&mut self) -> Result<u8, IdentityCodecError> {
        let mut value = [0_u8; 1];
        value.copy_from_slice(self.take(1)?);
        Ok(value[0])
    }

    fn u64(&mut self) -> Result<u64, IdentityCodecError> {
        let mut value = [0_u8; 8];
        value.copy_from_slice(self.take(8)?);
        Ok(u64::from_be_bytes(value))
    }

    fn i64(&mut self) -> Result<i64, IdentityCodecError> {
        let mut value = [0_u8; 8];
        value.copy_from_slice(self.take(8)?);
        Ok(i64::from_be_bytes(value))
    }

    fn i128(&mut self) -> Result<i128, IdentityCodecError> {
        let mut value = [0_u8; 16];
        value.copy_from_slice(self.take(16)?);
        Ok(i128::from_be_bytes(value))
    }

    fn boolean(&mut self) -> Result<bool, IdentityCodecError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(IdentityCodecError::InvalidBoolByte { value }),
        }
    }

    fn ratio_option(&mut self) -> Result<Option<u64>, IdentityCodecError> {
        match self.byte()? {
            0 => Ok(None),
            1 => Ok(Some(self.u64()?)),
            value => Err(IdentityCodecError::InvalidOptionByte { value }),
        }
    }

    fn string(&mut self, field: &'static str) -> Result<String, IdentityCodecError> {
        let length = u32::from_be_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| IdentityCodecError::TruncatedValue { field })?,
        );
        let width = usize::try_from(length).map_err(|_| IdentityCodecError::CapacityOverflow {
            field: "stable value string",
        })?;
        let text = std::str::from_utf8(self.take(width)?)
            .map_err(|_| IdentityCodecError::NonUtf8String { field })?;
        copy_identity_string(field, text)
    }

    fn rest(&mut self) -> &[u8] {
        let rest = match self.bytes.get(self.position..) {
            Some(rest) => rest,
            None => &[],
        };
        self.position = self.bytes.len();
        rest
    }

    fn done(&self) -> Result<(), IdentityCodecError> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(IdentityCodecError::TrailingValueBytes {
                index: self.position,
            })
        }
    }
}

fn encode_value(
    value: &Value,
    resolver: &StableElementResolver,
    output: &mut IdentityWriter,
) -> Result<(), IdentityCodecError> {
    match value {
        Value::Mass(_) => Err(IdentityCodecError::InvalidConstantKind),
        Value::Int(value) => encode_int(*value, output),
        Value::Currency(value) => encode_currency(value.micro_units(), output),
        Value::Real(value) => encode_real(*value, output),
        Value::Ratio { value, floor, cap } => {
            output.push(0x04)?;
            output.extend(&canonical_f64_bits(value.get())?.to_be_bytes())?;
            encode_ratio_option(*floor, output)?;
            encode_ratio_option(*cap, output)
        }
        Value::Bool(value) => {
            output.push(0x05)?;
            output.push(u8::from(*value))
        }
        Value::Enum { enum_type, member } => {
            validate_enum_type("ValueV1 enum type", enum_type)?;
            validate_enum_member("ValueV1 enum member", member)?;
            output.push(0x06)?;
            output.str32("ValueV1 enum type", enum_type)?;
            output.str32("ValueV1 enum member", member)
        }
        Value::NodeRef(node) => {
            let key = resolver.node_key(*node)?;
            append_stable_key(0x07, key, output)
        }
        Value::HyperedgeRef(hyperedge) => {
            let key = resolver.hyperedge_key(*hyperedge)?;
            append_stable_key(0x08, key, output)
        }
        Value::EdgeRef(edge) => {
            let key = resolver.edge_key(&edge.edge_type, edge.source, edge.target)?;
            append_stable_key(0x09, &key, output)
        }
    }
}

fn encode_int(value: i64, output: &mut IdentityWriter) -> Result<(), IdentityCodecError> {
    output.push(0x01)?;
    output.extend(&value.to_be_bytes())
}

fn encode_currency(value: i128, output: &mut IdentityWriter) -> Result<(), IdentityCodecError> {
    output.push(0x02)?;
    output.extend(&value.to_be_bytes())
}

fn encode_real(value: f64, output: &mut IdentityWriter) -> Result<(), IdentityCodecError> {
    output.push(0x03)?;
    output.extend(&canonical_f64_bits(value)?.to_be_bytes())
}

fn encode_ratio_option(
    value: Option<Ratio>,
    output: &mut IdentityWriter,
) -> Result<(), IdentityCodecError> {
    match value {
        None => output.push(0),
        Some(value) => {
            output.push(1)?;
            output.extend(&canonical_f64_bits(value.get())?.to_be_bytes())
        }
    }
}

fn validate_stable_ratio(
    value: u64,
    floor: Option<u64>,
    cap: Option<u64>,
) -> Result<(Ratio, Option<Ratio>, Option<Ratio>), IdentityCodecError> {
    let value = stable_ratio_component(value)?;
    let floor = floor.map(stable_ratio_component).transpose()?;
    let cap = cap.map(stable_ratio_component).transpose()?;
    if floor.is_some_and(|floor| value <= floor)
        || cap.is_some_and(|cap| value > cap)
        || floor.zip(cap).is_some_and(|(floor, cap)| floor >= cap)
    {
        return Err(IdentityCodecError::InvalidRatioBounds);
    }
    Ok((value, floor, cap))
}

fn stable_ratio_component(value: u64) -> Result<Ratio, IdentityCodecError> {
    let raw = f64::from_bits(value);
    canonical_f64_bits(raw)?;
    if raw <= 0.0 {
        return Err(IdentityCodecError::NonPositiveRatio);
    }
    let ratio = Ratio::new(raw).map_err(|_| IdentityCodecError::NonCanonicalRatio)?;
    if ratio.get().to_bits() != value {
        return Err(IdentityCodecError::NonCanonicalRatio);
    }
    Ok(ratio)
}

fn append_stable_key(
    tag: u8,
    key: &StableElementKey,
    output: &mut IdentityWriter,
) -> Result<(), IdentityCodecError> {
    output.push(tag)?;
    output.extend(&key.canonical_bytes()?)
}

/// Encode one constant, restricted to the six live scalar forms.
///
/// # Errors
/// Returns [`IdentityCodecError::InvalidConstantKind`] for enum or graph
/// references, or the applicable scalar codec failure.
pub fn encode_const_value(value: &Value, output: &mut Vec<u8>) -> Result<(), IdentityCodecError> {
    let mut writer = IdentityWriter::new("ConstValueV1");
    match value {
        Value::Mass(value) => {
            writer.push(0x0a)?;
            writer.extend(&value.nanounits().to_be_bytes())?;
        }
        Value::Int(value) => encode_int(*value, &mut writer)?,
        Value::Currency(value) => encode_currency(value.micro_units(), &mut writer)?,
        Value::Real(value) => encode_real(*value, &mut writer)?,
        Value::Ratio { value, floor, cap } => {
            writer.push(0x04)?;
            writer.extend(&canonical_f64_bits(value.get())?.to_be_bytes())?;
            encode_ratio_option(*floor, &mut writer)?;
            encode_ratio_option(*cap, &mut writer)?;
        }
        Value::Bool(value) => {
            writer.push(0x05)?;
            writer.push(u8::from(*value))?;
        }
        Value::Enum { .. } | Value::NodeRef(_) | Value::HyperedgeRef(_) | Value::EdgeRef(_) => {
            return Err(IdentityCodecError::InvalidConstantKind)
        }
    }
    append_checked(output, "ConstValueV1 output", &writer.finish())
}

/// Encode one governed `BslTypeV1`.
///
/// # Errors
/// Returns an unknown-enum, semantic-string, conversion, byte, or allocation error.
pub fn encode_bsl_type(
    value: &BslType,
    enums: &EnumRegistry,
    output: &mut Vec<u8>,
) -> Result<(), IdentityCodecError> {
    let mut writer = IdentityWriter::new("BslTypeV1");
    match value {
        BslType::Mass => return Err(IdentityCodecError::UnsupportedStoredFieldType),
        BslType::Probability => writer.push(0x01)?,
        BslType::Intensity => writer.push(0x02)?,
        BslType::Coefficient => writer.push(0x03)?,
        BslType::Currency => writer.push(0x04)?,
        BslType::Real => writer.push(0x05)?,
        BslType::Int => writer.push(0x06)?,
        BslType::Bool => writer.push(0x07)?,
        BslType::Enum(id) => {
            let declaration = enums
                .declaration(*id)
                .ok_or(IdentityCodecError::UnknownEnumType { id: *id })?;
            validate_enum_type("BslTypeV1 enum type", &declaration.name)?;
            writer.push(0x08)?;
            writer.str32("BslTypeV1 enum type", &declaration.name)?;
        }
        BslType::NodeSet(member) => {
            validate_enum_member("BslTypeV1 NodeType member", member)?;
            writer.push(0x09)?;
            writer.str32("BslTypeV1 NodeType member", member)?;
        }
        BslType::EdgeSet(member) => {
            validate_enum_member("BslTypeV1 EdgeType member", member)?;
            writer.push(0x0a)?;
            writer.str32("BslTypeV1 EdgeType member", member)?;
        }
    }
    append_checked(output, "BslTypeV1 output", &writer.finish())
}

/// Return the governed `FieldKindV1` tag.
#[must_use]
pub const fn encode_field_kind(value: FieldKind) -> u8 {
    match value {
        FieldKind::Intensive => 0x01,
        FieldKind::Extensive => 0x02,
        FieldKind::NotApplicable => 0x03,
    }
}

/// Return the governed `RuleRoleV1` tag.
#[must_use]
pub const fn encode_rule_role(value: RuleRole) -> u8 {
    match value {
        RuleRole::Mechanic => 0x01,
        RuleRole::Recognizer => 0x02,
        RuleRole::ExternalEvent => 0x03,
        RuleRole::Intent => 0x04,
    }
}

/// Return the governed `EvidenceClassV1` tag.
#[must_use]
pub const fn encode_evidence_class(value: EvidenceClass) -> u8 {
    match value {
        EvidenceClass::Observed => 0x01,
        EvidenceClass::Derived => 0x02,
        EvidenceClass::Calibrated => 0x03,
        EvidenceClass::Designed => 0x04,
    }
}

/// Return the governed `ShapeVerbV1` tag.
#[must_use]
pub const fn encode_shape_verb(value: ShapeVerb) -> u8 {
    match value {
        ShapeVerb::AddNode => 0x01,
        ShapeVerb::RemoveNode => 0x02,
        ShapeVerb::AddEdge => 0x03,
        ShapeVerb::RemoveEdge => 0x04,
        ShapeVerb::AddHyperedge => 0x05,
        ShapeVerb::RemoveHyperedge => 0x06,
    }
}

/// Return the governed `EnumKindV1` tag.
#[must_use]
pub const fn encode_enum_kind(value: EnumKind) -> u8 {
    match value {
        EnumKind::NodeType => 0x01,
        EnumKind::EdgeType => 0x02,
        EnumKind::HyperedgeType => 0x03,
        EnumKind::EventType => 0x04,
    }
}

/// Encode one governed `EffectSignatureV1`.
///
/// # Errors
/// Returns a semantic-string, conversion, byte, or allocation error.
pub fn encode_effect_signature(
    value: &EffectSignature,
    output: &mut Vec<u8>,
) -> Result<(), IdentityCodecError> {
    let mut writer = IdentityWriter::new("EffectSignatureV1");
    match value {
        EffectSignature::MaterialCycle => writer.push(0x06)?,
        EffectSignature::OrganizerProducts => writer.push(0x07)?,
        EffectSignature::OrganizerPractice => writer.push(0x08)?,
        EffectSignature::CityPdObserve => writer.push(0x09)?,
        EffectSignature::CountyReview => writer.push(0x0a)?,
        EffectSignature::NodeField(qname) => encode_effect_field(0x01, qname, &mut writer)?,
        EffectSignature::EdgeField(qname) => encode_effect_field(0x02, qname, &mut writer)?,
        EffectSignature::HyperedgeField(qname) => encode_effect_field(0x03, qname, &mut writer)?,
        EffectSignature::MembershipField(qname) => encode_effect_field(0x0b, qname, &mut writer)?,
        EffectSignature::Event(event) => {
            let canonical = canonical_event_name(event)?;
            writer.push(0x04)?;
            writer.str32("effect event", &canonical)?;
        }
        EffectSignature::Shape(verb) => {
            writer.push(0x05)?;
            writer.push(encode_shape_verb(*verb))?;
        }
    }
    append_checked(output, "EffectSignatureV1 output", &writer.finish())
}

fn encode_effect_field(
    tag: u8,
    qname: &str,
    output: &mut IdentityWriter,
) -> Result<(), IdentityCodecError> {
    validate_qname("effect field", qname)?;
    output.push(tag)?;
    output.str32("effect field", qname)
}

/// Canonicalize a bare or full event name through the shared causal codec.
///
/// # Errors
/// Returns a semantic-string error for malformed event identities.
pub fn canonical_event_name(value: &str) -> Result<String, IdentityCodecError> {
    let canonical = crate::causal_contract::canonical_event_type(value).map_err(|_| {
        IdentityCodecError::InvalidString {
            field: "event name",
            index: value.len(),
        }
    })?;
    let member = canonical
        .strip_prefix("EventType/")
        .ok_or(IdentityCodecError::InvalidString {
            field: "event name",
            index: 0,
        })?;
    validate_enum_member("event member", member)?;
    Ok(canonical)
}

/// Decode an exact option-presence byte.
///
/// # Errors
/// Returns [`IdentityCodecError::InvalidOptionByte`] unless `value` is 0 or 1.
pub const fn decode_option_presence(value: u8) -> Result<bool, IdentityCodecError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(IdentityCodecError::InvalidOptionByte { value }),
    }
}

pub(crate) fn validate_symbol(field: &'static str, value: &str) -> Result<(), IdentityCodecError> {
    validate_segment(field, value, false)
}

pub(crate) fn validate_governance_text(
    field: &'static str,
    value: &str,
) -> Result<(), IdentityCodecError> {
    if value.len() <= MAX_GOVERNANCE_UTF8_BYTES {
        Ok(())
    } else {
        Err(IdentityCodecError::InvalidString {
            field,
            index: value.len(),
        })
    }
}

pub(crate) fn validate_qname(field: &'static str, value: &str) -> Result<(), IdentityCodecError> {
    if value.is_empty() || value.len() > 128 {
        return Err(IdentityCodecError::InvalidString {
            field,
            index: value.len(),
        });
    }
    let mut count = 0usize;
    for segment in value.split('/').take(5) {
        if count == 4 {
            return Err(IdentityCodecError::InvalidString {
                field,
                index: value.len(),
            });
        }
        validate_segment(field, segment, false)?;
        count = count.saturating_add(1);
    }
    Ok(())
}

pub(crate) fn validate_enum_type(
    field: &'static str,
    value: &str,
) -> Result<(), IdentityCodecError> {
    validate_segment(field, value, true)
}

pub(crate) fn validate_enum_member(
    field: &'static str,
    value: &str,
) -> Result<(), IdentityCodecError> {
    if value.is_empty() || value.len() > 64 {
        return Err(IdentityCodecError::InvalidString {
            field,
            index: value.len(),
        });
    }
    for (index, byte) in value.bytes().enumerate().take(64) {
        let valid = if index == 0 {
            byte.is_ascii_uppercase()
        } else {
            byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'
        };
        if !valid {
            return Err(IdentityCodecError::InvalidString { field, index });
        }
    }
    Ok(())
}

fn validate_segment(
    field: &'static str,
    value: &str,
    enum_type: bool,
) -> Result<(), IdentityCodecError> {
    if value.is_empty() || value.len() > 64 {
        return Err(IdentityCodecError::InvalidString {
            field,
            index: value.len(),
        });
    }
    for (index, byte) in value.bytes().enumerate().take(64) {
        let valid = if enum_type {
            if index == 0 {
                byte.is_ascii_uppercase()
            } else {
                byte.is_ascii_alphanumeric()
            }
        } else if index == 0 {
            byte.is_ascii_lowercase()
        } else {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
        };
        if !valid {
            return Err(IdentityCodecError::InvalidString { field, index });
        }
    }
    Ok(())
}

/// Return canonical finite binary64 bits, normalizing negative zero.
///
/// # Errors
/// Returns [`IdentityCodecError::NonFiniteValue`] for NaN or either infinity.
pub fn canonical_f64_bits(value: f64) -> Result<u64, IdentityCodecError> {
    if !value.is_finite() {
        return Err(IdentityCodecError::NonFiniteValue);
    }
    Ok(if value == 0.0 { 0 } else { value.to_bits() })
}

pub(crate) fn checked_u32(field: &'static str, value: usize) -> Result<u32, IdentityCodecError> {
    u32::try_from(value).map_err(|_| IdentityCodecError::IntegerConversion { field, value })
}

pub(crate) fn checked_add(
    field: &'static str,
    left: usize,
    right: usize,
) -> Result<usize, IdentityCodecError> {
    left.checked_add(right)
        .ok_or(IdentityCodecError::CapacityOverflow { field })
}

fn append_checked(
    output: &mut Vec<u8>,
    field: &'static str,
    value: &[u8],
) -> Result<(), IdentityCodecError> {
    let requested = checked_add(field, output.len(), value.len())?;
    if requested > MAX_IDENTITY_SECTION_BYTES {
        return Err(IdentityCodecError::ByteLimit {
            field,
            actual: requested,
            maximum: MAX_IDENTITY_SECTION_BYTES,
        });
    }
    output
        .try_reserve_exact(value.len())
        .map_err(|_: TryReserveError| IdentityCodecError::Allocation { field, requested })?;
    output.extend_from_slice(value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use babylon_graph::memory::MemoryGraph;
    use babylon_graph::stable_element::StableElementResolver;

    use babylon_graph::stable_element::StableElementKey;

    use super::{
        project_stable_value, project_stored_field_value, IdentityCodecError, StableBslValue,
    };
    use crate::evaluator::Value;
    use crate::types::{BslType, EnumRegistry, EnumTypeId, FieldDecl, FieldKind};

    /// A write to a membership's field is its own motion: tag `0x0b`, the next one unused
    /// (`0x05` is `Shape`, `0x06` to `0x0a` are taken), then the field's qname as the other
    /// three field signatures carry theirs. No content uses it, so no content digest moves.
    #[test]
    fn update_membership_signature_encodes_tag_0x0b() {
        let mut bytes = Vec::new();
        super::encode_effect_signature(
            &crate::causal_contract::EffectSignature::MembershipField("nation/share".to_owned()),
            &mut bytes,
        )
        .expect("a membership field signature encodes");
        let mut expected = vec![0x0b];
        expected.extend_from_slice(&12_u32.to_be_bytes());
        expected.extend_from_slice(b"nation/share");
        assert_eq!(bytes, expected);
    }

    fn empty_resolver() -> StableElementResolver {
        StableElementResolver::seal(
            &MemoryGraph::new(),
            "test/identity-codec",
            &HashMap::new(),
            &HashMap::new(),
        )
        .expect("the empty graph has one sealed resolver")
    }

    #[test]
    fn stable_projection_refuses_invalid_enum_identity() {
        let resolver = empty_resolver();
        let invalid_type = Value::Enum {
            enum_type: "bad type".to_owned(),
            member: "VALID".to_owned(),
        };
        let invalid_member = Value::Enum {
            enum_type: "EventType".to_owned(),
            member: "not_valid".to_owned(),
        };

        assert_eq!(
            project_stable_value(&invalid_type, &resolver),
            Err(IdentityCodecError::InvalidString {
                field: "ValueV1 enum type",
                index: 0,
            })
        );
        assert_eq!(
            project_stable_value(&invalid_member, &resolver),
            Err(IdentityCodecError::InvalidString {
                field: "ValueV1 enum member",
                index: 0,
            })
        );
    }

    #[test]
    fn stable_encoder_closes_scalar_and_key_invariants_without_partial_output() {
        let mut real = Vec::new();
        super::encode_stable_bsl_value(&StableBslValue::RealBits((-0.0_f64).to_bits()), &mut real)
            .expect("negative zero canonicalizes");
        assert_eq!(real, [vec![0x03], 0_u64.to_be_bytes().to_vec()].concat());

        let valid_ratio = StableBslValue::RatioBits {
            value: 0.5_f64.to_bits(),
            floor: Some(0.25_f64.to_bits()),
            cap: Some(1.0_f64.to_bits()),
        };
        let mut ratio = Vec::new();
        super::encode_stable_bsl_value(&valid_ratio, &mut ratio).expect("positive ratios encode");
        assert_eq!(ratio[0], 0x04);

        for (invalid, expected) in [
            (
                StableBslValue::RatioBits {
                    value: 0.0_f64.to_bits(),
                    floor: None,
                    cap: None,
                },
                IdentityCodecError::NonPositiveRatio,
            ),
            (
                StableBslValue::RatioBits {
                    value: f64::NAN.to_bits(),
                    floor: None,
                    cap: None,
                },
                IdentityCodecError::NonFiniteValue,
            ),
            (
                StableBslValue::RatioBits {
                    value: 0.123_456_789_f64.to_bits(),
                    floor: None,
                    cap: None,
                },
                IdentityCodecError::NonCanonicalRatio,
            ),
            (
                StableBslValue::RatioBits {
                    value: 0.5_f64.to_bits(),
                    floor: Some(0.5_f64.to_bits()),
                    cap: Some(1.0_f64.to_bits()),
                },
                IdentityCodecError::InvalidRatioBounds,
            ),
            (
                StableBslValue::RatioBits {
                    value: 0.5_f64.to_bits(),
                    floor: Some(0.25_f64.to_bits()),
                    cap: Some(0.25_f64.to_bits()),
                },
                IdentityCodecError::InvalidRatioBounds,
            ),
            (
                StableBslValue::RatioBits {
                    value: 1.0_f64.to_bits(),
                    floor: Some(0.25_f64.to_bits()),
                    cap: Some(0.5_f64.to_bits()),
                },
                IdentityCodecError::InvalidRatioBounds,
            ),
            (
                StableBslValue::Node(StableElementKey::Hyperedge {
                    scenario: "test/identity-codec".to_owned(),
                    local_name: "group".to_owned(),
                }),
                IdentityCodecError::StableKeyKindMismatch,
            ),
        ] {
            let mut output = vec![0xaa];
            assert_eq!(
                super::encode_stable_bsl_value(&invalid, &mut output),
                Err(expected)
            );
            assert_eq!(output, vec![0xaa]);
        }

        let invalid_enum = StableBslValue::Enum {
            enum_type: "bad type".to_owned(),
            member: "VALID".to_owned(),
        };
        let mut output = vec![0xbb];
        assert_eq!(
            super::encode_stable_bsl_value(&invalid_enum, &mut output),
            Err(IdentityCodecError::InvalidString {
                field: "ValueV1 enum type",
                index: 0,
            })
        );
        assert_eq!(output, vec![0xbb]);
    }

    fn field(ty: BslType) -> FieldDecl {
        FieldDecl {
            ty,
            kind: FieldKind::Extensive,
        }
    }

    #[test]
    fn stored_field_projection_closes_numeric_lane_and_enum_semantics() {
        let enums = EnumRegistry::default();
        let int = field(BslType::Int);
        for (exact, expected) in [
            (-9_007_199_254_740_992.0_f64, -9_007_199_254_740_992_i64),
            (-1.0, -1),
            (0.0, 0),
            (1.0, 1),
            (9_007_199_254_740_992.0, 9_007_199_254_740_992),
        ] {
            assert_eq!(
                project_stored_field_value(&int, Some(exact.to_bits()), None, &enums),
                Ok(StableBslValue::Int(expected))
            );
        }
        for refused in [1.5_f64, 9_007_199_254_740_994.0, -9_007_199_254_740_994.0] {
            assert_eq!(
                project_stored_field_value(&int, Some(refused.to_bits()), None, &enums),
                Err(IdentityCodecError::NonCanonicalStoredInt {
                    bits: refused.to_bits()
                })
            );
        }
        assert_eq!(
            project_stored_field_value(&int, None, Some(1), &enums),
            Err(IdentityCodecError::StoredLaneMismatch)
        );

        let unit = field(BslType::Intensity);
        assert_eq!(
            project_stored_field_value(&unit, Some((-0.0_f64).to_bits()), None, &enums),
            Ok(StableBslValue::RealBits(0.0_f64.to_bits()))
        );
        assert_eq!(
            project_stored_field_value(&unit, Some(1.25_f64.to_bits()), None, &enums),
            Err(IdentityCodecError::StoredUnitInterval {
                bits: 1.25_f64.to_bits()
            })
        );

        let real = field(BslType::Real);
        assert_eq!(
            project_stored_field_value(&real, Some((-0.0_f64).to_bits()), None, &enums),
            Ok(StableBslValue::RealBits(0.0_f64.to_bits()))
        );
        let currency = field(BslType::Currency);
        assert_eq!(
            project_stored_field_value(&currency, None, Some(7), &enums),
            Ok(StableBslValue::CurrencyMicroUnits(7))
        );
        assert_eq!(
            project_stored_field_value(&currency, Some(7.0_f64.to_bits()), None, &enums),
            Err(IdentityCodecError::StoredLaneMismatch)
        );

        for unsupported in [
            BslType::Bool,
            BslType::NodeSet("TERRITORY"),
            BslType::EdgeSet("PRESENCE"),
        ] {
            assert_eq!(
                project_stored_field_value(
                    &field(unsupported),
                    Some(0.0_f64.to_bits()),
                    None,
                    &enums,
                ),
                Err(IdentityCodecError::UnsupportedStoredFieldType)
            );
        }
    }

    #[test]
    fn stored_enum_projection_refuses_foreign_or_invalid_ordinals() {
        let mut enums = EnumRegistry::default();
        let territory_type = enums
            .declare(
                "TerritoryType",
                &["CORE".to_owned(), "PERIPHERY".to_owned()],
            )
            .expect("the scenario declares the authored entity");
        let declared = field(BslType::Enum(territory_type));
        assert_eq!(
            project_stored_field_value(&declared, Some(1.0_f64.to_bits()), None, &enums,),
            Ok(StableBslValue::Enum {
                enum_type: "TerritoryType".to_owned(),
                member: "PERIPHERY".to_owned(),
            })
        );
        for invalid in [-1.0_f64, 0.5, 2.0] {
            assert_eq!(
                project_stored_field_value(&declared, Some(invalid.to_bits()), None, &enums,),
                Err(IdentityCodecError::InvalidStoredEnumOrdinal {
                    bits: invalid.to_bits()
                })
            );
        }
        assert_eq!(
            project_stored_field_value(
                &field(BslType::Enum(EnumTypeId(99))),
                Some(0.0_f64.to_bits()),
                None,
                &enums,
            ),
            Err(IdentityCodecError::UnknownEnumType { id: EnumTypeId(99) })
        );
    }

    fn node_key(local_name: &str) -> StableElementKey {
        StableElementKey::Node {
            scenario: "test/identity-codec".to_owned(),
            local_name: local_name.to_owned(),
        }
    }

    fn encode(value: &StableBslValue) -> Vec<u8> {
        let mut bytes = Vec::new();
        super::encode_stable_bsl_value(value, &mut bytes).expect("the authored value is canonical");
        bytes
    }

    #[test]
    fn stable_value_decoder_is_the_exact_inverse_of_the_encoder() {
        let values = [
            StableBslValue::Int(-9_223_372_036_854_775_808),
            StableBslValue::CurrencyMicroUnits(i128::MIN),
            StableBslValue::RealBits(1.5_f64.to_bits()),
            StableBslValue::RatioBits {
                value: 0.5_f64.to_bits(),
                floor: Some(0.25_f64.to_bits()),
                cap: Some(1.0_f64.to_bits()),
            },
            StableBslValue::RatioBits {
                value: 0.5_f64.to_bits(),
                floor: None,
                cap: None,
            },
            StableBslValue::Bool(true),
            StableBslValue::Bool(false),
            StableBslValue::Enum {
                enum_type: "OrgKind".to_owned(),
                member: "FIRM".to_owned(),
            },
            StableBslValue::Node(node_key("node-a")),
            StableBslValue::Hyperedge(StableElementKey::Hyperedge {
                scenario: "test/identity-codec".to_owned(),
                local_name: "hyperedge-a".to_owned(),
            }),
            StableBslValue::Edge(StableElementKey::Edge {
                scenario: "test/identity-codec".to_owned(),
                edge_type: "PRESENCE".to_owned(),
                source_local_name: "node-a".to_owned(),
                target_local_name: "node-b".to_owned(),
            }),
        ];
        for value in values {
            let bytes = encode(&value);
            let decoded = super::decode_stable_bsl_value(&bytes)
                .expect("every canonical stable value decodes");
            assert_eq!(decoded, value, "the decoder returns the encoded value");
            assert_eq!(
                encode(&decoded),
                bytes,
                "the decoded value re-encodes to the exact input bytes"
            );
        }
    }

    #[test]
    fn stable_value_decoder_refuses_noncanonical_frames() {
        assert_eq!(
            super::decode_stable_bsl_value(&[0x0a]),
            Err(IdentityCodecError::InvalidValueTag { tag: 0x0a })
        );
        assert_eq!(
            super::decode_stable_bsl_value(&[0x05, 0x02]),
            Err(IdentityCodecError::InvalidBoolByte { value: 2 })
        );
        let mut trailing = encode(&StableBslValue::Int(1));
        trailing.push(0);
        assert_eq!(
            super::decode_stable_bsl_value(&trailing),
            Err(IdentityCodecError::TrailingValueBytes { index: 9 })
        );
        let negative_zero = [0x03].into_iter().chain((-0.0_f64).to_bits().to_be_bytes());
        assert_eq!(
            super::decode_stable_bsl_value(&negative_zero.collect::<Vec<u8>>()),
            Err(IdentityCodecError::NonCanonicalValue {
                field: "stable value"
            })
        );
        let nonfinite = [0x03].into_iter().chain(f64::NAN.to_bits().to_be_bytes());
        assert_eq!(
            super::decode_stable_bsl_value(&nonfinite.collect::<Vec<u8>>()),
            Err(IdentityCodecError::NonFiniteValue)
        );
        assert_eq!(
            super::decode_stable_bsl_value(&[0x01, 0, 0]),
            Err(IdentityCodecError::TruncatedValue {
                field: "stable value"
            })
        );
    }
}
