// Copyright (c) 2026 the cbvault contributors. MIT License.

//! Guiding text decoders for classic `.cbg` (`v1` plain/CR text with font runs,
//! `v3` multi-language HTML) and native `.2cbg` (`v5` multi-language HTML)
//! records.

use super::annotations::language;

/// One localized title stored inside a classic guiding-text record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuidingTitle {
    /// ChessBase language number (`0` English, `1` German, …).
    pub language: u16,
    /// Decoded title text.
    pub text: String,
}

/// One localized document body inside a guiding-text record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuidingSection {
    /// Raw language/nation field stored in the record.
    pub raw_language: u32,
    /// Normalized ChessBase language number ([`language`]).
    pub language: u16,
    /// Body text or HTML document.
    pub text: String,
    /// Whether the section payload is HTML (`v3`/`v5`) vs plain/CR text (`v1`).
    pub is_html: bool,
}

/// Decoded guiding text record (`RecordKind::Text`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuidingText {
    /// Record format version (`1`, `3` in classic `.cbg`; `5` in native `.2cbg`).
    pub version: u16,
    /// Inline localized titles (`v1` and `v3`; empty on `v5`, where titles live in `.2lid` tag container 5).
    pub titles: Vec<GuidingTitle>,
    /// Localized body documents.
    pub sections: Vec<GuidingSection>,
    /// Complete original body, including legacy formatting runs and
    /// currently uninterpreted fields. Not a claim of decoded semantics.
    pub raw_body: Vec<u8>,
    /// Bytes after the decoded section list (legacy font runs or trailers).
    pub trailing: Vec<u8>,
    /// Native embedded size field, retained without assuming its convention.
    pub declared_size: Option<u32>,
}

fn u16_le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?]))
}

fn u32_le(b: &[u8], o: usize) -> Option<u32> {
    let s = b.get(o..o + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl GuidingText {
    /// Parses a classic `.cbg` guiding-text stream (the slice after the 4-byte `.cbg` header,
    /// i.e. [`crate::cbh::moves::GameMoves::stream`] when `is_text()` is true).
    pub fn parse_classic(stream: &[u8]) -> Option<Self> {
        Self::parse_classic_with_codepage(stream, crate::codepage::CodePage::WESTERN)
    }

    /// Parse with an explicit legacy fallback for text fields.
    pub fn parse_classic_with_codepage(stream: &[u8], page: crate::codepage::CodePage) -> Option<Self> {
        let version = u16_le(stream, 0)?;
        let title_count = usize::from(u16_le(stream, 2)?);
        let mut o = 4usize;
        let mut titles = Vec::with_capacity(title_count.min(16));
        for _ in 0..title_count {
            let lang = u16_le(stream, o)?;
            let len = usize::from(u16_le(stream, o + 2)?);
            o += 4;
            let bytes = stream.get(o..o.checked_add(len)?)?;
            titles.push(GuidingTitle { language: lang, text: page.utf8_or(bytes) });
            o += len;
        }
        let mut sections = Vec::new();
        match version {
            1 => {
                let _flag = *stream.get(o)?;
                let count = usize::from(u16_le(stream, o + 1)?);
                o += 3;
                sections.reserve(count.min(16));
                for _ in 0..count {
                    let lang = u16_le(stream, o)?;
                    let len = usize::from(u16_le(stream, o + 2)?);
                    o += 4;
                    let bytes = stream.get(o..o.checked_add(len)?)?;
                    sections.push(GuidingSection {
                        raw_language: u32::from(lang),
                        language: lang,
                        text: page.utf8_or(bytes),
                        is_html: false,
                    });
                    o += len;
                }
            }
            3 => {
                if *stream.get(o)? != 1 {
                    return None;
                }
                let count = usize::from(u16_le(stream, o + 1)?);
                o += 3;
                sections.reserve(count.min(16));
                for _ in 0..count {
                    let lang = u16_le(stream, o)?;
                    let len = usize::try_from(u32_le(stream, o + 2)?).ok()?;
                    o += 6;
                    let bytes = stream.get(o..o.checked_add(len)?)?;
                    sections.push(GuidingSection {
                        raw_language: u32::from(lang),
                        language: lang,
                        text: page.utf8_or(bytes),
                        is_html: true,
                    });
                    o = o.checked_add(len)?.checked_add(4)?; // per-entry 4-byte trailer
                    if o > stream.len() {
                        return None;
                    }
                }
            }
            _ => return None,
        }
        Some(Self {
            version,
            titles,
            sections,
            raw_body: stream.to_vec(),
            trailing: stream[o..].to_vec(),
            declared_size: None,
        })
    }

    /// Parses a native `.2cbg` guiding-text frame payload (`Record::content()`).
    pub fn parse_v2(content: &[u8]) -> Option<Self> {
        Self::parse_v2_with_codepage(content, crate::codepage::CodePage::WESTERN)
    }

    /// Parse native guiding text with explicit fallback for invalid UTF-8.
    pub fn parse_v2_with_codepage(content: &[u8], page: crate::codepage::CodePage) -> Option<Self> {
        let version = u16_le(content, 0)?;
        if version != 5 {
            return None;
        }
        let sublen = u32_le(content, 2)?;
        let count = usize::try_from(u32_le(content, 6)?).ok()?;
        let mut o = 10usize;
        let mut sections = Vec::with_capacity(count.min(32));
        for _ in 0..count {
            let nation = u32_le(content, o)?;
            let len = usize::try_from(u32_le(content, o + 4)?).ok()?;
            o += 8;
            let bytes = content.get(o..o.checked_add(len)?)?;
            let normalized = if nation <= u32::from(u8::MAX) {
                language::from_nation(nation as u8)
            } else {
                u16::try_from(nation).unwrap_or(language::ANY)
            };
            sections.push(GuidingSection {
                raw_language: nation,
                language: normalized,
                text: page.utf8_or(bytes),
                is_html: true,
            });
            o += len;
        }
        Some(Self {
            version,
            titles: Vec::new(),
            sections,
            raw_body: content.to_vec(),
            trailing: content[o..].to_vec(),
            declared_size: Some(sublen),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_classic_v1_and_v3_guiding_texts() {
        let mut v1 = Vec::new();
        v1.extend_from_slice(&1u16.to_le_bytes());
        v1.extend_from_slice(&1u16.to_le_bytes());
        v1.extend_from_slice(&0u16.to_le_bytes());
        v1.extend_from_slice(&5u16.to_le_bytes());
        v1.extend_from_slice(b"Table");
        v1.push(1);
        v1.extend_from_slice(&1u16.to_le_bytes());
        v1.extend_from_slice(&0u16.to_le_bytes());
        v1.extend_from_slice(&6u16.to_le_bytes());
        v1.extend_from_slice(b"London");
        v1.extend_from_slice(&[0u8; 8]); // font style tail

        let g1 = GuidingText::parse_classic(&v1).expect("v1 guiding");
        assert_eq!(g1.version, 1);
        assert_eq!(g1.titles, [GuidingTitle { language: 0, text: "Table".into() }]);
        assert_eq!(g1.sections.len(), 1);
        assert!(!g1.sections[0].is_html);
        assert_eq!(g1.sections[0].text, "London");
        assert_eq!(g1.raw_body, v1);
        assert_eq!(g1.trailing, [0; 8]);
        assert_eq!(g1.declared_size, None);

        let mut v3 = Vec::new();
        v3.extend_from_slice(&3u16.to_le_bytes());
        v3.extend_from_slice(&1u16.to_le_bytes());
        v3.extend_from_slice(&1u16.to_le_bytes());
        v3.extend_from_slice(&10u16.to_le_bytes());
        v3.extend_from_slice(b"Einleitung");
        v3.push(1);
        v3.extend_from_slice(&1u16.to_le_bytes());
        v3.extend_from_slice(&1u16.to_le_bytes());
        let html = b"<html>A</html>";
        v3.extend_from_slice(&(html.len() as u32).to_le_bytes());
        v3.extend_from_slice(html);
        v3.extend_from_slice(&0u32.to_le_bytes());
        v3.extend_from_slice(&0u32.to_le_bytes());

        let g3 = GuidingText::parse_classic(&v3).expect("v3 guiding");
        assert_eq!(g3.version, 3);
        assert_eq!(g3.sections[0].language, language::GERMAN);
        assert!(g3.sections[0].is_html);
    }

    #[test]
    fn parses_v5_native_guiding_text() {
        let mut v5 = Vec::new();
        v5.extend_from_slice(&5u16.to_le_bytes());
        v5.extend_from_slice(&0u32.to_le_bytes()); // filled below
        v5.extend_from_slice(&2u32.to_le_bytes());
        v5.extend_from_slice(&42u32.to_le_bytes());
        let html = b"<html>Hi</html>";
        v5.extend_from_slice(&(html.len() as u32).to_le_bytes());
        v5.extend_from_slice(html);
        v5.extend_from_slice(&53u32.to_le_bytes());
        v5.extend_from_slice(&0u32.to_le_bytes());
        let sublen = (v5.len() - 6) as u32;
        v5[2..6].copy_from_slice(&sublen.to_le_bytes());

        let g5 = GuidingText::parse_v2(&v5).expect("v5 guiding");
        assert_eq!(g5.version, 5);
        assert_eq!(g5.sections[0].language, language::ENGLISH);
        assert_eq!(g5.sections[0].raw_language, 42);
        assert_eq!(g5.sections[1].language, language::GERMAN);
        assert_eq!(g5.raw_body, v5);
        assert_eq!(g5.declared_size, Some(sublen));
        for n in 0..v5.len() {
            assert!(GuidingText::parse_v2(&v5[..n]).is_none(), "truncation {n}");
        }
        v5.extend([0xde, 0xad]);
        let extended = GuidingText::parse_v2(&v5).unwrap();
        assert_eq!(extended.trailing, [0xde, 0xad]);
        assert_eq!(extended.raw_body, v5);
    }
}
