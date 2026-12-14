use std::path::Path;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeKey {
    pub season: Option<u32>,
    pub episode: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedPair {
    pub target: String,
    pub source: String,
    pub season: Option<u32>,
    pub episode: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeMatchResult {
    pub matched_pairs: Vec<MatchedPair>,
    pub unmatched_targets: Vec<String>,
    pub unmatched_sources: Vec<String>,
}

/// Extract season/episode numbering (e.g. `S01E02`, `1x02`, `EP02`, `- 02`) from a filename.
pub fn extract_episode_key(file_path: &str) -> Option<EpisodeKey> {
    if file_path.trim().is_empty() {
        return None;
    }

    let base = Path::new(file_path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if base.is_empty() {
        return None;
    }

    let re_crc = Regex::new(r"\[[0-9A-Fa-f]{8}\]").unwrap();
    let re_year = Regex::new(r"(?:^|[^0-9])(?:19|20)\d{2}(?:$|[^0-9])").unwrap();
    let re_tags = Regex::new(
        r"(?i)(?:^|[^a-zA-Z0-9])(?:2160p|1080p|720p|576p|480p|4k|uhd|x264|x265|h\.?264|h\.?265|hevc|av1|10bit|8bit|aac\d*(?:\.\d+)?|eac3|ac3|ddp\d*(?:\.\d+)?|flac|dts|mp3|bluray|web-?dl|webrip|bdrip|remux)(?:$|[^a-zA-Z0-9])",
    )
    .unwrap();

    let mut cleaned = re_crc.replace_all(&base, " ").to_string();
    cleaned = re_year.replace_all(&cleaned, " ").to_string();
    cleaned = re_tags.replace_all(&cleaned, " ").to_string();

    let re_se = Regex::new(r"(?i)(?:^|[^a-zA-Z0-9])S(\d{1,2})\s*[._-]?\s*E(\d{1,3})(?:$|[^a-zA-Z0-9])").unwrap();
    if let Some(caps) = re_se.captures(&cleaned) {
        if let (Ok(season), Ok(episode)) = (caps[1].parse::<u32>(), caps[2].parse::<u32>()) {
            return Some(EpisodeKey {
                season: Some(season),
                episode,
            });
        }
    }

    let re_x = Regex::new(r"(?i)(?:^|[^a-zA-Z0-9])(\d{1,2})x(\d{1,3})(?:$|[^a-zA-Z0-9])").unwrap();
    if let Some(caps) = re_x.captures(&cleaned) {
        if let (Ok(season), Ok(episode)) = (caps[1].parse::<u32>(), caps[2].parse::<u32>()) {
            return Some(EpisodeKey {
                season: Some(season),
                episode,
            });
        }
    }

    let re_ep = Regex::new(r"(?i)(?:^|[^a-zA-Z0-9])(?:episode|ep\.?|e)\.?\s*(\d{1,3})(?:v\d)?(?:$|[^a-zA-Z0-9])").unwrap();
    if let Some(caps) = re_ep.captures(&cleaned) {
        if let Ok(episode) = caps[1].parse::<u32>() {
            return Some(EpisodeKey {
                season: None,
                episode,
            });
        }
    }

    let re_dash = Regex::new(r"(?:[-_]\s*|\s+-\s+)(\d{1,3})(?:v\d)?(?:$|[^0-9])").unwrap();
    if let Some(caps) = re_dash.captures(&cleaned) {
        if let Ok(episode) = caps[1].parse::<u32>() {
            return Some(EpisodeKey {
                season: None,
                episode,
            });
        }
    }

    let re_num = Regex::new(r"(?:^|[^0-9])(\d{1,3})(?:$|[^0-9])").unwrap();
    if let Some(caps) = re_num.captures_iter(&cleaned).last() {
        if let Ok(episode) = caps[1].parse::<u32>() {
            return Some(EpisodeKey {
                season: None,
                episode,
            });
        }
    }

    None
}

/// Match target and source episode files by extracted season and episode key.
pub fn match_episodes(targets: &[String], sources: &[String]) -> EpisodeMatchResult {
    let mut remaining_sources = sources.to_vec();
    let mut matched_pairs = Vec::new();
    let mut unmatched_targets = Vec::new();

    for target in targets {
        let Some(t_key) = extract_episode_key(target) else {
            unmatched_targets.push(target.clone());
            continue;
        };

        let mut match_idx = None;
        for (i, src) in remaining_sources.iter().enumerate() {
            if let Some(s_key) = extract_episode_key(src) {
                let season_ok = t_key.season.is_none()
                    || s_key.season.is_none()
                    || t_key.season == s_key.season;
                if s_key.episode == t_key.episode && season_ok {
                    match_idx = Some(i);
                    break;
                }
            }
        }

        if let Some(idx) = match_idx {
            let source = remaining_sources.remove(idx);
            matched_pairs.push(MatchedPair {
                target: target.clone(),
                source,
                season: t_key.season,
                episode: t_key.episode,
            });
        } else {
            unmatched_targets.push(target.clone());
        }
    }

    EpisodeMatchResult {
        matched_pairs,
        unmatched_targets,
        unmatched_sources: remaining_sources,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_episode_key_formats() {
        assert_eq!(
            extract_episode_key("/media/Show.S02E05.1080p.x265.mkv"),
            Some(EpisodeKey { season: Some(2), episode: 5 })
        );
        assert_eq!(
            extract_episode_key("Show - 1x12 [DEADBEEF].mkv"),
            Some(EpisodeKey { season: Some(1), episode: 12 })
        );
        assert_eq!(
            extract_episode_key("Anime_EP07v2_10bit_HEVC.mkv"),
            Some(EpisodeKey { season: None, episode: 7 })
        );
        assert_eq!(
            extract_episode_key("[Fansub] Series - 09 (2024) [1080p].mkv"),
            Some(EpisodeKey { season: None, episode: 9 })
        );
        assert_eq!(extract_episode_key("Movie_Title_2023_1080p_BluRay.mkv"), None);
    }

    #[test]
    fn test_match_episodes_pairs_and_unmatched() {
        let targets = vec![
            "/t/Show.S01E01.mkv".to_string(),
            "/t/Show.S01E02.mkv".to_string(),
            "/t/Special.mkv".to_string(),
        ];
        let sources = vec![
            "/s/Show.S01E02.ita.srt".to_string(),
            "/s/Show.S02E01.ita.srt".to_string(),
            "/s/Show.S01E01.ita.srt".to_string(),
        ];

        let res = match_episodes(&targets, &sources);
        assert_eq!(res.matched_pairs.len(), 2);
        assert_eq!(res.matched_pairs[0].episode, 1);
        assert_eq!(res.matched_pairs[0].source, "/s/Show.S01E01.ita.srt");
        assert_eq!(res.matched_pairs[1].episode, 2);
        assert_eq!(res.matched_pairs[1].source, "/s/Show.S01E02.ita.srt");
        assert_eq!(res.unmatched_targets, vec!["/t/Special.mkv".to_string()]);
        assert_eq!(res.unmatched_sources, vec!["/s/Show.S02E01.ita.srt".to_string()]);
    }
}
