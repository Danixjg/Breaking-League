//! Recognising files WebView2 can't play, from their first and last bytes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use video::probe::{playability, sniff, Container, Playability, REMUX_HINT};

fn mp4_head(brand: &[u8; 4]) -> Vec<u8> {
    let mut b = vec![0, 0, 0, 0x20];
    b.extend_from_slice(b"ftyp");
    b.extend_from_slice(brand);
    b.extend_from_slice(&[0; 20]);
    b
}

fn ebml_head(doctype: &[u8]) -> Vec<u8> {
    let mut b = vec![
        0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 0x01, 0x42, 0x82, 0x88,
    ];
    b.extend_from_slice(doctype);
    b.extend_from_slice(&[0; 16]);
    b
}

#[test]
fn h264_mp4_plays() {
    let mut head = mp4_head(b"isom");
    head.extend_from_slice(b"....stsd....avc1....");
    let p = sniff(&head, &[]);
    assert_eq!(p.container, Container::Mp4);
    assert!(!p.hevc);
    assert_eq!(playability(&p, "mp4"), Playability::Supported);
}

#[test]
fn webm_plays() {
    let p = sniff(&ebml_head(b"webm"), &[]);
    assert_eq!(p.container, Container::WebM);
    assert_eq!(playability(&p, "webm"), Playability::Supported);
}

#[test]
fn mkv_needs_a_remux() {
    let p = sniff(&ebml_head(b"matroska"), &[]);
    assert_eq!(p.container, Container::Matroska);
    match playability(&p, "mkv") {
        Playability::NeedsRemux { message } => assert!(message.contains(REMUX_HINT)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn mkv_renamed_to_mp4_still_needs_a_remux() {
    // Content wins over the extension.
    let p = sniff(&ebml_head(b"matroska"), &[]);
    assert!(matches!(
        playability(&p, "mp4"),
        Playability::NeedsRemux { .. }
    ));
}

#[test]
fn hevc_mp4_is_flagged_even_when_the_index_is_at_the_end() {
    // OBS writes the `moov` box (with the codec) at the end of the file.
    let head = mp4_head(b"isom");
    let tail = b"....moov....stsd....hvc1....".to_vec();
    let p = sniff(&head, &tail);
    assert!(p.hevc);
    match playability(&p, "mp4") {
        Playability::Warn { message } => {
            assert!(message.contains("HEVC"));
            assert!(message.contains(REMUX_HINT) || message.contains("H.264"));
        }
        other => panic!("{other:?}"),
    }
    assert!(sniff(&mp4_head(b"isom"), b"stsd hev1").hevc);
}

#[test]
fn unknown_content_is_unsupported() {
    let p = sniff(b"RIFF....AVI LIST", &[]);
    assert_eq!(p.container, Container::Unknown);
    assert!(matches!(
        playability(&p, "avi"),
        Playability::Unsupported { .. }
    ));
    assert!(matches!(
        playability(&sniff(&[], &[]), "mp4"),
        Playability::Unsupported { .. }
    ));
}

#[test]
fn remux_hint_wording() {
    assert_eq!(REMUX_HINT, "Re-save as MP4 in OBS: File → Remux Recordings");
}
