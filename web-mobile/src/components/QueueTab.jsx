// Queue tab: the active running job card, the queued jobs list, and the
// persisted job history with expandable console logs, Repeat, and a
// native-dialog-gated Delete source action.

import { useCallback, useMemo, useState } from 'react';
import { Icon } from '../icons.jsx';
import { getModule } from '../modules.js';
import { useModalDialog } from '../dialogHelpers.js';

const TERMINAL_STATUSES = new Set(['completed', 'failed', 'cancelled', 'interrupted']);

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `qt-` to avoid collisions with the global sheet.
const STYLES = `
.qt-section {
  margin-top: 20px;
}

.qt-section-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
}

.qt-section-head .section-label {
  margin: 0;
}

.qt-section-head .btn {
  min-height: 32px;
  padding: 4px 12px;
  font-size: 0.78rem;
}

.qt-empty {
  margin-top: 8px;
}

.qt-log-toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding: 4px 10px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  cursor: pointer;
}

.qt-log-toggle:hover {
  color: var(--text-primary);
  border-color: var(--hairline-focus);
}

.qt-log-toggle:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 1px;
}

.qt-log-toggle[aria-expanded='true'] {
  color: var(--indigo-light);
  border-color: var(--hairline-focus);
}

.qt-console {
  margin-top: 8px;
  max-height: 240px;
  overflow-y: auto;
}

.qt-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 4px;
}

.qt-actions .btn {
  min-height: 36px;
  padding: 6px 14px;
  font-size: 0.8rem;
}

.qt-progress {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 6px;
  min-width: 0;
}

.qt-progress-head {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  min-width: 0;
  font-size: 0.75rem;
  color: var(--text-secondary);
}

/* Long MKV filenames must truncate instead of pushing the percent label
   (or the card) past the viewport. */
.qt-progress-head > span:first-child {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.qt-progress-head > span:last-child {
  flex-shrink: 0;
}

.qt-delete-note {
  margin-top: 6px;
  font-size: 0.78rem;
  color: var(--rose);
}

.qt-dialog-body {
  display: grid;
  gap: 10px;
}

.qt-dialog-path {
  font-family: var(--font-mono);
  font-size: 0.78rem;
  color: var(--text-secondary);
  overflow-wrap: anywhere;
}

.qt-dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 6px;
}

@media (pointer: coarse) {
  .qt-actions .btn {
    min-height: 44px;
  }

  .qt-log-toggle {
    min-height: 44px;
  }
}
`;

function baseNameOf(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const idx = trimmed.lastIndexOf('/');
  return idx >= 0 ? trimmed.slice(idx + 1) || trimmed : trimmed;
}

function statusChipClass(status) {
  switch (status) {
    case 'running':
      return 'chip chip-running';
    case 'queued':
      return 'chip chip-queued';
    case 'completed':
      return 'chip chip-completed';
    case 'failed':
      return 'chip chip-failed';
    default:
      return 'chip';
  }
}

function moduleTitle(job) {
  const id = job?.spec?.module ?? '';
  const mod = getModule(id);
  return mod ? mod.title : id || 'Job';
}

function jobSourcePath(job) {
  return String(job?.sourcePath ?? job?.spec?.video ?? '');
}

function ConsolePanel({ job, expanded, onToggle }) {
  const lines = Array.isArray(job.logs) ? job.logs : [];
  const panelId = `qt-console-${job.id}`;
  return (
    <>
      <button
        type="button"
        className="qt-log-toggle"
        aria-expanded={expanded}
        aria-controls={panelId}
        onClick={onToggle}
      >
        <Icon name={expanded ? 'close' : 'format_list_bulleted'} size={12} />
        {expanded ? 'Hide log' : 'Show log'}
      </button>
      {expanded ? (
        <div className="console qt-console" id={panelId}>
          {lines.length > 0 ? lines.join('\n') : 'No log output recorded.'}
          {job.message ? `\n${job.message}` : ''}
        </div>
      ) : null}
    </>
  );
}

function ActiveJobCard({ job, onCancelJob }) {
  const [expanded, setExpanded] = useState(false);
  const percent = Math.max(0, Math.min(100, Math.round(job.percent ?? 0)));
  const sourceName = baseNameOf(jobSourcePath(job));

  return (
    <li className="job-row">
      <div className="job-row-head">
        <strong>{moduleTitle(job)}</strong>
        <span className={statusChipClass(job.status)}>{job.status}</span>
      </div>
      {sourceName ? <span className="path">{sourceName}</span> : null}
      <div className="qt-progress">
        <div className="job-progress" role="progressbar" aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100} aria-label="Job progress">
          <div className="job-progress-fill" style={{ width: `${percent}%` }} />
        </div>
        <div className="qt-progress-head">
          <span className="mono">
            {job.currentFile
              ? job.currentFile
              : job.totalFiles > 0
                ? `${job.fileIndex ?? 0}/${job.totalFiles} files`
                : 'Working…'}
          </span>
          <span className="percent">{percent}%</span>
        </div>
      </div>
      <ConsolePanel job={job} expanded={expanded} onToggle={() => setExpanded((v) => !v)} />
      <div className="qt-actions">
        <button type="button" className="btn btn-danger" onClick={() => onCancelJob(job)}>
          <Icon name="close" size={16} />
          Stop task
        </button>
      </div>
    </li>
  );
}

function QueuedJobRow({ job, onCancelJob }) {
  const percent = Math.max(0, Math.min(100, Math.round(job.percent ?? 0)));
  return (
    <li className="job-row">
      <div className="job-row-head">
        <strong>{moduleTitle(job)}</strong>
        <span className={statusChipClass(job.status)}>{job.status}</span>
      </div>
      <span className="path">{baseNameOf(jobSourcePath(job))}</span>
      <div className="job-meta">
        <span className="mono">
          {job.totalFiles > 0 ? `${job.fileIndex ?? 0}/${job.totalFiles} files` : 'Waiting for a worker'}
        </span>
        <span className="percent">{percent}%</span>
      </div>
      <div className="qt-actions">
        <button type="button" className="btn btn-danger" onClick={() => onCancelJob(job)}>
          <Icon name="close" size={16} />
          Cancel
        </button>
      </div>
    </li>
  );
}

function HistoryRow({ job, onRepeatJob, onRequestDeleteSource, canDeleteSource }) {
  const [expanded, setExpanded] = useState(false);
  const sourcePath = jobSourcePath(job);
  const showDelete =
    job.status === 'completed' &&
    Boolean(sourcePath) &&
    canDeleteSource &&
    !job.sourceDeleted;

  return (
    <li className="job-row">
      <div className="job-row-head">
        <strong>{moduleTitle(job)}</strong>
        <span className={statusChipClass(job.status)}>{job.status}</span>
      </div>
      <span className="path">{baseNameOf(sourcePath)}</span>
      <div className="job-meta">
        <span className="mono">{new Date(job.createdAt ?? job.created_at ?? 0).toLocaleString()}</span>
        <span className="percent">{Math.max(0, Math.min(100, Math.round(job.percent ?? 0)))}%</span>
      </div>
      <ConsolePanel job={job} expanded={expanded} onToggle={() => setExpanded((v) => !v)} />
      <div className="qt-actions">
        <button type="button" className="btn" onClick={() => onRepeatJob(job)}>
          <Icon name="sync" size={16} />
          Repeat
        </button>
        {showDelete ? (
          <button
            type="button"
            className="btn btn-danger"
            onClick={() => onRequestDeleteSource(job)}
          >
            <Icon name="delete" size={16} />
            Delete source
          </button>
        ) : null}
      </div>
    </li>
  );
}

export function QueueTab({ jobs, onCancelJob, onRepeatJob, onDeleteSource, onClearHistory }) {
  const dialog = useModalDialog();
  const [pendingDelete, setPendingDelete] = useState(null);
  const [deleteError, setDeleteError] = useState(null);
  const [deleting, setDeleting] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [clearError, setClearError] = useState(null);

  const { active, queued, history } = useMemo(() => {
    const list = Array.isArray(jobs) ? jobs : [];
    return {
      active: list.filter((job) => job.status === 'running'),
      queued: list.filter(
        (job) => job.status !== 'running' && !TERMINAL_STATUSES.has(job.status),
      ),
      history: list.filter((job) => TERMINAL_STATUSES.has(job.status)),
    };
  }, [jobs]);

  const requestDelete = useCallback(
    (job) => {
      setDeleteError(null);
      setPendingDelete(job);
      dialog.show();
    },
    [dialog],
  );

  const confirmDelete = useCallback(async () => {
    const job = pendingDelete;
    if (!job || deleting) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      const ok = await onDeleteSource(job);
      if (ok === false) {
        setDeleteError('Delete was rejected by the backend.');
        return;
      }
      dialog.hide();
      setPendingDelete(null);
    } catch (err) {
      setDeleteError(err?.message ?? 'Delete failed.');
    } finally {
      setDeleting(false);
    }
  }, [pendingDelete, deleting, dialog, onDeleteSource]);

  const handleClearHistory = useCallback(async () => {
    if (!onClearHistory || clearing) return;
    setClearing(true);
    setClearError(null);
    try {
      await onClearHistory();
    } catch (err) {
      setClearError(err?.message ?? 'Could not clear history.');
    } finally {
      setClearing(false);
    }
  }, [onClearHistory, clearing]);

  const hasJobs = active.length + queued.length + history.length > 0;

  return (
    <div>
      <style>{STYLES}</style>
      <h1 className="view-title">Queue</h1>
      <p className="view-desc">
        {active.length + queued.length > 0
          ? `${active.length + queued.length} job${active.length + queued.length === 1 ? '' : 's'} active or queued.`
          : 'No active jobs. Launch a module to fill the queue.'}
      </p>

      {!hasJobs ? (
        <div className="placeholder qt-empty">
          <span className="placeholder-icon">
            <Icon name="sync" size={28} />
          </span>
          <strong>Queue is empty</strong>
          <span>Submitted jobs and their live progress will appear here.</span>
        </div>
      ) : (
        <>
          {active.length > 0 ? (
            <section className="qt-section" aria-label="Running jobs">
              <h2 className="section-label">Running</h2>
              <ul className="job-list">
                {active.map((job) => (
                  <ActiveJobCard key={job.id} job={job} onCancelJob={onCancelJob} />
                ))}
              </ul>
            </section>
          ) : null}

          {queued.length > 0 ? (
            <section className="qt-section" aria-label="Queued jobs">
              <h2 className="section-label">Queued</h2>
              <ul className="job-list">
                {queued.map((job) => (
                  <QueuedJobRow key={job.id} job={job} onCancelJob={onCancelJob} />
                ))}
              </ul>
            </section>
          ) : null}

          {history.length > 0 ? (
            <section className="qt-section" aria-label="Job history">
              <div className="qt-section-head">
                <h2 className="section-label">History</h2>
                {onClearHistory ? (
                  <button
                    type="button"
                    className="btn"
                    onClick={handleClearHistory}
                    disabled={clearing}
                    title="Remove finished jobs from history without deleting any source files"
                  >
                    <Icon name="delete" size={14} />
                    {clearing ? 'Clearing…' : 'Clear history'}
                  </button>
                ) : null}
              </div>
              {clearError ? (
                <p className="qt-delete-note" role="alert">
                  {clearError}
                </p>
              ) : null}
              <ul className="job-list">
                {history.map((job) => (
                  <HistoryRow
                    key={job.id}
                    job={job}
                    onRepeatJob={onRepeatJob}
                    onRequestDeleteSource={requestDelete}
                    canDeleteSource={Boolean(job.sourceInMount)}
                  />
                ))}
              </ul>
            </section>
          ) : null}
        </>
      )}

      <dialog ref={dialog.dialogRef} closedBy="any" aria-label="Delete source confirmation">
        <div className="dialog-head">
          <h2>Delete source files?</h2>
        </div>
        <div className="qt-dialog-body">
          <p>
            This permanently removes the source files from the mounted source
            folder. The muxed output stays untouched.
          </p>
          {pendingDelete ? (
            <span className="qt-dialog-path">{jobSourcePath(pendingDelete)}</span>
          ) : null}
          {deleteError ? (
            <p className="qt-delete-note" role="alert">
              {deleteError}
            </p>
          ) : null}
          <div className="qt-dialog-actions">
            <button type="button" className="btn" onClick={dialog.hide} disabled={deleting}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-danger"
              onClick={confirmDelete}
              disabled={deleting}
            >
              <Icon name="delete" size={16} />
              {deleting ? 'Deleting…' : 'Delete'}
            </button>
          </div>
        </div>
      </dialog>
    </div>
  );
}

export default QueueTab;