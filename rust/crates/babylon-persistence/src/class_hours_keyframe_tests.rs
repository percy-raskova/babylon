//! The class layer's ledger keyframe (PER-412): composed from a register's ledger frame, read back to it,
//! and its refusals; the prune statement and the relation that holds it.
use super::{
    ClassHoursKeyframe, ClassHoursKeyframeRefusal, CLASS_HOURS_KEYFRAME_CODEC_ZSTD,
    PRUNE_CLASS_HOURS_KEYFRAMES,
};
use crate::state_storage;
use babylon_kernel::content_digest;

/// A register with the ledger has one keyframe: a zstd frame of the ledger's frame as the register ends with
/// it, under that frame's length and SHA-256, the ones the register's stored form names.
#[test]
fn a_keyframe_holds_the_ledger_frame_its_register_names() {
    let (_, opening, close) = crate::test_support::ledger_world();
    for register in [&opening, &close] {
        let frame = state_storage::class_hours_frame(register)
            .expect("the frame walks")
            .expect("the world keeps its ledger");
        assert!(register.canonical_bytes().ends_with(frame));
        let reference = register
            .class_hours_framed()
            .expect("the frame walks")
            .expect("the world has the ledger");
        let keyframe = ClassHoursKeyframe::compose(register)
            .expect("the frame compresses")
            .expect("a world with the ledger has a keyframe");
        assert_eq!(
            u64::try_from(keyframe.decoded_length).ok(),
            Some(reference.framed_length)
        );
        assert_eq!(keyframe.decoded_sha256, reference.sha256);
        assert_eq!(keyframe.decoded_sha256, content_digest::sha256_of(frame));
        assert!(keyframe.frame.len() < frame.len());
        let decoded = ClassHoursKeyframe::decode(
            CLASS_HOURS_KEYFRAME_CODEC_ZSTD,
            keyframe.decoded_length,
            &keyframe.decoded_sha256,
            &keyframe.frame,
        )
        .expect("the keyframe reads back");
        assert_eq!(decoded, frame);
    }
}

/// A register without the ledger has no keyframe, and a stored keyframe is refused for a foreign codec, a
/// length out of bounds, or a frame that is not the one its length and SHA-256 name.
#[test]
fn a_keyframe_is_refused_unless_it_decodes_to_the_frame_it_names() {
    let (catalog, opening, _) = crate::test_support::ledger_world();
    let plain = babylon_tick::material_world::MaterialWorldRegister::try_new(
        &catalog,
        0,
        opening.state().clone(),
    )
    .expect("the world without the ledger opens");
    assert_eq!(ClassHoursKeyframe::compose(&plain), Ok(None));
    let keyframe = ClassHoursKeyframe::compose(&opening)
        .expect("the frame compresses")
        .expect("a world with the ledger has a keyframe");
    let decode = |codec, length, digest: &[u8], frame: &[u8]| {
        ClassHoursKeyframe::decode(codec, length, digest, frame).map(|_| ())
    };
    let (length, digest, frame) = (
        keyframe.decoded_length,
        keyframe.decoded_sha256,
        keyframe.frame.as_slice(),
    );
    assert_eq!(decode(1, length, &digest, frame), Ok(()));
    assert_eq!(
        decode(2, length, &digest, frame),
        Err(ClassHoursKeyframeRefusal::Codec)
    );
    for out in [0, -1, 1_000_000_001] {
        assert_eq!(
            decode(1, out, &digest, frame),
            Err(ClassHoursKeyframeRefusal::Length)
        );
    }
    assert_eq!(
        decode(1, length - 1, &digest, frame),
        Err(ClassHoursKeyframeRefusal::Frame)
    );
    assert_eq!(
        decode(1, length, &[7; 32], frame),
        Err(ClassHoursKeyframeRefusal::Frame)
    );
    assert_eq!(
        decode(1, length, &digest[..31], frame),
        Err(ClassHoursKeyframeRefusal::Frame)
    );
    assert_eq!(
        decode(1, length, &digest, &frame[..frame.len() - 1]),
        Err(ClassHoursKeyframeRefusal::Frame)
    );
}

/// Committing period T keeps the ledger keyframes of T and T-1; the relation holds the frame out of line, and
/// refuses updates and deleting the committed tail's keyframe.
#[test]
fn committing_a_period_keeps_the_ledger_of_it_and_the_period_before() {
    assert_eq!(
        PRUNE_CLASS_HOURS_KEYFRAMES,
        "DELETE FROM babylon_state.class_hours_keyframe_v1 \
         WHERE campaign_id = $1::uuid AND resolve_tick < $2::bigint - 1"
    );
    let schema = include_str!("../migrations/current_schema.sql");
    assert!(schema.contains("CREATE TABLE babylon_state.class_hours_keyframe_v1 ("));
    assert!(schema.contains(
        "ALTER TABLE babylon_state.class_hours_keyframe_v1 ALTER COLUMN frame SET STORAGE EXTERNAL;"
    ));
    assert!(schema.contains("MESSAGE='class_hours_keyframe_tail_delete'"));
    assert!(schema.contains(
        "CREATE TRIGGER class_hours_keyframe_immutable_v1 BEFORE UPDATE ON babylon_state.class_hours_keyframe_v1"
    ));
}
