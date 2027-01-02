import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from './icons.jsx';
import { api } from './api.js';
import { prefersReducedMotion, runViewTransition } from './dialogHelpers.js';
import { FilesTab } from './components/FilesTab.jsx';
import { ModulesTab } from './components/ModulesTab.jsx';
import QueueTab from './components/QueueTab.jsx';
import SettingsTab from './components/SettingsTab.jsx';
import WorkflowWizard from './components/WorkflowWizard.jsx';
import LoginView from './components/LoginView.jsx';

const TABS = [
  { id: 'files', label: 'Files', icon: 'folder' },
  { id: 'modules', label: 'Modules', icon: 'format_list_bulleted' },
  { id: 'queue', label: 'Queue', icon: 'sync' },
  { id: 'settings', label: 'Settings', icon: 'settings' },
];

const TERMINAL_STATUSES = new Set(['completed', 'failed', 'cancelled', 'interrupted']);

function isActive(job) {
  return job && !TERMINAL_STATUSES.has(job.status);
}

export default function App() {
  // Top-level shell state (see ticket contract).
  const [tab, setTab] = useState('modules');
  const [wizardLaunch, setWizardLaunch] = useState(null);
  const [jobs, setJobs] = useState([]);
  const [auth, setAuth] = useState({ loading: true, required: false, authenticated: false });
  const [health, setHealth] = useState(null);
  const [mountRoots, setMountRoots] = useState([]);
  const [mountLabel, setMountLabel] = useState('');
  const [settings, setSettings] = useState(null);
  const [presets, setPresets] = useState([]);
  const workspaceRef = useRef(null);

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

  // --- health, mounts, settings, and presets ---------------------------------
  const reloadPresets = useCallback(() => {
    return api
      .listPresets()
      .then((result) => {
        setPresets(Array.isArray(result) ? result : []);
      })
      .catch(() => {
        setPresets([]);
      });
  }, []);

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
        const list = Array.isArray(result?.mounts) ? result.mounts : [];
        setMountRoots(list);
        const firstSource = list.find((root) => root.kind === 'source') ?? list[0] ?? null;
        setMountLabel(firstSource ? String(firstSource.label ?? firstSource.name ?? '') : '');
      })
      .catch(() => {
        if (active) {
          setMountRoots([]);
          setMountLabel('');
        }
      });
    api
      .getSettings()
      .then((result) => {
        if (active && result && typeof result === 'object') setSettings(result);
      })
      .catch(() => {
        if (active) setSettings(null);
      });
    reloadPresets();
    return () => {
      active = false;
    };
  }, [authed, reloadPresets]);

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
        case 'job_log': {
          // Live console lines stream in between job updates; mirror the
          // backend's 500-line cap so memory stays bounded.
          if (event.job_id && typeof event.line === 'string') {
            setJobs((prev) =>
              prev.map((job) => {
                if (job.id !== event.job_id) return job;
                const logs = [...(Array.isArray(job.logs) ? job.logs : []), event.line];
                return { ...job, logs: logs.slice(-500) };
              }),
            );
          }
          break;
        }
        default:
          break;
      }
    };
    return api.connectEvents(handleEvent);
  }, [authed]);

  // Job records enriched with the derived source path and whether that path
  // lives inside a mounted source root (gates the Delete source action).
  const enrichedJobs = useMemo(() => {
    const sourceRoots = mountRoots.filter((root) => root.kind === 'source');
    return jobs.map((job) => {
      const sourcePath = String(job?.spec?.video ?? '');
      const inMount =
        sourcePath !== '' &&
        sourceRoots.some((root) => {
          const rootPath = String(root.path ?? '').replace(/\/+$/, '');
          return rootPath !== '' && sourcePath.startsWith(`${rootPath}/`);
        });
      return { ...job, sourcePath, sourceInMount: inMount };
    });
  }, [jobs, mountRoots]);

  const activeCount = enrichedJobs.filter(isActive).length;
  const activeJob = enrichedJobs.find((job) => job.status === 'running') ?? null;
  const showProgress = activeJob !== null;
  const headerPercent = activeJob ? Math.max(0, Math.min(100, activeJob.percent ?? 0)) : null;

  const switchTab = useCallback(
    (next) => {
      if (next === tab) return;
      runViewTransition(() => setTab(next));
    },
    [tab],
  );

  // Header brand tap: dismiss an open wizard and return to the Modules home
  // tab; when already home, scroll the workspace back to the top instead.
  const goHome = useCallback(() => {
    if (wizardLaunch) setWizardLaunch(null);
    if (tab !== 'modules') {
      switchTab('modules');
      return;
    }
    workspaceRef.current?.scrollTo({
      top: 0,
      behavior: prefersReducedMotion() ? 'auto' : 'smooth',
    });
  }, [tab, wizardLaunch, switchTab]);

  const openWizard = useCallback((launch) => {
    setWizardLaunch(launch);
  }, []);

  const launchModule = useCallback(
    (moduleId) => {
      openWizard({ sourcePath: '', initialModule: moduleId, initialPreset: null });
    },
    [openWizard],
  );

  const launchFromFiles = useCallback(
    (payload) => {
      openWizard({
        sourcePath: payload?.sourcePath ?? '',
        sourceIsDir: Boolean(payload?.isDir),
        initialModule: payload?.initialModule ?? '',
        initialPreset: null,
      });
    },
    [openWizard],
  );

  const launchPreset = useCallback(
    (preset) => {
      openWizard({
        sourcePath: '',
        initialModule: preset?.spec?.module ?? '',
        initialPreset: preset ?? null,
      });
    },
    [openWizard],
  );

  const cancelJob = useCallback((job) => {
    if (!job?.id) return;
    api.cancelJob(job.id).catch(() => {});
  }, []);

  const clearHistory = useCallback(async () => {
    await api.clearJobHistory();
    setJobs((prev) => prev.filter((job) => isActive(job)));
  }, []);

  const repeatJob = useCallback(
    (job) => {
      // Repeat re-hydrates the full stored JobSpec (module, paths, track
      // selections, destination and naming), not just the source and module.
      openWizard({
        sourcePath: String(job?.spec?.video ?? ''),
        initialModule: String(job?.spec?.module ?? ''),
        initialPreset: null,
        repeatSpec: job?.spec ?? null,
      });
    },
    [openWizard],
  );

  // Deletes the job's source files and marks the job so the Delete source
  // action disappears. Returns true on success for the caller's confirmation.
  const deleteSource = useCallback(async (job) => {
    const sourcePath = String(job?.sourcePath ?? job?.spec?.video ?? '');
    if (!sourcePath) return false;
    try {
      await api.deleteSource(sourcePath, true);
      setJobs((prev) =>
        prev.map((entry) => (entry.id === job.id ? { ...entry, sourceDeleted: true } : entry)),
      );
      return true;
    } catch {
      return false;
    }
  }, []);

  const handleContextChange = useCallback(
    (context) => {
      if (!context?.mountId) return;
      const root = mountRoots.find((entry) => entry.id === context.mountId);
      setMountLabel(root ? String(root.label ?? root.name ?? '') : '');
    },
    [mountRoots],
  );

  const handleWizardEnqueued = useCallback(() => {
    runViewTransition(() => setTab('queue'));
  }, []);

  const handleLogout = useCallback(() => {
    setAuth({ loading: false, required: true, authenticated: false });
    setJobs([]);
    setSettings(null);
    setPresets([]);
    setWizardLaunch(null);
    setTab('modules');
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
        <button
          type="button"
          className="brand-home-btn"
          onClick={goHome}
          aria-label="SyncForge home"
        >
          <img className="brand-mark" src="./icon.svg" alt="" width={30} height={30} />
          <span className="brand-text">
            <span className="brand-title">SyncForge</span>
            <span className="brand-subtitle">{mountLabel || 'Web workspace'}</span>
          </span>
        </button>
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

      <main className="workspace" ref={workspaceRef}>
        <div key={tab} className="view-stage">
          {tab === 'files' ? (
            <FilesTab mounts={mountRoots} onLaunchWizard={launchFromFiles} onContextChange={handleContextChange} />
          ) : null}
          {tab === 'modules' ? (
            <ModulesTab presets={presets} onLaunchModule={launchModule} onLaunchPreset={launchPreset} />
          ) : null}
          {tab === 'queue' ? (
            <QueueTab
              jobs={enrichedJobs}
              onCancelJob={cancelJob}
              onRepeatJob={repeatJob}
              onDeleteSource={deleteSource}
              onClearHistory={clearHistory}
            />
          ) : null}
          {tab === 'settings' ? (
            <SettingsTab
              health={health}
              settings={settings}
              presets={presets}
              authRequired={auth.required}
              onSettingsSaved={(result) => {
                if (result && typeof result === 'object') setSettings(result);
              }}
              onPresetsChanged={reloadPresets}
              onLogout={handleLogout}
            />
          ) : null}
        </div>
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
        <WorkflowWizard
          launch={wizardLaunch}
          mounts={mountRoots}
          presets={presets}
          settings={settings}
          onClose={() => setWizardLaunch(null)}
          onEnqueued={handleWizardEnqueued}
        />
      ) : null}
    </div>
  );
}