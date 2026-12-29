//! Explicit caller-supplied immutable database companions. No path discovery.
use super::*;
use cbvault_format::file::ReadAt;
use std::{collections::BTreeMap, sync::Arc};

/// One immutable snapshot, identified by a selected header and a flat list
/// of companions. Names are diagnostic labels, not native filesystem paths.
#[derive(Debug)]
pub struct CompanionSet {
    stem: PathBuf,
    generation: Generation,
    files: BTreeMap<String, (PathBuf, Arc<dyn ReadAt>)>,
}

fn split_name(name: &str) -> Result<(&str, String)> {
    let invalid = || Error::corrupt(name, 0, "expected a flat companion filename");
    if name.is_empty() || name.contains(['/', '\\', ':', '\0']) || name.chars().any(char::is_control) {
        return Err(invalid());
    }
    let (stem, ext) = name.rsplit_once('.').ok_or_else(invalid)?;
    if stem.is_empty() || stem == "." || stem == ".." || ext.is_empty() {
        return Err(invalid());
    }
    Ok((stem, format!(".{}", ext.to_ascii_lowercase())))
}

impl CompanionSet {
    /// Validate one selected CBH or 2CBH header, same-stem filenames, single
    /// generation, case-insensitive extension uniqueness and mandatory members.
    /// The caller is responsible for immutable backing snapshots.
    pub fn new(primary: &str, files: Vec<(String, Arc<dyn ReadAt>)>) -> Result<Self> {
        let (stem, ext) = split_name(primary)?;
        let (generation, allowed, mandatory): (_, &[_], &[_]) = match ext.as_str() {
            ".cbh" => (Generation::Classic, &CLASSIC_MEMBERS, &MANDATORY),
            ".2cbh" => (Generation::TwoCbh, &TWOCBH_MEMBERS, &MANDATORY_2CBH),
            _ => return Err(Error::corrupt(primary, 0, "select an explicit .cbh or .2cbh header")),
        };
        let mut set = Self { stem: stem.into(), generation, files: BTreeMap::new() };
        for (name, provider) in files {
            let (other, ext) = split_name(&name)?;
            if !stem.eq_ignore_ascii_case(other) || !allowed.contains(&ext.as_str()) {
                return Err(Error::corrupt(&name, 0, "unrelated or unsupported companion"));
            }
            if set.files.insert(ext, (name.clone().into(), provider)).is_some() {
                return Err(Error::corrupt(&name, 0, "duplicate case-insensitive companion"));
            }
        }
        for &(ext, role) in mandatory {
            if !set.files.contains_key(ext) {
                return Err(Error::MissingFile { path: set.label(ext), role });
            }
        }
        Ok(set)
    }

    fn label(&self, ext: &str) -> PathBuf {
        self.files.get(ext).map(|(name, _)| name.clone()).unwrap_or_else(|| {
            let mut name = self.stem.as_os_str().to_owned();
            name.push(ext);
            name.into()
        })
    }

    fn present_label(&self, ext: &str) -> Option<PathBuf> {
        self.files.get(ext).map(|(name, _)| name.clone())
    }

    pub(super) fn optional(&self, ext: &str) -> Option<DbFile> {
        self.files.get(ext).map(|(name, source)| DbFile::from_source(name.clone(), source.clone()))
    }

    pub(super) fn required(&self, ext: &str, role: Role) -> Result<DbFile> {
        self.optional(ext).ok_or_else(|| Error::MissingFile { path: self.label(ext), role })
    }
}

impl Database {
    /// Open an immutable companion snapshot with the native decoders and
    /// lazy game/annotation access, without any native filesystem discovery.
    pub fn open_source(source: CompanionSet) -> Result<Self> {
        Self::open_source_with_codepage(source, cbvault_format::codepage::CodePage::WESTERN)
    }

    /// Open a supplied immutable source with explicit legacy codepage fallback.
    pub fn open_source_with_codepage(
        source: CompanionSet,
        codepage: cbvault_format::codepage::CodePage,
    ) -> Result<Self> {
        let get = |ext, role| source.required(ext, role);
        let (members, backend) = match source.generation {
            Generation::Classic => {
                let headers = CbhHeaders::from_file(get(".cbh", Role::Headers)?)?;
                let entities = Entities::from_wire(
                    cbvault_format::cbh::Entities::from_files(
                        get(".cbp", Role::Entities)?,
                        get(".cbt", Role::Entities)?,
                        get(".cbc", Role::Entities)?,
                        get(".cbs", Role::Entities)?,
                        source.optional(".cbe"),
                    )?
                    .with_codepage(codepage),
                );
                let wide = if get(".cbg", Role::Moves)?.size()? >= 1u64 << 32
                    || get(".cba", Role::Annotations)?.size()? >= 1u64 << 32
                {
                    Some(Wide::from_cbj(cbvault_format::cbh::cbj::Cbj::from_file(get(".cbj", Role::Optional)?)?)?)
                } else {
                    None
                };
                let flags = source.optional(".flags").map(Flags::from_file).transpose()?;
                let members = Members {
                    headers: source.label(".cbh"),
                    moves: source.label(".cbg"),
                    annotations: source.label(".cba"),
                    players: source.label(".cbp"),
                    tournaments: source.label(".cbt"),
                    annotators: source.label(".cbc"),
                    sources: source.label(".cbs"),
                    wide: source.present_label(".cbj"),
                    teams: entities.team_count().gt(&0).then(|| source.label(".cbe")),
                    flags: flags.as_ref().map(|_| source.label(".flags")),
                    tournament_tree: source.present_label(".cbtt"),
                    cross_table: source.present_label(".cbl"),
                };
                (
                    members,
                    Backend::Classic(ClassicBackend {
                        headers,
                        entities,
                        wide,
                        flags,
                        cbj: Default::default(),
                        moves: Default::default(),
                        annotations: Default::default(),
                    }),
                )
            }
            Generation::TwoCbh => {
                let headers = cbvault_format::twocbh::Headers::from_file(get(".2cbh", Role::Headers)?)?;
                let entities = cbvault_format::twocbh::Entities::new(get(".2lid", Role::Entities)?)?;
                let members = Members {
                    headers: source.label(".2cbh"),
                    moves: source.label(".2cbg"),
                    annotations: source.label(".2cba"),
                    players: source.label(".2lid"),
                    tournaments: source.label(".2lid"),
                    annotators: source.label(".2lid"),
                    sources: source.label(".2lid"),
                    wide: None,
                    teams: source.present_label(".2lid"),
                    flags: None,
                    tournament_tree: source.present_label(".2lgd"),
                    cross_table: source.present_label(".2lcd"),
                };
                (
                    members,
                    Backend::TwoCbh(TwoCbhBackend {
                        headers,
                        entities,
                        name_indices: std::array::from_fn(|_| NativeNameCache::default()),
                        moves: Default::default(),
                        annotations: Default::default(),
                    }),
                )
            }
            Generation::Unknown => unreachable!("validated companion set"),
        };
        Ok(Self {
            base: source.stem.clone(),
            generation: source.generation,
            members,
            backend,
            read_mode: ReadMode::Positioned,
            legacy_codepage: codepage,
            source: Some(source),
            query_names: Default::default(),
        })
    }
}
