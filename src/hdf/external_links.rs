//! HDF5 external links (link message type 64): resolution policy.
//!
//! `hdf5-reader` parses external links and follows them through an
//! [`ExternalLinkResolver`](h5::ExternalLinkResolver) supplied at open time;
//! without one, an external child is silently omitted from its group. The
//! engine supplies its own resolver so the read model stays exact or refuse:
//!
//! - A relative stored file name resolves against the directory of the file
//!   that holds the link (the libhdf5/h5py rule); an absolute name is used
//!   as stored. `..` components are allowed, again as in libhdf5, so a model
//!   folder whose shared geometry sits beside or above the results reads
//!   after the folder is moved as a whole. (`HDF5_EXTLINK_PREFIX` is not
//!   consulted.)
//! - Chained links (a linked file whose target is itself an external link)
//!   resolve transitively, each hop relative to its own linking file, up to
//!   [`MAX_EXTERNAL_DEPTH`] file hops. The reader additionally caps total
//!   link expansions and detects cycles within one resolution.
//! - Every distinct target file is opened once per session and cached, and
//!   registered in the session [`Registry`], so per-dataset policies that
//!   re-read an object header (filter verdicts, datatype proof) run against
//!   the file that actually holds the dataset, never against the linking
//!   file at a coincidental address.
//! - A missing target file is an `Io(NotFound)` reader error (the engine
//!   classifies it `FileNotFound`), naming the resolved path and the stored
//!   name. A target with a non-zero superblock base address is refused, as
//!   for the linking file itself (see `reader.rs`).
//! - Sessions opened without a filesystem location (`from_bytes`, custom
//!   storage) get a refusing resolver instead: an external link is then a
//!   loud `Unsupported` refusal, never a silently missing group.
use hdf5_reader as h5;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) use h5::error::{Error, Result};

/// Most external file hops followed from one session file. The reader's own
/// per-resolution walk (depth 16, cycle detection, 1024 expansions) still
/// applies on top of this per-file hop count.
pub(crate) const MAX_EXTERNAL_DEPTH: u32 = 8;

/// Identity of one opened file's storage allocation, unique for as long as
/// the registry keeps the file open.
pub(crate) fn storage_id(storage: &dyn h5::Storage) -> usize {
    let ptr: *const dyn h5::Storage = storage;
    ptr as *const () as usize
}

/// One opened HDF5 file of a session: the session file itself plus every
/// external-link target opened through it.
pub(crate) struct FileEntry {
    pub(crate) id: usize,
    pub(crate) file: h5::Hdf5File,
    pub(crate) recorded_base: u64,
}

impl FileEntry {
    pub(crate) fn storage(&self) -> &dyn h5::Storage {
        self.file.storage()
    }
    pub(crate) fn offset_size(&self) -> usize {
        usize::from(self.file.superblock().offset_size)
    }
    pub(crate) fn length_size(&self) -> usize {
        usize::from(self.file.superblock().length_size)
    }
}

/// Every file opened for one session, by storage identity. Entries are kept
/// alive for the session so storage identities stay unique.
pub(crate) struct Registry {
    entries: Mutex<Vec<Arc<FileEntry>>>,
    by_storage: Mutex<HashMap<usize, usize>>,
}

impl Registry {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            entries: Mutex::default(),
            by_storage: Mutex::default(),
        })
    }

    /// Register `file`, or return the entry already registered for the same
    /// storage (the session file can also be reached through a link).
    pub(crate) fn register(&self, file: h5::Hdf5File) -> Result<Arc<FileEntry>> {
        let key = storage_id(file.storage());
        if let Some(entry) = self.by_storage(key) {
            return Ok(entry);
        }
        let recorded_base = super::reader::recorded_base_address(&file)?;
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        // Another thread may have registered the same storage meanwhile.
        if let Some(entry) = entries.iter().find(|e| storage_id(e.storage()) == key) {
            return Ok(entry.clone());
        }
        let entry = Arc::new(FileEntry {
            id: entries.len(),
            file,
            recorded_base,
        });
        self.by_storage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, entry.id);
        entries.push(entry.clone());
        Ok(entry)
    }

    pub(crate) fn by_storage(&self, key: usize) -> Option<Arc<FileEntry>> {
        let id = *self
            .by_storage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)?;
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
    }

    pub(crate) fn snapshot(&self) -> Vec<Arc<FileEntry>> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// The parts of [`h5::OpenOptions`] an external target inherits from the
/// file that links to it, so cache and allocation limits do not change
/// across a link. A custom filter registry is not inherited (the engine
/// never installs one); a target dataset needing one is refused by the
/// reader like any unknown filter.
#[derive(Clone)]
pub(crate) struct OpenTemplate {
    chunk_cache_bytes: usize,
    chunk_cache_slots: usize,
    max_chunk_bytes: usize,
    max_read_bytes: usize,
    max_object_header_bytes: usize,
    external_file_resolver: Option<Arc<dyn h5::ExternalFileResolver>>,
}

impl OpenTemplate {
    pub(crate) fn from_options(options: &h5::OpenOptions) -> Self {
        Self {
            chunk_cache_bytes: options.chunk_cache_bytes,
            chunk_cache_slots: options.chunk_cache_slots,
            max_chunk_bytes: options.max_chunk_bytes,
            max_read_bytes: options.max_read_bytes,
            max_object_header_bytes: options.max_object_header_bytes,
            external_file_resolver: options.external_file_resolver.clone(),
        }
    }

    fn to_options(&self, resolver: Arc<dyn h5::ExternalLinkResolver>) -> h5::OpenOptions {
        h5::OpenOptions {
            chunk_cache_bytes: self.chunk_cache_bytes,
            chunk_cache_slots: self.chunk_cache_slots,
            filter_registry: None,
            external_file_resolver: self.external_file_resolver.clone(),
            external_link_resolver: Some(resolver),
            max_chunk_bytes: self.max_chunk_bytes,
            max_read_bytes: self.max_read_bytes,
            max_object_header_bytes: self.max_object_header_bytes,
        }
    }
}

struct ResolverShared {
    template: OpenTemplate,
    registry: Arc<Registry>,
    /// Canonical target path to opened file: each target opens once.
    cache: Mutex<HashMap<PathBuf, h5::Hdf5File>>,
}

/// Resolves external links of one file against that file's directory.
/// `depth` counts the external hops already taken to reach that file.
pub(crate) struct SessionExternalLinkResolver {
    shared: Arc<ResolverShared>,
    base_dir: PathBuf,
    depth: u32,
}

impl SessionExternalLinkResolver {
    pub(crate) fn new(
        base_dir: PathBuf,
        template: OpenTemplate,
        registry: Arc<Registry>,
    ) -> Arc<Self> {
        Arc::new(Self {
            shared: Arc::new(ResolverShared {
                template,
                registry,
                cache: Mutex::default(),
            }),
            base_dir,
            depth: 0,
        })
    }

    fn child(&self, base_dir: PathBuf) -> Arc<dyn h5::ExternalLinkResolver> {
        Arc::new(Self {
            shared: self.shared.clone(),
            base_dir,
            depth: self.depth + 1,
        })
    }
}

impl h5::ExternalLinkResolver for SessionExternalLinkResolver {
    fn resolve_external_link(&self, filename: &str) -> Result<Option<h5::Hdf5File>> {
        if filename.is_empty() {
            return Err(Error::InvalidData(
                "external link file name is empty".into(),
            ));
        }
        if self.depth >= MAX_EXTERNAL_DEPTH {
            return Err(Error::UnsupportedEncoding(format!(
                "external link to '{filename}' exceeds the maximum external \
                 link depth of {MAX_EXTERNAL_DEPTH}"
            )));
        }
        let stored = Path::new(filename);
        let joined = if stored.is_absolute() {
            stored.to_path_buf()
        } else {
            self.base_dir.join(stored)
        };
        let canonical = match joined.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "external link target file not found: '{}' (stored as '{filename}')",
                        joined.display()
                    ),
                )
                .into());
            }
            Err(e) => return Err(e.into()),
        };
        // Hold the cache lock across the open so a target opens exactly
        // once even under concurrent first reads. Opening a file resolves
        // no links (resolution is lazy), so this cannot re-enter.
        let mut cache = self.shared.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = cache.get(&canonical) {
            return Ok(Some(file.clone()));
        }
        let base_dir = canonical
            .parent()
            .map_or_else(|| self.base_dir.clone(), Path::to_path_buf);
        let options = self.shared.template.to_options(self.child(base_dir));
        let file = h5::Hdf5File::open_with_options(&canonical, options)?;
        if file.superblock().base_address != 0 {
            return Err(Error::UnsupportedEncoding(
                "non-zero superblock base address".into(),
            ));
        }
        self.shared.registry.register(file.clone())?;
        cache.insert(canonical, file.clone());
        Ok(Some(file))
    }
}

/// Resolver for sessions without a filesystem location: every external link
/// is refused instead of silently dropped from its group.
pub(crate) struct RefusingExternalLinkResolver;

impl h5::ExternalLinkResolver for RefusingExternalLinkResolver {
    fn resolve_external_link(&self, filename: &str) -> Result<Option<h5::Hdf5File>> {
        Err(Error::UnsupportedEncoding(format!(
            "external link to '{filename}' cannot be resolved for a file \
             opened without a filesystem location"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use h5::ExternalLinkResolver as _;

    fn fixture_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/external_links")
    }

    fn resolver() -> (Arc<SessionExternalLinkResolver>, Arc<Registry>) {
        let registry = Registry::new();
        let template = OpenTemplate::from_options(&h5::OpenOptions::default());
        (
            SessionExternalLinkResolver::new(fixture_dir(), template, registry.clone()),
            registry,
        )
    }

    #[test]
    fn a_target_opens_once_and_registers_once() {
        let (resolver, registry) = resolver();
        let first = resolver
            .resolve_external_link("geometry_target.h5")
            .unwrap()
            .unwrap();
        let second = resolver
            .resolve_external_link("./geometry_target.h5")
            .unwrap()
            .unwrap();
        assert_eq!(storage_id(first.storage()), storage_id(second.storage()));
        assert_eq!(registry.snapshot().len(), 1);
        assert_eq!(resolver.shared.cache.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_missing_target_names_the_resolved_path() {
        let (resolver, _) = resolver();
        let err = resolver
            .resolve_external_link("absent_geometry.h5")
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(
            err,
            Error::Io(ref e) if e.kind() == io::ErrorKind::NotFound
        ));
        assert!(err.to_string().contains("absent_geometry.h5"), "{err}");
    }

    #[test]
    fn depth_is_capped() {
        let (resolver, _) = resolver();
        let deep = SessionExternalLinkResolver {
            shared: resolver.shared.clone(),
            base_dir: fixture_dir(),
            depth: MAX_EXTERNAL_DEPTH,
        };
        let err = deep
            .resolve_external_link("geometry_target.h5")
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(err, Error::UnsupportedEncoding(_)), "{err}");
    }
}
