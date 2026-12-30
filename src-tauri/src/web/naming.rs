//! Radarr/Sonarr-style naming and collision engine for the web backend.
//!
//! Deterministic title/metadata detection from release-style filenames plus
//! collision-safe preview of the renamed output layout.

use crate::core::matcher::extract_episode_key;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn default_true() -> bool {
    true
}

fn default_movie() -> String {
    "movie".to_string()
}

fn default_one() -> u32 {
    1
}

/// Naming options for the Radarr/Sonarr-style rename engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamingOptions {
    /// When false, original file names are preserved inside the target folder.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// `"movie"` or `"series"`.
    #[serde(default = "default_movie")]
    pub media_kind: String,
    /// Manual title override; empty means "use the detected title".
    #[serde(default)]
    pub title: String,
    /// Manual year override; empty means "use the detected year".
    #[serde(default)]
    pub year: String,
    /// Season used when a series file carries no season information.
    #[serde(default = "default_one")]
    pub season: u32,
    /// Keep resolution/codec/source tags in the generated file names.
    #[serde(default)]
    pub keep_quality_tags: bool,
    /// Write directly into `dest_category_dir` without a subfolder.
    #[serde(default)]
    pub save_directly: bool,
}

/// What to do when the target file name already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollisionPolicy {
    Overwrite,
    Skip,
    Suffix,
}

/// Deterministic title/metadata hints extracted from a release-style filename.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedMediaHints {
    pub title: String,
    pub year: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub quality_tags: Vec<String>,
    /// Guessed `"movie"` or `"series"` from the detected numbering.
    pub media_kind: String,
    /// One of `"Anime"`, `"Movies"`, `"TV Shows"`.
    pub suggested_category: String,
}

/// Per-file renaming preview entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamingFilePreview {
    pub orig_path: String,
    pub orig_name: String,
    pub out_name: String,
    pub collision: bool,
}

/// Preview of a renamed output layout. `folder_path` is the folder of the
/// first previewed file (batches spanning several seasons still report every
/// file name, but only one folder).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamingPreview {
    pub folder_path: String,
    pub folder_exists: bool,
    pub files: Vec<NamingFilePreview>,
    /// Full target paths that already exist on disk.
    pub collisions: Vec<String>,
}

/// Compiled patterns shared by the detection helpers.
struct Patterns {
    brackets: Regex,
    parens: Regex,
    year: Regex,
    tags: Regex,
    season_ep: Regex,
    x_pattern: Regex,
    ep: Regex,
    dash: Regex,
    release_group: Regex,
    season_dir: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| Patterns {
        brackets: Regex::new(r"\[[^\]]*\]").unwrap(),
        parens: Regex::new(r"\(\s*\)").unwrap(),
        year: Regex::new(r"(?:^|[^0-9])(19\d{2}|20\d{2})(?:$|[^0-9])").unwrap(),
        // Boundary-free tag pattern; surrounding delimiters are validated in
        // `find_tag_matches` so adjacent tags (e.g. `1080p.BluRay.x264`) are
        // each matched without consuming the shared delimiter.
        tags: Regex::new(
            r"(?i)(2160p|1080p|720p|576p|480p|4k|uhd|x264|x265|h\.?264|h\.?265|hevc|av1|10bit|8bit|dvdrip|hdtv|aac\d*(?:\.\d+)?|eac3|ac3|ddp\d*(?:\.\d+)?|flac|dts|mp3|bluray|web-?dl|webrip|bdrip|remux)",
        )
        .unwrap(),
        season_ep: Regex::new(
            r"(?i)(?:^|[^a-zA-Z0-9])S(\d{1,2})\s*[._-]?\s*E(\d{1,3})(?:$|[^a-zA-Z0-9])",
        )
        .unwrap(),
        x_pattern: Regex::new(r"(?i)(?:^|[^a-zA-Z0-9])(\d{1,2})x(\d{1,3})(?:$|[^a-zA-Z0-9])").unwrap(),
        ep: Regex::new(
            r"(?i)(?:^|[^a-zA-Z0-9])(?:episode|ep\.?|e)\.?\s*(\d{1,3})(?:v\d)?(?:$|[^a-zA-Z0-9])",
        )
        .unwrap(),
        dash: Regex::new(r"(?:[-_]\s*|\s+-\s+)(\d{1,3})(?:v\d)?(?:$|[^0-9])").unwrap(),
        release_group: Regex::new(r"(?:\s)-\s*[A-Z0-9]{2,}$").unwrap(),
        season_dir: Regex::new(r"(?i)^(?:season|s)[\s_.-]*(\d{1,3})$").unwrap(),
    })
}

/// Replaces path-illegal characters with spaces, collapses whitespace, and
/// falls back to `untitled` when nothing usable remains. Generated names can
/// never contain `/` or `\`, so naming cannot introduce path traversal.
fn sanitize_name(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed: String = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim().trim_end_matches('.').trim().to_string();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "untitled".to_string()
    } else {
        trimmed
    }
}

fn strip_bracket_groups(raw: &str) -> String {
    patterns().brackets.replace_all(raw, " ").to_string()
}

fn extract_year(base: &str) -> Option<String> {
    patterns().year.captures(base).map(|c| c[1].to_string())
}

/// Finds standalone quality-tag occurrences (start/end must not be adjacent
/// to alphanumeric characters) as `(start, end, tag)` byte spans.
fn find_tag_matches(s: &str) -> Vec<(usize, usize, String)> {
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    let bytes = s.as_bytes();
    for caps in patterns().tags.captures_iter(s) {
        let m = caps.get(0).unwrap();
        let before_ok = m.start() == 0 || !bytes[m.start() - 1].is_ascii_alphanumeric();
        let after_ok = m.end() == s.len() || !bytes[m.end()].is_ascii_alphanumeric();
        if before_ok && after_ok {
            out.push((m.start(), m.end(), caps[1].to_string()));
        }
    }
    out
}

fn extract_quality_tags(base: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for (_, _, tag) in find_tag_matches(base) {
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
            tags.push(tag);
        }
    }
    tags
}

fn remove_quality_tags(s: &str) -> String {
    let matches = find_tag_matches(s);
    if matches.is_empty() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for (start, end, _) in matches {
        out.push_str(&s[last..start]);
        out.push(' ');
        last = end;
    }
    out.push_str(&s[last..]);
    out
}

/// Strips release groups, CRC hashes, years, quality tags and episode
/// numbering from a filename stem, then normalizes separators.
fn clean_title(base: &str) -> String {
    let p = patterns();
    let mut s = p.brackets.replace_all(base, " ").to_string();
    s = p.year.replace_all(&s, " ").to_string();
    s = remove_quality_tags(&s);
    s = p.season_ep.replace_all(&s, " ").to_string();
    s = p.x_pattern.replace_all(&s, " ").to_string();
    s = p.ep.replace_all(&s, " ").to_string();
    s = p.dash.replace_all(&s, " ").to_string();
    s = p.parens.replace_all(&s, " ").to_string();
    s = s.replace(['.', '_'], " ");
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed
        .trim_matches(|c: char| matches!(c, '-' | '_' | '.' | '\'' | ':' | ',' | '!' | '?' | ' '))
        .to_string();
    let no_group = p.release_group.replace(&trimmed, "").to_string();
    let trimmed = no_group
        .trim_matches(|c: char| matches!(c, '-' | '_' | '.' | '\'' | ':' | ',' | '!' | '?' | ' '))
        .to_string();
    sanitize_name(&trimmed)
}

fn detect_one(path: &str) -> DetectedMediaHints {
    let base = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    let year = extract_year(&strip_bracket_groups(&base));
    let ep = extract_episode_key(path);
    let tags = extract_quality_tags(&base);
    let season = ep.as_ref().and_then(|k| k.season);
    let episode = ep.as_ref().map(|k| k.episode);
    let media_kind = if season.is_some() || episode.is_some() {
        "series"
    } else {
        "movie"
    }
    .to_string();
    let suggested_category = if media_kind == "series" {
        if tags.iter().any(|t| {
            let l = t.to_lowercase();
            l == "10bit" || l == "av1"
        }) {
            "Anime"
        } else {
            "TV Shows"
        }
    } else {
        "Movies"
    }
    .to_string();
    DetectedMediaHints {
        title: clean_title(&base),
        year,
        season,
        episode,
        quality_tags: tags,
        media_kind,
        suggested_category,
    }
}

/// Detects title, year, season/episode, quality tags, media kind and a
/// suggested library category for each release-style file path.
pub fn detect_media_metadata(file_paths: &[String]) -> Vec<DetectedMediaHints> {
    file_paths.iter().map(|p| detect_one(p)).collect()
}

/// Parses a season number from a folder/file component such as `Season 03`
/// or `S03`.
fn parse_season_component(name: &str) -> Option<u32> {
    patterns()
        .season_dir
        .captures(name)
        .and_then(|c| c[1].parse().ok())
}

/// Derives the season from the source file's parent folder (e.g.
/// `/src/Show/Season 03/episode.mkv` -> `Some(3)`).
fn season_from_source_path(path: &str) -> Option<u32> {
    let parent = Path::new(path).parent()?;
    let comp = parent.components().next_back()?;
    parse_season_component(&comp.as_os_str().to_string_lossy())
}

fn season_folder_name(season: u32) -> String {
    format!("Season {:02}", season)
}

fn year_part_of(year: &str) -> String {
    let y = year.trim();
    if y.is_empty() {
        String::new()
    } else {
        format!(" ({})", sanitize_name(y))
    }
}

fn quality_tags_suffix(tags: &[String], keep: bool) -> String {
    if keep && !tags.is_empty() {
        format!(" [{}]", tags.join(" "))
    } else {
        String::new()
    }
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn extension_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mkv")
        .to_string()
}

/// Appends ` (1)`, ` (2)`, ... before the extension until the path is free.
fn suffixed_path(target: &Path) -> PathBuf {
    let stem = target.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let ext = target.extension().and_then(|e| e.to_str());
    for n in 1..=999u32 {
        let name = match ext {
            Some(ext) => format!("{} ({}).{}", stem, n, ext),
            None => format!("{} ({})", stem, n),
        };
        let candidate = match target.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.join(name),
            _ => PathBuf::from(name),
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    target.to_path_buf()
}

/// Resolves the destination path for a file whose target already exists.
///
/// - [`CollisionPolicy::Overwrite`] returns the target itself (the caller
///   performs an atomic rename over it).
/// - [`CollisionPolicy::Skip`] returns `None` (the file is not written).
/// - [`CollisionPolicy::Suffix`] returns the first ` (n)`-suffixed free path.
///
/// A non-existent target is returned as-is for every policy.
pub fn resolve_collision_path(target: &Path, policy: CollisionPolicy) -> Option<PathBuf> {
    if !target.exists() {
        return Some(target.to_path_buf());
    }
    match policy {
        CollisionPolicy::Overwrite => Some(target.to_path_buf()),
        CollisionPolicy::Skip => None,
        CollisionPolicy::Suffix => Some(suffixed_path(target)),
    }
}

/// Moves `src` to `dst`, preferring a same-filesystem rename. When the rename
/// fails (e.g. across filesystems) it falls back to copying through a hidden
/// temporary file next to `dst`, renaming it into place, and unlinking `src`.
pub fn atomic_move_file(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.exists() {
        return Err(format!("source does not exist: {}", src.display()));
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            let parent = match dst.parent() {
                Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
                _ => PathBuf::from("."),
            };
            let dst_name = dst
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "media".to_string());
            let tmp = parent.join(format!(
                ".{}.syncforge-move-{}",
                dst_name,
                uuid::Uuid::new_v4()
            ));
            fs::copy(src, &tmp).map_err(|e| {
                format!("cannot copy {} to {}: {}", src.display(), tmp.display(), e)
            })?;
            // On Unix `rename` replaces `dst` atomically; unlinking it first
            // would open a window where the target is missing. Windows cannot
            // rename over an existing file, so retry once after removal only
            // when the rename actually failed because the target exists.
            match fs::rename(&tmp, dst) {
                Ok(()) => {
                    let _ = fs::remove_file(src);
                    Ok(())
                }
                Err(e) => {
                    if dst.exists() {
                        let _ = fs::remove_file(dst);
                        match fs::rename(&tmp, dst) {
                            Ok(()) => {
                                let _ = fs::remove_file(src);
                                return Ok(());
                            }
                            Err(retry) => {
                                let _ = fs::remove_file(&tmp);
                                return Err(format!(
                                    "cannot move {} to {}: {}",
                                    src.display(),
                                    dst.display(),
                                    retry
                                ));
                            }
                        }
                    }
                    let _ = fs::remove_file(&tmp);
                    Err(format!(
                        "cannot move {} to {}: {}",
                        src.display(),
                        dst.display(),
                        e
                    ))
                }
            }
        }
    }
}

/// Computes the renamed output layout for `source_files` inside
/// `dest_category_dir`.
///
/// - Movie: `<Title> (<Year>)/<Title> (<Year>)[ <QualityTags>].mkv`, with the
///   `(<Year>)` part omitted when the year is blank.
/// - Series: `<Title>/Season <SS>/<Title> - S<SS>E<EE>[ <QualityTags>].mkv`
///   (zero-padded). The `Season <SS>` folder is not appended when
///   `dest_category_dir` already ends with that season's folder; the season
///   falls back to the source file's season folder, then to `naming.season`.
/// - `save_directly` writes into `dest_category_dir` without a subfolder.
/// - `enabled: false` preserves the original file names.
pub fn compute_naming_preview(
    dest_category_dir: &str,
    source_files: &[String],
    naming: &NamingOptions,
    collision_policy: CollisionPolicy,
) -> NamingPreview {
    let dest = Path::new(dest_category_dir);
    let dest_is_dir = dest.is_dir();

    if source_files.is_empty() {
        return NamingPreview {
            folder_path: dest_category_dir.to_string(),
            folder_exists: dest_is_dir,
            files: Vec::new(),
            collisions: Vec::new(),
        };
    }

    let mut files: Vec<NamingFilePreview> = Vec::new();
    let mut collisions: Vec<String> = Vec::new();
    let mut first_folder: Option<PathBuf> = None;

    // Auto-naming off: keep the original relative file names inside the target.
    if !naming.enabled {
        for src in source_files {
            let orig_name = file_name_of(src);
            let target = dest.join(&orig_name);
            let collision = target.exists();
            let out_name = match resolve_collision_path(&target, collision_policy) {
                Some(p) => p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| orig_name.clone()),
                None => orig_name.clone(),
            };
            if collision {
                collisions.push(target.to_string_lossy().to_string());
            }
            files.push(NamingFilePreview {
                orig_path: src.clone(),
                orig_name,
                out_name,
                collision,
            });
        }
        return NamingPreview {
            folder_path: dest_category_dir.to_string(),
            folder_exists: dest_is_dir,
            files,
            collisions,
        };
    }

    let hints = detect_media_metadata(source_files);
    let is_series = naming.media_kind.eq_ignore_ascii_case("series");
    let batch_title = if !naming.title.trim().is_empty() {
        sanitize_name(&naming.title)
    } else {
        hints[0].title.clone()
    };
    let batch_year = if !naming.year.trim().is_empty() {
        naming.year.trim().to_string()
    } else {
        hints[0].year.clone().unwrap_or_default()
    };

    for (src, hint) in source_files.iter().zip(hints.iter()) {
        let ext = extension_of(src);
        let season = hint
            .season
            .or_else(|| season_from_source_path(src))
            .unwrap_or(naming.season);
        let tags_part = quality_tags_suffix(&hint.quality_tags, naming.keep_quality_tags);
        let title = sanitize_name(&batch_title);

        let (folder_parts, out_base) = if is_series {
            if let Some(ee) = hint.episode {
                let last_component = dest
                    .components()
                    .next_back()
                    .map(|c| c.as_os_str().to_string_lossy().to_string());
                let dest_is_same_season = last_component
                    .as_deref()
                    .map(|c| parse_season_component(c) == Some(season))
                    .unwrap_or(false);
                let dest_is_title = last_component
                    .as_deref()
                    .map(|c| c.eq_ignore_ascii_case(&title))
                    .unwrap_or(false);
                // Avoid double-nesting: when the destination already ends
                // with `Season XX`, write directly into it (no `Title`
                // folder); when it already ends with `Title`, append only
                // the `Season XX` folder.
                let parts: Vec<String> = if dest_is_same_season {
                    Vec::new()
                } else if dest_is_title {
                    vec![season_folder_name(season)]
                } else {
                    vec![title.clone(), season_folder_name(season)]
                };
                (
                    parts,
                    format!("{} - S{:02}E{:02}{}", title, season, ee, tags_part),
                )
            } else {
                // Series files without episode numbering fall back to
                // movie-style naming.
                let year_part = year_part_of(&batch_year);
                (
                    vec![format!("{}{}", title, year_part)],
                    format!("{}{}{}", title, year_part, tags_part),
                )
            }
        } else {
            let year_part = year_part_of(&batch_year);
            (
                vec![format!("{}{}", title, year_part)],
                format!("{}{}{}", title, year_part, tags_part),
            )
        };

        let folder = if naming.save_directly {
            dest.to_path_buf()
        } else {
            let mut f = dest.to_path_buf();
            for part in folder_parts {
                f = f.join(part);
            }
            f
        };

        let out_name = format!("{}.{}", out_base, ext);
        let target = folder.join(&out_name);
        let collision = target.exists();
        let final_out_name = match resolve_collision_path(&target, collision_policy) {
            Some(p) => p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| out_name.clone()),
            None => out_name.clone(),
        };
        if collision {
            collisions.push(target.to_string_lossy().to_string());
        }
        files.push(NamingFilePreview {
            orig_path: src.clone(),
            orig_name: file_name_of(src),
            out_name: final_out_name,
            collision,
        });
        if first_folder.is_none() {
            first_folder = Some(folder);
        }
    }

    let (folder_path, folder_exists) = match &first_folder {
        Some(f) => (f.to_string_lossy().to_string(), f.is_dir()),
        None => (dest_category_dir.to_string(), dest_is_dir),
    };

    NamingPreview {
        folder_path,
        folder_exists,
        files,
        collisions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn naming_opts(kind: &str) -> NamingOptions {
        NamingOptions {
            enabled: true,
            media_kind: kind.to_string(),
            title: String::new(),
            year: String::new(),
            season: 1,
            keep_quality_tags: true,
            save_directly: false,
        }
    }

    // --- NamingOptions / CollisionPolicy serde --------------------------------

    #[test]
    fn naming_options_serde_defaults_and_camel_case() {
        let o: NamingOptions = serde_json::from_str("{}").unwrap();
        assert!(o.enabled);
        assert_eq!(o.media_kind, "movie");
        assert_eq!(o.season, 1);
        assert!(!o.keep_quality_tags);
        assert!(!o.save_directly);

        let o2: NamingOptions = serde_json::from_str(
            r#"{"mediaKind":"series","keepQualityTags":true,"saveDirectly":true}"#,
        )
        .unwrap();
        assert_eq!(o2.media_kind, "series");
        assert!(o2.keep_quality_tags);
        assert!(o2.save_directly);

        let p: CollisionPolicy = serde_json::from_str("\"suffix\"").unwrap();
        assert_eq!(p, CollisionPolicy::Suffix);
        let p2: CollisionPolicy = serde_json::from_str("\"overwrite\"").unwrap();
        assert_eq!(p2, CollisionPolicy::Overwrite);
    }

    // --- detect_media_metadata -------------------------------------------------

    #[test]
    fn detects_movie_with_year_and_quality_tags() {
        let hints =
            detect_media_metadata(&["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()]);
        assert_eq!(hints.len(), 1);
        let h = &hints[0];
        assert_eq!(h.title, "Inception");
        assert_eq!(h.year.as_deref(), Some("2010"));
        assert_eq!(h.season, None);
        assert_eq!(h.episode, None);
        assert_eq!(h.quality_tags, vec!["1080p", "BluRay", "x264"]);
        assert_eq!(h.media_kind, "movie");
        assert_eq!(h.suggested_category, "Movies");
    }

    #[test]
    fn detects_movie_without_year() {
        let hints = detect_media_metadata(&["/src/Movie.Title.1080p.mkv".to_string()]);
        assert_eq!(hints[0].title, "Movie Title");
        assert_eq!(hints[0].year, None);
        assert_eq!(hints[0].media_kind, "movie");
        assert_eq!(hints[0].suggested_category, "Movies");
    }

    #[test]
    fn detects_series_with_brackets_crc_and_episode() {
        let hints = detect_media_metadata(&[
            "/src/[SubsPlease] Frieren - S01E05 (2024) [1080p] [A1B2C3D4].mkv".to_string(),
        ]);
        let h = &hints[0];
        assert_eq!(h.title, "Frieren");
        assert_eq!(h.year.as_deref(), Some("2024"));
        assert_eq!(h.season, Some(1));
        assert_eq!(h.episode, Some(5));
        assert_eq!(h.quality_tags, vec!["1080p"]);
        assert_eq!(h.media_kind, "series");
        assert_eq!(h.suggested_category, "TV Shows");
    }

    #[test]
    fn suggests_anime_category_for_fansub_tags() {
        let hints = detect_media_metadata(&[
            "/src/[SubsPlease] Some Show - 05 [1080p][10bit].mkv".to_string()
        ]);
        let h = &hints[0];
        assert_eq!(h.episode, Some(5));
        assert_eq!(h.media_kind, "series");
        assert_eq!(h.suggested_category, "Anime");
    }

    #[test]
    fn sanitizes_path_illegal_characters_in_title() {
        let hints = detect_media_metadata(&["/src/Bad:Title*Here?.mkv".to_string()]);
        assert_eq!(hints[0].title, "Bad Title Here");
    }

    // --- compute_naming_preview -------------------------------------------------

    #[test]
    fn preview_movie_with_year() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let preview = compute_naming_preview(
            dest,
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &naming_opts("movie"),
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, format!("{}/Inception (2010)", dest));
        assert!(!preview.folder_exists);
        assert_eq!(preview.files.len(), 1);
        let f = &preview.files[0];
        assert_eq!(
            f.orig_path,
            "/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv"
        );
        assert_eq!(f.orig_name, "Inception.2010.1080p.BluRay.x264-GROUP.mkv");
        assert_eq!(f.out_name, "Inception (2010) [1080p BluRay x264].mkv");
        assert!(!f.collision);
        assert!(preview.collisions.is_empty());
    }

    #[test]
    fn preview_movie_without_year_omits_year() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let preview = compute_naming_preview(
            dest,
            &["/src/Movie.Title.1080p.mkv".to_string()],
            &naming_opts("movie"),
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, format!("{}/Movie Title", dest));
        assert_eq!(preview.files[0].out_name, "Movie Title [1080p].mkv");
    }

    #[test]
    fn preview_series_with_season_folder() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let preview = compute_naming_preview(
            dest,
            &["/src/[SubsPlease] Frieren - S01E05 (2024) [1080p] [A1B2C3D4].mkv".to_string()],
            &naming_opts("series"),
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, format!("{}/Frieren/Season 01", dest));
        assert_eq!(preview.files[0].out_name, "Frieren - S01E05 [1080p].mkv");
    }

    #[test]
    fn preview_series_avoids_double_season_nesting() {
        let tmp = TempDir::new().unwrap();
        let season_dir = tmp.path().join("Frieren").join("Season 01");
        fs::create_dir_all(&season_dir).unwrap();
        let preview = compute_naming_preview(
            season_dir.to_str().unwrap(),
            &["/src/Frieren.S01E05.1080p.mkv".to_string()],
            &naming_opts("series"),
            CollisionPolicy::Overwrite,
        );
        // The destination already ends with `Season 01`, so neither the
        // `Frieren` title folder nor a second season folder is appended.
        assert_eq!(
            preview.folder_path,
            season_dir.to_str().unwrap().to_string()
        );
        // The destination folder already exists.
        assert!(preview.folder_exists);
    }

    #[test]
    fn preview_series_avoids_title_nesting_under_title_folder() {
        let tmp = TempDir::new().unwrap();
        let title_dir = tmp.path().join("Frieren");
        fs::create_dir_all(&title_dir).unwrap();
        let preview = compute_naming_preview(
            title_dir.to_str().unwrap(),
            &["/src/Frieren.S01E05.1080p.mkv".to_string()],
            &naming_opts("series"),
            CollisionPolicy::Overwrite,
        );
        // The destination already ends with the title, so only the season
        // folder is appended.
        assert_eq!(
            preview.folder_path,
            format!("{}/Season 01", title_dir.to_str().unwrap())
        );
        assert!(!preview.folder_exists);
    }

    #[test]
    fn preview_series_season_from_source_folder_when_name_lacks_it() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let preview = compute_naming_preview(
            dest,
            &["/src/Show/Season 03/Show - 05 [1080p].mkv".to_string()],
            &naming_opts("series"),
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, format!("{}/Show/Season 03", dest));
        assert_eq!(preview.files[0].out_name, "Show - S03E05 [1080p].mkv");
    }

    #[test]
    fn preview_series_without_episode_falls_back_to_movie_style() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let preview = compute_naming_preview(
            dest,
            &["/src/Some.Movie.Extra.1080p.mkv".to_string()],
            &naming_opts("series"),
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, format!("{}/Some Movie Extra", dest));
        assert_eq!(preview.files[0].out_name, "Some Movie Extra [1080p].mkv");
    }

    #[test]
    fn preview_quality_tags_toggle() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let mut opts = naming_opts("movie");
        opts.keep_quality_tags = false;
        let preview = compute_naming_preview(
            dest,
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &opts,
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.files[0].out_name, "Inception (2010).mkv");
    }

    #[test]
    fn preview_naming_disabled_preserves_original_names() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let mut opts = naming_opts("movie");
        opts.enabled = false;
        let preview = compute_naming_preview(
            dest,
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &opts,
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, dest);
        assert_eq!(
            preview.files[0].out_name,
            "Inception.2010.1080p.BluRay.x264-GROUP.mkv"
        );
        assert!(!preview.files[0].collision);
    }

    #[test]
    fn preview_save_directly_skips_subfolder() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let mut opts = naming_opts("movie");
        opts.save_directly = true;
        let preview = compute_naming_preview(
            dest,
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &opts,
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, dest);
        assert_eq!(
            preview.files[0].out_name,
            "Inception (2010) [1080p BluRay x264].mkv"
        );
    }

    #[test]
    fn preview_sanitizes_title_override() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let mut opts = naming_opts("movie");
        opts.title = "Bad/Title:Here".to_string();
        let preview = compute_naming_preview(
            dest,
            &["/src/whatever.mkv".to_string()],
            &opts,
            CollisionPolicy::Overwrite,
        );
        assert_eq!(preview.folder_path, format!("{}/Bad Title Here", dest));
        assert!(!preview.files[0].out_name.contains('/'));
    }

    #[test]
    fn preview_with_no_source_files() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().to_str().unwrap();
        let preview =
            compute_naming_preview(dest, &[], &naming_opts("movie"), CollisionPolicy::Overwrite);
        assert_eq!(preview.folder_path, dest);
        assert!(preview.folder_exists);
        assert!(preview.files.is_empty());
        assert!(preview.collisions.is_empty());
    }

    // --- collision reporting in preview ----------------------------------------

    #[test]
    fn preview_collision_overwrite_flags_collision() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().join("Inception (2010)");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("Inception (2010) [1080p BluRay x264].mkv"), b"x").unwrap();
        let preview = compute_naming_preview(
            tmp.path().to_str().unwrap(),
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &naming_opts("movie"),
            CollisionPolicy::Overwrite,
        );
        assert!(preview.files[0].collision);
        assert_eq!(
            preview.files[0].out_name,
            "Inception (2010) [1080p BluRay x264].mkv"
        );
        assert_eq!(preview.collisions.len(), 1);
        assert!(preview.collisions[0].ends_with("Inception (2010) [1080p BluRay x264].mkv"));
    }

    #[test]
    fn preview_collision_skip_flags_collision() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().join("Inception (2010)");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("Inception (2010) [1080p BluRay x264].mkv"), b"x").unwrap();
        let preview = compute_naming_preview(
            tmp.path().to_str().unwrap(),
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &naming_opts("movie"),
            CollisionPolicy::Skip,
        );
        assert!(preview.files[0].collision);
        assert_eq!(
            preview.files[0].out_name,
            "Inception (2010) [1080p BluRay x264].mkv"
        );
    }

    #[test]
    fn preview_collision_suffix_policy_appends_counter() {
        let tmp = TempDir::new().unwrap();
        let dest = tmp.path().join("Inception (2010)");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("Inception (2010) [1080p BluRay x264].mkv"), b"x").unwrap();
        let preview = compute_naming_preview(
            tmp.path().to_str().unwrap(),
            &["/src/Inception.2010.1080p.BluRay.x264-GROUP.mkv".to_string()],
            &naming_opts("movie"),
            CollisionPolicy::Suffix,
        );
        assert!(preview.files[0].collision);
        assert_eq!(
            preview.files[0].out_name,
            "Inception (2010) [1080p BluRay x264] (1).mkv"
        );
        assert_eq!(preview.collisions.len(), 1);
    }

    // --- resolve_collision_path --------------------------------------------------

    #[test]
    fn resolve_collision_free_target_returns_target_for_all_policies() {
        let tmp = TempDir::new().unwrap();
        let target = tmp.path().join("free.mkv");
        for policy in [
            CollisionPolicy::Overwrite,
            CollisionPolicy::Skip,
            CollisionPolicy::Suffix,
        ] {
            assert_eq!(
                resolve_collision_path(&target, policy),
                Some(target.clone())
            );
        }
    }

    #[test]
    fn resolve_collision_overwrite_returns_target() {
        let tmp = TempDir::new().unwrap();
        let target = tmp.path().join("taken.mkv");
        fs::write(&target, b"x").unwrap();
        assert_eq!(
            resolve_collision_path(&target, CollisionPolicy::Overwrite),
            Some(target.clone())
        );
    }

    #[test]
    fn resolve_collision_skip_returns_none() {
        let tmp = TempDir::new().unwrap();
        let target = tmp.path().join("taken.mkv");
        fs::write(&target, b"x").unwrap();
        assert_eq!(resolve_collision_path(&target, CollisionPolicy::Skip), None);
    }

    #[test]
    fn resolve_collision_suffix_appends_counters_before_extension() {
        let tmp = TempDir::new().unwrap();
        let target = tmp.path().join("taken.mkv");
        fs::write(&target, b"x").unwrap();
        fs::write(tmp.path().join("taken (1).mkv"), b"x").unwrap();
        let resolved = resolve_collision_path(&target, CollisionPolicy::Suffix).unwrap();
        assert_eq!(resolved, tmp.path().join("taken (2).mkv"));
    }

    // --- atomic_move_file ----------------------------------------------------------

    #[test]
    fn atomic_move_file_renames_within_filesystem() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("a.mkv");
        let dst = tmp.path().join("b.mkv");
        fs::write(&src, b"payload").unwrap();
        atomic_move_file(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"payload");
        assert!(!src.exists());
    }

    #[test]
    fn atomic_move_file_overwrites_existing_destination() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("a.mkv");
        let dst = tmp.path().join("b.mkv");
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        atomic_move_file(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        assert!(!src.exists());
    }

    #[test]
    fn atomic_move_file_errors_on_missing_source() {
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("missing.mkv");
        let dst = tmp.path().join("b.mkv");
        let err = atomic_move_file(&src, &dst).unwrap_err();
        assert!(!err.is_empty());
        assert!(!dst.exists());
    }
}
