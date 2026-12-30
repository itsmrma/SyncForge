// Step 2 of the workflow wizard: pre-flight track analysis with a group
// switcher, lossless video readouts, Emerald/Sky stream rows, and the
// per-module selection controls. Opus controls render only for modules in
// the Opus applicability matrix (OPUS_MODULES).

import { useCallback, useMemo } from 'react';
import { Icon } from '../icons.jsx';
import { OPUS_MODULES } from '../modules.js';

const OPUS_BITRATES = [64, 96, 128, 160, 192, 256, 320];

// Modules with keep/drop checkboxes for audio and subtitle tracks.
const KEEP_MODULES = new Set(['stream_manager', 'custom_merge']);

// Modules with reference/target single-selection prompts.
const SINGLE_SELECTORS = {
  injection: [
    { key: 'ref_audio', label: 'Reference audio track', filter: 'audio' },
    { key: 'target_audio', label: 'Target audio track', filter: 'audio' },
    { key: 'target_sub', label: 'Target subtitle track', filter: 'subs' },
  ],
  internal_sync: [{ key: 'ref_audio', label: 'Reference audio track', filter: 'audio' }],
  sync_subs_mkv: [
    { key: 'target_audio', label: 'Target audio track', filter: 'audio' },
    { key: 'target_sub', label: 'Target subtitle track', filter: 'subs' },
  ],
};

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `wst-` to avoid collisions with the global sheet.
const STYLES = `
.wst-summary {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  margin-bottom: 12px;
}

.wst-summary .path {
  flex: 1;
  min-width: 0;
}

.wst-tabs {
  display: inline-flex;
  gap: 3px;
  min-width: 0;
  padding: 3px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  margin-bottom: 12px;
}

.wst-tab {
  border: none;
  background: transparent;
  color: var(--text-secondary);
  padding: 7px 14px;
  min-height: 36px;
  border-radius: var(--radius-sm);
  font-size: 0.82rem;
  font-weight: 600;
  cursor: pointer;
  transition: color 140ms ease, background-color 140ms ease;
}

.wst-tab[aria-pressed='true'] {
  background: rgba(99, 102, 241, 0.14);
  color: var(--indigo-light);
}

.wst-tab:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.wst-list {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.wst-row {
  display: grid;
  gap: 6px;
  min-width: 0;
  padding: 12px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-left-width: 3px;
  border-radius: var(--radius-md);
}

.wst-row-audio {
  border-left-color: var(--emerald);
}

.wst-row-subs {
  border-left-color: var(--sky);
}

.wst-row-video {
  border-left-color: var(--hairline-strong);
  opacity: 0.85;
}

.wst-row-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.wst-track-id {
  font-size: 0.8rem;
  font-weight: 700;
  color: var(--text-primary);
}

.wst-track-kind {
  font-family: var(--font-mono);
  font-size: 0.62rem;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--text-secondary);
}

.wst-row-audio .wst-track-kind {
  color: var(--emerald);
}

.wst-row-subs .wst-track-kind {
  color: var(--sky);
}

.wst-track-name {
  font-size: 0.82rem;
  color: var(--text-secondary);
  overflow-wrap: anywhere;
}

.wst-check-row {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 40px;
  font-size: 0.85rem;
  cursor: pointer;
}

.wst-check-row input[type='checkbox'] {
  width: 20px;
  height: 20px;
  accent-color: var(--indigo);
  flex-shrink: 0;
  cursor: pointer;
}

.wst-section {
  display: grid;
  gap: 12px;
  min-width: 0;
  margin-top: 20px;
  padding: 14px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wst-section .section-label {
  margin: 0;
}

.wst-opus {
  border-color: rgba(52, 211, 153, 0.3);
}

.wst-opus .section-label {
  color: var(--emerald);
}

.wst-meta-edits {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.wst-state {
  margin-top: 8px;
}

.wst-spin {
  animation: wst-spin 900ms linear infinite;
}

@keyframes wst-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (pointer: coarse) {
  .wst-tab {
    min-height: 42px;
  }

  .wst-check-row {
    min-height: 44px;
  }
}
`;

function trackId(track) {
  return String(track?.id ?? '');
}

function trackLang(track) {
  return track?.properties?.language ?? track?.properties?.lang ?? 'und';
}

function trackName(track) {
  return track?.properties?.track_name ?? track?.properties?.trackName ?? '';
}

function trackCodec(track) {
  return track?.codec ?? 'unknown';
}

function isAudio(track) {
  return track?.type === 'audio';
}

function isSubs(track) {
  const type = track?.type;
  return type === 'subtitles' || type === 'sub' || type === 'subs';
}

function trackOptionLabel(track) {
  return `#${trackId(track)} · ${trackLang(track)} · ${trackCodec(track)}`;
}

export function WizardStepTracks({ state, setState, analysis, loading, error, onRetry }) {
  const moduleId = state.moduleId;
  const groups = useMemo(
    () => (Array.isArray(analysis?.groups) ? analysis.groups : []),
    [analysis],
  );
  const activeIndex = Math.min(state.activeGroupIdx, Math.max(groups.length - 1, 0));
  const group = useMemo(() => groups[activeIndex] ?? null, [groups, activeIndex]);
  const tracks = useMemo(
    () => (Array.isArray(group?.tracks) ? group.tracks : []),
    [group],
  );
  const audioTracks = useMemo(() => tracks.filter(isAudio), [tracks]);
  const subsTracks = useMemo(() => tracks.filter(isSubs), [tracks]);
  const activeSelection = useMemo(
    () => state.groupSelections[String(activeIndex)] ?? {},
    [state.groupSelections, activeIndex],
  );

  const updateSelection = useCallback(
    (index, updater) => {
      setState((prev) => {
        const key = String(index);
        const current = prev.groupSelections[key] ?? {};
        const next = updater(current) ?? current;
        return { ...prev, groupSelections: { ...prev.groupSelections, [key]: next } };
      });
    },
    [setState],
  );

  const setSingle = useCallback(
    (key, value) => {
      updateSelection(activeIndex, (sel) => ({
        ...sel,
        singles: { ...(sel.singles ?? {}), [key]: value },
      }));
    },
    [updateSelection, activeIndex],
  );

  const isKept = useCallback(
    (track) => {
      if (!Array.isArray(activeSelection.keep)) return true;
      return activeSelection.keep.includes(trackId(track));
    },
    [activeSelection],
  );

  const toggleKeep = useCallback(
    (track) => {
      const id = trackId(track);
      updateSelection(activeIndex, (sel) => {
        const all = tracks.filter((t) => isAudio(t) || isSubs(t)).map(trackId);
        const current = Array.isArray(sel.keep) ? sel.keep : all;
        const keep = current.includes(id)
          ? current.filter((entry) => entry !== id)
          : [...current, id];
        return { ...sel, keep };
      });
    },
    [updateSelection, activeIndex, tracks],
  );

  const setFlag = useCallback(
    (field, value) => {
      setState((prev) => ({ ...prev, [field]: value }));
    },
    [setState],
  );

  const setMetadataEdit = useCallback(
    (id, field, value) => {
      setState((prev) => ({
        ...prev,
        metadataEdits: {
          ...prev.metadataEdits,
          [id]: { ...(prev.metadataEdits[id] ?? {}), [field]: value },
        },
      }));
    },
    [setState],
  );

  const setOpus = useCallback(
    (updates) => {
      setState((prev) => ({ ...prev, opusSettings: { ...prev.opusSettings, ...updates } }));
    },
    [setState],
  );

  if (loading) {
    return (
      <div className="placeholder wst-state">
        <span className="placeholder-icon">
          <Icon name="sync" size={28} className="wst-spin" />
        </span>
        <strong>Analyzing tracks…</strong>
        <span>Probing video, audio and subtitle streams of this source.</span>
      </div>
    );
  }

  if (error) {
    return (
      <div className="placeholder wst-state">
        <span className="placeholder-icon">
          <Icon name="flag" size={28} />
        </span>
        <strong>Could not analyze this source</strong>
        <span>{error}</span>
        <button type="button" className="btn" onClick={onRetry}>
          <Icon name="refresh" size={16} />
          Retry
        </button>
      </div>
    );
  }

  if (!analysis || groups.length === 0) {
    return (
      <div className="placeholder wst-state">
        <span className="placeholder-icon">
          <Icon name="movie" size={28} />
        </span>
        <strong>No video files found</strong>
        <span>The selected source contains no video files to analyze.</span>
      </div>
    );
  }

  return (
    <div>
      <style>{STYLES}</style>

      <div className="wst-summary">
        <span className="path">{analysis.path}</span>
        <span className="chip">{analysis.totalFiles ?? 0} files</span>
      </div>

      {groups.length > 1 ? (
        <div className="wst-tabs" role="group" aria-label="Track groups">
          {groups.map((entry) => (
            <button
              key={entry.index}
              type="button"
              className="wst-tab"
              aria-pressed={entry.index === activeIndex}
              onClick={() => setState((prev) => ({ ...prev, activeGroupIdx: entry.index }))}
            >
              Group {entry.index + 1} ({entry.files?.length ?? 0})
            </button>
          ))}
        </div>
      ) : null}

      <ul className="wst-list">
        {tracks.map((track) => {
          const id = trackId(track);
          const audio = isAudio(track);
          const subs = isSubs(track);
          const selectable = audio || subs;
          const rowClass = audio
            ? 'wst-row wst-row-audio'
            : subs
              ? 'wst-row wst-row-subs'
              : 'wst-row wst-row-video';
          return (
            <li key={id} className={rowClass}>
              <div className="wst-row-head">
                <span className="wst-track-id mono">#{id}</span>
                <span className="wst-track-kind">
                  {audio ? 'Audio' : subs ? 'Subtitle' : 'Video'}
                </span>
                <span className="chip">{trackLang(track)}</span>
                <span className="chip">{trackCodec(track)}</span>
              </div>
              {trackName(track) ? <span className="wst-track-name">{trackName(track)}</span> : null}

              {!selectable ? (
                <span className="field-hint">Video stream is always copied losslessly.</span>
              ) : null}

              {selectable && KEEP_MODULES.has(moduleId) ? (
                <label className="wst-check-row">
                  <input
                    type="checkbox"
                    checked={isKept(track)}
                    onChange={() => toggleKeep(track)}
                  />
                  {isKept(track) ? 'Keep this track' : 'Drop this track'}
                </label>
              ) : null}

              {selectable && moduleId === 'edit_metadata' ? (
                <div className="wst-meta-edits">
                  <div className="field">
                    <label className="field-label" htmlFor={`wst-lang-${id}`}>
                      Language code
                    </label>
                    <input
                      id={`wst-lang-${id}`}
                      className="input mono"
                      type="text"
                      value={state.metadataEdits[id]?.language ?? ''}
                      onChange={(event) => setMetadataEdit(id, 'language', event.target.value)}
                      placeholder={trackLang(track)}
                    />
                  </div>
                  <div className="field">
                    <label className="field-label" htmlFor={`wst-name-${id}`}>
                      Track name
                    </label>
                    <input
                      id={`wst-name-${id}`}
                      className="input"
                      type="text"
                      value={state.metadataEdits[id]?.name ?? ''}
                      onChange={(event) => setMetadataEdit(id, 'name', event.target.value)}
                      placeholder={trackName(track) || 'Track name'}
                    />
                  </div>
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>

      {moduleId === 'set_default' ? (
        <section className="wst-section" aria-label="Default and forced flags">
          <h2 className="section-label">Default & Forced flags</h2>
          <div className="field">
            <label className="field-label" htmlFor="wst-default-audio">
              Default audio track
            </label>
            <select
              id="wst-default-audio"
              className="input"
              value={state.defaultAudio}
              onChange={(event) => setFlag('defaultAudio', event.target.value)}
            >
              <option value="">No change</option>
              {audioTracks.map((track) => (
                <option key={trackId(track)} value={trackId(track)}>
                  {trackOptionLabel(track)}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label className="field-label" htmlFor="wst-default-sub">
              Default subtitle track
            </label>
            <select
              id="wst-default-sub"
              className="input"
              value={state.defaultSub}
              onChange={(event) => setFlag('defaultSub', event.target.value)}
            >
              <option value="">No change</option>
              {subsTracks.map((track) => (
                <option key={trackId(track)} value={trackId(track)}>
                  {trackOptionLabel(track)}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label className="field-label" htmlFor="wst-forced-sub">
              Forced subtitle track
            </label>
            <select
              id="wst-forced-sub"
              className="input"
              value={state.forcedSub}
              onChange={(event) => setFlag('forcedSub', event.target.value)}
            >
              <option value="">No change</option>
              {subsTracks.map((track) => (
                <option key={trackId(track)} value={trackId(track)}>
                  {trackOptionLabel(track)}
                </option>
              ))}
            </select>
          </div>
        </section>
      ) : null}

      {SINGLE_SELECTORS[moduleId] ? (
        <section className="wst-section" aria-label="Reference and target selection">
          <h2 className="section-label">Reference & target selection</h2>
          {SINGLE_SELECTORS[moduleId].map(({ key, label, filter }) => {
            const options = filter === 'audio' ? audioTracks : subsTracks;
            return (
              <div className="field" key={key}>
                <label className="field-label" htmlFor={`wst-single-${key}`}>
                  {label}
                </label>
                <select
                  id={`wst-single-${key}`}
                  className="input"
                  value={activeSelection.singles?.[key] ?? ''}
                  onChange={(event) => setSingle(key, event.target.value)}
                >
                  <option value="">First available track</option>
                  {options.map((track) => (
                    <option key={trackId(track)} value={trackId(track)}>
                      {trackOptionLabel(track)}
                    </option>
                  ))}
                </select>
              </div>
            );
          })}
        </section>
      ) : null}

      {OPUS_MODULES.includes(moduleId) ? (
        <section className="wst-section wst-opus" aria-label="Opus audio conversion">
          <h2 className="section-label">Opus audio conversion</h2>
          <label className="wst-check-row">
            <input
              type="checkbox"
              checked={state.opusSettings.enabled}
              onChange={(event) => setOpus({ enabled: event.target.checked })}
            />
            Convert audio tracks to Opus
          </label>
          {state.opusSettings.enabled ? (
            <>
              <div className="field">
                <label className="field-label" htmlFor="wst-opus-bitrate">
                  Opus bitrate
                </label>
                <select
                  id="wst-opus-bitrate"
                  className="input"
                  value={state.opusSettings.bitrate}
                  onChange={(event) => setOpus({ bitrate: Number(event.target.value) })}
                >
                  {OPUS_BITRATES.map((rate) => (
                    <option key={rate} value={rate}>
                      {rate} kbps
                    </option>
                  ))}
                </select>
              </div>
              <label className="wst-check-row">
                <input
                  type="checkbox"
                  checked={state.opusSettings.downmix}
                  onChange={(event) => setOpus({ downmix: event.target.checked })}
                />
                Downmix to stereo
              </label>
            </>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}

export default WizardStepTracks;