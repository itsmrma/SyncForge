//! Path sandbox and filesystem operations for the web backend.
//!
//! All user-supplied paths are resolved inside a fixed set of mount roots
//! (source mounts + destination mount). Canonicalization rejects `..`
//! traversal and symlink escapes, and mount roots themselves can never be
//! deleted.

use crate::core::config::{SUB_EXT, VIDEO_EXT};
use crate::core::mkv_tools::{get_tracks_info, Track};
use crate::core::utils::get_track_signature;
use crate::web::naming::detect_media_metadata;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A sandboxed mount point exposed by the web backend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MountRoot {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub path: PathBuf,
}

/// Web server configuration, built from `SYNCFORGE_*` environment variables.
#[derive(Debug, Clone)]
pub struct WebConfig {
    pub source_roots: Vec<MountRoot>,
    pub dest_root: MountRoot,
    pub config_dir: PathBuf,
    pub port: u16,
    pub base_path: String,
    pub password: Option<String>,
    pub static_dir: PathBuf,
}

impl WebConfig {
    pub fn from_env() -> Self {
        let getter = |key: &str| std::env::var(key).ok();
        Self::from_env_with(&getter)
    }

    /// Testable seam: `from_env_with` parses configuration through an
    /// injectable environment getter instead of reading `std::env` directly.
    pub fn from_env_with(get: &dyn Fn(&str) -> Option<String>) -> Self {
        let source_dirs = get("SYNCFORGE_SOURCE_DIRS");
        let source_roots = parse_source_roots(source_dirs.as_deref().unwrap_or("/media/source"));
        let dest_path = get("SYNCFORGE_DEST_DIR");
        let dest_str = dest_path.as_deref().unwrap_or("/media/dest");
        let config_dir = get("SYNCFORGE_CONFIG_DIR");
        let config_str = config_dir.as_deref().unwrap_or("/config");
        let static_dir = get("SYNCFORGE_STATIC_DIR");
        let static_str = static_dir.as_deref().unwrap_or("/app/static");
        let port = get("SYNCFORGE_PORT")
            .as_deref()
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(8080);
        let base_path = normalize_base_path(get("SYNCFORGE_BASE_PATH").as_deref().unwrap_or("/"));
        let password = get("SYNCFORGE_PASSWORD")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        Self {
            source_roots,
            dest_root: MountRoot {
                id: "dest".to_string(),
                label: dest_str.to_string(),
                kind: "dest".to_string(),
                path: PathBuf::from(dest_str),
            },
            config_dir: PathBuf::from(config_str),
            port,
            base_path,
            password,
            static_dir: PathBuf::from(static_str),
        }
    }

    pub fn all_roots(&self) -> Vec<&MountRoot> {
        self.source_roots
            .iter()
            .chain(std::iter::once(&self.dest_root))
            .collect()
    }
}

fn parse_source_roots(raw: &str) -> Vec<MountRoot> {
    let roots: Vec<MountRoot> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .enumerate()
        .map(|(i, p)| MountRoot {
            id: format!("source-{}", i + 1),
            label: p.to_string(),
            kind: "source".to_string(),
            path: PathBuf::from(p),
        })
        .collect();
    if roots.is_empty() {
        vec![MountRoot {
            id: "source-1".to_string(),
            label: "/media/source".to_string(),
            kind: "source".to_string(),
            path: PathBuf::from("/media/source"),
        }]
    } else {
        roots
    }
}

/// Normalizes a base path: always absolute, no trailing slash except root.
pub fn normalize_base_path(raw: &str) -> String {
    let mut p = raw.trim().to_string();
    if p.is_empty() {
        return "/".to_string();
    }
    if !p.starts_with('/') {
        p = format!("/{}", p);
    }
    while p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    p
}

/// A single directory entry as seen by the web UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_epoch: u64,
    pub video_count: usize,
    pub sub_count: usize,
    pub audio_langs: Vec<String>,
    pub sub_langs: Vec<String>,
    pub multi_group: bool,
    pub detected_title: Option<String>,
}

/// Response payload for a directory listing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsListResponse {
    pub path: String,
    pub entries: Vec<FsEntry>,
}

/// Canonicalizes `path` within `canon_roots`, tolerating non-existent
/// trailing components by resolving the nearest existing ancestor and
/// re-joining the tail.
///
/// The resolved ancestor is verified to stay inside `canon_roots` before any
/// directory inspection occurs. If the first missing component exists in that
/// ancestor as a symlink (i.e. a dangling or broken symlink), it is rejected
/// outright so an unresolved link can never be smuggled past the containment
/// check.
fn canonicalize_with_missing_tail(
    path: &Path,
    canon_roots: &[PathBuf],
) -> Result<PathBuf, String> {
    let mut missing: Vec<OsString> = Vec::new();
    let mut cur = path.to_path_buf();
    let canon = loop {
        if let Ok(canon) = fs::canonicalize(&cur) {
            break canon;
        }
        let last = cur
            .components()
            .next_back()
            .map(|c| c.as_os_str().to_os_string());
        if !cur.pop() {
            return Err(format!("cannot resolve path: {}", path.display()));
        }
        if let Some(l) = last {
            missing.push(l);
        }
    };
    if !is_inside(&canon, canon_roots) {
        return Err(format!(
            "path is outside the allowed mount roots: {}",
            path.display()
        ));
    }
    if let Some(first_missing) = missing.last() {
        if let Ok(entries) = fs::read_dir(&canon) {
            for entry in entries.flatten() {
                if entry.file_name() == *first_missing {
                    if entry.file_type().is_ok_and(|ft| ft.is_symlink()) {
                        return Err(format!(
                            "broken or escaping symlink: {}",
                            canon.join(first_missing).display()
                        ));
                    }
                    break;
                }
            }
        }
    }
    let mut out = canon;
    for comp in missing.iter().rev() {
        out.push(comp);
    }
    Ok(out)
}

fn canonical_roots(roots: &[&MountRoot]) -> Vec<PathBuf> {
    roots
        .iter()
        .map(|r| fs::canonicalize(&r.path).unwrap_or_else(|_| r.path.clone()))
        .collect()
}

fn is_inside(canon: &Path, canon_roots: &[PathBuf]) -> bool {
    canon_roots.iter().any(|r| canon.starts_with(r))
}

/// Resolves a user-supplied path and verifies it stays inside `roots`.
///
/// Rejects `..` traversal components outright, and canonicalizes symlinks so
/// links pointing outside the mount roots are rejected.
pub fn resolve_in_roots(path: &Path, roots: &[&MountRoot]) -> Result<PathBuf, String> {
    if roots.is_empty() {
        return Err("no mount roots are configured".to_string());
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!(
            "path traversal ('..') is not allowed: {}",
            path.display()
        ));
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("cannot resolve current directory: {}", e))?
            .join(path)
    };
    let canon_roots = canonical_roots(roots);
    let canonical = canonicalize_with_missing_tail(&abs, &canon_roots)?;
    Ok(canonical)
}

fn validate_child_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("name must not be empty".to_string());
    }
    if name == "." || name == ".." {
        return Err(format!("invalid name: {}", name));
    }
    let p = Path::new(name);
    match p.components().next() {
        Some(Component::Normal(_)) if p.components().count() == 1 => Ok(()),
        _ => Err(format!("invalid name: {}", name)),
    }
}

/// Resolves a new child path `parent/name`, verifying the name is safe and
/// the parent (or an existing entry at the child path) stays inside `roots`.
pub fn resolve_new_child_in_roots(
    parent: &Path,
    name: &str,
    roots: &[&MountRoot],
) -> Result<PathBuf, String> {
    validate_child_name(name)?;
    let parent_canon = resolve_in_roots(parent, roots)?;
    if !parent_canon.is_dir() {
        return Err(format!("parent is not a directory: {}", parent.display()));
    }
    let candidate = parent_canon.join(name);
    if candidate.symlink_metadata().is_ok() {
        // An existing entry (possibly a symlink) must not escape the roots.
        let canon = fs::canonicalize(&candidate)
            .map_err(|e| format!("cannot resolve {}: {}", candidate.display(), e))?;
        if !is_inside(&canon, &canonical_roots(roots)) {
            return Err(format!("path is outside the allowed mount roots: {}", name));
        }
    }
    Ok(candidate)
}

/// Returns true when `path` canonicalizes to exactly one of the mount roots.
pub fn is_mount_root(path: &Path, roots: &[&MountRoot]) -> bool {
    let Ok(canon) = fs::canonicalize(path) else {
        return false;
    };
    canonical_roots(roots).iter().any(|r| canon == *r)
}

/// Resolves a listing target that may be a root id (e.g. `src`) or a path.
fn resolve_target(target: &Path, roots: &[&MountRoot]) -> Result<PathBuf, String> {
    if target.components().count() == 1 {
        if let Some(id) = target.to_str() {
            if let Some(root) = roots.iter().find(|r| r.id == id) {
                return Ok(root.path.clone());
            }
        }
    }
    resolve_in_roots(target, roots)
}

fn stem_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .to_string()
}

fn is_mkv_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("mkv"))
        .unwrap_or(false)
}

/// Summarizes MKV tracks into the hint fields of a [`FsEntry`]. A folder is
/// flagged `multi_group` when any language carries more than one audio track.
fn apply_track_hints(entry: &mut FsEntry, tracks: &[Track]) {
    let mut audio_counts: HashMap<String, usize> = HashMap::new();
    for t in tracks {
        let lang = t
            .properties
            .as_ref()
            .and_then(|p| p.language.as_deref())
            .unwrap_or("und")
            .to_string();
        match t.track_type.as_str() {
            "video" => entry.video_count += 1,
            "audio" => {
                if !entry.audio_langs.contains(&lang) {
                    entry.audio_langs.push(lang.clone());
                }
                *audio_counts.entry(lang).or_insert(0) += 1;
            }
            "subtitles" => {
                if !entry.sub_langs.contains(&lang) {
                    entry.sub_langs.push(lang);
                }
                entry.sub_count += 1;
            }
            _ => {}
        }
    }
    entry.audio_langs.sort();
    entry.sub_langs.sort();
    entry.multi_group = audio_counts.values().any(|&c| c > 1);
}

/// Upper bound on the MKVs sampled per directory for track-signature hints.
const MAX_PROBE_SAMPLES: usize = 8;

/// Aggregated media statistics for one directory subtree.
#[derive(Default)]
struct DirAgg {
    video_count: usize,
    sub_count: usize,
    size_bytes: u64,
    audio_langs: Vec<String>,
    sub_langs: Vec<String>,
    /// Distinct track signatures of the sampled MKVs (deterministic order).
    signatures: Vec<String>,
    /// Number of MKVs already probed; bounds `mkvmerge` invocations even
    /// when signatures collide (distinct-signature counting alone would let
    /// every MKV in the tree be probed).
    probed_files: usize,
}

fn extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default()
}

/// Recursively aggregates media statistics under `dir`. Symlinks are skipped
/// (they are never part of the aggregate) and every probed file is verified
/// to stay inside the mount roots before `mkvmerge` touches it.
fn collect_dir_aggregate(dir: &Path, roots: &[&MountRoot], agg: &mut DirAgg) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Ok(md) = fs::symlink_metadata(&path) else {
            continue;
        };
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            collect_dir_aggregate(&path, roots, agg);
            continue;
        }
        agg.size_bytes += md.len();
        let ext = extension_lower(&path);
        if VIDEO_EXT.contains(&ext.as_str()) {
            agg.video_count += 1;
            // Cap the number of `mkvmerge` probes by files sampled, not by
            // distinct signatures: duplicate signatures would otherwise let
            // every MKV in the tree be probed.
            if agg.probed_files < MAX_PROBE_SAMPLES
                && resolve_in_roots(&path, roots).is_ok()
            {
                agg.probed_files += 1;
                if let Ok(tracks) = get_tracks_info(&path.to_string_lossy()) {
                    let sig = get_track_signature(&tracks);
                    if !agg.signatures.contains(&sig) {
                        agg.signatures.push(sig);
                    }
                    for t in &tracks {
                        let lang = t
                            .properties
                            .as_ref()
                            .and_then(|p| p.language.as_deref())
                            .unwrap_or("und")
                            .to_string();
                        match t.track_type.as_str() {
                            "audio" => {
                                if !agg.audio_langs.contains(&lang) {
                                    agg.audio_langs.push(lang);
                                }
                            }
                            "subtitles" => {
                                if !agg.sub_langs.contains(&lang) {
                                    agg.sub_langs.push(lang);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        } else if SUB_EXT.contains(&ext.as_str()) {
            agg.sub_count += 1;
        }
    }
}

/// Lists a directory inside the sandbox. `target` may be a root id or a path
/// inside any mount root. Directory entries report aggregated `video_count`,
/// `sub_count`, `size_bytes`, language lists and `multi_group` (distinct
/// track signatures across sampled MKVs); single-file entries carry a
/// `detected_title` from the naming engine and `multi_group: false`. Every
/// probed entry is verified to stay inside the mount roots first, probe
/// failures are tolerated, and non-MKV files never fail the listing.
pub fn list_directory(cfg: &WebConfig, target: &Path) -> Result<FsListResponse, String> {
    let roots = cfg.all_roots();
    let target_resolved = resolve_target(target, &roots)?;
    let resolved = fs::canonicalize(&target_resolved)
        .map_err(|e| format!("cannot read {}: {}", target.display(), e))?;
    let meta = fs::metadata(&resolved)
        .map_err(|e| format!("cannot read {}: {}", resolved.display(), e))?;
    if !meta.is_dir() {
        return Err(format!("not a directory: {}", target.display()));
    }

    let mut entries: Vec<FsEntry> = Vec::new();
    for item in
        fs::read_dir(&resolved).map_err(|e| format!("cannot list {}: {}", resolved.display(), e))?
    {
        let item = item.map_err(|e| {
            format!(
                "cannot read directory entry in {}: {}",
                resolved.display(),
                e
            )
        })?;
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        let md = item.metadata().ok();
        let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let modified_epoch = md
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut entry = FsEntry {
            name: name.clone(),
            path: path.to_string_lossy().to_string(),
            is_dir,
            size_bytes: md.as_ref().map(|m| m.len()).unwrap_or(0),
            modified_epoch,
            video_count: 0,
            sub_count: 0,
            audio_langs: Vec::new(),
            sub_langs: Vec::new(),
            multi_group: false,
            detected_title: Some(stem_of(&name)),
        };

        // Containment is verified before any probing or aggregation so a
        // symlinked entry can never leak track info (or tool invocations)
        // outside the roots; entries outside the roots are listed bare.
        if resolve_in_roots(&path, &roots).is_ok() {
            if is_dir {
                let mut agg = DirAgg::default();
                collect_dir_aggregate(&path, &roots, &mut agg);
                entry.video_count = agg.video_count;
                entry.sub_count = agg.sub_count;
                entry.size_bytes = agg.size_bytes;
                entry.audio_langs = agg.audio_langs;
                entry.sub_langs = agg.sub_langs;
                entry.multi_group = agg.signatures.len() > 1;
            } else {
                let detected = detect_media_metadata(&[path.to_string_lossy().to_string()]);
                entry.detected_title = Some(
                    detected
                        .first()
                        .map(|h| h.title.clone())
                        .unwrap_or_else(|| stem_of(&name)),
                );
                if is_mkv_file(&name) {
                    if let Ok(tracks) = get_tracks_info(&path.to_string_lossy()) {
                        apply_track_hints(&mut entry, &tracks);
                        // A single file can never split into multiple groups.
                        entry.multi_group = false;
                    }
                }
            }
        }

        entries.push(entry);
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(FsListResponse {
        path: resolved.to_string_lossy().to_string(),
        entries,
    })
}

/// Creates a new directory inside the destination mount only. Writes are
/// restricted to `dest_root` (C-14 / ADR-0007) so output folders can never
/// target read-only source mounts.
pub fn create_directory(cfg: &WebConfig, parent: &Path, name: &str) -> Result<PathBuf, String> {
    let roots: Vec<&MountRoot> = vec![&cfg.dest_root];
    let candidate = resolve_new_child_in_roots(parent, name, &roots)?;
    if candidate.exists() {
        return Err(format!("already exists: {}", candidate.display()));
    }
    fs::create_dir(&candidate)
        .map_err(|e| format!("cannot create {}: {}", candidate.display(), e))?;
    Ok(candidate)
}

/// Deletes a file or directory tree inside a source mount. Mount roots are
/// never deletable and `confirmed` must be true.
pub fn delete_source_path(cfg: &WebConfig, target: &Path, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("deletion requires confirmed: true".to_string());
    }
    let roots: Vec<&MountRoot> = cfg.source_roots.iter().collect();
    let resolved = resolve_in_roots(target, &roots)?;
    if is_mount_root(&resolved, &roots) {
        return Err("refusing to delete a mount root".to_string());
    }
    let meta = fs::symlink_metadata(&resolved)
        .map_err(|e| format!("cannot stat {}: {}", resolved.display(), e))?;
    if meta.is_dir() {
        fs::remove_dir_all(&resolved)
            .map_err(|e| format!("cannot delete {}: {}", resolved.display(), e))
    } else {
        fs::remove_file(&resolved)
            .map_err(|e| format!("cannot delete {}: {}", resolved.display(), e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::mkv_tools::{clear_metadata_cache, set_capture_hook};
    use crate::core::processes::CompletedProcess;
    use std::collections::HashMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use tempfile::TempDir;

    struct Fixture {
        _tmp: TempDir,
        root: PathBuf,
        cfg: WebConfig,
    }

    fn fixture() -> Fixture {
        let tmp = TempDir::new().expect("tempdir");
        let root = tmp.path().to_path_buf();
        let src = root.join("src");
        let dst = root.join("dst");
        let cfgdir = root.join("cfg");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::create_dir_all(&cfgdir).unwrap();
        let cfg = WebConfig {
            source_roots: vec![MountRoot {
                id: "src".to_string(),
                label: "Source".to_string(),
                kind: "source".to_string(),
                path: src,
            }],
            dest_root: MountRoot {
                id: "dst".to_string(),
                label: "Dest".to_string(),
                kind: "dest".to_string(),
                path: dst,
            },
            config_dir: cfgdir,
            port: 8080,
            base_path: "/".to_string(),
            password: None,
            static_dir: root.join("static"),
        };
        Fixture {
            _tmp: tmp,
            root,
            cfg,
        }
    }

    fn roots(cfg: &WebConfig) -> Vec<&MountRoot> {
        cfg.all_roots()
    }

    fn getter(map: HashMap<&'static str, String>) -> impl Fn(&str) -> Option<String> {
        move |key: &str| map.get(key).cloned()
    }

    // --- WebConfig::from_env -------------------------------------------------

    #[test]
    fn from_env_uses_defaults_when_vars_absent() {
        let cfg = WebConfig::from_env_with(&getter(HashMap::new()));
        assert_eq!(cfg.port, 8080);
        assert_eq!(cfg.base_path, "/");
        assert_eq!(cfg.config_dir, PathBuf::from("/config"));
        assert_eq!(cfg.static_dir, PathBuf::from("/app/static"));
        assert_eq!(cfg.dest_root.path, PathBuf::from("/media/dest"));
        assert_eq!(cfg.source_roots.len(), 1);
        assert_eq!(cfg.source_roots[0].path, PathBuf::from("/media/source"));
        assert!(cfg.password.is_none());
    }

    #[test]
    fn from_env_parses_overrides_and_normalizes_base_path() {
        let mut map: HashMap<&'static str, String> = HashMap::new();
        map.insert(
            "SYNCFORGE_SOURCE_DIRS",
            "/media/a, /media/b ,/media/c".to_string(),
        );
        map.insert("SYNCFORGE_DEST_DIR", "/out".to_string());
        map.insert("SYNCFORGE_CONFIG_DIR", "/myconf".to_string());
        map.insert("SYNCFORGE_PORT", "9090".to_string());
        map.insert("SYNCFORGE_BASE_PATH", "app/".to_string());
        map.insert("SYNCFORGE_PASSWORD", "  secret  ".to_string());
        map.insert("SYNCFORGE_STATIC_DIR", "/srv/web".to_string());
        let cfg = WebConfig::from_env_with(&getter(map));
        assert_eq!(cfg.source_roots.len(), 3);
        assert_eq!(cfg.source_roots[0].path, PathBuf::from("/media/a"));
        assert_eq!(cfg.source_roots[2].path, PathBuf::from("/media/c"));
        assert_eq!(cfg.dest_root.path, PathBuf::from("/out"));
        assert_eq!(cfg.port, 9090);
        assert_eq!(cfg.base_path, "/app");
        assert_eq!(cfg.password.as_deref(), Some("secret"));
        assert_eq!(cfg.static_dir, PathBuf::from("/srv/web"));
    }

    #[test]
    fn base_path_root_and_trailing_slashes() {
        assert_eq!(normalize_base_path(""), "/");
        assert_eq!(normalize_base_path("/"), "/");
        assert_eq!(normalize_base_path("///"), "/");
        assert_eq!(normalize_base_path("/a/b/"), "/a/b");
        assert_eq!(normalize_base_path("a"), "/a");
    }

    #[test]
    fn all_roots_includes_sources_and_dest() {
        let f = fixture();
        let all = roots(&f.cfg);
        assert_eq!(all.len(), 2);
        assert!(all.contains(&&f.cfg.source_roots[0]));
        assert!(all.contains(&&f.cfg.dest_root));
    }

    // --- resolve_in_roots ----------------------------------------------------

    #[test]
    fn resolve_accepts_path_inside_root() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        let target = src.join("movies").join("film.mkv");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"x").unwrap();
        let resolved = resolve_in_roots(&target, &roots(&f.cfg)).unwrap();
        assert_eq!(resolved, fs::canonicalize(&target).unwrap());
    }

    #[test]
    fn resolve_rejects_parent_traversal() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        let err = resolve_in_roots(&src.join(".."), &roots(&f.cfg)).unwrap_err();
        assert!(err.to_lowercase().contains("traversal"), "{}", err);
        let err = resolve_in_roots(
            &src.join("a").join("..").join("..").join("etc"),
            &roots(&f.cfg),
        )
        .unwrap_err();
        assert!(err.to_lowercase().contains("traversal"), "{}", err);
    }

    #[test]
    fn resolve_rejects_absolute_path_outside_roots() {
        let f = fixture();
        let outside = f.root.join("elsewhere");
        fs::create_dir_all(&outside).unwrap();
        let err = resolve_in_roots(&outside, &roots(&f.cfg)).unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);
    }

    #[test]
    fn resolve_rejects_symlink_escape() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        let outside = f.root.join("outside");
        fs::create_dir_all(&outside).unwrap();

        let link = src.join("escape");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let err = resolve_in_roots(&link, &roots(&f.cfg)).unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);

        // Symlink chain that eventually escapes must also be rejected.
        let inner = src.join("inner");
        fs::create_dir_all(&inner).unwrap();
        let link2 = inner.join("out");
        std::os::unix::fs::symlink(&f.root, &link2).unwrap();
        let err = resolve_in_roots(&link2, &roots(&f.cfg)).unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);
    }

    #[test]
    fn resolve_rejects_dangling_symlinks() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        // A symlink whose target does not exist must not be re-joined onto a
        // missing tail and pass the containment check.
        let link = src.join("dangle");
        std::os::unix::fs::symlink(f.root.join("nowhere"), &link).unwrap();
        let err = resolve_in_roots(&link.join("secret.mkv"), &roots(&f.cfg)).unwrap_err();
        assert!(
            err.to_lowercase().contains("symlink"),
            "{}",
            err
        );
        let err = resolve_in_roots(&link, &roots(&f.cfg)).unwrap_err();
        assert!(err.to_lowercase().contains("symlink"), "{}", err);
    }

    #[test]
    fn resolve_allows_symlink_staying_inside_root() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        fs::create_dir_all(src.join("real")).unwrap();
        std::os::unix::fs::symlink(src.join("real"), src.join("link")).unwrap();
        let resolved = resolve_in_roots(&src.join("link"), &roots(&f.cfg)).unwrap();
        assert_eq!(resolved, fs::canonicalize(src.join("real")).unwrap());
    }

    #[test]
    fn resolve_handles_nonexistent_child_paths() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        let resolved = resolve_in_roots(&src.join("new").join("dir"), &roots(&f.cfg)).unwrap();
        assert_eq!(resolved, src.join("new").join("dir"));
    }

    // --- is_mount_root -------------------------------------------------------

    #[test]
    fn is_mount_root_detects_roots_only() {
        let f = fixture();
        let all = roots(&f.cfg);
        assert!(is_mount_root(&f.cfg.source_roots[0].path, &all));
        assert!(is_mount_root(&f.cfg.dest_root.path, &all));
        assert!(!is_mount_root(
            &f.cfg.source_roots[0].path.join("sub"),
            &all
        ));
        assert!(!is_mount_root(&f.root.join("elsewhere"), &all));
    }

    // --- create_directory ----------------------------------------------------

    #[test]
    fn create_directory_is_restricted_to_dest_root() {
        let f = fixture();
        let created = create_directory(&f.cfg, &f.cfg.dest_root.path, "output").unwrap();
        assert!(created.is_dir());
        // Writes into read-only source mounts are rejected (C-14 / ADR-0007).
        let err = create_directory(&f.cfg, &f.cfg.source_roots[0].path, "incoming").unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);
        assert!(!f.cfg.source_roots[0].path.join("incoming").exists());
    }

    #[test]
    fn create_directory_rejects_config_dir() {
        let f = fixture();
        let err = create_directory(&f.cfg, &f.cfg.config_dir, "nope").unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);
    }

    #[test]
    fn create_directory_rejects_bad_names() {
        let f = fixture();
        for bad in ["..", ".", "a/b", "", " ", "../x"] {
            let err = create_directory(&f.cfg, &f.cfg.dest_root.path, bad).unwrap_err();
            assert!(!err.is_empty(), "name {:?} should be rejected", bad);
        }
    }

    #[test]
    fn create_directory_rejects_existing_and_non_dir_parent() {
        let f = fixture();
        fs::create_dir(f.cfg.dest_root.path.join("dup")).unwrap();
        assert!(create_directory(&f.cfg, &f.cfg.dest_root.path, "dup").is_err());
        let file = f.cfg.dest_root.path.join("file.txt");
        fs::write(&file, b"x").unwrap();
        assert!(create_directory(&f.cfg, &file, "child").is_err());
    }

    // --- delete_source_path --------------------------------------------------

    #[test]
    fn delete_requires_confirmation() {
        let f = fixture();
        let file = f.cfg.source_roots[0].path.join("trash.txt");
        fs::write(&file, b"x").unwrap();
        let err = delete_source_path(&f.cfg, &file, false).unwrap_err();
        assert!(err.to_lowercase().contains("confirm"), "{}", err);
        assert!(file.exists());
    }

    #[test]
    fn delete_refuses_mount_roots() {
        let f = fixture();
        let err = delete_source_path(&f.cfg, &f.cfg.source_roots[0].path, true).unwrap_err();
        assert!(err.to_lowercase().contains("root"), "{}", err);
        assert!(f.cfg.source_roots[0].path.is_dir());

        let err = delete_source_path(&f.cfg, &f.cfg.dest_root.path, true).unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);
        assert!(f.cfg.dest_root.path.is_dir());
    }

    #[test]
    fn delete_rejects_paths_outside_source_mounts() {
        let f = fixture();
        let err =
            delete_source_path(&f.cfg, &f.cfg.dest_root.path.join("keep.txt"), true).unwrap_err();
        assert!(err.to_lowercase().contains("outside"), "{}", err);
    }

    #[test]
    fn delete_removes_files_and_directories() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        let file = src.join("a.txt");
        fs::write(&file, b"x").unwrap();
        delete_source_path(&f.cfg, &file, true).unwrap();
        assert!(!file.exists());

        let dir = src.join("season").join("ep1");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("b.mkv"), b"y").unwrap();
        delete_source_path(&f.cfg, &src.join("season"), true).unwrap();
        assert!(!src.join("season").exists());
    }

    #[test]
    fn delete_rejects_traversal() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        let err = delete_source_path(&f.cfg, &src.join("..").join("dst"), true).unwrap_err();
        assert!(err.to_lowercase().contains("traversal"), "{}", err);
    }

    // --- list_directory ------------------------------------------------------

    #[test]
    fn list_directory_sorts_entries_with_metadata() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        fs::write(src.join("z.txt"), b"hello").unwrap();
        fs::write(src.join("a.txt"), b"hi").unwrap();
        fs::create_dir(src.join("Movie.2024")).unwrap();
        fs::write(src.join("fake.mkv"), b"not really an mkv").unwrap();

        let resp = list_directory(&f.cfg, &Path::new("src")).unwrap();
        assert_eq!(resp.path, fs::canonicalize(src).unwrap().to_string_lossy());
        let names: Vec<&str> = resp.entries.iter().map(|e| e.name.as_str()).collect();
        // Directories first, then files alphabetically.
        assert_eq!(names, vec!["Movie.2024", "a.txt", "fake.mkv", "z.txt"]);

        let dir_entry = resp
            .entries
            .iter()
            .find(|e| e.name == "Movie.2024")
            .unwrap();
        assert!(dir_entry.is_dir);
        assert_eq!(dir_entry.video_count, 0);

        let file_entry = resp.entries.iter().find(|e| e.name == "z.txt").unwrap();
        assert!(!file_entry.is_dir);
        assert_eq!(file_entry.size_bytes, 5);
        assert!(file_entry.modified_epoch > 0);
        assert_eq!(file_entry.detected_title.as_deref(), Some("z"));
    }

    #[test]
    fn list_directory_by_root_id_and_absolute_path() {
        let f = fixture();
        fs::write(f.cfg.dest_root.path.join("out.mkv"), b"x").unwrap();
        let by_id = list_directory(&f.cfg, Path::new("dst")).unwrap();
        assert_eq!(by_id.entries.len(), 1);
        let by_path = list_directory(&f.cfg, &f.cfg.dest_root.path).unwrap();
        assert_eq!(by_path.entries.len(), 1);
        assert!(list_directory(&f.cfg, &f.root.join("nope")).is_err());
    }

    #[test]
    fn list_directory_does_not_fail_on_non_mkv() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        for name in ["notes.txt", "poster.jpg", "subs.srt", "song.mp3"] {
            fs::write(src.join(name), b"data").unwrap();
        }
        let resp = list_directory(&f.cfg, &Path::new("src")).unwrap();
        assert_eq!(resp.entries.len(), 4);
        for e in &resp.entries {
            assert_eq!(e.video_count, 0);
            assert!(e.audio_langs.is_empty());
            assert!(!e.multi_group);
        }
    }

    #[test]
    fn list_directory_probes_mkv_track_hints() {
        clear_metadata_cache();
        set_capture_hook(Some(Arc::new(|_argv: &[String], _cwd: Option<&Path>| {
            Ok(CompletedProcess {
                cmd: vec![],
                returncode: 0,
                stdout: r#"{"tracks":[
                    {"id":1,"type":"video","codec":"AVC"},
                    {"id":2,"type":"audio","properties":{"language":"eng"}},
                    {"id":3,"type":"audio","properties":{"language":"eng"}},
                    {"id":4,"type":"subtitles","properties":{"language":"ita"}}
                ]}"#
                .to_string(),
                stderr: String::new(),
            })
        })));

        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        fs::write(src.join("show.mkv"), b"x").unwrap();
        fs::write(src.join("other.mkv"), b"x").unwrap();

        let resp = list_directory(&f.cfg, &Path::new("src")).unwrap();
        set_capture_hook(None);
        clear_metadata_cache();

        let mkv = resp.entries.iter().find(|e| e.name == "show.mkv").unwrap();
        assert_eq!(mkv.video_count, 1);
        assert_eq!(mkv.sub_count, 1);
        assert_eq!(mkv.audio_langs, vec!["eng".to_string()]);
        assert_eq!(mkv.sub_langs, vec!["ita".to_string()]);
        // A single file entry can never span multiple track groups.
        assert!(!mkv.multi_group);
        assert_eq!(mkv.detected_title.as_deref(), Some("show"));
    }

    #[test]
    fn list_directory_rejects_traversal_and_non_dir() {
        let f = fixture();
        let src = &f.cfg.source_roots[0].path;
        fs::write(src.join("file.txt"), b"x").unwrap();
        assert!(list_directory(&f.cfg, &src.join("..")).is_err());
        assert!(list_directory(&f.cfg, &src.join("file.txt")).is_err());
    }
}
