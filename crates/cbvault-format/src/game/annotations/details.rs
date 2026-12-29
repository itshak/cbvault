// Copyright (c) 2026 the cbvault contributors. MIT License.

//! Structured decoders for scalar and media annotation opcodes shared by
//! classic `.cba` and native `.2cba` records: `0x08`, `0x14`, `0x15`, `0x18`,
//! `0x1c`, `0x20`, `0x22`, `0x23`.

use super::language;
use crate::codepage::CodePage;

/// Reads an unsigned 32-bit integer stored big-endian in classic `.cba` and
/// little-endian in native `.2cba`.
#[inline]
pub fn u32_payload(data: &[u8], classic: bool) -> Option<u32> {
    let b: [u8; 4] = data.try_into().ok()?;
    Some(if classic { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
}

/// Decoded URL web link annotation (opcode `0x1c`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebLink {
    /// Target URL string.
    pub url: String,
    /// Optional human-readable link description.
    pub description: String,
}

impl WebLink {
    /// Parses a classic `.cba` (`0x1c`) or native `.2cba` (`0x1c`) payload.
    pub fn parse(data: &[u8], classic: bool) -> Option<Self> {
        Self::parse_with_codepage(data, classic, CodePage::WESTERN)
    }

    /// Parse with explicit fallback for legacy text.
    pub fn parse_with_codepage(data: &[u8], classic: bool, page: CodePage) -> Option<Self> {
        if classic {
            if data.len() < 3 {
                return None;
            }
            let _declared_len = u16::from_le_bytes([data[0], data[1]]);
            let mut at = 2;
            let url_len = usize::from(*data.get(at)?);
            at += 1;
            let url = page.utf8_or(data.get(at..at.checked_add(url_len)?)?);
            at += url_len;
            let description = if let Some(&desc_len) = data.get(at) {
                at += 1;
                let n = usize::from(desc_len);
                if n == 0 { String::new() } else { page.utf8_or(data.get(at..at.checked_add(n)?)?) }
            } else {
                String::new()
            };
            Some(Self { url, description })
        } else {
            if data.len() < 9 || data[0] != 1 {
                return None;
            }
            let url_len = usize::try_from(i32::from_le_bytes(data[1..5].try_into().ok()?)).ok()?;
            let url_end = 5usize.checked_add(url_len)?;
            let url = page.utf8_or(data.get(5..url_end)?);
            let desc_hdr = data.get(url_end..url_end + 4)?;
            let desc_len = usize::try_from(i32::from_le_bytes(desc_hdr.try_into().ok()?)).ok()?;
            let desc_end = url_end + 4 + desc_len;
            let desc = page.utf8_or(data.get(url_end + 4..desc_end)?);
            Some(Self { url, description: desc })
        }
    }
}

/// Decoded multimedia/video caption annotation (opcode `0x20`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultimediaCaption {
    /// ChessBase language number (mapped via [`language::from_nation`] on classic).
    pub language: u16,
    /// Caption text.
    pub text: String,
}

impl MultimediaCaption {
    /// Parses a classic `.cba` or native `.2cba` (`0x20`) caption payload.
    pub fn parse(data: &[u8], classic: bool) -> Option<Self> {
        Self::parse_with_codepage(data, classic, CodePage::WESTERN)
    }

    /// Parse with explicit fallback for legacy text.
    pub fn parse_with_codepage(data: &[u8], classic: bool, page: CodePage) -> Option<Self> {
        if classic {
            let &[version, nation, ref rest @ ..] = data else {
                return None;
            };
            if version != 1 {
                return None;
            }
            Some(Self { language: language::from_nation(nation), text: page.utf8_or(rest) })
        } else {
            if data.len() < 8 {
                return None;
            }
            let version = u16::from_le_bytes([data[0], data[1]]);
            if version != 1 {
                return None;
            }
            let lang = u16::from_le_bytes([data[2], data[3]]);
            let len = usize::try_from(i32::from_le_bytes(data[4..8].try_into().ok()?)).ok()?;
            let text_bytes = data.get(8..8usize.checked_add(len)?)?;
            Some(Self { language: lang, text: page.utf8_or(text_bytes) })
        }
    }
}

/// Game medal bitmask (opcode `0x22`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medal(pub u32);

impl Medal {
    /// Best game (`0x0001`).
    pub const BEST_GAME: u32 = 1 << 0;
    /// Decided tournament (`0x0002`).
    pub const DECIDED_TOURNAMENT: u32 = 1 << 1;
    /// Model game (`0x0004`).
    pub const MODEL_GAME: u32 = 1 << 2;
    /// Novelty (`0x0008`).
    pub const NOVELTY: u32 = 1 << 3;
    /// Pawn structure (`0x0010`).
    pub const PAWN_STRUCTURE: u32 = 1 << 4;
    /// Strategy (`0x0020`).
    pub const STRATEGY: u32 = 1 << 5;
    /// Tactics (`0x0040`).
    pub const TACTICS: u32 = 1 << 6;
    /// Attack (`0x0080`).
    pub const ATTACK: u32 = 1 << 7;
    /// Defense (`0x0100`).
    pub const DEFENSE: u32 = 1 << 8;
    /// Opening (`0x0200`).
    pub const OPENING: u32 = 1 << 9;
    /// Middlegame (`0x0400`).
    pub const MIDDLEGAME: u32 = 1 << 10;
    /// Endgame (`0x0800`).
    pub const ENDGAME: u32 = 1 << 11;
    /// Theoretical novelty (`0x1000`).
    pub const THEORETICAL_NOVELTY: u32 = 1 << 12;
    /// Blunder (`0x2000`).
    pub const BLUNDER: u32 = 1 << 13;
    /// User (`0x4000`).
    pub const USER: u32 = 1 << 14;
    /// Correspondence (`0x8000`).
    pub const CORRESPONDENCE: u32 = 1 << 15;

    /// Parses a medal payload (`0x22`).
    #[inline]
    pub fn parse(data: &[u8], classic: bool) -> Option<Self> {
        u32_payload(data, classic).map(Self)
    }
}

/// Decoded variation highlight colour (`0x23`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariationColour {
    /// Red channel.
    pub red: u8,
    /// Green channel.
    pub green: u8,
    /// Blue channel.
    pub blue: u8,
    /// High byte (`flags`).
    pub flags: u8,
}

impl VariationColour {
    /// Parses a variation colour payload (`0x23`): `COLORREF`-ordered `u32` (BE classic, LE 2CBH).
    #[inline]
    pub fn parse(data: &[u8], classic: bool) -> Option<Self> {
        let word = u32_payload(data, classic)?;
        let [red, green, blue, flags] = word.to_le_bytes();
        Some(Self { red, green, blue, flags })
    }
}

/// Critical position flag (`0x18`), e.g. `1` opening, `2` middlegame, `3` endgame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CriticalPosition(pub u8);

impl CriticalPosition {
    /// Parses a critical-position payload (`0x18`).
    #[inline]
    pub fn parse(data: &[u8]) -> Option<Self> {
        (data.len() == 1).then(|| Self(data[0]))
    }
}

/// Pawn structure theme marker (`0x14`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PawnStructure(pub u8);

impl PawnStructure {
    /// Parses a pawn-structure payload (`0x14`).
    #[inline]
    pub fn parse(data: &[u8]) -> Option<Self> {
        (data.len() == 1).then(|| Self(data[0]))
    }
}

/// Piece path marker (`0x15`): `kind` (`0x03`) and 1-based square (`1..=64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PiecePath {
    /// Path kind byte.
    pub kind: u8,
    /// Destination square numbered `1..=64` (file-major `a1=1 .. h8=64`).
    pub square: u8,
}

impl PiecePath {
    /// Parses a piece-path payload (`0x15`).
    #[inline]
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() != 2 || !(1..=64).contains(&data[1]) {
            return None;
        }
        Some(Self { kind: data[0], square: data[1] })
    }
}

/// Sound/media reference scalar (`0x08`).
#[inline]
pub fn sound_marker(data: &[u8], classic: bool) -> Option<u32> {
    u32_payload(data, classic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weblink_parses_classic_and_v2() {
        let mut classic = vec![0x1c, 0x00, 0x17];
        classic.extend_from_slice(b"https://chessbase.example");
        classic[2] = b"https://chessbase.example".len() as u8;
        classic.push(0);
        let len = classic.len() as u16;
        classic[0..2].copy_from_slice(&len.to_le_bytes());

        let w1 = WebLink::parse(&classic, true).expect("classic weblink");
        assert_eq!(w1.url, "https://chessbase.example");
        assert!(w1.description.is_empty());

        let mut v2 = vec![1];
        v2.extend_from_slice(&(b"https://example.org".len() as i32).to_le_bytes());
        v2.extend_from_slice(b"https://example.org");
        v2.extend_from_slice(&(b"Video".len() as i32).to_le_bytes());
        v2.extend_from_slice(b"Video");

        let w2 = WebLink::parse(&v2, false).expect("v2 weblink");
        assert_eq!(w2.url, "https://example.org");
        assert_eq!(w2.description, "Video");
    }

    #[test]
    fn media_caption_medal_colour_and_markers_match_endianness() {
        let c_cap = [1, 53, b'H', b'a', b'l', b'l', b'o'];
        assert_eq!(
            MultimediaCaption::parse(&c_cap, true),
            Some(MultimediaCaption { language: language::GERMAN, text: "Hallo".into() })
        );
        let mut v2_cap = vec![1, 0, 1, 0];
        v2_cap.extend_from_slice(&5i32.to_le_bytes());
        v2_cap.extend_from_slice(b"Hallo");
        assert_eq!(
            MultimediaCaption::parse(&v2_cap, false),
            Some(MultimediaCaption { language: language::GERMAN, text: "Hallo".into() })
        );

        assert_eq!(Medal::parse(&[0, 0, 0, 5], true), Some(Medal(5)));
        assert_eq!(Medal::parse(&[5, 0, 0, 0], false), Some(Medal(5)));
        assert_eq!(
            VariationColour::parse(&[0x00, 0x80, 0x00, 0x40], true),
            Some(VariationColour { red: 0x40, green: 0x00, blue: 0x80, flags: 0x00 })
        );
        assert_eq!(
            VariationColour::parse(&[0x40, 0x00, 0x80, 0x00], false),
            Some(VariationColour { red: 0x40, green: 0x00, blue: 0x80, flags: 0x00 })
        );
        assert_eq!(CriticalPosition::parse(&[2]), Some(CriticalPosition(2)));
        assert_eq!(PawnStructure::parse(&[3]), Some(PawnStructure(3)));
        assert_eq!(PiecePath::parse(&[3, 7]), Some(PiecePath { kind: 3, square: 7 }));
        assert!(PiecePath::parse(&[3, 65]).is_none());
        assert_eq!(sound_marker(&[0, 0, 0, 6], true), Some(6));
        assert_eq!(sound_marker(&[6, 0, 0, 0], false), Some(6));
    }
}
