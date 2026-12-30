// Step 1 of the workflow wizard: saved 1-tap presets, the eight-module
// catalog, source selection, second-input pairing for 2-input modules, and
// the three subtitle input channels for `sync_subs`.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../api.js';
import { Icon } from '../icons.jsx';
import {
  getModule,
  MANAGE_META_IDS,
  SYNC_MERGE_IDS,
  TWO_INPUT_MODULES,
} from '../modules.js';

const SUBTITLE_EXTENSIONS = new Set(['srt', 'ass', 'ssa', 'vtt']);

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `wso-` to avoid collisions with the global sheet.
const STYLES = `
.wso-presets {
  display: flex;
  gap: 8px;
  min-width: 0;
  overflow-x: auto;
  overscroll-behavior-x: contain;
  padding: 2px;
  scrollbar-width: thin;
}

.wso-preset {
  flex: 0 0 auto;
  display: grid;
  gap: 3px;
  min-width: 0;
  max-width: 210px;
  padding: 10px 12px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: border-color 140ms ease;
}

.wso-preset:hover {
  border-color: var(--hairline-focus);
}

.wso-preset:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
}

.wso-preset.active {
  border-color: var(--hairline-focus);
  background: rgba(99, 102, 241, 0.1);
}

.wso-preset strong {
  min-width: 0;
  font-size: 0.84rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-preset-module {
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 0.66rem;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-jump {
  display: grid;
  gap: 8px;
  margin-top: 12px;
}

.wso-modules {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.wso-module {
  width: 100%;
  text-align: left;
  cursor: pointer;
  transition: border-color 140ms ease;
}

.wso-module:hover {
  border-color: var(--hairline-focus);
}

.wso-module:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
}

.wso-module.selected {
  border-color: var(--hairline-focus);
  background: rgba(99, 102, 241, 0.08);
}

.wso-module-check {
  display: inline-flex;
  align-self: center;
  flex-shrink: 0;
  color: var(--indigo-light);
}

.wso-selected {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 10px 12px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wso-selected .path {
  flex: 1;
  min-width: 0;
}

.wso-selected .btn {
  flex-shrink: 0;
  min-height: 34px;
  padding: 5px 12px;
  font-size: 0.78rem;
}

.wso-picker {
  display: grid;
  gap: 8px;
  min-width: 0;
  padding: 12px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wso-roots {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}

.wso-root-chip {
  min-width: 0;
  max-width: 100%;
  padding: 4px 10px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-recessed);
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.03em;
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-root-chip.active {
  color: var(--indigo-light);
  border-color: var(--hairline-focus);
  background: rgba(99, 102, 241, 0.1);
}

.wso-root-chip:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.wso-pathbar {
  min-width: 0;
  padding: 6px 10px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
}

.wso-pathbar .path {
  display: block;
}

.wso-list {
  display: grid;
  min-width: 0;
}

.wso-list-item + .wso-list-item {
  border-top: 1px solid var(--hairline);
}

.wso-entry {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  min-width: 0;
  padding: 10px 4px;
  border: none;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.wso-entry:hover {
  background: rgba(148, 163, 184, 0.05);
}

.wso-entry:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: -2px;
}

.wso-entry:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.wso-entry-icon {
  display: inline-flex;
  flex-shrink: 0;
  color: var(--text-muted);
}

.wso-entry.is-dir .wso-entry-icon {
  color: var(--indigo-light);
}

.wso-entry-text {
  display: grid;
  gap: 2px;
  flex: 1;
  min-width: 0;
}

.wso-entry-text strong {
  min-width: 0;
  font-size: 0.88rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-entry-text .path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-entry-go {
  display: inline-flex;
  flex-shrink: 0;
  color: var(--text-muted);
}

.wso-tabs {
  display: inline-flex;
  gap: 3px;
  min-width: 0;
  padding: 3px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wso-tab {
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

.wso-tab[aria-pressed='true'] {
  background: rgba(99, 102, 241, 0.14);
  color: var(--indigo-light);
}

.wso-tab:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.wso-os-search {
  display: flex;
  gap: 8px;
  min-width: 0;
}

.wso-os-search .input {
  flex: 1;
  min-width: 0;
}

.wso-os-list {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.wso-os-item {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding: 10px 12px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wso-os-text {
  display: grid;
  gap: 4px;
  flex: 1;
  min-width: 0;
}

.wso-os-text strong {
  min-width: 0;
  font-size: 0.85rem;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.wso-os-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.wso-os-downloads {
  font-size: 0.7rem;
  color: var(--text-muted);
}

.wso-pair-list {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.wso-pair {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding: 10px 12px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wso-pair-text {
  display: grid;
  gap: 2px;
  flex: 1;
  min-width: 0;
}

.wso-pair-label {
  font-family: var(--font-mono);
  font-size: 0.62rem;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.wso-pair-text .path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-pair-actions {
  display: flex;
  gap: 6px;
  flex-shrink: 0;
}

.wso-unmatched {
  display: grid;
  gap: 3px;
  min-width: 0;
  margin-top: 8px;
  padding: 8px 10px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
}

.wso-unmatched .path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wso-state {
  margin-top: 8px;
}

.wso-spin {
  animation: wso-spin 900ms linear infinite;
}

@keyframes wso-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (pointer: coarse) {
  .wso-tab {
    min-height: 44px;
  }

  .wso-selected .btn {
    min-height: 44px;
  }
}
`;

function extensionOf(name) {
  const dot = String(name ?? '').lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
}

function baseNameOf(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const idx = trimmed.lastIndexOf('/');
  return idx >= 0 ? trimmed.slice(idx + 1) || trimmed : trimmed;
}

function normalizeMounts(mounts) {
  const list = Array.isArray(mounts)
    ? mounts
    : Array.isArray(mounts?.mounts)
      ? mounts.mounts
      : [];
  return list.filter((root) => root && typeof root === 'object' && root.id && root.path);
}

// Sandboxed folder browser shared by the source, secondary-input and mounted
// subtitle pickers. Directories navigate on tap; files select on tap; the
// footer button selects the current directory itself.
function FilePicker({ mounts, onSelect, accept }) {
  const roots = normalizeMounts(mounts);
  const [activeRootId, setActiveRootId] = useState(null);
  const [currentPath, setCurrentPath] = useState(null);
  // Latest completed load: { path, data, error }. A load is in flight while
  // it does not yet match the effective path, so `loading` is derived.
  const [loaded, setLoaded] = useState(null);

  const activeRoot = roots.find((root) => root.id === activeRootId) ?? roots[0] ?? null;
  const effectivePath = currentPath ?? activeRoot?.path ?? null;
  const loading = effectivePath !== null && loaded?.path !== effectivePath;
  const error = loaded?.path === effectivePath ? (loaded?.error ?? null) : null;

  useEffect(() => {
    if (!effectivePath) return undefined;
    let active = true;
    api
      .listFs(effectivePath)
      .then((result) => {
        if (!active) return;
        setLoaded({ path: effectivePath, data: result, error: null });
      })
      .catch((err) => {
        if (!active) return;
        setLoaded({
          path: effectivePath,
          data: null,
          error: err?.message ?? 'Could not list this folder.',
        });
      });
    return () => {
      active = false;
    };
  }, [effectivePath]);

  if (roots.length === 0) {
    return (
      <div className="placeholder">
        <span className="placeholder-icon">
          <Icon name="folder" size={24} />
        </span>
        <strong>No mount roots available</strong>
        <span>The backend has not published any source or library mounts yet.</span>
      </div>
    );
  }

  const entries =
    loaded?.path === effectivePath && loaded.data ? (loaded.data.entries ?? []) : [];

  const selectRoot = (root) => {
    setActiveRootId(root.id);
    setCurrentPath(null);
  };

  const entryAcceptable = (entry) =>
    !accept || Boolean(entry.is_dir) || SUBTITLE_EXTENSIONS.has(extensionOf(entry.name));

  return (
    <div className="wso-picker">
      <div className="wso-roots" aria-label="Mount roots">
        {roots.map((root) => (
          <button
            key={root.id}
            type="button"
            className={`wso-root-chip${root.id === activeRoot?.id ? ' active' : ''}`}
            aria-pressed={root.id === activeRoot?.id}
            onClick={() => selectRoot(root)}
          >
            {baseNameOf(root.path)}
          </button>
        ))}
      </div>

      <div className="wso-pathbar">
        <span className="path">{effectivePath ?? ''}</span>
      </div>

      {error ? (
        <div className="placeholder wso-state">
          <span className="placeholder-icon">
            <Icon name="flag" size={24} />
          </span>
          <strong>Could not load this folder</strong>
          <span>{error}</span>
        </div>
      ) : loading ? (
        <div className="placeholder wso-state">
          <span className="placeholder-icon">
            <Icon name="sync" size={24} className="wso-spin" />
          </span>
          <strong>Loading folder…</strong>
        </div>
      ) : entries.length === 0 ? (
        <div className="placeholder wso-state">
          <span className="placeholder-icon">
            <Icon name="folder" size={24} />
          </span>
          <strong>This folder is empty</strong>
        </div>
      ) : (
        <ul className="wso-list">
          {entries.map((entry) => {
            const isDir = Boolean(entry.is_dir);
            const acceptable = entryAcceptable(entry);
            const iconName = isDir
              ? 'folder'
              : SUBTITLE_EXTENSIONS.has(extensionOf(entry.name))
                ? 'subtitles'
                : 'movie';
            return (
              <li key={entry.path} className="wso-list-item">
                <button
                  type="button"
                  className={`wso-entry${isDir ? ' is-dir' : ''}`}
                  disabled={!isDir && !acceptable}
                  onClick={() => {
                    if (isDir) setCurrentPath(entry.path);
                    else if (acceptable) onSelect(entry.path, false);
                  }}
                >
                  <span className="wso-entry-icon">
                    <Icon name={iconName} size={isDir ? 20 : 18} />
                  </span>
                  <span className="wso-entry-text">
                    <strong>{entry.detected_title ?? entry.name}</strong>
                    <span className="path">{entry.name}</span>
                  </span>
                  {!isDir ? (
                    <span className="wso-entry-go" aria-hidden="true">
                      <Icon name="check" size={16} />
                    </span>
                  ) : null}
                </button>
              </li>
            );
          })}
        </ul>
      )}

      {effectivePath ? (
        <button type="button" className="btn btn-block" onClick={() => onSelect(effectivePath, true)}>
          Use this folder
        </button>
      ) : null}
    </div>
  );
}

function ModuleOption({ mod, selected, onSelect }) {
  return (
    <li>
      <button
        type="button"
        className={`card wso-module${selected ? ' selected' : ''}`}
        aria-pressed={selected}
        onClick={() => onSelect(mod.id)}
      >
        <span className="card-icon">
          <Icon name={mod.icon} size={20} />
        </span>
        <span className="card-body">
          <strong>{mod.title}</strong>
          <p>{mod.desc}</p>
        </span>
        {selected ? (
          <span className="wso-module-check" aria-hidden="true">
            <Icon name="check" size={18} />
          </span>
        ) : null}
      </button>
    </li>
  );
}

function ModuleGroup({ title, ids, selectedId, onSelect }) {
  return (
    <section>
      <h2 className="section-label">{title}</h2>
      <ul className="wso-modules">
        {ids.map((id) => {
          const mod = getModule(id);
          return mod ? (
            <ModuleOption
              key={mod.id}
              mod={mod}
              selected={selectedId === mod.id}
              onSelect={onSelect}
            />
          ) : null;
        })}
      </ul>
    </section>
  );
}

export function WizardStepOperation({
  state,
  setState,
  mounts,
  presets,
  onApplyPreset,
  onJumpToReview,
}) {
  const patch = useCallback(
    (updates) => setState((prev) => ({ ...prev, ...updates })),
    [setState],
  );

  // Latest completed pairing fetch: { key, error }. A fetch is in flight
  // while it does not yet match the effective pair key, so `matchLoading`
  // is derived rather than stored (no setState inside the fetch effect).
  const [matchFetch, setMatchFetch] = useState(null);

  const selectModule = useCallback(
    (moduleId) => {
      setMatchFetch(null);
      setState((prev) => ({
        ...prev,
        moduleId,
        presetId: '',
        secondaryPath: '',
        pairs: [],
        unmatched: null,
        subSource: 'mount',
        uploadedSub: null,
        groupSelections: {},
      }));
    },
    [setState],
  );

  const isTwoInput = TWO_INPUT_MODULES.includes(state.moduleId);
  const isSyncSubs = state.moduleId === 'sync_subs';

  // --- source picker visibility -------------------------------------------------
  const [sourcePickerOpen, setSourcePickerOpen] = useState(!state.sourcePath);

  // --- episode pairing preview for 2-input modules ------------------------------
  const matchKey =
    isTwoInput && state.sourcePath && state.secondaryPath
      ? `${state.sourcePath}::${state.secondaryPath}`
      : null;
  const matchLoading = matchKey !== null && matchFetch?.key !== matchKey;
  const matchError = matchFetch?.key === matchKey ? matchFetch.error : null;

  useEffect(() => {
    if (!matchKey || matchFetch?.key === matchKey) return undefined;
    let active = true;
    api
      .match(state.sourcePath, state.secondaryPath)
      .then((result) => {
        if (!active) return;
        setState((prev) => ({
          ...prev,
          pairs: Array.isArray(result?.pairs) ? result.pairs : [],
          unmatched: {
            targets: Array.isArray(result?.unmatchedTargets) ? result.unmatchedTargets : [],
            sources: Array.isArray(result?.unmatchedSources) ? result.unmatchedSources : [],
          },
        }));
        setMatchFetch({ key: matchKey, error: null });
      })
      .catch((err) => {
        if (!active) return;
        setState((prev) => ({ ...prev, pairs: [], unmatched: null }));
        setMatchFetch({ key: matchKey, error: err?.message ?? 'Episode pairing failed.' });
      });
    return () => {
      active = false;
    };
  }, [matchKey, matchFetch, state.sourcePath, state.secondaryPath, setState]);

  const swapPair = useCallback(
    (index) => {
      // Swap the *source* of this pair with the source of an adjacent pair.
      // Swapping target<->source instead would corrupt the episode-key
      // pairing the backend matcher established.
      setState((prev) => {
        const pairs = Array.isArray(prev.pairs) ? prev.pairs : [];
        const neighbor = index + 1 < pairs.length ? index + 1 : index - 1;
        if (neighbor < 0 || neighbor >= pairs.length) return prev;
        return {
          ...prev,
          pairs: pairs.map((pair, i) => {
            if (i === index) {
              return {
                ...pair,
                source: pairs[neighbor].source,
                sourceName: pairs[neighbor].sourceName,
              };
            }
            if (i === neighbor) {
              return {
                ...pair,
                source: pairs[index].source,
                sourceName: pairs[index].sourceName,
              };
            }
            return pair;
          }),
        };
      });
    },
    [setState],
  );

  const removePair = useCallback(
    (index) => {
      setState((prev) => ({ ...prev, pairs: prev.pairs.filter((_, i) => i !== index) }));
    },
    [setState],
  );

  // --- OpenSubtitles channel ----------------------------------------------------
  const [osQuery, setOsQuery] = useState('');
  const [osResults, setOsResults] = useState(null);
  const [osLoading, setOsLoading] = useState(false);
  const [osError, setOsError] = useState(null);
  const [downloadingId, setDownloadingId] = useState(null);

  const searchOpenSubtitles = useCallback(async () => {
    setOsLoading(true);
    setOsError(null);
    try {
      // Hash lookup requires a single file; a folder source cannot be
      // hashed, so `filePath` is omitted and the search falls back to the
      // text query.
      const filePath =
        state.sourcePath && !state.sourceIsDir ? state.sourcePath : undefined;
      const result = await api.searchOpenSubtitles({
        query: osQuery.trim() || undefined,
        filePath,
      });
      setOsResults(result);
    } catch (err) {
      setOsResults(null);
      setOsError(err?.message ?? 'Subtitle search failed.');
    } finally {
      setOsLoading(false);
    }
  }, [osQuery, state.sourcePath, state.sourceIsDir]);

  const downloadSubtitle = useCallback(
    async (item, fileId) => {
      setDownloadingId(fileId);
      setOsError(null);
      try {
        const result = await api.downloadOpenSubtitle({ fileId, subFormat: 'srt' });
        // The backend emits both camelCase and snake_case field names; read
        // either so the saved upload path is never `undefined`.
        const path = result?.output_path ?? result?.outputPath ?? result?.path ?? '';
        patch({
          secondaryPath: path,
          uploadedSub: {
            name:
              result?.file_name ?? result?.fileName ?? item?.file_name ?? item?.fileName ?? 'subtitle.srt',
            path,
            origin: 'opensubtitles',
          },
        });
      } catch (err) {
        setOsError(err?.message ?? 'Subtitle download failed.');
      } finally {
        setDownloadingId(null);
      }
    },
    [patch],
  );

  // --- phone upload channel ------------------------------------------------------
  const uploadRef = useRef(null);
  const [uploading, setUploading] = useState(false);
  const [uploadError, setUploadError] = useState(null);

  const handleUploadChange = useCallback(
    async (event) => {
      const file = event.target.files?.[0];
      event.target.value = '';
      if (!file) return;
      if (!SUBTITLE_EXTENSIONS.has(extensionOf(file.name))) {
        setUploadError('Allowed formats: .srt, .ass, .ssa, .vtt');
        return;
      }
      setUploading(true);
      setUploadError(null);
      try {
        const result = await api.uploadSubtitle(file);
        const path = result?.path ?? '';
        patch({
          secondaryPath: path,
          uploadedSub: {
            name: result?.name ?? file.name,
            path,
            sizeBytes: result?.sizeBytes ?? file.size,
            origin: 'upload',
          },
        });
      } catch (err) {
        setUploadError(err?.message ?? 'Subtitle upload failed.');
      } finally {
        setUploading(false);
      }
    },
    [patch],
  );

  const presetList = Array.isArray(presets) ? presets : [];

  return (
    <div>
      <style>{STYLES}</style>

      {presetList.length > 0 ? (
        <section aria-label="Saved presets">
          <h2 className="section-label">Quick presets</h2>
          <div className="wso-presets">
            {presetList.map((preset, index) => {
              const presetModule = getModule(preset?.spec?.module ?? '');
              const name = preset?.name ?? `preset-${index}`;
              const active = state.presetId !== '' && state.presetId === name;
              return (
                <button
                  key={name}
                  type="button"
                  className={`wso-preset${active ? ' active' : ''}`}
                  aria-pressed={active}
                  onClick={() => onApplyPreset?.(preset)}
                >
                  <strong>{preset?.name ?? 'Preset'}</strong>
                  <span className="wso-preset-module">
                    {presetModule ? presetModule.title : preset?.spec?.module ?? 'custom'}
                  </span>
                </button>
              );
            })}
          </div>
          {state.presetId ? (
            <div className="wso-jump">
              <p className="field-hint">
                Preset applied. Jump straight to review, or continue step by step.
              </p>
              <button type="button" className="btn btn-primary btn-block" onClick={onJumpToReview}>
                <Icon name="check" size={16} />
                Jump to Review
              </button>
            </div>
          ) : null}
        </section>
      ) : null}

      <ModuleGroup
        title="Manage & Metadata"
        ids={MANAGE_META_IDS}
        selectedId={state.moduleId}
        onSelect={selectModule}
      />
      <ModuleGroup
        title="Sync & Merge"
        ids={SYNC_MERGE_IDS}
        selectedId={state.moduleId}
        onSelect={selectModule}
      />

      <section aria-label="Source">
        <h2 className="section-label">Source</h2>
        {state.sourcePath && !sourcePickerOpen ? (
          <div className="wso-selected">
            <span className="path">{state.sourcePath}</span>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => setSourcePickerOpen(true)}
            >
              Change
            </button>
          </div>
        ) : (
          <FilePicker
            mounts={mounts}
            onSelect={(path, isDir) => {
              setSourcePickerOpen(false);
              patch({ sourcePath: path, sourceIsDir: Boolean(isDir) });
            }}
          />
        )}
      </section>

      {isTwoInput ? (
        <section aria-label="Second input">
          <h2 className="section-label">Second input</h2>
          {state.secondaryPath ? (
            <div className="wso-selected">
              <span className="path">{state.secondaryPath}</span>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => {
                  setMatchFetch(null);
                  patch({ secondaryPath: '', pairs: [] });
                }}
              >
                Clear
              </button>
            </div>
          ) : (
            <FilePicker
              mounts={mounts}
              onSelect={(path) => patch({ secondaryPath: path })}
            />
          )}

          {state.secondaryPath ? (
            <div className="wso-pairs">
              <h3 className="section-label">Episode pairing</h3>
              {matchLoading ? (
                <div className="placeholder wso-state">
                  <span className="placeholder-icon">
                    <Icon name="sync" size={24} className="wso-spin" />
                  </span>
                  <strong>Pairing episodes…</strong>
                </div>
              ) : null}
              {matchError ? <p className="field-error">{matchError}</p> : null}
              {!matchLoading && !matchError && state.pairs.length === 0 ? (
                <div className="placeholder wso-state">
                  <span className="placeholder-icon">
                    <Icon name="flag" size={24} />
                  </span>
                  <strong>No automatic pairs found</strong>
                  <span>
                    Files will be paired 1:1 in discovery order when the job runs.
                  </span>
                </div>
              ) : null}
              {state.pairs.length > 0 ? (
                <ul className="wso-pair-list">
                  {state.pairs.map((pair, index) => (
                    <li key={`${pair.target}::${pair.source}`} className="wso-pair">
                      <span className="chip">{pair.episodeKey ?? 'pair'}</span>
                      <div className="wso-pair-text">
                        <span className="wso-pair-label">Target</span>
                        <span className="path">
                          {pair.targetName ?? baseNameOf(pair.target)}
                        </span>
                        <span className="wso-pair-label">Source</span>
                        <span className="path">
                          {pair.sourceName ?? baseNameOf(pair.source)}
                        </span>
                      </div>
                      <div className="wso-pair-actions">
                        <button
                          type="button"
                          className="icon-btn"
                          aria-label={`Swap pair ${index + 1}`}
                          onClick={() => swapPair(index)}
                        >
                          <Icon name="sync" size={16} />
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          aria-label={`Remove pair ${index + 1}`}
                          onClick={() => removePair(index)}
                        >
                          <Icon name="delete" size={16} />
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              ) : null}
              {state.unmatched &&
              ((state.unmatched.targets ?? []).length > 0 ||
                (state.unmatched.sources ?? []).length > 0) ? (
                <div className="wso-unmatched">
                  <span className="wso-pair-label">Unmatched</span>
                  {(state.unmatched.targets ?? []).map((item, i) => (
                    <span key={`ut-${i}`} className="path">
                      Target: {typeof item === 'string' ? baseNameOf(item) : item?.name ?? ''}
                    </span>
                  ))}
                  {(state.unmatched.sources ?? []).map((item, i) => (
                    <span key={`us-${i}`} className="path">
                      Source: {typeof item === 'string' ? baseNameOf(item) : item?.name ?? ''}
                    </span>
                  ))}
                </div>
              ) : null}
            </div>
          ) : null}
        </section>
      ) : null}

      {isSyncSubs ? (
        <section aria-label="Subtitle input">
          <h2 className="section-label">Subtitle input</h2>
          <div className="wso-tabs" role="group" aria-label="Subtitle source">
            <button
              type="button"
              className="wso-tab"
              aria-pressed={state.subSource === 'mount'}
              onClick={() => patch({ subSource: 'mount' })}
            >
              Mounted files
            </button>
            <button
              type="button"
              className="wso-tab"
              aria-pressed={state.subSource === 'opensubtitles'}
              onClick={() => patch({ subSource: 'opensubtitles' })}
            >
              OpenSubtitles
            </button>
            <button
              type="button"
              className="wso-tab"
              aria-pressed={state.subSource === 'upload'}
              onClick={() => patch({ subSource: 'upload' })}
            >
              Upload from phone
            </button>
          </div>

          {state.subSource === 'mount' ? (
            state.secondaryPath ? null : (
              <div className="wso-state">
                <FilePicker
                  mounts={mounts}
                  accept
                  onSelect={(path) =>
                    patch({
                      secondaryPath: path,
                      uploadedSub: { name: baseNameOf(path), path, origin: 'mount' },
                    })
                  }
                />
              </div>
            )
          ) : null}

          {state.subSource === 'opensubtitles' ? (
            <div className="wso-state">
              <div className="field">
                <label className="field-label" htmlFor="wso-os-query">
                  Search query
                </label>
                <div className="wso-os-search">
                  <input
                    id="wso-os-query"
                    className="input"
                    type="text"
                    value={osQuery}
                    onChange={(event) => setOsQuery(event.target.value)}
                    placeholder="Movie or episode name"
                  />
                  <button
                    type="button"
                    className="btn"
                    disabled={
                      osLoading || (osQuery.trim() === '' && !(state.sourcePath && !state.sourceIsDir))
                    }
                    onClick={searchOpenSubtitles}
                  >
                    <Icon name="refresh" size={16} />
                    Search
                  </button>
                </div>
                <p className="field-hint">
                  With a source selected, the search also matches by file hash.
                </p>
              </div>

              {osLoading ? (
                <div className="placeholder wso-state">
                  <span className="placeholder-icon">
                    <Icon name="sync" size={24} className="wso-spin" />
                  </span>
                  <strong>Searching OpenSubtitles…</strong>
                </div>
              ) : null}
              {osError ? <p className="field-error">{osError}</p> : null}

              {osResults ? (
                (osResults.subtitles ?? []).length === 0 ? (
                  <div className="placeholder wso-state">
                    <span className="placeholder-icon">
                      <Icon name="subtitles" size={24} />
                    </span>
                    <strong>No subtitles found</strong>
                    <span>Try a different query or language.</span>
                  </div>
                ) : (
                  <ul className="wso-os-list">
                    {(osResults.subtitles ?? []).map((item) => {
                      const fileId = item?.file_id ?? item?.fileId;
                      const name = item?.file_name ?? item?.fileName ?? 'subtitle';
                      const lang = item?.language ?? '';
                      const format = item?.format ?? '';
                      const downloads = item?.download_count ?? item?.downloadCount;
                      const hearingImpaired = item?.hearing_impaired ?? item?.hearingImpaired;
                      return (
                        <li key={fileId ?? name} className="wso-os-item">
                          <div className="wso-os-text">
                            <strong>{name}</strong>
                            <div className="wso-os-meta">
                              {lang ? <span className="chip">{lang}</span> : null}
                              {format ? <span className="chip">{format}</span> : null}
                              {hearingImpaired ? <span className="chip">HI</span> : null}
                              {typeof downloads === 'number' ? (
                                <span className="wso-os-downloads mono">
                                  {downloads} downloads
                                </span>
                              ) : null}
                            </div>
                          </div>
                          <button
                            type="button"
                            className="btn"
                            disabled={downloadingId !== null || !fileId}
                            onClick={() => downloadSubtitle(item, fileId)}
                          >
                            {downloadingId === fileId ? 'Saving…' : 'Get'}
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                )
              ) : null}
            </div>
          ) : null}

          {state.subSource === 'upload' ? (
            <div className="wso-state">
              <input
                ref={uploadRef}
                type="file"
                accept=".srt,.ass,.ssa,.vtt"
                hidden
                onChange={handleUploadChange}
              />
              <button
                type="button"
                className="btn btn-block"
                disabled={uploading}
                onClick={() => uploadRef.current?.click()}
              >
                <Icon name="add" size={16} />
                {uploading ? 'Uploading…' : 'Choose subtitle file'}
              </button>
              <p className="field-hint">Allowed formats: .srt, .ass, .ssa, .vtt.</p>
              {uploadError ? <p className="field-error">{uploadError}</p> : null}
            </div>
          ) : null}

          {state.secondaryPath ? (
            <div className="wso-selected">
              <span className="path">
                {state.uploadedSub?.name ?? baseNameOf(state.secondaryPath)}
              </span>
              <span className="chip">{state.uploadedSub?.origin ?? 'mount'}</span>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => patch({ secondaryPath: '', uploadedSub: null })}
              >
                Clear
              </button>
            </div>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}

export default WizardStepOperation;