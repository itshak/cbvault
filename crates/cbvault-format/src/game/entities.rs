// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! Game entities: players, tournaments, sources, teams, game tags, and
//! clean-room verified ChessBase nation/team tables.
//!
//! Ported from `cbformat` in `oschess-cb-bridge` @ `ca9e8f8e` (MIT); extended
//! for rich classic and 2CBH entity metadata. See `docs/provenance.md`.

use super::Date;

/// Maps a ChessBase nation/country byte (`1..=253`) to its 3-letter IOC/FIDE
/// code as emitted by ChessBase PGN exports (`[EventCountry]`,
/// `[WhiteTeamCountry]`, `[BlackTeamCountry]`).
///
/// Verified clean-room against the frozen 3,410,497-game ChessBase 18 PGN
/// export (176 distinct codes, zero conflicts) and classic PGN export.
pub fn country_code(code: u8) -> Option<&'static str> {
    Some(match code {
        1 => "AFG",
        2 => "ALB",
        3 => "ALG",
        4 => "AND",
        5 => "ANG",
        6 => "ANT",
        7 => "ARG",
        8 => "ARM",
        9 => "AUS",
        10 => "AUT",
        11 => "AZE",
        12 => "BAH",
        13 => "BHN",
        14 => "BAN",
        15 => "BAR",
        16 => "BLR",
        17 => "BEL",
        19 => "BER",
        20 => "BOL",
        21 => "BIH",
        22 => "BOT",
        23 => "BRA",
        24 => "IVB",
        25 => "BRN",
        26 => "BUL",
        28 => "CAN",
        29 => "CHI",
        30 => "CHN",
        31 => "COL",
        32 => "CRI",
        33 => "CRO",
        34 => "CUB",
        35 => "CYP",
        36 => "CZE",
        37 => "DEN",
        38 => "DJI",
        39 => "DOM",
        40 => "ECU",
        41 => "EGY",
        42 => "ENG",
        43 => "ESP",
        44 => "EST",
        45 => "ETH",
        46 => "FAI",
        47 => "FIJ",
        48 => "FIN",
        49 => "FRA",
        50 => "MKD",
        51 => "GAM",
        52 => "GEO",
        53 => "GER",
        54 => "GHA",
        55 => "GRE",
        56 => "GUA",
        57 => "GCI",
        58 => "GUY",
        59 => "HAI",
        60 => "HON",
        61 => "HKG",
        62 => "HUN",
        63 => "ISL",
        64 => "IND",
        65 => "INA",
        66 => "IRI",
        67 => "IRQ",
        68 => "ISR",
        69 => "IRL",
        70 => "ITA",
        71 => "IVO",
        72 => "JAM",
        73 => "JPN",
        74 => "JCI",
        75 => "JOR",
        76 => "KAZ",
        77 => "KEN",
        79 => "KGZ",
        80 => "KUW",
        81 => "LAT",
        82 => "LBN",
        83 => "LBY",
        84 => "LIE",
        85 => "LTU",
        86 => "LUX",
        87 => "MAC",
        89 => "MAS",
        90 => "MLI",
        91 => "MLT",
        92 => "MAU",
        93 => "MRI",
        94 => "MEX",
        95 => "MDA",
        96 => "MNC",
        97 => "MGL",
        98 => "MAR",
        99 => "MOZ",
        100 => "MYA",
        101 => "NAM",
        103 => "NED",
        104 => "AHO",
        105 => "NZL",
        106 => "NCA",
        107 => "NGR",
        108 => "NOR",
        109 => "PAK",
        110 => "PLE",
        111 => "PAN",
        112 => "PNG",
        113 => "PAR",
        114 => "PER",
        115 => "PHI",
        116 => "POL",
        117 => "POR",
        118 => "PUR",
        119 => "QAT",
        120 => "ROU",
        121 => "RUS",
        122 => "ESA",
        123 => "SMR",
        124 => "SCO",
        125 => "SEN",
        126 => "SEY",
        127 => "SIN",
        128 => "SVK",
        129 => "SLO",
        130 => "RSA",
        131 => "SRI",
        132 => "SUD",
        133 => "SUR",
        134 => "SWE",
        135 => "SUI",
        136 => "SYR",
        137 => "TJK",
        139 => "THA",
        140 => "TRI",
        141 => "TUN",
        142 => "TUR",
        143 => "TKM",
        144 => "UGA",
        145 => "UKR",
        146 => "UAE",
        147 => "USA",
        148 => "URU",
        149 => "URS",
        150 => "UZB",
        151 => "VEN",
        152 => "VIE",
        153 => "ISV",
        154 => "WLS",
        155 => "YEM",
        156 => "YUG",
        157 => "ZAM",
        158 => "ZIM",
        159 => "ZRE",
        160 => "DDR",
        161 => "CSR",
        163 => "CHD",
        182 => "VAT",
        185 => "SIE",
        192 => "GE2",
        193 => "ZAR",
        194 => "RWA",
        196 => "NET",
        200 => "ARN",
        217 => "GGB",
        219 => "GRL",
        224 => "IOM",
        232 => "NMI",
        236 => "RUF",
        237 => "SAO",
        238 => "SOM",
        245 => "NIR",
        247 => "GBR",
        249 => "MNE",
        250 => "SRB",
        251 => "CAT",
        253 => "KOS",
        _ => return None,
    })
}

/// Roman numeral suffix appended by ChessBase when a club fields multiple
/// teams (`number >= 2`). Teams `0` and `1` have no suffix.
pub const fn team_roman_suffix(number: u8) -> Option<&'static str> {
    Some(match number {
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        10 => "X",
        11 => "XI",
        12 => "XII",
        13 => "XIII",
        14 => "XIV",
        15 => "XV",
        16 => "XVI",
        17 => "XVII",
        18 => "XVIII",
        19 => "XIX",
        20 => "XX",
        21 => "XXI",
        22 => "XXII",
        23 => "XXIII",
        24 => "XXIV",
        25 => "XXV",
        26 => "XXVI",
        27 => "XXVII",
        28 => "XXVIII",
        29 => "XXIX",
        30 => "XXX",
        _ => return None,
    })
}

/// Formats a club name together with its Roman team-number suffix when `number >= 2`
/// and `name` is non-empty.
pub fn format_team_name(name: &str, number: u8) -> String {
    if name.is_empty() || number < 2 {
        return name.to_owned();
    }
    if let Some(roman) = team_roman_suffix(number) {
        return format!("{name} {roman}");
    }
    let mut out = format!("{name} ");
    let mut n = number;
    for &(val, sym) in
        &[(100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")]
    {
        while n >= val {
            out.push_str(sym);
            n -= val;
        }
    }
    out
}

/// A player, as the `.cbp` / `.2lid` namebase stores one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Player {
    /// The family name.
    pub last: String,
    /// The given name; empty when the namebase has none.
    pub first: String,
    /// FIDE player ID (`0` when absent or in classic `.cbp`).
    pub fide_id: u32,
}

impl Player {
    /// The name as PGN writes it: `Last, First`, or just `Last`.
    pub fn pgn(&self) -> String {
        if self.first.is_empty() { self.last.clone() } else { format!("{}, {}", self.last, self.first) }
    }
}

/// A tournament, as the `.cbt` / `.2lid` namebase stores one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tournament {
    /// The tournament's title.
    pub title: String,
    /// Where it was played.
    pub place: String,
    /// The date it started; 0 parts are unknown.
    pub start: Date,
    /// Style and time control byte (`0x20` blitz, `0x40` rapid, `0x80` corr, bits `0..=4` kind).
    pub event_type: u8,
    /// Whether this tournament is marked as a team event.
    pub is_team: bool,
    /// ChessBase nation/country byte (`0` when unset; see [`country_code`]).
    pub country: u8,
    /// FIDE tournament category (`0` when unset).
    pub event_category: u8,
    /// Number of rounds (`0` when unset).
    pub rounds: u16,
    /// Venue latitude in degrees (2CBH `.2lid` only, when set).
    pub latitude: Option<f32>,
    /// Venue longitude in degrees (2CBH `.2lid` only, when set).
    pub longitude: Option<f32>,
}

impl Tournament {
    /// Whether bit `0x20` is set (Blitz time control).
    pub fn is_blitz(&self) -> bool {
        self.event_type & 0x20 != 0
    }

    /// Whether bit `0x40` is set (Rapid time control).
    pub fn is_rapid(&self) -> bool {
        self.event_type & 0x40 != 0
    }

    /// Whether bit `0x80` is set (Correspondence event).
    pub fn is_correspondence(&self) -> bool {
        self.event_type & 0x80 != 0
    }

    /// Tournament format code (bits `0x00..=0x1f`).
    pub fn category(&self) -> u8 {
        self.event_type & 0x1f
    }

    /// Three-letter IOC/FIDE country code for [`Self::country`], if known.
    pub fn country_code(&self) -> Option<&'static str> {
        country_code(self.country)
    }

    /// ChessBase `[EventType "..."]` PGN tag value, or `None` when unset.
    pub fn event_type_pgn(&self) -> Option<String> {
        let base = match (self.category(), self.is_team) {
            (0, true) => Some("team"),
            (0, false) => None,
            (1, false) => Some("game"),
            (1, true) => Some("team-game"),
            (2, false) => Some("match"),
            (2, true) => Some("team-match"),
            (3, false) => Some("tourn"),
            (3, true) => Some("team-tourn"),
            (4, false) => Some("swiss"),
            (4, true) => Some("team-swiss"),
            (5, false) => Some("team"),
            (5, true) => Some("team-tourn"),
            (6, false) => Some("k.o."),
            (6, true) => Some("team-k.o."),
            (7, false) => Some("simul"),
            (7, true) => Some("team-simul"),
            (8, false) => Some("schev"),
            (8, true) => Some("team-schev"),
            _ => None,
        };
        let speed = if self.is_correspondence() {
            Some("corr")
        } else if self.is_rapid() {
            Some("rapid")
        } else if self.is_blitz() {
            Some("blitz")
        } else {
            None
        };
        match (base, speed) {
            (Some(b), Some(s)) => Some(format!("{b} ({s})")),
            (Some(b), None) => Some(b.to_owned()),
            (None, Some(s)) => Some(s.to_owned()),
            (None, None) => None,
        }
    }
}

/// A bibliographic/publication source, as stored in `.cbs` and `.2lid`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    /// Source title (`[SourceTitle]`).
    pub title: String,
    /// Publisher (`[Source]`, e.g. `"ChessBase"`).
    pub publisher: String,
    /// Publication date (`[SourceDate]`).
    pub date: Date,
    /// Version date (`[SourceVersionDate]`).
    pub version_date: Date,
    /// Source version (`[SourceVersion]`).
    pub version: u16,
    /// Source quality (`[SourceQuality]`).
    pub quality: u16,
}

/// A club or national team entity, as stored in `.cbe` and `.2lid`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Team {
    /// Raw club or federation name as stored in the entity record.
    pub name: String,
    /// Team ordinal (`0` or `1` = first/unnumbered team; `2` = `"II"`, `3` = `"III"`, …).
    pub number: u8,
    /// Whether the record marks `year` as an active/season year.
    pub has_year: bool,
    /// Season/edition year (`0` when unset).
    pub year: u16,
    /// ChessBase nation/country byte (`0` when unset; see [`country_code`]).
    pub country: u8,
}

impl Team {
    /// Three-letter IOC/FIDE country code for [`Self::country`], if known.
    pub fn country_code(&self) -> Option<&'static str> {
        country_code(self.country)
    }

    /// Roman suffix (`"II"`, `"III"`, …) when [`Self::number`] is at least `2`.
    pub fn roman_suffix(&self) -> Option<&'static str> {
        team_roman_suffix(self.number)
    }

    /// Team name with its Roman suffix appended when `number >= 2`.
    pub fn display_name(&self) -> String {
        format_team_name(&self.name, self.number)
    }
}

/// One localized title inside a 2CBH `.2lid` game-tag (`Container[5]`) record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameTagEntry {
    /// Raw 32-bit nation/language tag stored in the container.
    pub raw_language: u32,
    /// Normalized ChessBase language code ([`super::annotations::language`]).
    pub language: u16,
    /// Decoded UTF-8 title string.
    pub text: String,
}
