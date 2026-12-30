import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../api.js';
import { Icon } from '../icons.jsx';

const SUB_EXTENSIONS = new Set(['srt', 'ass', 'ssa', 'sub', 'vtt']);

function extensionOf(name) {
  const dot = String(name ?? '').lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
}

function isSubFile(name) {
  return SUB_EXTENSIONS.has(extensionOf(name));
}

function formatBytes(bytes) {
  const value = Number(bytes);
  if (!Number.isFinite(value) || value <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let scaled = value;
  let unit = 0;
  while (scaled >= 1024 && unit < units.length - 1) {
    scaled /= 1024;
    unit += 1;
  }
  const rounded = unit === 0 || scaled >= 10 ? Math.round(scaled) : scaled.toFixed(1);
  return `${rounded} ${units[unit]}`;
}

function baseNameOf(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const idx = trimmed.lastIndexOf('/');
  return idx >= 0 ? trimmed.slice(idx + 1) || trimmed : trimmed;
}

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `ft-` to avoid collisions with the global sheet.
const STYLES = `
.ft-segments {
  display: inline-flex;
  gap: 3px;
  min-width: 0;
  padding: 3px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.ft-seg {
  border: none;
  background: transparent;
  color: var(--text-secondary);
  padding: 7px 16px;
  min-height: 36px;
  border-radius: var(--radius-sm);
  font-size: 0.84rem;
  font-weight: 600;
  cursor: pointer;
  transition: color 140ms ease, background-color 140ms ease;
}

.ft-seg[aria-pressed='true'] {
  background: rgba(99, 102, 241, 0.14);
  color: var(--indigo-light);
}

.ft-seg:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.ft-root-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
  margin-top: 8px;
}

.ft-root-chip {
  min-width: 0;
  max-width: 100%;
  padding: 4px 10px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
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

.ft-root-chip.active {
  color: var(--indigo-light);
  border-color: var(--hairline-focus);
  background: rgba(99, 102, 241, 0.12);
}

.ft-breadcrumb {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 2px;
  min-width: 0;
  margin-top: 14px;
}

.ft-crumb {
  min-width: 0;
  max-width: 100%;
  padding: 3px 6px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 0.76rem;
  cursor: pointer;
  text-align: left;
  overflow-wrap: anywhere;
}

.ft-crumb:hover {
  color: var(--text-primary);
  background: var(--bg-elevated);
}

.ft-crumb[aria-current='location'] {
  color: var(--text-primary);
}

.ft-crumb-sep {
  color: var(--text-muted);
  font-size: 0.7rem;
  flex-shrink: 0;
}

.ft-crumb-wrap {
  display: contents;
}

.ft-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  margin-top: 10px;
}

.ft-search {
  position: relative;
  flex: 1;
  min-width: 0;
}

.ft-search .input {
  padding-right: 42px;
}

.ft-search-clear {
  position: absolute;
  right: 5px;
  top: 50%;
  transform: translateY(-50%);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.ft-search-clear:hover {
  color: var(--text-primary);
}

.ft-list {
  margin-top: 10px;
}

.ft-row-item + .ft-row-item {
  border-top: 1px solid var(--hairline);
}

.ft-row {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding: 10px 4px;
  cursor: pointer;
}

.ft-row:hover {
  background: rgba(148, 163, 184, 0.05);
}

.ft-row:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: -2px;
}

.ft-row-icon {
  display: inline-flex;
  flex-shrink: 0;
  color: var(--text-muted);
}

.ft-row.is-dir .ft-row-icon {
  color: var(--indigo-light);
}

.ft-row-text {
  display: grid;
  gap: 2px;
  flex: 1;
  min-width: 0;
}

.ft-row-title {
  min-width: 0;
  font-size: 0.88rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ft-row-name {
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 0.72rem;
  color: var(--text-secondary);
  overflow-wrap: anywhere;
}

.ft-row-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
  min-width: 0;
  margin-top: 2px;
}

.ft-size {
  font-family: var(--font-mono);
  font-size: 0.7rem;
  color: var(--text-muted);
  flex-shrink: 0;
}

.ft-tag {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  max-width: 100%;
  padding: 1px 7px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: 0.62rem;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ft-tag-audio {
  color: var(--emerald);
  border-color: rgba(52, 211, 153, 0.35);
  background: rgba(52, 211, 153, 0.08);
}

.ft-tag-sub {
  color: var(--sky);
  border-color: rgba(56, 189, 248, 0.35);
  background: rgba(56, 189, 248, 0.08);
}

.ft-tag-warn {
  color: var(--amber);
  border-color: rgba(245, 158, 11, 0.4);
  background: rgba(245, 158, 11, 0.1);
}

.ft-row-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.ft-row-actions .btn {
  min-height: 34px;
  padding: 5px 12px;
  font-size: 0.78rem;
}

.ft-row-go {
  display: inline-flex;
  flex-shrink: 0;
  color: var(--text-muted);
}

.ft-state {
  margin-top: 12px;
}

.ft-spin {
  animation: ft-spin 900ms linear infinite;
}

@keyframes ft-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (pointer: coarse) {
  .ft-seg {
    min-height: 44px;
  }

  .ft-search-clear {
    width: 44px;
    height: 44px;
  }

  .ft-row-actions .btn {
    min-height: 44px;
  }
}
`;

function FileRow({ entry, onLaunch, onBrowse }) {
  const isDir = Boolean(entry.is_dir);
  const iconName = isDir ? 'folder' : isSubFile(entry.name) ? 'subtitles' : 'movie';
  const trackCount = (entry.video_count ?? 0) + (entry.sub_count ?? 0);

  const handleKeyDown = (event) => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      onLaunch(entry);
    }
  };

  return (
    <li className="ft-row-item">
      <div
        className={`ft-row${isDir ? ' is-dir' : ''}`}
        role="button"
        tabIndex={0}
        onClick={() => onLaunch(entry)}
        onKeyDown={handleKeyDown}
      >
        <span className="ft-row-icon">
          <Icon name={iconName} size={isDir ? 22 : 20} />
        </span>
        <div className="ft-row-text">
          <span className="ft-row-title">{entry.detected_title ?? entry.name}</span>
          <span className="ft-row-name">{entry.name}</span>
          <div className="ft-row-meta">
            {isDir && trackCount > 0 ? (
              <span className="ft-size">
                {entry.video_count} video / {entry.sub_count} sub
              </span>
            ) : null}
            {!isDir ? <span className="ft-size">{formatBytes(entry.size_bytes)}</span> : null}
            {(entry.audio_langs ?? []).map((lang) => (
              <span key={`audio-${lang}`} className="ft-tag ft-tag-audio">
                {String(lang)}
              </span>
            ))}
            {(entry.sub_langs ?? []).map((lang) => (
              <span key={`sub-${lang}`} className="ft-tag ft-tag-sub">
                {String(lang)}
              </span>
            ))}
            {entry.multi_group ? (
              <span className="ft-tag ft-tag-warn">
                <Icon name="flag" size={10} />
                Multi-group
              </span>
            ) : null}
          </div>
        </div>
        {isDir ? (
          <div className="ft-row-actions">
            <button
              type="button"
              className="btn btn-ghost"
              onClick={(event) => {
                event.stopPropagation();
                onBrowse(entry);
              }}
            >
              Open
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={(event) => {
                event.stopPropagation();
                onLaunch(entry);
              }}
            >
              Sync
            </button>
          </div>
        ) : (
          <span className="ft-row-go" aria-hidden="true">
            <Icon name="sync" size={16} />
          </span>
        )}
      </div>
    </li>
  );
}

export function FilesTab({ mounts, onLaunchWizard, onContextChange }) {
  const roots = useMemo(() => {
    const list = Array.isArray(mounts)
      ? mounts
      : Array.isArray(mounts?.mounts)
        ? mounts.mounts
        : [];
    return list.filter((root) => root && typeof root === 'object' && root.id);
  }, [mounts]);

  const sourceRoots = roots.filter((root) => root.kind === 'source');
  const destRoot = roots.find((root) => root.kind === 'dest') ?? null;

  const [activeRootId, setActiveRootId] = useState(null);
  const [currentPath, setCurrentPath] = useState(null);
  const [filter, setFilter] = useState('');
  // Latest completed load: { path, data, error }. A load is in flight while
  // it does not yet match the effective path, so `loading` is derived rather
  // than stored (no setState inside the fetch effect).
  const [loaded, setLoaded] = useState(null);
  const [refreshing, setRefreshing] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);

  const activeRoot = roots.find((root) => root.id === activeRootId) ?? roots[0] ?? null;
  const effectivePath = currentPath ?? activeRoot?.path ?? null;
  const loading = effectivePath !== null && loaded?.path !== effectivePath;
  const error = loaded?.path === effectivePath ? (loaded?.error ?? null) : null;

  const contextCallback = useRef(onContextChange);
  useEffect(() => {
    contextCallback.current = onContextChange;
  }, [onContextChange]);

  // Notify the shell about the active mount + directory context.
  useEffect(() => {
    if (!effectivePath || !activeRoot) return;
    if (contextCallback.current) {
      contextCallback.current({ mountId: activeRoot.id, path: effectivePath });
    }
  }, [effectivePath, activeRoot]);

  // Load the directory listing (re-runs on navigation and manual refresh).
  useEffect(() => {
    if (!effectivePath) return undefined;
    let active = true;
    api
      .listFs(effectivePath)
      .then((result) => {
        if (!active) return;
        setLoaded({ path: effectivePath, data: result, error: null });
        setRefreshing(false);
      })
      .catch((err) => {
        if (!active) return;
        setLoaded({
          path: effectivePath,
          data: null,
          error: err?.message ?? 'Could not list this folder.',
        });
        setRefreshing(false);
      });
    return () => {
      active = false;
    };
  }, [effectivePath, reloadKey]);

  const refresh = useCallback(() => {
    setLoaded(null);
    setRefreshing(true);
    setReloadKey((key) => key + 1);
  }, []);

  const selectRoot = useCallback(
    (root) => {
      if (!root) return;
      setActiveRootId(root.id);
      setCurrentPath(null);
      setFilter('');
    },
    [],
  );

  const launch = useCallback(
    (entry) => {
      if (!onLaunchWizard || !entry) return;
      onLaunchWizard({
        sourcePath: entry.path,
        sourceName: entry.name,
        isDir: Boolean(entry.is_dir),
        detected: entry.detected_title ?? null,
        entry,
      });
    },
    [onLaunchWizard],
  );

  const browse = useCallback((entry) => {
    setCurrentPath(entry.path);
    setFilter('');
  }, []);

  const crumbs = useMemo(() => {
    if (!activeRoot || !effectivePath) return [];
    const rootPath = String(activeRoot.path ?? '').replace(/\/+$/, '');
    let rel;
    if (rootPath === '') {
      rel = effectivePath.replace(/^\/+/, '');
    } else if (effectivePath === rootPath) {
      rel = '';
    } else if (effectivePath.startsWith(`${rootPath}/`)) {
      rel = effectivePath.slice(rootPath.length + 1);
    } else {
      return [];
    }
    const parts = rel.split('/').filter(Boolean);
    const out = [];
    let acc = rootPath;
    parts.forEach((part, index) => {
      acc = acc === '' ? `/${part}` : `${acc}/${part}`;
      out.push({ label: part, path: acc, last: index === parts.length - 1 });
    });
    return out;
  }, [activeRoot, effectivePath]);

  const entries = useMemo(
    () => (loaded?.path === effectivePath && loaded.data ? loaded.data.entries : []),
    [loaded, effectivePath],
  );
  const visible = useMemo(() => {
    const query = filter.trim().toLowerCase();
    if (query === '') return entries;
    return entries.filter(
      (entry) =>
        String(entry.name ?? '').toLowerCase().includes(query) ||
        String(entry.detected_title ?? '').toLowerCase().includes(query),
    );
  }, [entries, filter]);

  if (roots.length === 0) {
    return (
      <div>
        <style>{STYLES}</style>
        <h1 className="view-title">Files</h1>
        <div className="placeholder ft-state">
          <span className="placeholder-icon">
            <Icon name="folder" size={28} />
          </span>
          <strong>No mount roots available</strong>
          <span>The backend has not published any source or library mounts yet.</span>
        </div>
      </div>
    );
  }

  const hasSources = sourceRoots.length > 0;
  const downloadsActive = activeRoot?.kind === 'source';
  const libraryActive = activeRoot?.kind === 'dest';

  return (
    <div>
      <style>{STYLES}</style>
      <h1 className="view-title">Files</h1>
      <p className="view-desc">Browse mounted media folders and launch a workflow.</p>

      <div className="ft-segments" role="group" aria-label="Mount switcher">
        {hasSources ? (
          <button
            type="button"
            className="ft-seg"
            aria-pressed={downloadsActive}
            onClick={() => {
              if (downloadsActive) setCurrentPath(null);
              else selectRoot(sourceRoots[0]);
            }}
          >
            Downloads
          </button>
        ) : null}
        {destRoot ? (
          <button
            type="button"
            className="ft-seg"
            aria-pressed={libraryActive}
            onClick={() => {
              if (libraryActive) setCurrentPath(null);
              else selectRoot(destRoot);
            }}
          >
            Library
          </button>
        ) : null}
      </div>

      {sourceRoots.length > 1 ? (
        <div className="ft-root-chips" aria-label="Source roots">
          {sourceRoots.map((root) => (
            <button
              key={root.id}
              type="button"
              className={`ft-root-chip${root.id === activeRoot?.id ? ' active' : ''}`}
              aria-pressed={root.id === activeRoot?.id}
              onClick={() => selectRoot(root)}
            >
              {baseNameOf(root.path)}
            </button>
          ))}
        </div>
      ) : null}

      <nav className="ft-breadcrumb" data-testid="files-breadcrumb" aria-label="Directory path">
        <button
          type="button"
          className="ft-crumb"
          aria-current={crumbs.length === 0 ? 'location' : undefined}
          onClick={() => setCurrentPath(null)}
        >
          {baseNameOf(activeRoot?.path ?? '')}
        </button>
        {crumbs.map((crumb) => (
          <span key={crumb.path} className="ft-crumb-wrap">
            <span className="ft-crumb-sep" aria-hidden="true">
              /
            </span>
            <button
              type="button"
              className="ft-crumb"
              aria-current={crumb.last ? 'location' : undefined}
              onClick={() => setCurrentPath(crumb.path)}
            >
              {crumb.label}
            </button>
          </span>
        ))}
      </nav>

      <div className="ft-toolbar">
        <div className="ft-search">
          <input
            className="input"
            type="text"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter by name or title"
            aria-label="Filter files"
          />
          {filter.length > 0 ? (
            <button
              type="button"
              className="ft-search-clear"
              aria-label="Clear filter"
              onClick={() => setFilter('')}
            >
              <Icon name="close" size={14} />
            </button>
          ) : null}
        </div>
        <button
          type="button"
          className="icon-btn"
          aria-label="Refresh folder"
          disabled={loading || refreshing}
          onClick={refresh}
        >
          <Icon name="refresh" size={18} className={loading || refreshing ? 'ft-spin' : undefined} />
        </button>
      </div>

      {error ? (
        <div className="placeholder ft-state">
          <span className="placeholder-icon">
            <Icon name="flag" size={28} />
          </span>
          <strong>Could not load this folder</strong>
          <span>{error}</span>
          <button type="button" className="btn" onClick={refresh}>
            <Icon name="refresh" size={16} />
            Retry
          </button>
        </div>
      ) : loading ? (
        <div className="placeholder ft-state">
          <span className="placeholder-icon">
            <Icon name="sync" size={28} className="ft-spin" />
          </span>
          <strong>Loading folder…</strong>
        </div>
      ) : visible.length === 0 ? (
        <div className="placeholder ft-state">
          <span className="placeholder-icon">
            <Icon name="folder" size={28} />
          </span>
          <strong>
            {filter.trim() === '' ? 'This folder is empty' : 'No matches for this filter'}
          </strong>
          <span>
            {filter.trim() === ''
              ? 'Media files placed in this mount will appear here.'
              : 'Adjust the filter to see more entries.'}
          </span>
        </div>
      ) : (
        <ul className="ft-list">
          {visible.map((entry) => (
            <FileRow key={entry.path} entry={entry} onLaunch={launch} onBrowse={browse} />
          ))}
        </ul>
      )}
    </div>
  );
}