//! Can WebView2's `<video>` play this file? Decided from the container's magic bytes
//! and a scan for the HEVC sample entry, so the user gets a clear message instead of
//! a black player.
//!
//! WebView2 plays MP4 (H.264/AAC) and WebM (VP9/AV1, Opus). OBS's default MKV, and
//! HEVC on PCs without the HEVC extension, don't play.

use serde::{Deserialize, Serialize};

/// Shown for MKV and HEVC recordings.
pub const REMUX_HINT: &str = "Re-save as MP4 in OBS: File → Remux Recordings";

/// Bytes to read from each end of the file for [`sniff`].
pub const SNIFF_BYTES: usize = 1 << 20;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Container {
    Mp4,
    WebM,
    Matroska,
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Probe {
    pub container: Container,
    /// An `hvc1`/`hev1` sample entry was found (H.265).
    pub hevc: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind")]
pub enum Playability {
    Supported,
    /// Try to play, but tell the user it may fail and how to fix it.
    Warn {
        message: String,
    },
    /// Don't try: it won't play.
    NeedsRemux {
        message: String,
    },
    Unsupported {
        message: String,
    },
}

const EBML_MAGIC: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// `head`/`tail`: up to [`SNIFF_BYTES`] from the start and end of the file.
pub fn sniff(head: &[u8], tail: &[u8]) -> Probe {
    let container = if head.get(4..8) == Some(b"ftyp") {
        Container::Mp4
    } else if head.starts_with(&EBML_MAGIC) {
        // The EBML header names the doctype within its first few dozen bytes.
        let header = &head[..head.len().min(64)];
        if contains(header, b"webm") {
            Container::WebM
        } else {
            Container::Matroska
        }
    } else {
        Container::Unknown
    };
    let hevc = [head, tail]
        .iter()
        .any(|b| contains(b, b"hvc1") || contains(b, b"hev1") || contains(b, b"V_MPEGH/ISO/HEVC"));
    Probe { container, hevc }
}

/// What to do with a probed file. The content decides; `extension` only shapes the
/// message.
pub fn playability(probe: &Probe, extension: &str) -> Playability {
    let ext = extension.trim_start_matches('.').to_ascii_lowercase();
    match probe.container {
        Container::Matroska => Playability::NeedsRemux {
            message: format!(
                "This recording is an MKV file, which the player can't open. {REMUX_HINT}."
            ),
        },
        Container::Mp4 | Container::WebM if probe.hevc => Playability::Warn {
            // Remuxing keeps the codec, so the fix here is the encoder, not a remux.
            message:
                "This recording uses HEVC (H.265), which plays only on PCs with the HEVC video \
                      extension. If the picture stays black, record with H.264 in OBS \
                      (Settings → Output → Video Encoder)."
                    .to_string(),
        },
        Container::Mp4 | Container::WebM => Playability::Supported,
        Container::Unknown => Playability::Unsupported {
            message: format!(
                "Can't play this {} file. Use an MP4 (H.264) or WebM recording. {REMUX_HINT}.",
                if ext.is_empty() {
                    "video".to_string()
                } else {
                    format!(".{ext}")
                }
            ),
        },
    }
}
