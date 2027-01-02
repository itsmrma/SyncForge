// Step 3 of the workflow wizard: destination selection, Radarr/Sonarr-style
// naming controls, live naming preview and collision policy. In-place modules
// (`set_default`, `edit_metadata`) skip the folder picker and render a
// mkvpropedit review panel instead.

import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api.js';
import { Icon } from '../icons.jsx';
import { IN_PLACE_MODULES } from '../modules.js';

const COLLISION_POLICIES = [
  { value: 'overwrite', label: 'Overwrite (atomic)' },
  { value: 'skip', label: 'Skip existing' },
  { value: 'suffix', label: 'Rename with suffix' },
];

const MEDIA_KINDS = [
  { value: 'movie', label: 'Movie' },
  { value: 'series', label: 'Series' },
];

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `wd-` to avoid collisions with the global sheet.
const STYLES = `
.wd-stack {
  display: grid;
  gap: 14px;
  min-width: 0;
}

.wd-dest-layout {
  display: grid;
  gap: 14px;
  min-width: 0;
}

.wd-dest-controls,
.wd-dest-preview-col {
  display: grid;
  gap: 14px;
  min-width: 0;
  align-content: start;
}

.wd-section-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.wd-section-head .section-label {
  margin: 0;
}

.wd-dest-layout section > .section-label {
  margin: 0 0 8px;
}

.wd-subfolders-box {
  display: grid;
  gap: 8px;
  min-width: 0;
  padding: 10px 12px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wd-subfolders-details {
  min-width: 0;
}

.wd-subfolders-details > summary {
  cursor: pointer;
  font-family: var(--font-mono);
  font-size: 0.74rem;
  font-weight: 600;
  color: var(--indigo-light);
  padding: 4px 0;
  user-select: none;
}

.wd-subfolders-details > summary:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
  border-radius: var(--radius-sm);
}

.wd-subfolders-scroll {
  max-height: 220px;
  overflow-y: auto;
  scrollbar-gutter: stable;
  padding-right: 4px;
}

.wd-subfolder-filter {
  display: grid;
  gap: 6px;
}

@media (min-width: 900px) {
  .wd-dest-layout {
    grid-template-columns: minmax(0, 1.05fr) minmax(0, 0.95fr);
    gap: 20px;
    align-items: start;
  }

  .wd-dest-preview-col {
    position: sticky;
    top: 0;
  }

  .wd-preview-files {
    max-height: 360px;
    overflow-y: auto;
    scrollbar-gutter: stable;
    padding-right: 4px;
  }
}

.wd-pathbar {
  min-width: 0;
  padding: 6px 10px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
}

.wd-pathbar .path {
  display: block;
  overflow-wrap: anywhere;
}

.wd-categories {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}

.wd-cat-chip {
  min-width: 0;
  max-width: 100%;
  padding: 6px 12px;
  min-height: 36px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-recessed);
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 0.72rem;
  font-weight: 700;
  letter-spacing: 0.03em;
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: border-color 140ms ease, color 140ms ease;
}

.wd-cat-chip:hover {
  border-color: var(--hairline-focus);
}

.wd-cat-chip:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.wd-cat-chip.active {
  color: var(--indigo-light);
  border-color: var(--hairline-focus);
  background: rgba(99, 102, 241, 0.1);
}

.wd-subfolders {
  display: grid;
  min-width: 0;
}

.wd-subfolder {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding: 9px 4px;
}

.wd-subfolder + .wd-subfolder {
  border-top: 1px solid var(--hairline);
}

.wd-subfolder-icon {
  display: inline-flex;
  flex-shrink: 0;
  color: var(--text-muted);
}

.wd-subfolder-text {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 0.76rem;
  overflow-wrap: anywhere;
}

.wd-subfolder.match .wd-subfolder-icon {
  color: var(--indigo-light);
}

.wd-subfolder.match .wd-subfolder-text {
  color: var(--text-primary);
}

.wd-newfolder {
  display: flex;
  gap: 8px;
  min-width: 0;
}

.wd-newfolder .input {
  flex: 1;
  min-width: 0;
}

.wd-newfolder .btn {
  flex-shrink: 0;
}

.wd-section {
  display: grid;
  gap: 12px;
  min-width: 0;
  padding: 14px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wd-section .section-label {
  margin: 0;
}

.wd-check-row {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 40px;
  font-size: 0.85rem;
  cursor: pointer;
}

.wd-check-row input[type='checkbox'],
.wd-check-row input[type='radio'] {
  width: 20px;
  height: 20px;
  accent-color: var(--indigo);
  flex-shrink: 0;
  cursor: pointer;
}

.wd-segmented {
  display: inline-flex;
  gap: 3px;
  min-width: 0;
  padding: 3px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wd-tab {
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

.wd-tab[aria-pressed='true'] {
  background: rgba(99, 102, 241, 0.14);
  color: var(--indigo-light);
}

.wd-tab:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.wd-naming-grid {
  display: grid;
  gap: 10px;
  min-width: 0;
}

.wd-preview {
  display: grid;
  gap: 8px;
  min-width: 0;
  padding: 10px 12px;
  background: var(--bg-console);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wd-preview-folder {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.wd-preview-folder .path {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
  color: var(--text-primary);
}

.wd-preview-files {
  display: grid;
  gap: 6px;
  min-width: 0;
}

.wd-preview-file {
  display: grid;
  gap: 2px;
  min-width: 0;
  padding: 6px 8px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
}

.wd-preview-file.collision {
  border-color: rgba(245, 158, 11, 0.4);
}

.wd-preview-row {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}

.wd-preview-orig,
.wd-preview-out {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 0.72rem;
  overflow-wrap: anywhere;
}

.wd-preview-orig {
  color: var(--text-muted);
}

.wd-preview-out {
  color: var(--text-primary);
}

.wd-preview-file.collision .wd-preview-out {
  color: var(--amber);
}

.wd-preview-arrow {
  flex-shrink: 0;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: 0.72rem;
}

.wd-collisions {
  display: grid;
  gap: 10px;
  min-width: 0;
  padding: 12px;
  background: rgba(245, 158, 11, 0.07);
  border: 1px solid rgba(245, 158, 11, 0.4);
  border-radius: var(--radius-md);
}

.wd-collisions-head {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--amber);
  font-size: 0.85rem;
  font-weight: 600;
}

.wd-collision-list {
  display: grid;
  gap: 4px;
  min-width: 0;
}

.wd-collision-list .path {
  overflow-wrap: anywhere;
}

.wd-policy {
  display: grid;
  gap: 2px;
  min-width: 0;
  margin: 0;
  padding: 0;
  border: none;
}

.wd-policy legend {
  padding: 0;
  margin-bottom: 4px;
  font-family: var(--font-mono);
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-secondary);
}

.wd-inplace-notice {
  display: grid;
  gap: 6px;
  justify-items: start;
  min-width: 0;
  padding: 14px;
  background: rgba(99, 102, 241, 0.08);
  border: 1px solid var(--hairline-focus);
  border-radius: var(--radius-md);
}

.wd-inplace-notice .wd-inplace-icon {
  color: var(--indigo-light);
}

.wd-inplace-notice strong {
  font-size: 0.9rem;
}

.wd-inplace-notice span {
  font-size: 0.8rem;
  color: var(--text-secondary);
}

.wd-stat {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.wd-stat .path {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.wd-flag-list {
  display: grid;
  gap: 6px;
  min-width: 0;
}

.wd-flag-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-width: 0;
  font-size: 0.82rem;
}

.wd-flag-label {
  color: var(--text-secondary);
}

.wd-edit-list {
  display: grid;
  gap: 6px;
  min-width: 0;
}

.wd-edit-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 8px 10px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  font-size: 0.8rem;
  overflow-wrap: anywhere;
}

.wd-state {
  margin-top: 8px;
}

.wd-spin {
  animation: wd-spin 900ms linear infinite;
}

@keyframes wd-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (pointer: coarse) {
  .wd-check-row {
    min-height: 44px;
  }

  .wd-tab {
    min-height: 44px;
  }

  .wd-cat-chip {
    min-height: 44px;
  }
}
`;

function normalizeMounts(mounts) {
  const list = Array.isArray(mounts)
    ? mounts
    : Array.isArray(mounts?.mounts)
      ? mounts.mounts
      : [];
  return list.filter((root) => root && typeof root === 'object' && root.id && root.path);
}

function baseNameOf(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const idx = trimmed.lastIndexOf('/');
  return idx >= 0 ? trimmed.slice(idx + 1) || trimmed : trimmed;
}

// Sandboxed directory listing with derived loading/error state, mirroring the
// FilePicker pattern used in Step 1. `nonce` forces a reload after mutations.
function useDirListing(path, nonce) {
  const [loaded, setLoaded] = useState(null);

  useEffect(() => {
    if (!path) return undefined;
    let active = true;
    api
      .listFs(path)
      .then((result) => {
        if (!active) return;
        setLoaded({ path, data: result, error: null });
      })
      .catch((err) => {
        if (!active) return;
        setLoaded({
          path,
          data: null,
          error: err?.message ?? 'Could not list this folder.',
        });
      });
    return () => {
      active = false;
    };
  }, [path, nonce]);

  const entries =
    loaded?.path === path && loaded.data ? (loaded.data.entries ?? []) : [];
  const loading = Boolean(path) && loaded?.path !== path;
  const error = loaded?.path === path ? (loaded?.error ?? null) : null;
  return { entries, loading, error };
}

function InPlaceReview({ state, analysis }) {
  const moduleId = state.moduleId;
  const fileCount = analysis?.totalFiles ?? 0;

  // Flags and metadata edits are stored per track group; aggregate them for
  // the review panel.
  const selections = Object.values(state.groupSelections ?? {});
  const flagRows = [];
  const seenFlags = new Set();
  for (const sel of selections) {
    const singles = sel?.singles ?? {};
    for (const [key, label] of [
      ['default_audio', 'Default audio track'],
      ['default_sub', 'Default subtitle track'],
      ['forced_sub', 'Forced subtitle track'],
    ]) {
      const value = singles[key];
      if (value && !seenFlags.has(`${label}:${value}`)) {
        seenFlags.add(`${label}:${value}`);
        flagRows.push({ label, value });
      }
    }
  }

  const edits = selections
    .flatMap((sel) => (Array.isArray(sel?.metadataEdits) ? sel.metadataEdits : []))
    .filter((edit) => edit && (edit.language || edit.name));

  return (
    <div className="wd-stack">
      <style>{STYLES}</style>

      <div className="wd-inplace-notice">
        <span className="wd-inplace-icon">
          <Icon name="flag" size={22} />
        </span>
        <strong>Files are modified in-place</strong>
        <span>
          mkvpropedit edits the selected MKV files directly. No copies are created
          and no output folder is used.
        </span>
      </div>

      <div className="wd-stat">
        <span className="chip">{fileCount} file{fileCount === 1 ? '' : 's'} affected</span>
        {state.sourcePath ? <span className="path">{state.sourcePath}</span> : null}
      </div>

      {moduleId === 'set_default' ? (
        <section className="wd-section" aria-label="Configured flags">
          <h2 className="section-label">Default & forced flags</h2>
          {flagRows.length === 0 ? (
            <p className="field-hint">
              No flags configured in Step 2. Nothing will change.
            </p>
          ) : (
            <div className="wd-flag-list">
              {flagRows.map((row) => (
                <div key={row.label} className="wd-flag-row">
                  <span className="wd-flag-label">{row.label}</span>
                  <span className="chip">#{row.value}</span>
                </div>
              ))}
            </div>
          )}
        </section>
      ) : null}

      {moduleId === 'edit_metadata' ? (
        <section className="wd-section" aria-label="Configured metadata edits">
          <h2 className="section-label">Track metadata edits</h2>
          {edits.length === 0 ? (
            <p className="field-hint">
              No language or name edits configured in Step 2. Nothing will change.
            </p>
          ) : (
            <div className="wd-edit-list">
              {edits.map((edit, index) => (
                <div key={`${edit.trackId ?? index}-${index}`} className="wd-edit-row">
                  <span className="chip mono">#{edit.trackId ?? '?'}</span>
                  {edit.language ? <span className="chip">{edit.language}</span> : null}
                  {edit.name ? <span>{edit.name}</span> : null}
                </div>
              ))}
            </div>
          )}
        </section>
      ) : null}
    </div>
  );
}

function DestinationPicker({
  state,
  setState,
  mounts,
  preview,
  previewLoading,
  previewError,
}) {
  const naming = state.naming ?? {};
  const selectedCategory = state.destCategory ?? '';

  const patch = useCallback(
    (updates) => setState((prev) => ({ ...prev, ...updates })),
    [setState],
  );

  const setNaming = useCallback(
    (updates) =>
      setState((prev) => ({
        ...prev,
        // Manual naming edits stop the analysis hydration from re-seeding
        // the form from detection hints.
        namingTouched: true,
        naming: { ...(prev.naming ?? {}), ...updates },
      })),
    [setState],
  );

  const roots = normalizeMounts(mounts);
  const destRoot =
    roots.find((root) => root.kind === 'dest' || root.id === 'dest')?.path ?? '/media/dest';

  const [newFolderName, setNewFolderName] = useState('');
  const [createError, setCreateError] = useState(null);
  const [newCategoryName, setNewCategoryName] = useState('');
  const [categoryError, setCategoryError] = useState(null);
  const [folderFilter, setFolderFilter] = useState('');

  const { entries: destEntries, loading: categoriesLoading, error: categoriesError } =
    useDirListing(destRoot, 0);
  const existingCategories = destEntries.filter((entry) => entry.is_dir);

  const plannedCategories = useMemo(
    () => (Array.isArray(state.plannedCategories) ? state.plannedCategories : []),
    [state.plannedCategories],
  );

  // Merge existing on-disk categories with staged (not-yet-created) categories
  // so users can complete the entire wizard before anything touches disk.
  const categories = useMemo(() => {
    const existingPaths = new Set(existingCategories.map((entry) => entry.path));
    const plannedEntries = plannedCategories
      .filter((entry) => entry?.path && !existingPaths.has(entry.path))
      .map((entry) => ({ name: entry.name, path: entry.path, is_dir: true, planned: true }));
    return [...existingCategories, ...plannedEntries];
  }, [existingCategories, plannedCategories]);

  const selectedIsPlanned = plannedCategories.some((entry) => entry.path === selectedCategory);

  const {
    entries: subEntries,
    loading: subsLoading,
    error: subsError,
  } = useDirListing(selectedCategory && !selectedIsPlanned ? selectedCategory : null, 0);
  const subFolders = subEntries.filter((entry) => entry.is_dir);

  // The folder that should match inside the selected category: for series the
  // preview path is `Category/Show/Season 01`, so the matching folder is the
  // first segment after the category (`Show`), not the leaf (`Season 01`).
  const previewFolderName = useMemo(() => {
    const folderPath = preview?.folderPath;
    if (!folderPath) return '';
    const folder = String(folderPath).replace(/\/+$/, '');
    const category = selectedCategory.replace(/\/+$/, '');
    if (category && folder.startsWith(`${category}/`)) {
      const rest = folder.slice(category.length + 1);
      return rest.split('/')[0] ?? '';
    }
    return baseNameOf(folder);
  }, [preview, selectedCategory]);

  const matchingFolder = useMemo(
    () =>
      previewFolderName
        ? subFolders.find((entry) => entry.name === previewFolderName) ?? null
        : null,
    [subFolders, previewFolderName],
  );

  const otherFolders = useMemo(() => {
    const query = folderFilter.trim().toLowerCase();
    return subFolders.filter((entry) => {
      if (matchingFolder && entry.path === matchingFolder.path) return false;
      if (!query) return true;
      return entry.name.toLowerCase().includes(query);
    });
  }, [subFolders, matchingFolder, folderFilter]);

  const validateFolderName = (raw) => {
    const name = raw.trim();
    if (!name) return 'Enter a folder name.';
    if (name === '.' || name === '..' || name.includes('/') || name.includes('\\')) {
      return 'Folder name cannot contain slashes or "..".';
    }
    return null;
  };

  // Deferred category creation: stage the category in wizard state instead of
  // calling `api.mkdir` eagerly. The backend creates it only when the confirmed
  // job actually runs.
  const stageCategory = useCallback(() => {
    const name = newCategoryName.trim();
    const validationError = validateFolderName(name);
    if (validationError) {
      setCategoryError(validationError);
      return;
    }
    setCategoryError(null);
    const normalizedRoot = String(destRoot).replace(/\/+$/, '');
    const targetPath = `${normalizedRoot}/${name}`;
    const alreadyExists = existingCategories.some(
      (entry) => entry.path === targetPath || entry.name.toLowerCase() === name.toLowerCase(),
    );
    if (alreadyExists) {
      const match = existingCategories.find(
        (entry) => entry.path === targetPath || entry.name.toLowerCase() === name.toLowerCase(),
      );
      patch({ destCategory: match ? match.path : targetPath });
      setNewCategoryName('');
      return;
    }
    setState((prev) => {
      const prevPlanned = Array.isArray(prev.plannedCategories) ? prev.plannedCategories : [];
      const nextPlanned = prevPlanned.some((entry) => entry.path === targetPath)
        ? prevPlanned
        : [...prevPlanned, { name, path: targetPath }];
      return {
        ...prev,
        plannedCategories: nextPlanned,
        destCategory: targetPath,
      };
    });
    setNewCategoryName('');
  }, [newCategoryName, destRoot, existingCategories, patch, setState]);

  // Deferred subfolder creation: stage the folder name as the output title so
  // the live preview and final confirmation modal reflect the exact path before
  // any directory is created on disk.
  const stageFolder = useCallback(() => {
    const name = newFolderName.trim();
    const validationError = validateFolderName(name);
    if (validationError) {
      setCreateError(validationError);
      return;
    }
    setCreateError(null);
    setNaming({ title: name, enabled: true, saveDirectly: false });
    setNewFolderName('');
  }, [newFolderName, setNaming]);

  if (roots.length === 0) {
    return (
      <div className="placeholder wd-state">
        <span className="placeholder-icon">
          <Icon name="folder" size={24} />
        </span>
        <strong>No destination mount available</strong>
        <span>The backend has not published a destination library mount yet.</span>
      </div>
    );
  }

  const showFolderFilter = subFolders.length > 6;
  const collapseOtherFolders = otherFolders.length > 8 && folderFilter.trim() === '';

  return (
    <div className="wd-dest-layout">
      <style>{STYLES}</style>

      <div className="wd-dest-controls">
        <section aria-label="Destination category">
          <h2 className="section-label">Destination category</h2>
          <div className="wd-pathbar">
            <span className="path">{destRoot}</span>
          </div>

          {categoriesError ? (
            <p className="field-error">{categoriesError}</p>
          ) : categoriesLoading ? (
            <p className="field-hint">Loading categories…</p>
          ) : categories.length === 0 ? (
            <p className="field-hint">
              No category folders found in the destination library. Stage one below — it will only
              be created after you confirm.
            </p>
          ) : (
            <div className="wd-categories" role="group" aria-label="Destination categories">
              {categories.map((entry) => (
                <button
                  key={entry.path}
                  type="button"
                  className={`wd-cat-chip${entry.path === selectedCategory ? ' active' : ''}`}
                  aria-pressed={entry.path === selectedCategory}
                  onClick={() => {
                    patch({ destCategory: entry.path });
                    setFolderFilter('');
                  }}
                >
                  {entry.name}
                  {entry.planned ? ' (new)' : ''}
                </button>
              ))}
            </div>
          )}

          <div className="wd-newfolder">
            <input
              className="input mono"
              type="text"
              value={newCategoryName}
              onChange={(event) => {
                setNewCategoryName(event.target.value);
                if (categoryError) setCategoryError(null);
              }}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  event.preventDefault();
                  stageCategory();
                }
              }}
              placeholder="New category (e.g. Movies)"
              aria-label="New category name"
            />
            <button
              type="button"
              className="btn"
              disabled={newCategoryName.trim() === ''}
              onClick={stageCategory}
            >
              <Icon name="add" size={16} />
              New category
            </button>
          </div>
          {categoryError ? (
            <p className="field-error">{categoryError}</p>
          ) : (
            <p className="field-hint">
              New categories are not created immediately — they are created only after you confirm
              at the end.
            </p>
          )}
        </section>

        {selectedCategory ? (
          <section aria-label="Existing folders">
            <div className="wd-section-head">
              <h2 className="section-label">Folders in {baseNameOf(selectedCategory)}</h2>
              {selectedIsPlanned ? (
                <span className="chip chip-queued">will be created</span>
              ) : !subsLoading && !subsError ? (
                <span className="chip">
                  {subFolders.length} folder{subFolders.length === 1 ? '' : 's'}
                </span>
              ) : null}
            </div>
            <div className="wd-pathbar">
              <span className="path">{selectedCategory}</span>
            </div>

            {selectedIsPlanned ? (
              <p className="field-hint">
                This category does not exist yet. It will be created when the confirmed job runs.
              </p>
            ) : subsError ? (
              <p className="field-error">{subsError}</p>
            ) : subsLoading ? (
              <p className="field-hint">Loading folders…</p>
            ) : subFolders.length === 0 ? (
              <p className="field-hint">No folders inside this category yet.</p>
            ) : (
              <div className="wd-subfolders-box">
                {matchingFolder ? (
                  <div className="wd-subfolder match">
                    <span className="wd-subfolder-icon">
                      <Icon name="folder" size={18} />
                    </span>
                    <span className="wd-subfolder-text">{matchingFolder.name}</span>
                    <span
                      className={`chip ${preview?.folderExists ? 'chip-completed' : 'chip-queued'}`}
                    >
                      {preview?.folderExists ? 'exists' : 'matches preview'}
                    </span>
                  </div>
                ) : null}

                {showFolderFilter ? (
                  <div className="wd-subfolder-filter">
                    <input
                      className="input mono"
                      type="text"
                      value={folderFilter}
                      onChange={(event) => setFolderFilter(event.target.value)}
                      placeholder="Filter existing folders…"
                      aria-label="Filter existing folders"
                    />
                  </div>
                ) : null}

                {otherFolders.length > 0 ? (
                  collapseOtherFolders ? (
                    <details className="wd-subfolders-details">
                      <summary>
                        Show {matchingFolder ? 'other ' : ''}
                        {otherFolders.length} existing folder
                        {otherFolders.length === 1 ? '' : 's'}
                      </summary>
                      <div className="wd-subfolders wd-subfolders-scroll">
                        {otherFolders.map((entry) => (
                          <div key={entry.path} className="wd-subfolder">
                            <span className="wd-subfolder-icon">
                              <Icon name="folder" size={18} />
                            </span>
                            <span className="wd-subfolder-text">{entry.name}</span>
                          </div>
                        ))}
                      </div>
                    </details>
                  ) : (
                    <div
                      className={`wd-subfolders${otherFolders.length > 5 ? ' wd-subfolders-scroll' : ''}`}
                    >
                      {otherFolders.map((entry) => (
                        <div key={entry.path} className="wd-subfolder">
                          <span className="wd-subfolder-icon">
                            <Icon name="folder" size={18} />
                          </span>
                          <span className="wd-subfolder-text">{entry.name}</span>
                        </div>
                      ))}
                    </div>
                  )
                ) : folderFilter.trim() !== '' ? (
                  <p className="field-hint">No folders match &ldquo;{folderFilter.trim()}&rdquo;.</p>
                ) : null}
              </div>
            )}

            <div className="wd-newfolder">
              <input
                className="input mono"
                type="text"
                value={newFolderName}
                onChange={(event) => {
                  setNewFolderName(event.target.value);
                  if (createError) setCreateError(null);
                }}
                onKeyDown={(event) => {
                  if (event.key === 'Enter') {
                    event.preventDefault();
                    stageFolder();
                  }
                }}
                placeholder={previewFolderName || 'Custom output folder name'}
                aria-label="New folder name"
              />
              <button
                type="button"
                className="btn"
                disabled={newFolderName.trim() === ''}
                onClick={stageFolder}
              >
                <Icon name="add" size={16} />
                Set folder
              </button>
            </div>
            {createError ? <p className="field-error">{createError}</p> : null}
          </section>
        ) : (
          <p className="field-hint">Select a category to see its folders and naming preview.</p>
        )}

        <section className="wd-section" aria-label="Auto-naming">
          <h2 className="section-label">Auto-naming</h2>
          <label className="wd-check-row">
            <input
              type="checkbox"
              checked={naming.enabled !== false}
              onChange={(event) => setNaming({ enabled: event.target.checked })}
            />
            Radarr/Sonarr auto-naming
          </label>

          {naming.enabled !== false ? (
            <>
              <div className="wd-segmented" role="group" aria-label="Media type">
                {MEDIA_KINDS.map((kind) => (
                  <button
                    key={kind.value}
                    type="button"
                    className="wd-tab"
                    aria-pressed={(naming.mediaKind ?? 'movie') === kind.value}
                    onClick={() => setNaming({ mediaKind: kind.value })}
                  >
                    {kind.label}
                  </button>
                ))}
              </div>

              <div className="wd-naming-grid">
                <div className="field">
                  <label className="field-label" htmlFor="wd-title">
                    Title
                  </label>
                  <input
                    id="wd-title"
                    className="input mono"
                    type="text"
                    value={naming.title ?? ''}
                    onChange={(event) => setNaming({ title: event.target.value })}
                    placeholder="Detected title"
                  />
                </div>
                <div className="field">
                  <label className="field-label" htmlFor="wd-year">
                    Year
                  </label>
                  <input
                    id="wd-year"
                    className="input mono"
                    type="text"
                    inputMode="numeric"
                    value={naming.year ?? ''}
                    onChange={(event) => setNaming({ year: event.target.value })}
                    placeholder="Detected year"
                  />
                </div>
                <div className="field">
                  <label className="field-label" htmlFor="wd-season">
                    Season
                  </label>
                  <input
                    id="wd-season"
                    className="input mono"
                    type="number"
                    min={1}
                    max={99}
                    value={naming.season ?? 1}
                    onChange={(event) =>
                      setNaming({ season: Number(event.target.value) || 1 })
                    }
                  />
                </div>
              </div>

              <label className="wd-check-row">
                <input
                  type="checkbox"
                  checked={Boolean(naming.keepQualityTags)}
                  onChange={(event) => setNaming({ keepQualityTags: event.target.checked })}
                />
                Keep quality tags in output names
              </label>
              <label className="wd-check-row">
                <input
                  type="checkbox"
                  checked={Boolean(naming.saveDirectly)}
                  onChange={(event) => setNaming({ saveDirectly: event.target.checked })}
                />
                Save directly into the category folder
              </label>
            </>
          ) : (
            <p className="field-hint">
              Auto-naming disabled: original file names are preserved inside the
              destination folder.
            </p>
          )}
        </section>
      </div>

      <div className="wd-dest-preview-col">
        <section aria-label="Destination preview">
          <div className="wd-section-head">
            <h2 className="section-label">Destination preview</h2>
            {preview?.files?.length > 0 ? (
              <span className="chip">
                {preview.files.length} file{preview.files.length === 1 ? '' : 's'}
              </span>
            ) : null}
          </div>

          {previewLoading ? (
            <div className="placeholder wd-state">
              <span className="placeholder-icon">
                <Icon name="sync" size={24} className="wd-spin" />
              </span>
              <strong>Computing preview…</strong>
            </div>
          ) : previewError ? (
            <div className="placeholder wd-state">
              <span className="placeholder-icon">
                <Icon name="flag" size={24} />
              </span>
              <strong>Preview unavailable</strong>
              <span>{previewError}</span>
            </div>
          ) : !preview ? (
            <div className="placeholder wd-state">
              <span className="placeholder-icon">
                <Icon name="folder" size={24} />
              </span>
              <strong>Select a destination category</strong>
              <span>
                The output folder and final filenames will appear here before you confirm.
              </span>
            </div>
          ) : (
            <div className="wd-preview">
              <div className="wd-preview-folder">
                <span className="path">{preview.folderPath}</span>
                <span
                  className={`chip ${preview.folderExists ? 'chip-completed' : 'chip-queued'}`}
                >
                  {preview.folderExists ? 'exists' : 'will be created'}
                </span>
              </div>
              {(preview.files ?? []).length === 0 ? (
                <p className="field-hint">No files to rename.</p>
              ) : (
                <div className="wd-preview-files">
                  {(preview.files ?? []).map((file) => (
                    <div
                      key={file.origPath}
                      className={`wd-preview-file${file.collision ? ' collision' : ''}`}
                    >
                      <div className="wd-preview-row">
                        <span className="wd-preview-orig">{file.origName}</span>
                        <span className="wd-preview-arrow" aria-hidden="true">
                          -&gt;
                        </span>
                        <span className="wd-preview-out">{file.outName}</span>
                      </div>
                      {file.collision ? (
                        <span className="chip chip-queued">collision</span>
                      ) : null}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </section>

        {Array.isArray(preview?.collisions) && preview.collisions.length > 0 ? (
          <div className="wd-collisions" role="alert">
            <div className="wd-collisions-head">
              <Icon name="flag" size={18} />
              <span>
                {preview.collisions.length} existing target
                {preview.collisions.length === 1 ? '' : 's'} found
              </span>
            </div>
            <div className="wd-collision-list">
              {preview.collisions.map((path) => (
                <span key={path} className="path">
                  {path}
                </span>
              ))}
            </div>
            <fieldset className="wd-policy">
              <legend>Collision policy</legend>
              {COLLISION_POLICIES.map((policy) => (
                <label key={policy.value} className="wd-check-row">
                  <input
                    type="radio"
                    name="wd-collision-policy"
                    value={policy.value}
                    checked={(state.collisionPolicy ?? 'suffix') === policy.value}
                    onChange={() => patch({ collisionPolicy: policy.value })}
                  />
                  {policy.label}
                </label>
              ))}
            </fieldset>
          </div>
        ) : null}
      </div>
    </div>
  );
}

export function WizardStepDestination({
  state,
  setState,
  mounts,
  analysis,
  preview,
  previewLoading,
  previewError,
}) {
  const isInPlace = IN_PLACE_MODULES.includes(state.moduleId);

  if (isInPlace) {
    return <InPlaceReview state={state} analysis={analysis} />;
  }

  return (
    <DestinationPicker
      state={state}
      setState={setState}
      mounts={mounts}
      preview={preview}
      previewLoading={previewLoading}
      previewError={previewError}
    />
  );
}

export default WizardStepDestination;