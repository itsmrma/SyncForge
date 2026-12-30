import { useCallback, useEffect, useState } from 'react';
import modules, { MANAGE_META_IDS, SYNC_MERGE_IDS } from './modules.js';
import { Icon } from './icons.jsx';
import { api } from './api.js';
import { runViewTransition } from './dialogHelpers.js';
import LoginView from './components/LoginView.jsx';

const TABS = [
  { id: 'files', label: 'Files', icon: 'folder' },
  { id: 'modules', label: 'Modules', icon: 'format_list_bulleted' },
  { id: 'queue', label: 'Queue', icon: 'sync' },
  { id: 'settings', label: 'Settings', icon: 'settings' },
];

const TERMINAL_STATUSES = new Set(['completed', 'failed', 'cancelled', 'interrupted']);

const getModuleById = (id) => modules.find((mod) => mod.id === id) ?? null;

function isActive(job) {
  return job && !TERMINAL_STATUSES.has(job.status);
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

function ModuleCard({ mod, onLaunch }) {
  return (
    <li className="card">
      <span className="card-icon">
        <Icon name={mod.icon} size={20} />
      </span>
      <div className="card-body">
        <strong>{mod.title}</strong>
        <p>{mod.desc}</p>
      </div>
      <div className="card-actions">
        <button type="button" className="btn" onClick={() => onLaunch(mod)}>
          Launch
        </button>
      </div>
    </li>
  );
}

function ModuleGroup({ title, ids, onLaunch }) {
  return (
    <section>
      <h2 className="section-label">{title}</h2>
      <ul className="module-list">
        {ids.map((id) => {
          const mod = getModuleById(id);
          return mod ? <ModuleCard key={mod.id} mod={mod} onLaunch={onLaunch} /> : null;
        })}
      </ul>
    </section>
  );
}

function ModulesTab({ onLaunch }) {
  return (
    <div>
      <h1 className="view-title">Processing Modules</h1>
      <p className="view-desc">
        Pick a module to open the guided three-step wizard for your media
        workspace.
      </p>
      <ModuleGroup title="Manage & Metadata" ids={MANAGE_META_IDS} onLaunch={onLaunch} />
      <ModuleGroup title="Sync & Merge" ids={SYNC_MERGE_IDS} onLaunch={onLaunch} />
    </div>
  );
}

function FilesTab() {
  return (
    <div>
      <h1 className="view-title">Files</h1>
      <p className="view-desc">Browse mounted media folders.</p>
      <div className="placeholder">
        <span className="placeholder-icon">
          <Icon name="folder" size={28} />
        </span>
        <strong>File browser coming soon</strong>
        <span>Mount browsing and batch selection land with the Files tab build.</span>
      </div>
    </div>
  );
}

function QueueTab({ jobs, activeCount, onCancel }) {
  return (
    <div>
      <h1 className="view-title">Queue</h1>
      <p className="view-desc">
        {activeCount > 0
          ? `${activeCount} job${activeCount === 1 ? '' : 's'} active or queued.`
          : 'No active jobs. Launch a module to fill the queue.'}
      </p>
      {jobs.length === 0 ? (
        <div className="placeholder">
          <span className="placeholder-icon">
            <Icon name="sync" size={28} />
          </span>
          <strong>Queue is empty</strong>
          <span>Submitted jobs and their live progress will appear here.</span>
        </div>
      ) : (
        <ul className="job-list">
          {jobs.map((job) => {
            const running = job.status === 'running';
            const percent = Math.max(0, Math.min(100, Math.round(job.percent ?? 0)));
            return (
              <li key={job.id} className="job-row">
                <div className="job-row-head">
                  <strong>{getModuleById(job.spec?.module)?.title ?? job.spec?.module ?? 'Job'}</strong>
                  <span className={statusChipClass(job.status)}>{job.status}</span>
                </div>
                {job.currentFile ? <span className="path">{job.currentFile}</span> : null}
                {running || (job.totalFiles ?? 0) > 0 ? (
                  <div className="job-progress" aria-hidden="true">
                    <div className="job-progress-fill" style={{ width: `${percent}%` }} />
                  </div>
                ) : null}
                <div className="job-meta">
                  <span className="mono">
                    {job.totalFiles > 0
                      ? `${job.fileIndex ?? 0}/${job.totalFiles}`
                      : new Date(job.createdAt ?? 0).toLocaleTimeString()}
                  </span>
                  <span className="percent">{percent}%</span>
                </div>
                {isActive(job) ? (
                  <button type="button" className="btn btn-danger" onClick={() => onCancel(job)}>
                    <Icon name="close" size={16} />
                    Stop
                  </button>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function SettingsTab({ health, eventStatus }) {
  return (
    <div>
      <h1 className="view-title">Settings</h1>
      <p className="view-desc">Backend connection and live status.</p>
      <div className="settings-list">
        <div className="settings-row">
          <span className="row-label">Backend</span>
          <span className="row-value">{health ? `v${health.version}` : 'unreachable'}</span>
        </div>
        <div className="settings-row">
          <span className="row-label">Event stream</span>
          <span className="row-value">{eventStatus}</span>
        </div>
      </div>
      <p className="section-label">Note</p>
      <div className="placeholder">
        <span className="placeholder-icon">
          <Icon name="settings" size={28} />
        </span>
        <strong>Full settings coming soon</strong>
        <span>General, audio, and integration preferences land with the Settings tab build.</span>
      </div>
    </div>
  );
}

function WizardPlaceholder({ launch, onClose }) {
  const mod = getModuleById(launch.initialModule);
  return (
    <div className="wizard" role="region" aria-label="Workflow wizard">
      <header className="wizard-head">
        <button type="button" className="icon-btn" onClick={onClose} aria-label="Close wizard">
          <Icon name="close" size={20} />
        </button>
        <h2>{mod ? mod.title : 'Workflow'}</h2>
        <div className="wizard-steps" aria-hidden="true">
          <span className="wizard-step-dot current" />
          <span className="wizard-step-dot" />
          <span className="wizard-step-dot" />
        </div>
      </header>
      <div className="wizard-body">
        <div className="placeholder">
          <span className="placeholder-icon">
            <Icon name={mod ? mod.icon : 'tune'} size={28} />
          </span>
          <strong>Wizard coming soon</strong>
          <span>
            The three-step guided flow for{' '}
            {mod ? mod.title : 'this module'} will open here.
          </span>
        </div>
      </div>
      <footer className="wizard-foot">
        <button type="button" className="btn" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="btn btn-primary" disabled>
          Launch
        </button>
      </footer>
    </div>
  );
}

export default function App() {
  // Top-level shell state (see ticket contract).
  const [tab, setTab] = useState('modules');
  const [wizardLaunch, setWizardLaunch] = useState(null);
  const [jobs, setJobs] = useState([]);
  const [auth, setAuth] = useState({ loading: true, required: false, authenticated: false });
  const [health, setHealth] = useState(null);
  const [eventStatus, setEventStatus] = useState('connecting');
  const [mountLabel, setMountLabel] = useState('');

  // --- auth bootstrap -------------------------------------------------------
  useEffect(() => {
    let active = true;
    api
      .authStatus()
      .then((status) => {
        if (!active) return;
        setAuth({
          loading: false,
          required: Boolean(status.authRequired),
          authenticated: Boolean(status.authenticated),
        });
      })
      .catch(() => {
        if (!active) return;
        setAuth({ loading: false, required: false, authenticated: false });
      });
    return () => {
      active = false;
    };
  }, []);

  const authed = auth.authenticated;

  // --- health + mounts (context subtitle) -----------------------------------
  useEffect(() => {
    if (!authed) return undefined;
    let active = true;
    api
      .health()
      .then((result) => {
        if (active) setHealth(result);
      })
      .catch(() => {
        if (active) setHealth(null);
      });
    api
      .mounts()
      .then((result) => {
        if (!active) return;
        const first = Array.isArray(result.mounts) ? result.mounts[0] : null;
        setMountLabel(first ? String(first.label ?? first.name ?? '') : '');
      })
      .catch(() => {
        if (active) setMountLabel('');
      });
    return () => {
      active = false;
    };
  }, [authed]);

  // --- live job state over WebSocket with REST polling fallback --------------
  useEffect(() => {
    if (!authed) return undefined;
    const handleEvent = (event) => {
      if (!event || typeof event !== 'object') return;
      switch (event.type) {
        case 'queue_snapshot':
          if (Array.isArray(event.jobs)) setJobs(event.jobs);
          break;
        case 'job_updated':
          if (event.job && event.job.id) {
            setJobs((prev) => {
              const next = prev.filter((job) => job.id !== event.job.id);
              return [event.job, ...next];
            });
          }
          break;
        case 'job_progress':
          setJobs((prev) =>
            prev.map((job) =>
              job.id === event.job_id
                ? {
                    ...job,
                    percent: event.percent ?? job.percent,
                    currentFile: event.current_file ?? job.currentFile,
                    fileIndex: event.file_index ?? job.fileIndex,
                    totalFiles: event.total_files ?? job.totalFiles,
                  }
                : job,
            ),
          );
          break;
        default:
          break;
      }
    };
    return api.connectEvents(handleEvent, setEventStatus);
  }, [authed]);

  const activeCount = jobs.filter(isActive).length;
  const activeJob = jobs.find((job) => job.status === 'running') ?? null;
  const showProgress = activeJob !== null;
  const headerPercent = activeJob ? Math.max(0, Math.min(100, activeJob.percent ?? 0)) : 0;

  const switchTab = useCallback(
    (next) => {
      if (next === tab) return;
      runViewTransition(() => setTab(next));
    },
    [tab],
  );

  const launchModule = useCallback((mod) => {
    setWizardLaunch({ sourceItem: mod.id, initialModule: mod.id, initialPreset: null });
  }, []);

  const cancelJob = useCallback((job) => {
    api.cancelJob(job.id).catch(() => {});
  }, []);

  const handleLoginSuccess = useCallback(() => {
    setAuth((prev) => ({ ...prev, required: true, authenticated: true, loading: false }));
  }, []);

  if (auth.loading) {
    return (
      <div className="login-screen">
        <p className="login-copy">Checking server authentication…</p>
      </div>
    );
  }

  if (auth.required && !auth.authenticated) {
    return <LoginView onSuccess={handleLoginSuccess} />;
  }

  return (
    <div className="shell">
      <header className="app-header">
        <img className="brand-mark" src="./icon.svg" alt="" width={30} height={30} />
        <div className="brand-text">
          <h1>SyncForge</h1>
          <p className="brand-subtitle">{mountLabel || 'Web workspace'}</p>
        </div>
        <div className="header-actions">
          <button
            type="button"
            className="icon-btn"
            onClick={() => switchTab('settings')}
            aria-label="Status"
          >
            <Icon name="tune" size={20} />
          </button>
        </div>
        {showProgress ? (
          <div
            className="header-progress"
            role="progressbar"
            aria-valuenow={Math.round(headerPercent)}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-label="Active job progress"
          >
            <div className="header-progress-fill" style={{ width: `${headerPercent}%` }} />
          </div>
        ) : null}
      </header>

      <main className="workspace">
        {tab === 'files' ? <FilesTab /> : null}
        {tab === 'modules' ? <ModulesTab onLaunch={launchModule} /> : null}
        {tab === 'queue' ? (
          <QueueTab jobs={jobs} activeCount={activeCount} onCancel={cancelJob} />
        ) : null}
        {tab === 'settings' ? <SettingsTab health={health} eventStatus={eventStatus} /> : null}
      </main>

      <nav className="dock" aria-label="Primary">
        {TABS.map((entry) => (
          <button
            key={entry.id}
            type="button"
            className="dock-btn"
            aria-current={tab === entry.id ? 'page' : undefined}
            onClick={() => switchTab(entry.id)}
          >
            <Icon name={entry.icon} size={22} />
            <span className="dock-label">{entry.label}</span>
            {entry.id === 'queue' && activeCount > 0 ? (
              <span className="badge">{activeCount}</span>
            ) : null}
          </button>
        ))}
      </nav>

      {wizardLaunch ? (
        <WizardPlaceholder launch={wizardLaunch} onClose={() => setWizardLaunch(null)} />
      ) : null}
    </div>
  );
}