// Full-screen three-step workflow wizard: Step 1 Operation, Step 2 Tracks,
// Step 3 Destination/Review. Step 3 renders `WizardStepDestination` and keeps
// a live `api.namingPreview` effect plus the `api.createJob` enqueue handler.

import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from '../api.js';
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
`;

function baseNameOf(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const idx = trimmed.lastIndexOf('/');
  return idx >= 0 ? trimmed.slice(idx + 1) || trimmed : trimmed;
}

// Builds the camelCase web JobSpec consumed by `POST /api/jobs`. Track specs
// are track-id strings, matching `resolve_track_spec` in the CLI bridge.
function buildJobSpec(state) {
  const isOpusModule = OPUS_MODULES.includes(state.moduleId);
  const opusEnabled = isOpusModule && state.opusSettings.enabled;

  const settings = {};
  if (isOpusModule) {
    settings.opus_mode = opusEnabled ? 'always' : 'off';
    settings.opus_bitrate = Number(state.opusSettings.bitrate) || 128;
    settings.opus_downmix = Boolean(state.opusSettings.downmix);
  }

  const groupSelections = {};
  const groupCount = Math.max(state.analysis?.groups?.length ?? 0, 1);
  for (let idx = 0; idx < groupCount; idx += 1) {
    const key = String(idx);
    const base = state.groupSelections[key] ?? {};
    const singles = { ...(base.singles ?? {}) };
    if (state.defaultAudio) singles.default_audio = state.defaultAudio;
    if (state.defaultSub) singles.default_sub = state.defaultSub;
    if (state.forcedSub) singles.forced_sub = state.forcedSub;
    const selection = { ...base, singles };
    const edits = Object.entries(state.metadataEdits)
      .filter(([, value]) => value && (value.language || value.name))
      .map(([trackId, value]) => ({
        trackId: Number(trackId),
        language: value.language || null,
        name: value.name || null,
      }));
    if (edits.length > 0) selection.metadataEdits = edits;
    groupSelections[key] = selection;
  }

  return {
    module: state.moduleId,
    video: state.sourcePath,
    sub: state.moduleId === 'sync_subs' ? state.secondaryPath : '',
    output: '',
    settings,
    options: {
      groupSelections,
      pairs: (state.pairs ?? []).map((pair) => [pair.target, pair.source]),
      opusMode: opusEnabled ? 'always' : 'off',
    },
    destCategory: state.destCategory || '',
    naming: state.naming ?? DEFAULT_NAMING,
    collisionPolicy: state.collisionPolicy || 'suffix',
  };
}

export function WorkflowWizard({ launch, mounts, presets, settings, onClose, onEnqueued }) {
  const [state, setState] = useState(() => ({
    step: 1,
    sourcePath: launch?.sourcePath ?? '',
    moduleId: launch?.initialModule ?? '',
    presetId: launch?.initialPreset?.name ?? '',
    secondaryPath: '',
    pairs: [],
    subSource: 'mount',
    uploadedSub: null,
    analysis: null,
    activeGroupIdx: 0,
    groupSelections: {},
    defaultAudio: '',
    defaultSub: '',
    forcedSub: '',
    metadataEdits: {},
    opusSettings: {
      enabled: (settings?.opus_mode ?? settings?.opusMode) === 'always',
      bitrate: Number(settings?.opus_bitrate ?? settings?.opusBitrate) || 128,
      downmix: (settings?.opus_downmix ?? settings?.opusDownmix) !== false,
    },
    destCategory: launch?.initialPreset?.spec?.destCategory ?? '',
    naming: launch?.initialPreset?.spec?.naming ?? DEFAULT_NAMING,
    collisionPolicy: launch?.initialPreset?.spec?.collisionPolicy ?? 'suffix',
  }));
  // Latest completed analysis fetch: { path, error }. A fetch is in flight
  // while it does not yet match the effective source, so `analysisLoading`
  // is derived rather than stored (no setState inside the fetch effect).
  const [analysisFetch, setAnalysisFetch] = useState(null);
  const [submitting, setSubmitting] = useState(false);
  const [queueError, setQueueError] = useState(null);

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
    state.step === 2 && Boolean(state.sourcePath) && analysisFetch?.path !== state.sourcePath;
  const analysisError =
    analysisFetch?.path === state.sourcePath ? analysisFetch.error : null;

  // Pre-flight track analysis for Step 2 (re-runs when the source changes).
  useEffect(() => {
    if (state.step !== 2 || !state.sourcePath) return undefined;
    if (state.analysis && state.analysis.path === state.sourcePath) return undefined;
    let active = true;
    api
      .analyze(state.sourcePath)
      .then((result) => {
        if (!active) return;
        setState((prev) => ({ ...prev, analysis: result, activeGroupIdx: 0 }));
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

  // Applies a saved preset: module, language-track selections, Opus settings
  // and destination configuration. Module-specific inputs are reset first so
  // stale selections from the previous module never leak into the job.
  const applyPreset = useCallback(
    (preset) => {
      if (!preset || typeof preset !== 'object') return;
      const spec = preset.spec ?? {};
      const options = spec.options ?? {};
      const selections = options.groupSelections ?? {};
      const base = selections['0'] ?? Object.values(selections)[0] ?? {};
      const baseSingles = base.singles ?? {};
      const presetSettings = spec.settings ?? {};
      const opusMode = presetSettings.opus_mode ?? presetSettings.opusMode ?? options.opusMode;

      setState((prev) => ({
        ...prev,
        moduleId: spec.module ?? prev.moduleId,
        presetId: preset.name ?? '',
        secondaryPath: '',
        pairs: [],
        subSource: 'mount',
        uploadedSub: null,
        analysis: null,
        activeGroupIdx: 0,
        groupSelections: { ...selections },
        defaultAudio: baseSingles.default_audio ?? baseSingles.defaultAudio ?? '',
        defaultSub: baseSingles.default_sub ?? baseSingles.defaultSub ?? '',
        forcedSub: baseSingles.forced_sub ?? baseSingles.forcedSub ?? '',
        metadataEdits: {},
        opusSettings: {
          enabled: opusMode === 'always',
          bitrate:
            Number(presetSettings.opus_bitrate ?? presetSettings.opusBitrate) ||
            prev.opusSettings.bitrate,
          downmix: (presetSettings.opus_downmix ?? presetSettings.opusDownmix) !== false,
        },
        destCategory: spec.destCategory ?? prev.destCategory,
        naming: spec.naming ? { ...DEFAULT_NAMING, ...spec.naming } : prev.naming,
        collisionPolicy: spec.collisionPolicy ?? prev.collisionPolicy,
      }));
    },
    [setState],
  );

  // Builds the fully constructed JobSpec and submits it via `api.createJob`.
  const handleEnqueue = useCallback(async () => {
    if (submitting) return;
    setSubmitting(true);
    setQueueError(null);
    try {
      const job = await api.createJob(buildJobSpec(state));
      if (onEnqueued) onEnqueued(job);
      if (onClose) onClose();
    } catch (err) {
      setQueueError(err?.message ?? 'Could not queue the job.');
      setSubmitting(false);
    }
  }, [state, submitting, onEnqueued, onClose]);

  const step3Label = isInPlace ? 'Review' : STEP_LABELS[2];
  const stepLabels = [STEP_LABELS[0], STEP_LABELS[1], step3Label];

  return (
    <div className="wizard" role="region" aria-label="Workflow wizard">
      <style>{STYLES}</style>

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
            disabled={!step1Ready || submitting}
            onClick={handleEnqueue}
          >
            {submitting ? 'Queueing…' : 'Queue job'}
          </button>
        )}
      </footer>
    </div>
  );
}

export default WorkflowWizard;