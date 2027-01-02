// Full-screen three-step workflow wizard: Step 1 Operation, Step 2 Tracks,
// Step 3 Destination/Review. Step 3 renders `WizardStepDestination` and keeps
// a live `api.namingPreview` effect plus the `api.createJob` enqueue handler.

import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api.js';
import { useModalDialog } from '../dialogHelpers.js';
import { Icon } from '../icons.jsx';
import { getModule, IN_PLACE_MODULES, OPUS_MODULES, TWO_INPUT_MODULES } from '../modules.js';
import { WizardStepDestination } from './WizardStepDestination.jsx';
import { WizardStepOperation } from './WizardStepOperation.jsx';
import { WizardStepTracks } from './WizardStepTracks.jsx';

const STEP_LABELS = ['Operation', 'Tracks', 'Destination'];

const DEFAULT_NAMING = {
  enabled: true,
  mediaKind: 'movie',
  title: '',
  year: '',
  season: 1,
  keepQualityTags: false,
  saveDirectly: false,
};

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `wz-` to avoid collisions with the global sheet.
const STYLES = `
.wizard .wizard-head {
  flex-wrap: wrap;
  row-gap: 8px;
}

.wz-head-main {
  flex: 1;
  min-width: 0;
  display: grid;
  gap: 2px;
}

.wz-head-main h2 {
  flex: none;
  min-width: 0;
  font-size: 0.98rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wz-source {
  font-size: 0.72rem;
}

.wz-steps {
  width: 100%;
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.wz-step {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-family: var(--font-mono);
  font-size: 0.64rem;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.wz-step .wizard-step-dot {
  width: 18px;
  height: 3px;
}

.wz-step.current {
  color: var(--indigo-light);
}

.wz-step.done {
  color: var(--emerald);
}

.wz-destination {
  display: grid;
  gap: 12px;
}

.wz-queue-error {
  color: var(--rose);
  font-size: 0.8rem;
}

.wz-confirm-dialog {
  width: min(94vw, 580px);
}

.wz-confirm-body {
  display: grid;
  gap: 12px;
  min-width: 0;
}

.wz-confirm-intro {
  font-size: 0.84rem;
  color: var(--text-secondary);
}

.wz-confirm-grid {
  display: grid;
  gap: 8px;
  min-width: 0;
  padding: 12px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.wz-confirm-row {
  display: grid;
  gap: 3px;
  min-width: 0;
}

.wz-confirm-label {
  font-family: var(--font-mono);
  font-size: 0.66rem;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.wz-confirm-value {
  font-size: 0.84rem;
  font-weight: 600;
  color: var(--text-primary);
  overflow-wrap: anywhere;
}

.wz-confirm-folders {
  display: grid;
  gap: 6px;
}

.wz-confirm-folder-item {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 6px 8px;
  background: rgba(245, 158, 11, 0.07);
  border: 1px solid rgba(245, 158, 11, 0.35);
  border-radius: var(--radius-sm);
}

.wz-confirm-folder-item .path {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
}

.wz-confirm-files {
  display: grid;
  gap: 4px;
  max-height: 220px;
  overflow-y: auto;
  scrollbar-gutter: stable;
  padding-right: 2px;
}

.wz-confirm-file {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 6px;
  padding: 6px 8px;
  background: var(--bg-console);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: 0.72rem;
  overflow-wrap: anywhere;
}

.wz-confirm-file-orig {
  color: var(--text-muted);
}

.wz-confirm-file-out {
  color: var(--text-primary);
}

.wz-confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 4px;
}

@media (min-width: 900px) {
  .wizard .wizard-head {
    flex-wrap: nowrap;
  }

  .wz-steps {
    width: auto;
    flex-wrap: nowrap;
    flex-shrink: 0;
  }
}
`;

function baseNameOf(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const idx = trimmed.lastIndexOf('/');
  return idx >= 0 ? trimmed.slice(idx + 1) || trimmed : trimmed;
}

function mountList(mounts) {
  if (Array.isArray(mounts?.mounts)) return mounts.mounts;
  return Array.isArray(mounts) ? mounts : [];
}

/// Resolves a possibly-relative destination category (`Movies`) against the
/// destination mount root so presets and repeats land inside the sandbox.
function resolveDestCategory(raw, mounts) {
  const value = String(raw ?? '').trim();
  if (!value) return '';
  if (value.startsWith('/')) return value;
  const destRoot = mountList(mounts).find(
    (root) => root && (root.kind === 'dest' || root.id === 'dest'),
  )?.path;
  return destRoot ? `${String(destRoot).replace(/\/+$/, '')}/${value}` : value;
}

/// Hydrates wizard state from a saved preset spec (module, per-group track
/// selections, Opus settings, destination and naming).
function hydrateFromPreset(prev, preset, mounts) {
  const spec = preset?.spec ?? {};
  const options = spec.options ?? {};
  const selections = options.groupSelections ?? {};
  const presetSettings = spec.settings ?? {};
  const opusMode = presetSettings.opus_mode ?? presetSettings.opusMode ?? options.opusMode;
  return {
    ...prev,
    moduleId: spec.module ?? prev.moduleId,
    presetId: preset?.name ?? '',
    secondaryPath: '',
    pairs: [],
    subSource: 'mount',
    uploadedSub: null,
    analysis: null,
    secondaryAnalysis: null,
    activeGroupIdx: 0,
    groupSelections: { ...selections },
    namingTouched: Boolean(spec.naming),
    opusSettings: {
      enabled: opusMode === 'always',
      bitrate:
        Number(presetSettings.opus_bitrate ?? presetSettings.opusBitrate) ||
        prev.opusSettings.bitrate,
      downmix: (presetSettings.opus_downmix ?? presetSettings.opusDownmix) !== false,
    },
    destCategory: resolveDestCategory(spec.destCategory, mounts),
    naming: spec.naming ? { ...DEFAULT_NAMING, ...spec.naming } : prev.naming,
    collisionPolicy: spec.collisionPolicy ?? prev.collisionPolicy,
  };
}

/// Hydrates wizard state from a previously executed full JobSpec (Repeat).
function hydrateFromSpec(prev, spec, mounts) {
  const options = spec?.options ?? {};
  const settings = spec?.settings ?? {};
  const pairs = Array.isArray(options.pairs)
    ? options.pairs.map((pair) => ({
        target: Array.isArray(pair) ? (pair[0] ?? '') : (pair?.target ?? ''),
        source: Array.isArray(pair) ? (pair[1] ?? '') : (pair?.source ?? ''),
      }))
    : [];
  return {
    ...prev,
    moduleId: spec?.module ?? prev.moduleId,
    sourcePath: spec?.video || prev.sourcePath,
    secondaryPath: spec?.sub ?? '',
    pairs,
    subSource: 'mount',
    uploadedSub: null,
    analysis: null,
    secondaryAnalysis: null,
    activeGroupIdx: 0,
    groupSelections: { ...(options.groupSelections ?? {}) },
    namingTouched: true,
    opusSettings: {
      enabled: (settings.opus_mode ?? settings.opusMode ?? options.opusMode) === 'always',
      bitrate:
        Number(settings.opus_bitrate ?? settings.opusBitrate) || prev.opusSettings.bitrate,
      downmix: (settings.opus_downmix ?? settings.opusDownmix) !== false,
    },
    destCategory: resolveDestCategory(spec?.destCategory, mounts),
    naming: spec?.naming ? { ...DEFAULT_NAMING, ...spec.naming } : prev.naming,
    collisionPolicy: spec?.collisionPolicy ?? prev.collisionPolicy,
  };
}

// Builds the camelCase web JobSpec consumed by `POST /api/jobs`. Track specs
// are track-id strings, matching `resolve_track_spec` in the CLI bridge.
function buildJobSpec(state, settings) {
  const isOpusModule = OPUS_MODULES.includes(state.moduleId);
  const opusEnabled = isOpusModule && state.opusSettings.enabled;
  const needsSecondary =
    TWO_INPUT_MODULES.includes(state.moduleId) || state.moduleId === 'sync_subs';

  // Forwarded shared defaults; the backend merges `<config_dir>/config.json`
  // underneath the job settings, so these keep headless jobs consistent with
  // the persisted configuration even before the merge lands.
  const settingsOut = {
    auto_audio: Boolean(settings?.auto_audio ?? settings?.autoAudio ?? true),
    auto_subs: Boolean(settings?.auto_subs ?? settings?.autoSubs ?? true),
    enable_max_offset: Boolean(
      settings?.enable_max_offset ?? settings?.enableMaxOffset ?? false,
    ),
    max_offset: Number(settings?.max_offset ?? settings?.maxOffset ?? 1) || 1,
  };
  if (isOpusModule) {
    settingsOut.opus_mode = opusEnabled ? 'always' : 'off';
    settingsOut.opus_bitrate = Number(state.opusSettings.bitrate) || 128;
    settingsOut.opus_downmix = Boolean(state.opusSettings.downmix);
  }

  const groupSelections = {};
  const groupCount = Math.max(state.analysis?.groups?.length ?? 0, 1);
  for (let idx = 0; idx < groupCount; idx += 1) {
    groupSelections[String(idx)] = state.groupSelections[String(idx)] ?? {};
  }

  // Server-managed subtitle uploads (phone upload / OpenSubtitles download)
  // are cleaned up once the job reaches a terminal state; only reference
  // them when they actually came from one of those managed channels.
  const managedOrigin =
    state.uploadedSub?.origin === 'upload' || state.uploadedSub?.origin === 'opensubtitles';
  const uploads = managedOrigin && state.uploadedSub?.path ? [state.uploadedSub.path] : [];

  return {
    module: state.moduleId,
    video: state.sourcePath,
    sub: needsSecondary ? state.secondaryPath : '',
    output: '',
    settings: settingsOut,
    options: {
      groupSelections,
      pairs: (state.pairs ?? []).map((pair) => [pair.target, pair.source]),
      opusMode: opusEnabled ? 'always' : 'off',
    },
    uploads,
    destCategory: state.destCategory || '',
    naming: state.naming ?? DEFAULT_NAMING,
    collisionPolicy: state.collisionPolicy || 'suffix',
  };
}

export function WorkflowWizard({ launch, mounts, presets, settings, onClose, onEnqueued }) {
  const [state, setState] = useState(() => {
    const base = {
      step: 1,
      sourcePath: launch?.sourcePath ?? '',
      moduleId: launch?.initialModule ?? '',
      presetId: launch?.initialPreset?.name ?? '',
      secondaryPath: '',
      sourceIsDir: Boolean(launch?.sourceIsDir),
      pairs: [],
      subSource: 'mount',
      uploadedSub: null,
      analysis: null,
      secondaryAnalysis: null,
      activeGroupIdx: 0,
      groupSelections: {},
      namingTouched: false,
      opusSettings: {
        enabled: (settings?.opus_mode ?? settings?.opusMode) === 'always',
        bitrate: Number(settings?.opus_bitrate ?? settings?.opusBitrate) || 128,
        downmix: (settings?.opus_downmix ?? settings?.opusDownmix) !== false,
      },
      destCategory: '',
      plannedCategories: [],
      naming: DEFAULT_NAMING,
      collisionPolicy: 'suffix',
    };
    // Repeat re-hydrates the full stored JobSpec; a preset launch hydrates
    // module, per-group selections, Opus settings and destination up front.
    if (launch?.repeatSpec) return hydrateFromSpec(base, launch.repeatSpec, mounts);
    if (launch?.initialPreset) return hydrateFromPreset(base, launch.initialPreset, mounts);
    return base;
  });
  // Latest completed analysis fetch: { path, error }. A fetch is in flight
  // while it does not yet match the effective source, so `analysisLoading`
  // is derived rather than stored (no setState inside the fetch effect).
  const [analysisFetch, setAnalysisFetch] = useState(null);
  const [submitting, setSubmitting] = useState(false);
  const [queueError, setQueueError] = useState(null);
  const confirmDialog = useModalDialog();

  const mod = getModule(state.moduleId);
  const isTwoInput = TWO_INPUT_MODULES.includes(state.moduleId);
  const isInPlace = IN_PLACE_MODULES.includes(state.moduleId);
  const needsSecondary = isTwoInput || state.moduleId === 'sync_subs';
  const step1Ready = Boolean(
    state.moduleId && state.sourcePath && (!needsSecondary || state.secondaryPath),
  );
  const canContinue =
    state.step === 1 ? step1Ready : state.step === 2 ? Boolean(state.sourcePath) : true;

  const analysisLoading =
    state.step >= 2 && Boolean(state.sourcePath) && analysisFetch?.path !== state.sourcePath;
  const analysisError =
    analysisFetch?.path === state.sourcePath ? analysisFetch.error : null;

  // Pre-flight track analysis for Step 2 (and the jump-to-review shortcut,
  // which lands on Step 3 directly). Re-runs when the source changes.
  useEffect(() => {
    if (state.step < 2 || !state.sourcePath) return undefined;
    if (state.analysis && state.analysis.path === state.sourcePath) return undefined;
    let active = true;
    api
      .analyze(state.sourcePath)
      .then((result) => {
        if (!active) return;
        setState((prev) => {
          const detected = result?.detected ?? null;
          // Seed the naming form from the detection hints unless the user or
          // a preset already configured naming fields.
          if (prev.namingTouched || !detected) {
            return { ...prev, analysis: result, activeGroupIdx: 0 };
          }
          return {
            ...prev,
            analysis: result,
            activeGroupIdx: 0,
            naming: {
              ...prev.naming,
              mediaKind: detected.mediaKind || prev.naming.mediaKind,
              title: detected.title || prev.naming.title,
              year: detected.year || prev.naming.year,
              season: detected.season || prev.naming.season,
            },
          };
        });
        setAnalysisFetch({ path: state.sourcePath, error: null });
      })
      .catch((err) => {
        if (!active) return;
        setState((prev) => ({ ...prev, analysis: null }));
        setAnalysisFetch({
          path: state.sourcePath,
          error: err?.message ?? 'Could not analyze this source.',
        });
      });
    return () => {
      active = false;
    };
  }, [state.step, state.sourcePath, state.analysis, setState]);

  // Two-input modules (injection, custom_merge, sync_subs_mkv) also analyze
  // the secondary input so Step 2 can offer its track selections: the
  // injection reference track and the sync_subs_mkv source tracks live there.
  const needsSecondaryAnalysis =
    TWO_INPUT_MODULES.includes(state.moduleId) && Boolean(state.secondaryPath);
  useEffect(() => {
    if (state.step < 2 || !needsSecondaryAnalysis) return undefined;
    if (
      state.secondaryAnalysis &&
      state.secondaryAnalysis.path === state.secondaryPath
    ) {
      return undefined;
    }
    let active = true;
    api
      .analyze(state.secondaryPath)
      .then((result) => {
        if (!active) return;
        setState((prev) => ({ ...prev, secondaryAnalysis: result }));
      })
      .catch(() => {
        if (!active) return;
        setState((prev) => ({ ...prev, secondaryAnalysis: null }));
      });
    return () => {
      active = false;
    };
  }, [state.step, state.moduleId, state.secondaryPath, state.secondaryAnalysis, needsSecondaryAnalysis]);

  const retryAnalysis = useCallback(() => {
    setAnalysisFetch(null);
    setState((prev) => ({ ...prev, analysis: null }));
  }, [setState]);

  const goBack = useCallback(() => {
    setState((prev) => ({ ...prev, step: Math.max(1, prev.step - 1) }));
  }, [setState]);

  const goNext = useCallback(() => {
    setState((prev) => ({ ...prev, step: Math.min(3, prev.step + 1) }));
  }, [setState]);

  const jumpToReview = useCallback(() => {
    setState((prev) => ({ ...prev, step: 3 }));
  }, [setState]);

  // --- live naming preview for Step 3 (output modules only) ------------------
  // Latest completed preview fetch: { key, data, error }. A fetch is in
  // flight while the stored key does not match the effective preview key, so
  // `previewLoading` is derived rather than stored.
  const [previewFetch, setPreviewFetch] = useState(null);

  const previewFiles = useMemo(() => {
    if (isInPlace) return [];
    const files = (state.analysis?.groups ?? []).flatMap((group) => group.files ?? []);
    if (files.length > 0) return files;
    return state.sourcePath ? [state.sourcePath] : [];
  }, [isInPlace, state.analysis, state.sourcePath]);

  const previewKey = useMemo(() => {
    if (state.step !== 3 || isInPlace || !state.destCategory || previewFiles.length === 0) {
      return null;
    }
    return JSON.stringify({
      destCategory: state.destCategory,
      files: previewFiles,
      naming: { ...DEFAULT_NAMING, ...state.naming },
      collisionPolicy: state.collisionPolicy,
    });
  }, [state.step, isInPlace, state.destCategory, previewFiles, state.naming, state.collisionPolicy]);

  const previewLoading = previewKey !== null && previewFetch?.key !== previewKey;
  const previewError = previewFetch?.key === previewKey ? (previewFetch.error ?? null) : null;
  const preview = previewFetch?.key === previewKey ? (previewFetch.data ?? null) : null;

  useEffect(() => {
    if (!previewKey || previewFetch?.key === previewKey) return undefined;
    let active = true;
    // Debounced so typing in the naming inputs does not spam the backend.
    const timer = setTimeout(() => {
      api
        .namingPreview({
          destCategory: state.destCategory,
          files: previewFiles,
          naming: { ...DEFAULT_NAMING, ...state.naming },
          collisionPolicy: state.collisionPolicy,
        })
        .then((result) => {
          if (!active) return;
          setPreviewFetch({ key: previewKey, data: result, error: null });
        })
        .catch((err) => {
          if (!active) return;
          setPreviewFetch({
            key: previewKey,
            data: null,
            error: err?.message ?? 'Could not compute the naming preview.',
          });
        });
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [previewKey, previewFetch, state.destCategory, previewFiles, state.naming, state.collisionPolicy]);

  // Applies a saved preset: module, per-group track selections, Opus settings
  // and destination configuration. Module-specific inputs are reset first so
  // stale selections from the previous module never leak into the job.
  const applyPreset = useCallback(
    (preset) => {
      if (!preset || typeof preset !== 'object') return;
      setState((prev) => hydrateFromPreset(prev, preset, mounts));
    },
    [setState, mounts],
  );

  // Builds the fully constructed JobSpec and submits it via `api.createJob`.
  // Only called after the user explicitly confirms in the final modal.
  const handleConfirmEnqueue = useCallback(async () => {
    if (submitting) return;
    setSubmitting(true);
    setQueueError(null);
    try {
      const job = await api.createJob(buildJobSpec(state, settings));
      confirmDialog.hide();
      if (onEnqueued) onEnqueued(job);
      if (onClose) onClose();
    } catch (err) {
      confirmDialog.hide();
      setQueueError(err?.message ?? 'Could not queue the job.');
      setSubmitting(false);
    }
  }, [state, settings, submitting, confirmDialog, onEnqueued, onClose]);

  const handleRequestEnqueue = useCallback(() => {
    if (submitting) return;
    setQueueError(null);
    confirmDialog.show();
  }, [submitting, confirmDialog]);

  // Collect directories that do not exist yet and will only be created when
  // the queued job runs (never eagerly during wizard setup).
  const foldersToCreate = useMemo(() => {
    if (isInPlace || !state.destCategory) return [];
    const list = [];
    const plannedMatch = (state.plannedCategories ?? []).find(
      (entry) => entry.path === state.destCategory,
    );
    if (plannedMatch) {
      list.push(plannedMatch.path);
    }
    if (preview?.folderPath && !preview.folderExists && !list.includes(preview.folderPath)) {
      list.push(preview.folderPath);
    }
    return list;
  }, [isInPlace, state.destCategory, state.plannedCategories, preview]);

  const previewFileList = useMemo(() => {
    if (isInPlace) return [];
    if (Array.isArray(preview?.files) && preview.files.length > 0) return preview.files;
    return previewFiles.map((file) => ({
      origPath: file,
      origName: baseNameOf(file),
      outName: baseNameOf(file),
      collision: false,
    }));
  }, [isInPlace, preview, previewFiles]);

  // Output modules require a destination category before the job can be
  // queued; in-place modules modify the source files directly.
  const canQueue = step1Ready && (isInPlace || Boolean(state.destCategory)) && !submitting;

  const step3Label = isInPlace ? 'Review' : STEP_LABELS[2];
  const stepLabels = [STEP_LABELS[0], STEP_LABELS[1], step3Label];
  const affectedCount = state.analysis?.totalFiles ?? previewFiles.length;

  return (
    <div className="wizard" role="region" aria-label="Workflow wizard">
      <style>{STYLES}</style>

      <div className="wizard-panel">
        <header className="wizard-head">
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close wizard">
            <Icon name="close" size={20} />
          </button>
          {state.step > 1 ? (
            <button type="button" className="btn btn-ghost" onClick={goBack}>
              Back
            </button>
          ) : null}
          <div className="wz-head-main">
            <h2>{mod ? mod.title : 'Workflow'}</h2>
            <span className="path wz-source">
              {state.sourcePath ? baseNameOf(state.sourcePath) : 'No source selected'}
            </span>
          </div>
          <ol className="wizard-steps wz-steps" aria-label="Wizard progress">
            {stepLabels.map((label, index) => {
              const number = index + 1;
              const status =
                number < state.step ? ' done' : number === state.step ? ' current' : '';
              return (
                <li
                  key={label}
                  className={`wz-step${status}`}
                  aria-current={number === state.step ? 'step' : undefined}
                >
                  <span className={`wizard-step-dot${status}`} aria-hidden="true" />
                  {number}. {label}
                </li>
              );
            })}
          </ol>
        </header>

        <div className="wizard-body">
          {state.step === 1 ? (
            <WizardStepOperation
              state={state}
              setState={setState}
              mounts={mounts}
              presets={presets}
              onApplyPreset={applyPreset}
              onJumpToReview={jumpToReview}
            />
          ) : null}
          {state.step === 2 ? (
            <WizardStepTracks
              state={state}
              setState={setState}
              analysis={state.analysis}
              secondaryAnalysis={state.secondaryAnalysis}
              loading={analysisLoading}
              error={analysisError}
              onRetry={retryAnalysis}
            />
          ) : null}
          {state.step === 3 ? (
            <section className="wz-destination" aria-label={isInPlace ? 'Review' : 'Destination'}>
              <WizardStepDestination
                state={state}
                setState={setState}
                mounts={mounts}
                analysis={state.analysis}
                preview={preview}
                previewLoading={previewLoading}
                previewError={previewError}
              />
              {queueError ? (
                <p className="wz-queue-error" role="alert">
                  {queueError}
                </p>
              ) : null}
            </section>
          ) : null}
        </div>

        <footer className="wizard-foot">
          <button type="button" className="btn" disabled={state.step === 1} onClick={goBack}>
            Back
          </button>
          {state.step < 3 ? (
            <button
              type="button"
              className="btn btn-primary"
              disabled={!canContinue}
              onClick={goNext}
            >
              Continue
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-primary"
              disabled={!canQueue}
              onClick={handleRequestEnqueue}
              title={
                !isInPlace && !state.destCategory
                  ? 'Select a destination category first'
                  : undefined
              }
            >
              {submitting ? 'Queueing…' : 'Queue job'}
            </button>
          )}
        </footer>
      </div>

      <dialog
        ref={confirmDialog.dialogRef}
        className="wz-confirm-dialog"
        closedBy="any"
        aria-labelledby="wz-confirm-title"
      >
        <div className="dialog-head">
          <h2 id="wz-confirm-title">Confirm & queue job</h2>
          <button
            type="button"
            className="icon-btn"
            onClick={confirmDialog.hide}
            aria-label="Close confirmation"
            disabled={submitting}
          >
            <Icon name="close" size={18} />
          </button>
        </div>

        <div className="wz-confirm-body">
          <p className="wz-confirm-intro">
            {isInPlace
              ? 'No folders will be created. Review the in-place changes below before queueing.'
              : 'No folders or files have been modified yet. Confirm the plan below before queueing.'}
          </p>

          <div className="wz-confirm-grid">
            <div className="wz-confirm-row">
              <span className="wz-confirm-label">Module</span>
              <span className="wz-confirm-value">{mod ? mod.title : state.moduleId}</span>
            </div>
            <div className="wz-confirm-row">
              <span className="wz-confirm-label">Source</span>
              <span className="path">{state.sourcePath}</span>
            </div>
            {!isInPlace ? (
              <div className="wz-confirm-row">
                <span className="wz-confirm-label">Output folder</span>
                <span className="path">{preview?.folderPath || state.destCategory}</span>
              </div>
            ) : (
              <div className="wz-confirm-row">
                <span className="wz-confirm-label">Mode</span>
                <span className="wz-confirm-value">
                  In-place edit ({affectedCount} file{affectedCount === 1 ? '' : 's'})
                </span>
              </div>
            )}
          </div>

          {foldersToCreate.length > 0 ? (
            <div className="wz-confirm-row">
              <span className="wz-confirm-label">
                Folders that will be created ({foldersToCreate.length})
              </span>
              <div className="wz-confirm-folders">
                {foldersToCreate.map((folder) => (
                  <div key={folder} className="wz-confirm-folder-item">
                    <span className="path">{folder}</span>
                    <span className="chip chip-queued">will be created</span>
                  </div>
                ))}
              </div>
            </div>
          ) : null}

          {!isInPlace && previewFileList.length > 0 ? (
            <div className="wz-confirm-row">
              <span className="wz-confirm-label">
                Output files ({previewFileList.length})
              </span>
              <div className="wz-confirm-files">
                {previewFileList.map((file) => (
                  <div key={file.origPath} className="wz-confirm-file">
                    <span className="wz-confirm-file-orig">{file.origName}</span>
                    <span aria-hidden="true">-&gt;</span>
                    <span className="wz-confirm-file-out">{file.outName}</span>
                    {file.collision ? (
                      <span className="chip chip-queued">{state.collisionPolicy}</span>
                    ) : null}
                  </div>
                ))}
              </div>
            </div>
          ) : null}

          <div className="wz-confirm-actions">
            <button
              type="button"
              className="btn"
              onClick={confirmDialog.hide}
              disabled={submitting}
              autoFocus
            >
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={handleConfirmEnqueue}
              disabled={submitting}
            >
              {submitting ? 'Queueing…' : 'Confirm & queue'}
            </button>
          </div>
        </div>
      </dialog>
    </div>
  );
}

export default WorkflowWizard;