//! Generation-aware, read-only [`Database`] access to classic `.cbh` and
//! native `.2cbh` file sets, plus the streaming conversion and search APIs
//! for independent Rust consumers.
//!
//! # What this module is for
//!
//! Consumers work directly with classic `.cbh` or native `.2cbh` sets: *convert* — stream every
//! game into a target reference base or user database, as fast as
//! the source can be read. And *serve* it read-only: list games, show one,
//! search by tag, search by position. Both are here, and both are read-only:
//! cbvault never opens a source file for writing, never creates anything in a
//! database's directory, and writes no target database of its own.
//!
//! The conversion is a callback, not a format. [`GameSink`] is told once per run
//! what it needs — position keys, annotations — and is then handed one
//! [`GameRef`] per game, entirely borrowed, in ascending game-number order.
//! Nothing is allocated per game across that boundary, and nothing is
//! formatted: a sink that only counts games touches the allocator zero times.
//!
//! # The shape of the API
//!
//! - [`Database::open`] takes a base name or any member file, resolves its
//!   siblings case-insensitively, checks the mandatory set, and reports the
//!   generation, the record count and which optional members it found.
//! - [`Database::headers`] walks the header records and nothing else: it never
//!   opens the moves file, so listing eleven million games is a scan of a
//!   513 MB file and a handful of name lookups each.
//! - [`Database::game`] hands over one game, and [`for_each_game`] /
//!   [`convert_parallel`] hand over all of them, sequentially or across
//!   threads, in the same order either way.
//! - [`Entities`] answers name to id for a tag search, and the scan in
//!   [`scan`] pushes a resolved id down to a per-record comparison.
//!
//! # Provenance
//!
//! Original to cbvault. It consumes
//! `cbvault-format` for bytes and `cbvault-chess` for chess, and re-reads the
//! namebase tree itself because the format crate's reader addresses entities by
//! id only — see the private `namebase` module.

pub(crate) mod annotation_view;
mod convert;
mod namebase;
#[cfg(feature = "portable-source")]
mod portable;
#[cfg(feature = "portable-source")]
pub use portable::CompanionSet;
pub(crate) mod search;
mod sink;
mod variation_view;
mod walk;

#[cfg(test)]
mod alloc;
#[cfg(test)]
mod real;
#[cfg(test)]
mod tests;

pub use annotation_view::{AnnotationAttachment, AnnotationFact, AnnotationRead, ResolvedAnnotationMove};
pub use convert::{ConvertStats, DEFAULT_BATCH, convert_parallel, for_each_game, for_each_range};
pub use namebase::{Entities, Name};
pub use search::{
    AllOf, EntityIdSet, EntityName, Filter, Hit, IdPage, IdPagePlan, IdScan, IdSet, Match, MetadataPage, PlayerSide,
    PositionQuery, PositionSearch, Range, Scan, SearchContext, SearchStats, for_each_position_key, scan, scan_id_page,
    scan_ids, scan_ids_range, scan_range,
};
pub use sink::{GameHeaderRef, GameRef, GameSink};
pub use walk::{Flow, GameBuf, MovesBuf, Names};

pub use cbvault_format::error::{Error, Result};

use std::path::{Path, PathBuf};

pub use cbvault_format::cbh::Entity;
use cbvault_format::cbh::Headers as CbhHeaders;
use cbvault_format::cbh::moves::GameMoves;
use cbvault_format::cbh::{Annotations, Flags, GameHeader, Wide};
use cbvault_format::error::Role;
use cbvault_format::file::DbFile;
pub use cbvault_format::file::ReadMode;
use cbvault_format::game::RecordKind;

/// Which generation of the format a file set is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// The classic `.cbh` family, supported by the native read-only database API.
    Classic,
    /// The modern 2CBH `.2cbh` family. Headers, moves, native annotations,
    /// entity names, search and PGN share the same read-only database façade.
    TwoCbh,
    /// Neither: the directory holds no member of a known generation.
    Unknown,
}

impl Generation {
    /// The generation's name, as [`Generation::as_str`] spells it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Generation::Classic => "classic",
            Generation::TwoCbh => "2CBH",
            Generation::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for Generation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The extensions that make a path a member of a classic set, and the ones
/// that make it a member of a 2CBH set. A path whose extension is one of these
/// is a member file; anything else is taken as a base name, so a base name that
/// happens to contain a dot still works.
const CLASSIC_MEMBERS: [&str; 19] = [
    ".cbh", ".cbg", ".cba", ".cbp", ".cbt", ".cbc", ".cbs", ".cbe", ".cbj", ".cbl", ".cbtt", ".cbm", ".flags", ".cit",
    ".cib", ".cit2", ".cib2", ".cbb", ".cbgi",
];
const TWOCBH_MEMBERS: [&str; 6] = [".2cbh", ".2cbg", ".2cba", ".2lid", ".2lgd", ".2lcd"];

/// The members a classic set must have, with the role each plays, in the order
/// they are checked — headers first, so a directory that holds a `.cbt` and
/// nothing else is told about the `.cbh` it is missing.
const MANDATORY: [(&str, Role); 7] = [
    (".cbh", Role::Headers),
    (".cbg", Role::Moves),
    (".cba", Role::Annotations),
    (".cbp", Role::Entities),
    (".cbt", Role::Entities),
    (".cbc", Role::Entities),
    (".cbs", Role::Entities),
];

const MANDATORY_2CBH: [(&str, Role); 3] = [(".2cbh", Role::Headers), (".2cbg", Role::Moves), (".2lid", Role::Entities)];

/// The path `ext` appended to `stem`, resolved case-insensitively from the same
/// directory when the exact name is not there.
///
/// ChessBase on Windows writes a set with whatever case the file names carry,
/// and a set copied between systems keeps it, so `Mega Database 2025.cbh` and
/// `MEGA DATABASE 2025.CBH` are the same file. The exact name is returned when
/// nothing matches, so a [`Error::MissingFile`] names the path that was looked
/// for.
pub(crate) fn sibling(stem: &Path, ext: &str) -> PathBuf {
    let mut name = stem.as_os_str().to_owned();
    name.push(ext);
    let exact = PathBuf::from(name);
    if exact.symlink_metadata().is_ok() {
        return exact;
    }
    let (Some(dir), Some(want)) = (exact.parent(), exact.file_name()) else { return exact };
    let want = want.to_string_lossy().to_ascii_lowercase();
    let Ok(entries) = std::fs::read_dir(dir) else { return exact };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().to_ascii_lowercase() == want {
            return entry.path();
        }
    }
    exact
}

/// The base path of the set `path` names: `path` itself when it carries no
/// member extension, and `path` without that extension when it does.
pub fn stem_of(path: &Path) -> PathBuf {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else { return path.to_owned() };
    let ext = format!(".{}", ext.to_ascii_lowercase());
    let member = CLASSIC_MEMBERS.contains(&ext.as_str()) || TWOCBH_MEMBERS.contains(&ext.as_str());
    if member { path.with_extension("") } else { path.to_owned() }
}

/// The generation of the set whose files share `path`'s base name, without
/// opening any of them: a `.cbh` or `.cbg` makes the set classic, a `.2cbh` or
/// `.2cbg` makes it 2CBH, and a directory with neither is [`Generation::Unknown`].
///
/// Cheap enough to call before every open. The resolved generation directs
/// [`Database::open`] to the correct native classic or 2CBH reader, instead
/// of assuming every database is a classic `.cbh` file set.
pub fn generation_of(path: impl AsRef<Path>) -> Generation {
    let path = path.as_ref();
    // The caller's explicit extension wins even when both generations share
    // one basename. Avoid silently interpreting a 2CBH database as classic.
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if matches!(ext.as_str(), "2cbh" | "2cbg" | "2cba" | "2lid" | "2lgd" | "2lcd") {
        return Generation::TwoCbh;
    }
    if matches!(ext.as_str(), "cbh" | "cbg" | "cba" | "cbp" | "cbt" | "cbc" | "cbs") {
        return Generation::Classic;
    }
    let stem = stem_of(path);
    let classic = [".cbh", ".cbg"].iter().any(|e| sibling(&stem, e).symlink_metadata().is_ok());
    let v2 = [".2cbh", ".2cbg"].iter().any(|e| sibling(&stem, e).symlink_metadata().is_ok());
    match (classic, v2) {
        (true, false) => Generation::Classic,
        (false, true) => Generation::TwoCbh,
        // Ambiguous bare stems must be explicitly selected by extension.
        _ => Generation::Unknown,
    }
}

/// The files of an opened set: the seven every classic set has, and the
/// optional ones that were found beside them.
///
/// The mandatory paths are reported because a consumer shows them when a set is
/// incomplete, and the optional ones because their presence is what a caller
/// checks before asking for something only a complete set has — `.flags` for
/// the Top Games bits, `.cbj` for the 64-bit offsets of a set over 4 GiB, `.cbe`
/// for teams, `.cbtt` for the tournament tree.
#[derive(Clone, Debug, Default)]
pub struct Members {
    /// `.cbh`: the 46-byte header records.
    pub headers: PathBuf,
    /// `.cbg`: the move records.
    pub moves: PathBuf,
    /// `.cba`: the annotation records.
    pub annotations: PathBuf,
    /// `.cbp`: players.
    pub players: PathBuf,
    /// `.cbt`: tournaments.
    pub tournaments: PathBuf,
    /// `.cbc`: annotators.
    pub annotators: PathBuf,
    /// `.cbs`: sources.
    pub sources: PathBuf,
    /// `.cbj`: 64-bit offsets, for a set whose moves or annotations pass 4 GiB.
    pub wide: Option<PathBuf>,
    /// `.cbe`: teams and clubs.
    pub teams: Option<PathBuf>,
    /// `.flags`: the Top Games bits, two per record.
    pub flags: Option<PathBuf>,
    /// `.cbtt`: the tournament tree, one record per tournament.
    pub tournament_tree: Option<PathBuf>,
    /// `.cbl`: the cross-table settings.
    pub cross_table: Option<PathBuf>,
}

impl Members {
    /// The paths of the optional members that were found, with the extension
    /// each carries — what an error message about a missing optional member
    /// needs, and what a caller checks for.
    pub fn optional(&self) -> Vec<(&'static str, &Path)> {
        let found = [
            (".cbj", &self.wide),
            (".cbe", &self.teams),
            (".flags", &self.flags),
            (".cbtt", &self.tournament_tree),
            (".cbl", &self.cross_table),
        ];
        found.into_iter().filter_map(|(ext, path)| path.as_deref().map(|p| (ext, p))).collect()
    }

    /// The names of the optional members that were found.
    pub fn optional_names(&self) -> Vec<&'static str> {
        self.optional().into_iter().map(|(ext, _)| ext).collect()
    }
}

/// A generation-aware borrowed header index. A caller can select the proper
/// wire layout without ever interpreting 192-byte 2CBH records as 46-byte CBH.
pub enum HeaderSource<'a> {
    /// Classic CBH header index.
    Classic(&'a CbhHeaders),
    /// Native ChessBase 2 header index.
    TwoCbh(&'a cbvault_format::twocbh::Headers),
}

impl<'a> HeaderSource<'a> {
    /// Classic wire-level header index, if applicable.
    pub fn as_classic(&self) -> Option<&'a CbhHeaders> {
        match self {
            Self::Classic(h) => Some(h),
            Self::TwoCbh(_) => None,
        }
    }

    /// 2CBH wire-level header index, if applicable.
    pub fn as_twocbh(&self) -> Option<&'a cbvault_format::twocbh::Headers> {
        match self {
            Self::Classic(_) => None,
            Self::TwoCbh(h) => Some(h),
        }
    }

    /// Total record slots, including deleted and guiding text entries.
    pub fn records(&self) -> u32 {
        match self {
            Self::Classic(h) => h.records(),
            Self::TwoCbh(h) => h.games(),
        }
    }
}

/// Match a decoded entity's first field (surname or title).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameMatch {
    /// Full, case-sensitive Unicode text equality.
    Exact,
    /// Case-sensitive Unicode text prefix.
    Prefix,
}

/// Generation-neutral entity access. Explicit format access remains available.
#[derive(Clone, Copy, Debug)]
pub struct EntitySource<'a> {
    db: &'a Database,
}

impl<'a> EntitySource<'a> {
    /// Classic wire-level entity access, if applicable.
    pub fn as_classic(&self) -> Option<&'a Entities> {
        match &self.db.backend {
            Backend::Classic(c) => Some(&c.entities),
            _ => None,
        }
    }

    /// 2CBH wire-level entity access, if applicable.
    pub fn as_twocbh(&self) -> Option<&'a cbvault_format::twocbh::Entities> {
        match &self.db.backend {
            Backend::TwoCbh(t) => Some(&t.entities),
            _ => None,
        }
    }

    /// Resolve a display name across generations and I/O modes.
    /// Missing entities return a blank name.
    pub fn name(&self, entity: Entity, id: i64) -> Result<EntityName<'a>> {
        match &self.db.backend {
            Backend::Classic(c) => match u32::try_from(id) {
                Ok(id) => EntityName::classic_from_entity(&c.entities, entity, id),
                Err(_) => Ok(EntityName::blank()),
            },
            Backend::TwoCbh(t) => {
                let e = &t.entities;
                let (last, first) = match entity {
                    Entity::Player | Entity::Annotator => e.player_name(id)?.unwrap_or_default(),
                    Entity::Tournament => e.tournament_name(id)?.unwrap_or_default(),
                    Entity::Source => (e.source_name(id)?.unwrap_or_default(), "".into()),
                    Entity::Team => (e.team_name(id)?.unwrap_or_default(), "".into()),
                };
                Ok(EntityName::from_native(last, first))
            }
        }
    }

    /// Find every matching entity ID, sorted and deduplicated. Queries use
    /// decoded text, not raw code-page bytes. Blank queries match nothing.
    /// First access builds a per-kind index. Warm lookup locates the matching
    /// range in logarithmic time, plus materializing and ordering its IDs.
    pub fn find(&self, entity: Entity, query: &str, mode: NameMatch) -> Result<EntityIdSet> {
        if query.is_empty() {
            return Ok(EntityIdSet::default());
        }
        let prefix = mode == NameMatch::Prefix;
        match &self.db.backend {
            Backend::Classic(c) => c.entities.lookup_id_set(entity, query, prefix),
            Backend::TwoCbh(t) => {
                use cbvault_format::twocbh::entities::{PLAYER, SOURCE, TEAM, TOURNAMENT};
                let (slot, typ) = match entity {
                    Entity::Player | Entity::Annotator => (0, PLAYER),
                    Entity::Tournament => (1, TOURNAMENT),
                    Entity::Source => (2, SOURCE),
                    Entity::Team => (3, TEAM),
                };
                let cache = &t.name_indices[slot];
                if cache.index.get().is_none() {
                    let _guard = cache.build.lock().unwrap_or_else(|e| e.into_inner());
                    if cache.index.get().is_none() {
                        let cap = t.entities.stored_count(typ).max(0) as usize;
                        let path = &self.db.members.players;
                        let mut index = namebase::KeyTable::with_capacity(cap, path)?;
                        t.entities.visit_names(typ, |id, first, _| index.add(id, first, path))?;
                        index.sort();
                        let _ = cache.index.set(index);
                    }
                }
                let index = cache.index.get().expect("index initialized");
                Ok(index.find_id_set(query.as_bytes(), prefix))
            }
        }
    }
}

/// A read-only view of one ChessBase database.
///
/// Keep companion files immutable while the database and borrowed views
/// exist. Positioned I/O avoids mapped-file faults but not inconsistent
/// cross-file results during external editing.
///
/// A `Database` holds no writable handle on anything and creates, modifies and
/// deletes nothing in the set's directory: every file is opened for reading
/// only, and the moves and annotation files are not opened at all until
/// something asks for a game. Two operations therefore stay honest by
/// construction — a game list never touches `.cbg`, and a conversion that does
/// not want annotations never touches `.cba`, which is 209 MB on the reference
/// set. Both are asserted by tests rather than merely intended.
///
/// ```no_run
/// use cbvault::bridge::{Database, GameRef, GameSink};
///
/// struct Counted(u64);
/// impl GameSink for Counted {
///     fn game(&mut self, _: GameRef<'_>) { self.0 += 1; }
/// }
///
/// let db = Database::open("Mega Database 2025/Mega Database 2025")?;
/// let mut sink = Counted(0);
/// cbvault::bridge::for_each_game(&db, &mut sink)?;
/// # Ok::<(), cbvault::bridge::Error>(())
/// ```
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
enum Backend {
    Classic(ClassicBackend),
    TwoCbh(TwoCbhBackend),
}

#[derive(Debug)]
struct ClassicBackend {
    headers: CbhHeaders,
    entities: Entities,
    wide: Option<Wide>,
    flags: Option<Flags>,
    cbj: std::sync::OnceLock<cbvault_format::cbh::cbj::Cbj>,
    moves: std::sync::OnceLock<DbFile>,
    annotations: std::sync::OnceLock<Annotations>,
}

#[derive(Debug, Default)]
struct NativeNameCache {
    index: std::sync::OnceLock<namebase::KeyTable<i64>>,
    build: std::sync::Mutex<()>,
}

#[derive(Debug)]
struct TwoCbhBackend {
    name_indices: [NativeNameCache; 4],
    headers: cbvault_format::twocbh::Headers,
    entities: cbvault_format::twocbh::Entities,
    moves: std::sync::OnceLock<cbvault_format::twocbh::Segment>,
    #[allow(dead_code)]
    annotations: std::sync::OnceLock<Option<cbvault_format::twocbh::Segment>>,
}

/// A read-only view of one ChessBase database.
#[derive(Debug)]
pub struct Database {
    /// The base path every member of the set shares, extension included.
    base: PathBuf,
    /// Which generation the set is.
    generation: Generation,
    /// The files that were found.
    members: Members,
    backend: Backend,
    read_mode: ReadMode,
    legacy_codepage: cbvault_format::codepage::CodePage,
    #[cfg(feature = "portable-source")]
    source: Option<CompanionSet>,
    pub(crate) query_names: crate::query::names::NameCache,
}

impl Database {
    /// Opens the set `path` names — its base name with no extension, or any one
    /// of its member files, in any case.
    pub fn open(path: impl AsRef<Path>) -> Result<Database> {
        Self::open_with_mode(path, ReadMode::from_environment())
    }

    /// Open with a per-database policy, including lazy companion opens on
    /// worker threads. Does not mutate environment variables.
    pub fn open_with_mode(path: impl AsRef<Path>, read_mode: ReadMode) -> Result<Database> {
        Self::open_with_codepage(path, read_mode, cbvault_format::codepage::CodePage::WESTERN)
    }

    /// Open with an explicit legacy fallback; all valid UTF-8 remains UTF-8.
    pub fn open_with_codepage(
        path: impl AsRef<Path>,
        read_mode: ReadMode,
        codepage: cbvault_format::codepage::CodePage,
    ) -> Result<Database> {
        let path = path.as_ref();
        let stem = stem_of(path);
        match generation_of(path) {
            Generation::Classic => Self::open_classic(stem, read_mode, codepage),
            Generation::TwoCbh => Self::open_twocbh(stem, read_mode, codepage),
            Generation::Unknown => {
                if sibling(&stem, ".cbh").exists() && sibling(&stem, ".2cbh").exists() {
                    Err(Error::corrupt(&stem, 0, "both classic and 2CBH exist: pass an explicit .cbh or .2cbh path"))
                } else {
                    Err(Error::MissingFile { path: sibling(&stem, ".cbh"), role: Role::Headers })
                }
            }
        }
    }

    fn open_classic(
        stem: PathBuf,
        read_mode: ReadMode,
        codepage: cbvault_format::codepage::CodePage,
    ) -> Result<Database> {
        for (ext, role) in MANDATORY {
            let path = sibling(&stem, ext);
            if path.symlink_metadata().is_err() {
                return Err(Error::MissingFile { path, role });
            }
        }

        let headers = CbhHeaders::open_path_with_mode(sibling(&stem, ".cbh"), read_mode)?;
        let entities = Entities::from_wire(
            cbvault_format::cbh::Entities::open_with_mode(&stem, read_mode)?.with_codepage(codepage),
        );
        let wide = Wide::open_auto_with_mode(&stem, read_mode)?;
        let flags = match Flags::open_path_with_mode(sibling(&stem, ".flags"), read_mode) {
            Ok(flags) => Some(flags),
            Err(Error::MissingFile { .. }) => None,
            Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let members = Members {
            headers: sibling(&stem, ".cbh"),
            moves: sibling(&stem, ".cbg"),
            annotations: sibling(&stem, ".cba"),
            players: sibling(&stem, ".cbp"),
            tournaments: sibling(&stem, ".cbt"),
            annotators: sibling(&stem, ".cbc"),
            sources: sibling(&stem, ".cbs"),
            wide: present(&stem, ".cbj"),
            teams: entities.team_count().gt(&0).then(|| sibling(&stem, ".cbe")),
            flags: flags.as_ref().map(|_| sibling(&stem, ".flags")),
            tournament_tree: present(&stem, ".cbtt"),
            cross_table: present(&stem, ".cbl"),
        };
        Ok(Database {
            base: stem,
            read_mode,
            legacy_codepage: codepage,
            query_names: Default::default(),
            #[cfg(feature = "portable-source")]
            source: None,
            generation: Generation::Classic,
            members,
            backend: Backend::Classic(ClassicBackend {
                headers,
                entities,
                wide,
                flags,
                cbj: std::sync::OnceLock::new(),
                moves: std::sync::OnceLock::new(),
                annotations: std::sync::OnceLock::new(),
            }),
        })
    }

    fn open_twocbh(
        stem: PathBuf,
        read_mode: ReadMode,
        codepage: cbvault_format::codepage::CodePage,
    ) -> Result<Database> {
        for (ext, role) in MANDATORY_2CBH {
            let path = sibling(&stem, ext);
            if path.symlink_metadata().is_err() {
                return Err(Error::MissingFile { path, role });
            }
        }

        let headers = cbvault_format::twocbh::Headers::open_path_with_mode(sibling(&stem, ".2cbh"), read_mode)?;
        let entities =
            cbvault_format::twocbh::Entities::new(DbFile::open_with_mode(sibling(&stem, ".2lid"), read_mode)?)?;
        let members = Members {
            headers: sibling(&stem, ".2cbh"),
            moves: sibling(&stem, ".2cbg"),
            annotations: sibling(&stem, ".2cba"),
            players: sibling(&stem, ".2lid"),
            tournaments: sibling(&stem, ".2lid"),
            annotators: sibling(&stem, ".2lid"),
            sources: sibling(&stem, ".2lid"),
            wide: None,
            teams: present(&stem, ".2lid"),
            flags: None,
            tournament_tree: present(&stem, ".2lgd"),
            cross_table: present(&stem, ".2lcd"),
        };
        Ok(Database {
            base: stem,
            read_mode,
            legacy_codepage: codepage,
            query_names: Default::default(),
            #[cfg(feature = "portable-source")]
            source: None,
            generation: Generation::TwoCbh,
            members,
            backend: Backend::TwoCbh(TwoCbhBackend {
                name_indices: std::array::from_fn(|_| NativeNameCache::default()),
                headers,
                entities,
                moves: std::sync::OnceLock::new(),
                annotations: std::sync::OnceLock::new(),
            }),
        })
    }

    /// Explicit legacy fallback associated with this immutable source.
    pub fn legacy_codepage(&self) -> cbvault_format::codepage::CodePage {
        self.legacy_codepage
    }

    /// Requested I/O policy, not a guarantee that the platform maps files.
    pub fn read_mode(&self) -> ReadMode {
        self.read_mode
    }

    /// The base path the set's members share, without an extension.
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// Which generation the set is written in.
    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// The files of the set, and which optional members were found.
    pub fn members(&self) -> &Members {
        &self.members
    }

    /// Records in the header file, guiding texts and deleted games included.
    pub fn records(&self) -> u32 {
        match &self.backend {
            Backend::Classic(c) => c.headers.records(),
            Backend::TwoCbh(t) => t.headers.games(),
        }
    }

    /// Header index of the actual generation; unlike `headers_file`,
    /// this never panics when the database is 2CBH.
    pub fn header_source(&self) -> HeaderSource<'_> {
        match &self.backend {
            Backend::Classic(c) => HeaderSource::Classic(&c.headers),
            Backend::TwoCbh(t) => HeaderSource::TwoCbh(&t.headers),
        }
    }

    /// Entity store of the actual generation, with unified name resolution.
    pub fn entity_source(&self) -> EntitySource<'_> {
        EntitySource { db: self }
    }

    // Internal classic-only conversion path: mismatch is an error, not a panic.
    fn require_classic_entities(&self) -> Result<&Entities> {
        self.entity_source()
            .as_classic()
            .ok_or_else(|| Error::corrupt(&self.base, 0, "classic conversion requires classic entities"))
    }

    /// The 64-bit offsets of a set whose moves or annotations pass 4 GiB, when
    /// it has a `.cbj` and the index was opened.
    pub fn wide(&self) -> Option<&Wide> {
        match &self.backend {
            Backend::Classic(c) => c.wide.as_ref(),
            Backend::TwoCbh(_) => None,
        }
    }

    /// The Top Games bits, when the set has a `.flags` file.
    pub fn flags(&self) -> Option<&Flags> {
        match &self.backend {
            Backend::Classic(c) => c.flags.as_ref(),
            Backend::TwoCbh(_) => None,
        }
    }

    /// Full `.cbj` companion reader when classic `.cbj` is present.
    /// A present but malformed companion is an error, not an absent file.
    pub fn cbj(&self) -> Result<Option<&cbvault_format::cbh::cbj::Cbj>> {
        match &self.backend {
            Backend::Classic(c) => {
                if let Some(wide) = c.wide.as_ref() {
                    return Ok(Some(wide.cbj()));
                }
                if self.members.wide.is_none() {
                    return Ok(None);
                }
                if let Some(cbj) = c.cbj.get() {
                    return Ok(Some(cbj));
                }
                #[cfg(feature = "portable-source")]
                let cbj = if let Some(source) = &self.source {
                    cbvault_format::cbh::cbj::Cbj::from_file(source.required(".cbj", Role::Optional)?)?
                } else {
                    cbvault_format::cbh::cbj::Cbj::open_with_mode(&self.base, self.read_mode)?
                };
                #[cfg(not(feature = "portable-source"))]
                let cbj = cbvault_format::cbh::cbj::Cbj::open_with_mode(&self.base, self.read_mode)?;
                let _ = c.cbj.set(cbj);
                Ok(c.cbj.get())
            }
            Backend::TwoCbh(_) => Ok(None),
        }
    }

    /// The moves file, opened on the first request for a game and shared by
    /// every later one.
    pub(crate) fn moves(&self) -> Result<&DbFile> {
        match &self.backend {
            Backend::Classic(c) => {
                if let Some(file) = c.moves.get() {
                    return Ok(file);
                }
                #[cfg(feature = "portable-source")]
                let file = if let Some(source) = &self.source {
                    source.required(".cbg", Role::Moves)?
                } else {
                    DbFile::open_with_mode(self.members.moves.clone(), self.read_mode)?
                };
                #[cfg(not(feature = "portable-source"))]
                let file = DbFile::open_with_mode(self.members.moves.clone(), self.read_mode)?;
                Ok(c.moves.get_or_init(|| file))
            }
            Backend::TwoCbh(_) => {
                let seg = self.moves_segment()?;
                Ok(seg.db_file())
            }
        }
    }

    /// The 2CBH moves segment.
    pub(crate) fn moves_segment(&self) -> Result<&cbvault_format::twocbh::Segment> {
        match &self.backend {
            Backend::Classic(_) => Err(Error::corrupt(&self.base, 0, "not a 2CBH database")),
            Backend::TwoCbh(t) => {
                if let Some(s) = t.moves.get() {
                    return Ok(s);
                }
                #[cfg(feature = "portable-source")]
                let s = if let Some(source) = &self.source {
                    cbvault_format::twocbh::Segment::from_file(source.required(".2cbg", Role::Moves)?)?
                } else {
                    cbvault_format::twocbh::Segment::open_with_mode(self.members.moves.clone(), self.read_mode)?
                };
                #[cfg(not(feature = "portable-source"))]
                let s = cbvault_format::twocbh::Segment::open_with_mode(self.members.moves.clone(), self.read_mode)?;
                Ok(t.moves.get_or_init(|| s))
            }
        }
    }

    /// The annotation file, opened on the first request for annotations.
    pub(crate) fn annotations(&self) -> Result<&Annotations> {
        match &self.backend {
            Backend::Classic(c) => {
                if let Some(file) = c.annotations.get() {
                    return Ok(file);
                }
                #[cfg(feature = "portable-source")]
                let file = if let Some(source) = &self.source {
                    Annotations::from_file(source.required(".cba", Role::Annotations)?)
                } else {
                    Annotations::open_with_mode(&self.base, self.read_mode)?
                };
                #[cfg(not(feature = "portable-source"))]
                let file = Annotations::open_with_mode(&self.base, self.read_mode)?;
                Ok(c.annotations.get_or_init(|| file))
            }
            Backend::TwoCbh(_) => Err(Error::corrupt(&self.base, 0, "classic annotations not supported on 2CBH")),
        }
    }

    /// The 2CBH annotations segment, if present.
    #[allow(dead_code)]
    pub(crate) fn annotations_segment(&self) -> Result<Option<&cbvault_format::twocbh::Segment>> {
        match &self.backend {
            Backend::Classic(_) => Ok(None),
            Backend::TwoCbh(t) => {
                if let Some(opt) = t.annotations.get() {
                    return Ok(opt.as_ref());
                }
                #[cfg(feature = "portable-source")]
                if let Some(source) = &self.source {
                    let seg = source.optional(".2cba").map(cbvault_format::twocbh::Segment::from_file).transpose()?;
                    let _ = t.annotations.set(seg);
                    return Ok(t.annotations.get().and_then(|o| o.as_ref()));
                }
                let path = self.members.annotations.clone();
                let seg = if path.exists() {
                    Some(cbvault_format::twocbh::Segment::open_with_mode(path, self.read_mode)?)
                } else {
                    None
                };
                let _ = t.annotations.set(seg);
                Ok(t.annotations.get().and_then(|o| o.as_ref()))
            }
        }
    }
}

/// The path `ext` appended to `stem` when the set has that member.
fn present(stem: &Path, ext: &str) -> Option<PathBuf> {
    let path = sibling(stem, ext);
    path.symlink_metadata().is_ok().then_some(path)
}

impl std::fmt::Debug for HeaderRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeaderRef")
            .field("id", &self.id)
            .field("white", &String::from_utf8_lossy(self.white.last()))
            .field("black", &String::from_utf8_lossy(self.black.last()))
            .field("event", &String::from_utf8_lossy(self.event.last()))
            .finish()
    }
}

/// Full decoded metadata for one record (`Game`, `Text`, or `Analysis`).
#[derive(Clone, Debug, PartialEq)]
pub struct GameMetadata {
    /// 1-based record id.
    pub id: u32,
    /// Record kind (`Game`, `Text`, `Analysis`, `Unknown`).
    pub kind: RecordKind,
    /// Whether the record is marked deleted.
    pub is_deleted: bool,
    /// Resolved white player record.
    pub white: Option<cbvault_format::game::Player>,
    /// Resolved black player record.
    pub black: Option<cbvault_format::game::Player>,
    /// Resolved tournament record.
    pub tournament: Option<cbvault_format::game::Tournament>,
    /// Resolved source record.
    pub source: Option<cbvault_format::game::Source>,
    /// Resolved annotator name.
    pub annotator: Option<String>,
    /// Author of a native analysis or guiding text record.
    pub author: Option<cbvault_format::game::Player>,
    /// Resolved native analysis title, separate from localized game tags.
    pub analysis_title: Option<String>,
    /// Resolved white team record.
    pub white_team: Option<cbvault_format::game::Team>,
    /// Resolved black team record.
    pub black_team: Option<cbvault_format::game::Team>,
    /// Localized game tags / titles (2CBH `.2lid` container 5).
    pub game_tags: Vec<cbvault_format::game::GameTagEntry>,
    /// Stable 64-bit `GameId` (when present).
    pub game_id: Option<u64>,
    /// Beauty score (2CBH).
    pub beauty: Option<u64>,
    /// Creation timestamp (2CBH).
    pub created_timestamp: Option<u64>,
    /// Top-game flags from `.flags` (classic).
    pub top_game: Option<u8>,
    /// Played date.
    pub played_date: cbvault_format::game::Date,
    /// Game result.
    pub result: cbvault_format::game::GameResult,
    /// ECO code.
    pub eco: cbvault_format::game::Eco,
    /// Round and sub-round.
    pub round: (i32, i32),
    /// White rating.
    pub white_elo: i32,
    /// Black rating.
    pub black_elo: i32,
    /// Byte offset in `.cbg`/`.2cbg`.
    pub moves_offset: u64,
    /// Byte offset in `.cba`/`.2cba`.
    pub annotations_offset: u64,
}

impl Default for GameMetadata {
    fn default() -> Self {
        Self {
            id: 0,
            kind: RecordKind::Unknown(0),
            is_deleted: false,
            white: None,
            black: None,
            tournament: None,
            source: None,
            annotator: None,
            author: None,
            analysis_title: None,
            white_team: None,
            black_team: None,
            game_tags: Vec::new(),
            game_id: None,
            beauty: None,
            created_timestamp: None,
            top_game: None,
            played_date: cbvault_format::game::Date::default(),
            result: cbvault_format::game::GameResult::Line,
            eco: cbvault_format::game::Eco::None,
            round: (0, 0),
            white_elo: 0,
            black_elo: 0,
            moves_offset: 0,
            annotations_offset: 0,
        }
    }
}

/// One game header with resolved names across both formats and I/O modes.
#[derive(Clone)]
pub struct HeaderRef<'a> {
    /// The record's id in `.cbh`.
    pub id: u32,
    /// The header record as stored.
    pub header: GameHeaderRef<'a>,
    /// The white player: a last name and a forename, in one record.
    pub white: EntityName<'a>,
    /// The black player.
    pub black: EntityName<'a>,
    /// The tournament: a title, and a place in [`HeaderRef::site`].
    pub event: EntityName<'a>,
    /// The tournament's place.
    pub site: EntityName<'a>,
    /// The game's annotator, or a blank name.
    pub annotator: EntityName<'a>,
    /// The game's source, or a blank name.
    pub source: EntityName<'a>,
}

/// What a walk over the headers of a database met.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeaderStats {
    /// Game records handed to the caller.
    pub games: u64,
    /// Guiding texts skipped: records that hold text, not a game.
    pub texts: u64,
    /// Records marked deleted.
    pub deleted: u64,
    /// Records past the last game, which the format has no kind for.
    pub unknown: u64,
}

impl Default for Records<'_> {
    fn default() -> Records<'static> {
        Records::Mapped(&[])
    }
}

/// The records of a batch, borrowed from the memory map where there is one.
enum Records<'db> {
    Mapped(&'db [u8]),
    Owned(Vec<u8>),
}

impl Records<'_> {
    /// The `index`th record of the batch, which starts at id `first`.
    fn get(&self, first: u32, index: u32) -> Option<GameHeader> {
        let at = index as usize * 46;
        let bytes: &[u8; 46] = self.as_slice().get(at..at + 46)?.try_into().ok()?;
        Some(GameHeader::from_bytes(first + index, bytes))
    }

    /// The batch's bytes.
    fn as_slice(&self) -> &[u8] {
        match self {
            Records::Mapped(slice) => slice,
            Records::Owned(bytes) => bytes,
        }
    }
}

/// How many records one list step reads: 8,192 records are 376 KB, the batch
/// the replay and export paths read at too.
const LIST_BATCH: u32 = 8192;

/// The name of one entity kind, remembered from the record before, so a list
/// resolves a name once per *run* of games rather than once per game.
///
/// On the reference database consecutive records repeat the same tournament in
/// 99.0 % of steps, the same annotator in 98.5 % and the same source in 98.2 %;
/// the two players repeat in 4.2 % and 0.25 % of steps, so those two are looked
/// up every time. One remembered id per field is six words of state and turns
/// three of the five lookups per record into a comparison.
#[derive(Debug)]
struct Memo<'db> {
    white: Option<(i64, EntityName<'db>)>,
    black: Option<(i64, EntityName<'db>)>,
    event: Option<(i64, EntityName<'db>)>,
    annotator: Option<(i64, EntityName<'db>)>,
    source: Option<(i64, EntityName<'db>)>,
}

impl<'db> Memo<'db> {
    /// A memo with nothing remembered yet.
    fn new() -> Memo<'db> {
        Memo { white: None, black: None, event: None, annotator: None, source: None }
    }

    /// The name of `entity` at `id`, remembered from the last call.
    ///
    /// The remembered name borrows the same mapped namebase, so it stays valid
    /// for as long as the database does; nothing is re-read and nothing is
    /// allocated on a hit.
    fn resolve(&mut self, entities: &EntitySource<'db>, entity: Entity, id: i64) -> Result<EntityName<'db>> {
        let slot = match (entity, id) {
            (Entity::Player, _) if self.white.as_ref().is_some_and(|(seen, _)| *seen == id) => &mut self.white,
            (Entity::Player, _) if self.black.as_ref().is_some_and(|(seen, _)| *seen == id) => &mut self.black,
            (Entity::Player, _) => &mut self.white,
            (Entity::Tournament, _) => &mut self.event,
            (Entity::Annotator, _) => &mut self.annotator,
            _ => &mut self.source,
        };
        if let Some((seen, name)) = slot.as_ref()
            && *seen == id
        {
            return Ok(name.clone());
        }
        let name = entities.name(entity, id)?;
        *slot = Some((id, name.clone()));
        Ok(name)
    }
}

/// An iterator over the game headers of a database, with the entity names each
/// record's ids resolve to.
///
/// It reads the header file and the namebases and nothing else: the moves file
/// is never opened, and neither are the annotations. Records that are not games
/// — guiding texts, records marked deleted, records past the last game — are
/// skipped, and counted in the [`HeaderStats`] the bulk walk reports.
///
/// Header windows are bounded. Names borrow mapped bytes or retain owned
/// storage where necessary; no move or annotation payload is read.
/// Use [`Headers::try_for_each`] to propagate errors.
pub struct Headers<'db> {
    db: &'db Database,
    /// The id of the next record to read.
    at: u32,
    /// The last id of the set.
    last: u32,
    /// The records of the current batch.
    batch: Records<'db>,
    /// The first id in `batch`.
    batch_first: u32,
    /// How many records `batch` holds.
    batch_len: u32,
    /// The next index within `batch`.
    index: u32,
    memo: Memo<'db>,
    stats: HeaderStats,
    exhausted: bool,
}

impl<'db> Headers<'db> {
    /// The iterator over `db`'s games, starting at the first record.
    pub fn new(db: &'db Database) -> Headers<'db> {
        Headers {
            db,
            at: 1,
            last: db.records(),
            batch: Records::Owned(Vec::new()),
            batch_first: 1,
            batch_len: 0,
            index: 0,
            memo: Memo::new(),
            stats: HeaderStats::default(),
            exhausted: false,
        }
    }

    /// What the walk has met so far.
    pub fn stats(&self) -> HeaderStats {
        self.stats
    }

    /// How many games the walk has handed over so far.
    pub fn count(&self) -> u64 {
        self.stats.games
    }

    /// The whole list, in order, through `f`, which may fail: the fallible
    /// bulk form, for a caller that wants the typed error rather than
    /// [`Iterator::for_each`]'s silence.
    pub fn try_for_each(&mut self, mut f: impl FnMut(HeaderRef<'db>) -> Result<()>) -> Result<HeaderStats> {
        for header in self.by_ref() {
            f(header?)?;
        }
        Ok(self.stats)
    }

    /// Reads the next batch of records, borrowing when mapped.
    fn fill(&mut self) -> Result<()> {
        let count = LIST_BATCH.min(self.last - self.at + 1);
        let source = self.db.header_source();
        let stride = match &source {
            HeaderSource::Classic(_) => 46,
            HeaderSource::TwoCbh(_) => cbvault_format::twocbh::RECORD_SIZE,
        };
        let bytes = count as usize * stride;
        let at = u64::from(self.at) * stride as u64;
        // A revision-6 `.2cbh` is not packed 192-byte records, so only
        // `mapped_records` may borrow its mapping.
        let mapped = match &source {
            HeaderSource::Classic(h) => h.db_file().slice_at(at, bytes),
            HeaderSource::TwoCbh(h) => h.mapped_records(self.at, count),
        };
        let batch = match mapped {
            Some(slice) => Records::Mapped(slice),
            None => {
                let mut owned = match std::mem::take(&mut self.batch) {
                    Records::Owned(bytes) => bytes,
                    Records::Mapped(_) => Vec::new(),
                };
                owned.resize(bytes, 0);
                let read = match source {
                    HeaderSource::Classic(h) => h.read_records(self.at, count, &mut owned)?,
                    HeaderSource::TwoCbh(h) => h.read_records(self.at, count, &mut owned)?,
                };
                if read != count {
                    return Err(Error::corrupt(self.db.base(), at, "short header window"));
                }
                Records::Owned(owned)
            }
        };
        self.batch = batch;
        self.batch_first = self.at;
        self.batch_len = count;
        self.index = 0;
        if self.at.saturating_add(count - 1) == self.last {
            self.exhausted = true;
        } else {
            self.at += count;
        }
        Ok(())
    }
}

impl<'db> Headers<'db> {
    fn resolve(&mut self, header: GameHeaderRef<'db>) -> Result<HeaderRef<'db>> {
        let entities = self.db.entity_source();
        let white = self.memo.resolve(&entities, Entity::Player, header.white())?;
        let black = self.memo.resolve(&entities, Entity::Player, header.black())?;
        let (event, site) = self.memo.resolve(&entities, Entity::Tournament, header.tournament())?.split();
        let annotator = self.memo.resolve(&entities, Entity::Annotator, header.annotator())?;
        let source = self.memo.resolve(&entities, Entity::Source, header.source())?;
        Ok(HeaderRef { id: header.id(), header, white, black, event, site, annotator, source })
    }
}

impl<'db> Iterator for Headers<'db> {
    type Item = Result<HeaderRef<'db>>;

    /// The next game, or `None` at the end of the set.
    ///
    /// Nothing that is not a game is yielded: a guiding text, a record marked
    /// deleted and a record past the last game are passed over and tallied in
    /// [`Headers::stats`], which is what makes the difference between
    /// [`Database::records`] and [`Database::game_count`] the number a caller
    /// reports.
    fn next(&mut self) -> Option<Result<HeaderRef<'db>>> {
        loop {
            if self.index >= self.batch_len {
                if self.exhausted || self.at > self.last {
                    return None;
                }
                if let Err(e) = self.fill() {
                    self.exhausted = true;
                    self.index = self.batch_len;
                    return Some(Err(e));
                }
            }
            let index = self.index;
            self.index += 1;
            let id = self.batch_first + index;
            let header = match self.db.generation() {
                Generation::Classic => self.batch.get(self.batch_first, index).map(GameHeaderRef::from),
                Generation::TwoCbh => {
                    use cbvault_format::twocbh::{GameHeader, RECORD_SIZE};
                    let at = index as usize * RECORD_SIZE;
                    self.batch
                        .as_slice()
                        .get(at..at + RECORD_SIZE)
                        .and_then(|b| <&[u8; RECORD_SIZE]>::try_from(b).ok())
                        .map(|b| GameHeaderRef::from(GameHeader::from_bytes(id, b)))
                }
                Generation::Unknown => None,
            };
            let Some(header) = header else {
                self.exhausted = true;
                self.index = self.batch_len;
                return Some(Err(Error::NoSuchGame { id }));
            };
            if header.is_deleted() {
                self.stats.deleted += 1;
                continue;
            }
            match header.kind() {
                RecordKind::Game => {}
                RecordKind::Text => {
                    self.stats.texts += 1;
                    continue;
                }
                RecordKind::Analysis | RecordKind::Unknown(_) => {
                    self.stats.unknown += 1;
                    continue;
                }
            }
            let resolved = self.resolve(header);
            match resolved {
                Ok(item) => {
                    self.stats.games += 1;
                    return Some(Ok(item));
                }
                Err(e) => return Some(Err(e)),
            }
        }
    }
}

impl Database {
    /// Every game of the database, as a list of headers with their resolved names.
    ///
    /// Nothing but the header file and the namebases is read. The moves file is
    /// never opened — asserted by a test that instruments this module's open path
    /// and, independently, by one that renames `.cbg` away before listing — so the
    /// cost of a list is a sequential pass over `.cbh` and a few name lookups per
    /// record. Over the reference database (11,149,379 games) that is a 513 MB scan.
    pub fn headers(&self) -> Headers<'_> {
        Headers::new(self)
    }

    /// The number of records that are games — not guiding texts, not marked
    /// deleted, not past the last game.
    ///
    /// This is a scan of the header file, so it costs a pass over `.cbh` rather
    /// than a field read; the count the file states for free is
    /// [`Database::records`]. Only a caller that needs the exact number for a
    /// report should pay for it.
    pub fn game_count(&self) -> Result<u64> {
        search::count_games(self)
    }

    /// The header record of game `id`, borrowed from the mapped `.cbh` with no copy
    /// and no allocation.
    pub fn header_ref(&self, id: u32) -> Result<GameHeaderRef<'_>> {
        if id == 0 || id > self.records() {
            return Err(Error::NoSuchGame { id });
        }
        match &self.backend {
            Backend::Classic(c) => {
                let at = u64::from(id) * 46;
                if let Some(bytes) =
                    c.headers.db_file().slice_at(at, 46).and_then(|slice| <&[u8; 46]>::try_from(slice).ok())
                {
                    Ok(GameHeaderRef::from(cbvault_format::cbh::GameHeaderRef::from_bytes(id, bytes)))
                } else {
                    Ok(GameHeaderRef::from(c.headers.record(id)?))
                }
            }
            Backend::TwoCbh(t) => {
                let header = t.headers.record(id)?;
                Ok(GameHeaderRef::from(header))
            }
        }
    }

    /// The byte offset of `header`'s move record, in `.cbg`.
    pub fn move_offset(&self, header: &GameHeaderRef<'_>) -> Result<u64> {
        if let Some(h) = header.as_classic() {
            self.offset_of(h.id(), h.moves_offset(), h.annotations_offset())
        } else {
            Ok(header.moves_offset())
        }
    }

    /// Resolved annotation byte offset, including a zero low word in a
    /// classic wide record. Zero means no annotation only after resolution.
    pub fn annotation_offset(&self, header: &GameHeaderRef<'_>) -> Result<u64> {
        if let Some(h) = header.as_classic()
            && let Some(wide) = self.wide()
        {
            return Ok(wide.offsets(h.id(), (h.moves_offset(), h.annotations_offset()))?.1);
        }
        Ok(header.annotations_offset())
    }

    /// The byte offset of a game whose record holds the 32-bit offsets `short`.
    ///
    /// A set whose `.cbg` passes 4 GiB keeps the real offsets in `.cbj`, and a
    /// record whose `.cbj` entry disagrees with the 32-bit ones is a corrupt record
    /// rather than a guess — the same rule the batch and the PGN export follow.
    pub fn offset_of(&self, id: u32, moves: u32, annotations: u32) -> Result<u64> {
        let short = (moves, annotations);
        Ok(match self.wide() {
            Some(wide) => wide.offsets(id, short)?.0,
            None => u64::from(short.0),
        })
    }

    /// One game: its header, its `moves2` main line in `buf`, its position keys if
    /// `buf` was told to keep them, its resolved names, and — on request — its
    /// annotations.
    ///
    /// The `GameRef` borrows both the database and `buf`, so it is valid until the
    /// next call with the same buffer, and a caller that wants to keep a game copies
    /// what it needs out of it. The moves are exactly the ones
    /// [`for_each_game`] hands a sink for the same id, so this is a read of one
    /// game and not a second decoder.
    ///
    /// ```no_run
    /// use cbvault::bridge::{Database, GameBuf};
    ///
    /// let db = Database::open("Mega Database 2025/Mega Database 2025")?;
    /// let mut buf = GameBuf::new();
    /// let game = db.game(1, &mut buf)?;
    /// println!("{} moves for {}", game.moves.len(), game.white);
    /// # Ok::<(), cbvault::bridge::Error>(())
    /// ```
    pub fn game<'a>(&'a self, id: u32, buf: &'a mut GameBuf) -> Result<GameRef<'a>> {
        self.game_with(id, buf, buf.wants_annotations())
    }

    /// [`Database::game`], with the annotations asked for or not by the call rather
    /// than by the buffer. A single-game read is what a game view uses, so this is
    /// the shape that answers "show me this game with its comments".
    pub fn game_with<'a>(&'a self, id: u32, buf: &'a mut GameBuf, want_annotations: bool) -> Result<GameRef<'a>> {
        let header = self.header_ref(id)?;
        self.game_with_header(header, buf, want_annotations)
    }

    // The streaming reader already has a validated header. Do not read it
    // again (particularly costly when mmap is disabled).
    fn game_with_header<'a>(
        &'a self,
        header: GameHeaderRef<'a>,
        buf: &'a mut GameBuf,
        want_annotations: bool,
    ) -> Result<GameRef<'a>> {
        let id = header.id();
        let at = self.move_offset(&header)?;
        // The positioned source may borrow reusable scratch during decoding;
        // restore it on both success and ordinary error. Mapped frames need
        // neither that scratch nor a second segment lookup.
        let decoded = match &self.backend {
            Backend::Classic(_) => {
                // Matched classic attribution favored the unified frame
                // reader and scratch restoration over duplicating the hot
                // path for mapped versus positioned access.
                let mut record = std::mem::take(&mut buf.move_scratch);
                let decoded = (|| -> Result<()> {
                    let bytes = convert::move_record(self.moves()?, at, &mut record)?;
                    let game = GameMoves::parse(&self.members.moves, bytes)?;
                    buf.walk(id, at, &game)?;
                    walk::resolve_names(&header, self.require_classic_entities()?, buf)
                })();
                buf.move_scratch = record;
                decoded
            }
            Backend::TwoCbh(_) => {
                let seg = self.moves_segment()?;
                if let Some(frame) = seg.mapped_record_view(at)? {
                    return self.game_from_native_frame(header, buf, want_annotations, frame);
                }
                let mut record = std::mem::take(&mut buf.move_scratch);
                let decoded = (|| -> Result<()> {
                    let frame = seg.record_view_into(at, &mut record)?;
                    self.decode_native_frame(&header, buf, frame)
                })();
                buf.move_scratch = record;
                decoded
            }
        };
        decoded?;
        buf.view(id, header, self, want_annotations)
    }

    // Shared decoding after the caller has validated a native frame. The
    // stream may obtain it from read-ahead; random access still reads exactly
    // the referenced record. No returned game borrows the move frame.
    fn game_from_native_frame<'a>(
        &'a self,
        header: GameHeaderRef<'a>,
        buf: &'a mut GameBuf,
        want_annotations: bool,
        frame: cbvault_format::twocbh::record::Record<'_>,
    ) -> Result<GameRef<'a>> {
        self.decode_native_frame(&header, buf, frame)?;
        buf.view(header.id(), header, self, want_annotations)
    }

    fn decode_native_frame(
        &self,
        header: &GameHeaderRef<'_>,
        buf: &mut GameBuf,
        frame: cbvault_format::twocbh::record::Record<'_>,
    ) -> Result<()> {
        let Backend::TwoCbh(t) = &self.backend else {
            return Err(Error::corrupt(self.base(), u64::from(header.id()), "native frame for classic database"));
        };
        let header = header
            .as_twocbh()
            .ok_or_else(|| Error::corrupt(self.base(), u64::from(header.id()), "classic header for native frame"))?;
        let game = cbvault_format::twocbh::moves::GameMoves::from_record(&self.members.moves, frame)?;
        buf.walk_v2(header.id(), header.moves_offset(), &game)?;
        walk::resolve_names_v2(header, &t.entities, buf)
    }

    /// Exports game `id` as a PGN string, using `buf`'s annotation preference.
    pub fn game_pgn(&self, id: u32, buf: &mut GameBuf) -> Result<String> {
        self.game_pgn_with(id, buf, buf.wants_annotations())
    }

    /// Exports game `id` as a complete PGN string: tags, movetext, and annotations
    /// when `want_annotations` is true.
    ///
    /// Formats both standard games with moves and historical move-less (score-only)
    /// games cleanly (emitting `[PlyCount "0"]` and the terminal result).
    pub fn game_pgn_with(&self, id: u32, buf: &mut GameBuf, want_annotations: bool) -> Result<String> {
        self.game_pgn_with_options(id, buf, want_annotations, crate::pgn::PgnOptions::default())
    }

    /// Exports game `id` as a complete PGN string with explicit [`crate::pgn::PgnOptions`].
    pub fn game_pgn_with_options(
        &self,
        id: u32,
        buf: &mut GameBuf,
        want_annotations: bool,
        options: crate::pgn::PgnOptions,
    ) -> Result<String> {
        self.game_pgn_view_with_options(id, buf, want_annotations, options).map(str::to_owned)
    }

    /// Borrows the checked PGN from the reusable game buffer, valid until its
    /// next mutation. Batch consumers can copy directly into their output
    /// buffer without allocating an intermediate owned game string.
    pub fn game_pgn_view_with_options<'b>(
        &self,
        id: u32,
        buf: &'b mut GameBuf,
        want_annotations: bool,
        options: crate::pgn::PgnOptions,
    ) -> Result<&'b str> {
        let header = self.header_ref(id)?;
        if !matches!(header.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), u64::from(id), format!("record {id} is not a game or analysis")));
        }
        let at = self.move_offset(&header)?;
        match &self.backend {
            Backend::Classic(_) => {
                let bytes = convert::move_record(self.moves()?, at, &mut buf.move_scratch)?;
                let game = GameMoves::parse(&self.members.moves, bytes)?;
                let anns = if want_annotations && self.annotation_offset(&header)? != 0 {
                    let h_ref = header.as_classic().expect("classic header");
                    Some(self.annotations()?.of_ref(&h_ref, self.wide(), &mut buf.annotation)?)
                } else {
                    None
                };
                let cbj_entry = if options.gui_tags {
                    match self.cbj()? {
                        Some(c) => {
                            c.checked_entry(id, (header.moves_offset() as u32, header.annotations_offset() as u32))?
                        }
                        None => None,
                    }
                } else {
                    None
                };
                let entities = self.require_classic_entities()?.wire();
                let writer = buf.pgn_writer.get_or_insert_with(|| Box::new(crate::pgn::PgnWriter::new()));
                writer.set_legacy_codepage(self.legacy_codepage);
                let h_ref = header.as_classic().expect("classic header");
                let rendered = writer
                    .render_game_with_options(&h_ref, entities, &game, anns.as_ref(), cbj_entry.as_ref(), options)
                    .map_err(|e| Error::corrupt(self.base(), u64::from(id), e.to_string()))?;
                Ok(rendered)
            }
            Backend::TwoCbh(t) => {
                let seg = self.moves_segment()?;
                let seg_rec = seg.record_view_into(at, &mut buf.move_scratch)?;
                let game = cbvault_format::twocbh::moves::GameMoves::from_record(&self.members.moves, seg_rec)?;
                let h = header.as_twocbh().expect("2cbh header");
                let anns_rec = if want_annotations && h.annotations_offset() != 0 {
                    let seg = self.annotations_segment()?.ok_or_else(|| {
                        Error::corrupt(
                            &self.members.annotations,
                            h.annotations_offset(),
                            "2CBA annotation frame referenced but file is missing",
                        )
                    })?;
                    Some(seg.record_view_into(h.annotations_offset(), &mut buf.annotation)?)
                } else {
                    None
                };
                let anns = anns_rec.map(cbvault_format::twocbh::Annotations::from_record);
                let writer = buf.pgn_writer.get_or_insert_with(|| Box::new(crate::pgn::PgnWriter::new()));
                writer.set_legacy_codepage(self.legacy_codepage);
                let rendered = writer
                    .render_game_v2_with_options(h, &t.entities, &game, anns.as_ref(), options)
                    .map_err(|e| Error::corrupt(self.base(), u64::from(id), e.to_string()))?;
                Ok(rendered)
            }
        }
    }

    /// Reads classic annotations for `id` with error recovery, returning the
    /// decoded prefix along with any item error encountered.
    pub fn classic_annotations_recoverable<'b>(
        &'b self,
        id: u32,
        scratch: &'b mut Vec<u8>,
    ) -> Result<(Option<cbvault_format::cbh::GameAnnotations<'b>>, Option<Error>)> {
        let header = self.header_ref(id)?;
        let Some(h_ref) = header.as_classic() else {
            return Ok((None, None));
        };
        if self.annotation_offset(&header)? == 0 {
            return Ok((None, None));
        }
        let (anns, err) = self.annotations()?.of_ref_recoverable(&h_ref, self.wide(), scratch)?;
        Ok((Some(anns), err))
    }

    /// Decodes a guiding text record (`RecordKind::Text`) by 1-based `id`.
    pub fn guiding_text(&self, id: u32) -> Result<cbvault_format::game::GuidingText> {
        let header = self.header_ref(id)?;
        if header.kind() != RecordKind::Text {
            return Err(Error::corrupt(self.base(), u64::from(id), format!("record {id} is not a guiding text")));
        }
        let at = self.move_offset(&header)?;
        match &self.backend {
            Backend::Classic(_) => {
                let mut record = Vec::new();
                let bytes = convert::move_record(self.moves()?, at, &mut record)?;
                let game = GameMoves::parse(&self.members.moves, bytes)?;
                cbvault_format::game::GuidingText::parse_classic_with_codepage(game.stream(), self.legacy_codepage)
                    .ok_or_else(|| {
                        Error::corrupt(&self.members.moves, at, format!("invalid classic guiding text at record {id}"))
                    })
            }
            Backend::TwoCbh(t) => {
                let seg = self.moves_segment()?;
                let seg_rec = seg.record_at(at)?;
                let mut gt = cbvault_format::game::GuidingText::parse_v2_with_codepage(
                    seg_rec.record().content(),
                    self.legacy_codepage,
                )
                .ok_or_else(|| {
                    Error::corrupt(&self.members.moves, at, format!("invalid 2CBH guiding text at record {id}"))
                })?;
                if let Some(h) = header.as_twocbh()
                    && h.text_title() >= 0
                {
                    let tags = t.entities.game_tags(h.text_title())?;
                    for entry in tags {
                        gt.titles
                            .push(cbvault_format::game::GuidingTitle { language: entry.language, text: entry.text });
                    }
                }
                Ok(gt)
            }
        }
    }

    /// Resolves full structured metadata for record `id` across classic `.cbh`/`.cbj`/`.flags`
    /// and native `.2cbh`/`.2lid`.
    pub fn metadata(&self, id: u32) -> Result<GameMetadata> {
        let header = self.header_ref(id)?;
        self.metadata_for_header(&header)
    }

    // Reuse the validated header during direct logical projection, including
    // positioned reads. Preserve all structured metadata and error checks.
    pub(crate) fn metadata_for_header(&self, header: &GameHeaderRef<'_>) -> Result<GameMetadata> {
        let id = header.id();
        let kind = header.kind();
        let is_deleted = header.is_deleted();
        let mut meta = GameMetadata {
            id,
            kind,
            is_deleted,
            played_date: header.played_date(),
            result: header.result(),
            eco: header.eco(),
            round: header.round(),
            white_elo: header.elo().0,
            black_elo: header.elo().1,
            moves_offset: self.move_offset(header)?,
            annotations_offset: header.annotations_offset(),
            ..Default::default()
        };
        match &self.backend {
            Backend::Classic(_) => {
                let entities = self.require_classic_entities()?.wire();
                if header.white() >= 0 {
                    meta.white = entities.player(header.white() as u32)?;
                }
                if header.black() >= 0 {
                    meta.black = entities.player(header.black() as u32)?;
                }
                if header.tournament() >= 0 {
                    meta.tournament = entities.tournament(header.tournament() as u32)?;
                }
                if header.source() >= 0 {
                    meta.source = entities.source_info(header.source() as u32)?;
                }
                if header.annotator() >= 0 {
                    meta.annotator = entities.annotator(header.annotator() as u32)?;
                }
                if let Some(flags) = self.flags() {
                    meta.top_game = Some(flags.value(id)?);
                }
                if let Some(cbj) = self.cbj()?
                    && let Some(entry) =
                        cbj.checked_entry(id, (header.moves_offset() as u32, header.annotations_offset() as u32))?
                {
                    if let Some(wt) = entry.white_team {
                        meta.white_team = entities.team_info(wt)?;
                    }
                    if let Some(bt) = entry.black_team {
                        meta.black_team = entities.team_info(bt)?;
                    }
                    if entry.annotations_offset > 0 {
                        meta.annotations_offset = entry.annotations_offset;
                    }
                    if entry.moves_offset > 0 {
                        meta.moves_offset = entry.moves_offset;
                    }
                    if entry.game_id > 0 {
                        meta.game_id = Some(entry.game_id);
                    }
                }
            }
            Backend::TwoCbh(t) => {
                let h = header.as_twocbh().copied().expect("2cbh header");
                if kind == RecordKind::Game {
                    if h.white() >= 0 {
                        meta.white = t.entities.player(h.white())?;
                    }
                    if h.black() >= 0 {
                        meta.black = t.entities.player(h.black())?;
                    }
                    if h.tournament() >= 0 {
                        meta.tournament = t.entities.tournament(h.tournament())?;
                    }
                    if h.white_team() >= 0 {
                        meta.white_team = t.entities.team_info(h.white_team())?;
                    }
                    if h.black_team() >= 0 {
                        meta.black_team = t.entities.team_info(h.black_team())?;
                    }
                }
                if kind == RecordKind::Text && h.text_tournament() >= 0 {
                    meta.tournament = t.entities.tournament(h.text_tournament())?;
                }
                if kind == RecordKind::Analysis && h.analysis_title() >= 0 {
                    meta.analysis_title = t.entities.title(h.analysis_title())?;
                }
                let author_id = match kind {
                    RecordKind::Text => h.text_author(),
                    RecordKind::Analysis => h.analysis_author(),
                    _ => -1,
                };
                if author_id >= 0 {
                    meta.author = t.entities.player(author_id)?;
                }
                let src_id = match kind {
                    RecordKind::Text => h.text_source(),
                    RecordKind::Analysis => h.analysis_source(),
                    _ => h.source(),
                };
                if src_id >= 0 {
                    meta.source = t.entities.source_info(src_id)?;
                }
                if h.annotator() >= 0
                    && let Some((last, first)) = t.entities.player_name(h.annotator())?
                {
                    meta.annotator =
                        Some(if first.is_empty() { last.into_owned() } else { format!("{last}, {first}") });
                }
                let tag_id = h.game_tag();
                if tag_id >= 0 {
                    meta.game_tags = t.entities.game_tags(tag_id)?;
                }
                if h.game_id() > 0 {
                    meta.game_id = Some(h.game_id());
                }
                if h.beauty() > 0 {
                    meta.beauty = Some(h.beauty());
                }
                if h.created_timestamp() > 0 {
                    meta.created_timestamp = Some(h.created_timestamp());
                }
            }
        }
        Ok(meta)
    }

    /// The records `first..=last` as one batch, borrowed from the map where the file
    /// is mapped.
    ///
    /// The whole point of the batch is that a list or a scan reads `.cbh` in
    /// 8,192-record steps instead of one 46-byte read per record, which is what
    /// keeps eleven million headers inside two seconds. Without the `mmap` feature
    /// the batch is read into a buffer of its own, once per batch.
    pub fn record_batch<'a>(&'a self, first: u32, last: u32) -> Result<RecordBatch<'a>> {
        RecordBatch::open(self, first, last)
    }
}

// Shared v2 header window. Mapped data is borrowed; positioned reads use
// the caller's reusable scratch buffer. Returned headers own their bytes so
// they can outlive the window (e.g. in named search results).
pub(crate) struct V2HeaderWindow<'a> {
    first: u32,
    bytes: &'a [[u8; cbvault_format::twocbh::RECORD_SIZE]],
}

impl V2HeaderWindow<'_> {
    #[inline]
    pub(crate) fn get(&self, id: u32) -> Option<cbvault_format::twocbh::GameHeader> {
        let i = id.checked_sub(self.first)? as usize;
        self.bytes.get(i).map(|b| cbvault_format::twocbh::GameHeader::from_bytes(id, b))
    }

    #[inline]
    pub(crate) fn get_ref(&self, id: u32) -> Option<cbvault_format::twocbh::GameHeaderRef<'_>> {
        let i = id.checked_sub(self.first)? as usize;
        self.bytes.get(i).map(|b| cbvault_format::twocbh::GameHeaderRef::from_bytes(id, b))
    }
}

pub(crate) struct ClassicHeaderWindow<'a> {
    first: u32,
    bytes: &'a [[u8; cbvault_format::cbh::RECORD_SIZE]],
}

impl ClassicHeaderWindow<'_> {
    #[inline]
    pub(crate) fn records(&self) -> &[[u8; cbvault_format::cbh::RECORD_SIZE]] {
        self.bytes
    }

    #[inline]
    pub(crate) fn get_ref(&self, id: u32) -> Option<cbvault_format::cbh::GameHeaderRef<'_>> {
        let i = id.checked_sub(self.first)? as usize;
        self.bytes.get(i).map(|b| cbvault_format::cbh::GameHeaderRef::from_bytes(id, b))
    }
}

impl Database {
    pub(crate) fn classic_header_window<'a>(
        &'a self,
        first: u32,
        last: u32,
        scratch: &'a mut Vec<u8>,
    ) -> Result<ClassicHeaderWindow<'a>> {
        use cbvault_format::cbh::RECORD_SIZE;
        let headers = self
            .header_source()
            .as_classic()
            .ok_or_else(|| Error::corrupt(self.base(), 0, "not a classic header file"))?;
        if first == 0 || first > last || last > self.records() {
            return Err(Error::NoSuchGame { id: if first == 0 || first > last { first } else { last } });
        }
        let count = last - first + 1;
        let offset = u64::from(first) * RECORD_SIZE as u64;
        let len = (count as usize)
            .checked_mul(RECORD_SIZE)
            .ok_or_else(|| Error::corrupt(self.base(), offset, "classic header batch too large"))?;
        let data = if let Some(mapped) = headers.db_file().slice_at(offset, len) {
            mapped
        } else {
            scratch.resize(len, 0);
            headers.read_records(first, count, scratch)?;
            &scratch[..]
        };
        Ok(ClassicHeaderWindow { first, bytes: data.as_chunks::<RECORD_SIZE>().0 })
    }

    pub(crate) fn v2_header_window<'a>(
        &'a self,
        first: u32,
        last: u32,
        scratch: &'a mut Vec<u8>,
    ) -> Result<V2HeaderWindow<'a>> {
        use cbvault_format::twocbh::RECORD_SIZE;
        let headers =
            self.header_source().as_twocbh().ok_or_else(|| Error::corrupt(self.base(), 0, "not a v2 header file"))?;
        if first == 0 || first > last || last > headers.games() {
            return Err(Error::NoSuchGame { id: if first == 0 || first > last { first } else { last } });
        }
        let count = last - first + 1;
        let offset = u64::from(first) * RECORD_SIZE as u64;
        let len = (count as usize)
            .checked_mul(RECORD_SIZE)
            .ok_or_else(|| Error::corrupt(headers.path(), offset, "v2 header batch too large"))?;
        let data = if let Some(mapped) = headers.mapped_records(first, count) {
            mapped
        } else {
            scratch.resize(len, 0);
            if headers.read_records(first, count, scratch)? != count {
                return Err(Error::corrupt(headers.path(), offset, "short v2 header batch"));
            }
            &scratch[..]
        };
        Ok(V2HeaderWindow { first, bytes: data.as_chunks::<RECORD_SIZE>().0 })
    }
}

/// One batch of header records, in id order.
///
/// Borrows the mapped `.cbh` where the file is mapped, and a caller's scratch
/// where it is not, so a scan over eleven million records is a few hundred
/// reads rather than eleven million.
pub struct RecordBatch<'a> {
    records: Records<'a>,
    first: u32,
    index: u32,
    len: u32,
}

impl<'a> RecordBatch<'a> {
    /// Reads the records `first..=last`, bounded by what the file holds.
    fn open(db: &'a Database, first: u32, last: u32) -> Result<RecordBatch<'a>> {
        let Backend::Classic(c) = &db.backend else {
            return Err(Error::corrupt(db.base(), 0, "RecordBatch not supported on 2CBH"));
        };
        let total = db.records();
        let first = first.max(1);
        let last = last.min(total);
        if first > last {
            return Ok(RecordBatch { records: Records::Mapped(&[]), first, index: 0, len: 0 });
        }
        let count = last - first + 1;
        let bytes = count as usize * 46;
        let at = u64::from(first) * 46;
        let file = c.headers.db_file();
        let records = match file.slice_at(at, bytes) {
            Some(slice) => Records::Mapped(slice),
            None => {
                let mut owned = vec![0u8; bytes];
                c.headers.read_records(first, count, &mut owned)?;
                Records::Owned(owned)
            }
        };
        Ok(RecordBatch { records, first, index: 0, len: count })
    }

    /// The ids the batch covers.
    pub fn ids(&self) -> std::ops::RangeInclusive<u32> {
        self.first..=self.first + self.len.saturating_sub(1)
    }

    /// How many records the batch holds.
    pub fn len(&self) -> u32 {
        self.len
    }

    /// Whether the batch is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Iterator for RecordBatch<'_> {
    type Item = GameHeader;

    fn next(&mut self) -> Option<GameHeader> {
        if self.index >= self.len {
            return None;
        }
        let index = self.index;
        self.index += 1;
        self.records.get(self.first, index)
    }
}

impl Database {
    /// Native borrowed record access, with the format-specific header and scratch.
    pub fn borrowed_game<'a>(&'a self, id: chessdb::GameId, scratch: &'a mut GameBuf) -> Result<GameRef<'a>> {
        let id = u32::try_from(id).map_err(|_| Error::corrupt(self.base(), 0, "record id outside native range"))?;
        let h = self.header_ref(id)?;
        if h.is_deleted() || !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), u64::from(id), "record not eligible for borrowed playable access"));
        }
        self.game_with_header(h, scratch, scratch.wants_annotations())
    }
}

impl chessdb::MainlineView for GameRef<'_> {
    fn start(&self) -> chessdb::record::Result<gigachess::Board> {
        match self.start_fen {
            Some(f) => chessdb::record::fen_with_variant(f, self.start_chess960),
            None => Ok(gigachess::Board::startpos()),
        }
    }
    fn moves(&self) -> chessdb::VariationLine<'_> {
        chessdb::VariationLine::from_words(self.moves)
    }
}

/// Canonical alternative path: an alternative at the first move of an
/// existing branch is its next sibling, not a nested continuation.
pub(crate) fn alternative_path(current: &[u32], anchor: u32) -> Option<Vec<u32>> {
    let mut path = current.to_vec();
    if anchor == 0 && !path.is_empty() {
        let last = path.last_mut()?;
        *last = last.checked_add(1)?;
    } else {
        if path.len() >= 256 {
            return None;
        }
        path.extend([anchor, 0]);
    }
    Some(path)
}
