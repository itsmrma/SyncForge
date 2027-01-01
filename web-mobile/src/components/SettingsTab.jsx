// Settings tab: shared config.json editing (sync automation, Opus audio,
// OpenSubtitles credentials), the Quick Presets manager, and the bundled
// tool status panel from `api.health()`.

import { useCallback, useMemo, useState } from 'react';
import { api } from '../api.js';
import { Icon } from '../icons.jsx';
import modules, { getModule } from '../modules.js';
import {
  DEFAULT_TEXT_SCALE,
  TEXT_SCALE_OPTIONS,
  applyTextScale,
  loadTextScale,
  saveTextScale,
} from '../textScale.js';

const TOOL_NAMES = ['mkvmerge', 'mkvextract', 'mkvpropedit', 'ffmpeg', 'ffsubsync'];

const DEFAULT_FORM = {
  auto_audio: true,
  auto_subs: true,
  enable_max_offset: false,
  max_offset: 1,
  opus_mode: 'off',
  opus_bitrate: 128,
  opus_downmix: true,
};

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `st-` to avoid collisions with the global sheet.
const STYLES = `
.st-card {
  display: grid;
  gap: 12px;
  min-width: 0;
  padding: 14px;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.st-toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
  padding: 8px 0;
}

.st-text-scale-row {
  display: grid;
  gap: 10px;
  min-width: 0;
}

.st-text-scale-row strong {
  display: block;
  font-size: 0.85rem;
  font-weight: 600;
  color: var(--text-primary);
}

.st-text-scale-row span {
  display: block;
  font-size: 0.75rem;
  color: var(--text-muted);
}

.st-segmented {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 6px;
  min-width: 0;
}

.st-segmented-btn {
  min-width: 0;
  min-height: 40px;
  padding: 8px 4px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-recessed);
  color: var(--text-secondary);
  font-size: 0.82rem;
  font-weight: 600;
  cursor: pointer;
  transition:
    border-color 140ms ease,
    background-color 140ms ease,
    color 140ms ease,
    transform 120ms ease;
}

@media (prefers-reduced-motion: no-preference) {
  .st-segmented-btn:active {
    transform: scale(0.96);
  }
}

.st-segmented-btn[aria-pressed='true'] {
  background: rgba(99, 102, 241, 0.18);
  border-color: var(--hairline-focus);
  color: var(--indigo-light);
}

.st-segmented-btn:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
}

.st-toggle-row + .st-toggle-row {
  border-top: 1px solid var(--hairline);
}

.st-toggle-label {
  display: grid;
  flex: 1;
  gap: 2px;
  min-width: 0;
}

.st-toggle-label strong {
  font-size: 0.85rem;
  font-weight: 600;
}

.st-toggle-label span {
  font-size: 0.75rem;
  color: var(--text-muted);
}

.st-toggle {
  appearance: none;
  -webkit-appearance: none;
  position: relative;
  flex-shrink: 0;
  width: 46px;
  height: 26px;
  border: 1px solid var(--hairline-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-recessed);
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease;
}

.st-toggle::after {
  content: '';
  position: absolute;
  top: 3px;
  left: 3px;
  width: 18px;
  height: 18px;
  border-radius: var(--radius-sm);
  background: var(--text-muted);
  transition: transform 140ms ease, background-color 140ms ease;
}

.st-toggle:checked {
  background: rgba(99, 102, 241, 0.2);
  border-color: var(--hairline-focus);
}

.st-toggle:checked::after {
  transform: translateX(20px);
  background: var(--indigo-light);
}

.st-toggle:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
}

.st-toggle:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.st-grid {
  display: grid;
  gap: 10px;
  min-width: 0;
}

@media (pointer: fine) {
  .st-grid {
    grid-template-columns: 1fr 1fr;
  }
}

.st-status {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 0.78rem;
}

.st-status-ok {
  color: var(--emerald);
}

.st-status-bad {
  color: var(--rose);
}

.st-secret-status {
  font-family: var(--font-mono);
  font-size: 0.72rem;
  color: var(--text-secondary);
  overflow-wrap: anywhere;
}

.st-preset-list {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.st-preset-row {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  padding: 10px 12px;
  background: var(--bg-recessed);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
}

.st-preset-text {
  display: grid;
  gap: 2px;
  flex: 1;
  min-width: 0;
}

.st-preset-text strong {
  font-size: 0.85rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.st-preset-text span {
  font-family: var(--font-mono);
  font-size: 0.68rem;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.st-preset-delete {
  flex-shrink: 0;
}

.st-form-toggle {
  display: flex;
  justify-content: flex-start;
}

.st-save-row {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.st-save-msg {
  font-size: 0.78rem;
}

.st-tool-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-width: 0;
  padding: 7px 0;
}

.st-tool-row + .st-tool-row {
  border-top: 1px solid var(--hairline);
}

.st-tool-name {
  font-family: var(--font-mono);
  font-size: 0.78rem;
  overflow-wrap: anywhere;
}

.st-tool-path {
  font-family: var(--font-mono);
  font-size: 0.66rem;
  color: var(--text-muted);
  overflow-wrap: anywhere;
  text-align: right;
  min-width: 0;
}

@media (pointer: coarse) {
  .st-toggle {
    width: 72px;
    height: 44px;
  }

  .st-toggle::after {
    top: 12px;
    left: 12px;
    width: 20px;
    height: 20px;
  }

  .st-toggle:checked::after {
    transform: translateX(28px);
  }
}
`;

function formFromSettings(settings) {
  const src = settings && typeof settings === 'object' ? settings : {};
  return {
    ...DEFAULT_FORM,
    auto_audio: Boolean(src.auto_audio ?? src.autoAudio ?? true),
    auto_subs: Boolean(src.auto_subs ?? src.autoSubs ?? true),
    enable_max_offset: Boolean(src.enable_max_offset ?? src.enableMaxOffset ?? false),
    max_offset: Number(src.max_offset ?? src.maxOffset ?? 1) || 1,
    opus_mode: src.opus_mode === 'always' || src.opusMode === 'always' ? 'always' : 'off',
    opus_bitrate: Number(src.opus_bitrate ?? src.opusBitrate ?? 128) || 128,
    opus_downmix: Boolean(src.opus_downmix ?? src.opusDownmix ?? true),
  };
}

// The backend masks stored secrets as `abcd...wxyz` (or `****` for secrets
// shorter than 8 chars); masked previews must never be echoed back as new
// values.
function isMaskedSecret(value) {
  const text = String(value ?? '');
  return text === '****' || text.includes('...');
}

function ToggleRow({ label, hint, checked, disabled, onChange }) {
  return (
    <div className="st-toggle-row">
      <span className="st-toggle-label">
        <strong>{label}</strong>
        {hint ? <span>{hint}</span> : null}
      </span>
      <input
        type="checkbox"
        className="st-toggle"
        role="switch"
        checked={checked}
        disabled={disabled}
        aria-label={label}
        onChange={(event) => onChange(event.target.checked)}
      />
    </div>
  );
}

function PresetManager({ presets, onPresetsChanged }) {
  const [formOpen, setFormOpen] = useState(false);
  const [name, setName] = useState('');
  const [moduleId, setModuleId] = useState(modules[0]?.id ?? '');
  const [audioLangs, setAudioLangs] = useState('');
  const [subLangs, setSubLangs] = useState('');
  const [opusEnabled, setOpusEnabled] = useState(false);
  const [destCategory, setDestCategory] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState(null);
  const [deletingName, setDeletingName] = useState(null);

  const list = Array.isArray(presets) ? presets : [];

  const parseTags = (text) =>
    String(text ?? '')
      .split(',')
      .map((tag) => tag.trim())
      .filter(Boolean);

  const resetForm = useCallback(() => {
    setName('');
    setModuleId(modules[0]?.id ?? '');
    setAudioLangs('');
    setSubLangs('');
    setOpusEnabled(false);
    setDestCategory('');
    setError(null);
  }, []);

  const handleSave = useCallback(
    async (event) => {
      event.preventDefault();
      const trimmedName = name.trim();
      if (!trimmedName || saving) return;
      setSaving(true);
      setError(null);
      const audioTags = parseTags(audioLangs);
      const subTags = parseTags(subLangs);
      try {
        await api.savePreset({
          name: trimmedName,
          spec: {
            module: moduleId,
            video: '',
            sub: '',
            output: '',
            settings: opusEnabled
              ? { opus_mode: 'always', opus_bitrate: 128, opus_downmix: true }
              : {},
            options: {
              groupSelections: {
                0: {
                  // Full audio/subs specs alongside the default-flag singles,
                  // so the wizard can restore the whole selection.
                  audio: audioTags,
                  subs: subTags,
                  singles: {
                    default_audio: audioTags[0] ?? '',
                    default_sub: subTags[0] ?? '',
                  },
                },
              },
              opusMode: opusEnabled ? 'always' : 'off',
            },
            destCategory: destCategory.trim(),
          },
        });
        resetForm();
        setFormOpen(false);
        await onPresetsChanged?.();
      } catch (err) {
        setError(err?.message ?? 'Could not save the preset.');
      } finally {
        setSaving(false);
      }
    },
    [name, moduleId, audioLangs, subLangs, opusEnabled, destCategory, saving, resetForm, onPresetsChanged],
  );

  const handleDelete = useCallback(
    async (presetName) => {
      if (deletingName) return;
      setDeletingName(presetName);
      setError(null);
      try {
        await api.deletePreset(presetName);
        await onPresetsChanged?.();
      } catch (err) {
        setError(err?.message ?? 'Could not delete the preset.');
      } finally {
        setDeletingName(null);
      }
    },
    [deletingName, onPresetsChanged],
  );

  return (
    <section aria-label="Quick Presets">
      <h2 className="section-label">Quick Presets</h2>
      <div className="st-card">
        {list.length === 0 ? (
          <p className="field-hint">No saved presets yet.</p>
        ) : (
          <ul className="st-preset-list">
            {list.map((preset) => {
              const mod = getModule(preset?.spec?.module ?? '');
              return (
                <li key={preset?.name ?? 'preset'} className="st-preset-row">
                  <span className="st-preset-text">
                    <strong>{preset?.name ?? 'Preset'}</strong>
                    <span>
                      {mod ? mod.title : preset?.spec?.module || 'custom'}
                      {preset?.spec?.destCategory ? ` -> ${preset.spec.destCategory}` : ''}
                    </span>
                  </span>
                  <button
                    type="button"
                    className="icon-btn st-preset-delete"
                    aria-label={`Delete preset ${preset?.name ?? ''}`}
                    disabled={deletingName === preset?.name}
                    onClick={() => handleDelete(preset?.name ?? '')}
                  >
                    <Icon name="delete" size={18} />
                  </button>
                </li>
              );
            })}
          </ul>
        )}

        {formOpen ? (
          <form className="st-grid" onSubmit={handleSave}>
            <div className="field">
              <label className="field-label" htmlFor="st-preset-name">
                Preset name
              </label>
              <input
                id="st-preset-name"
                className="input"
                type="text"
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="e.g. English anime batch"
                required
              />
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-preset-module">
                Module
              </label>
              <select
                id="st-preset-module"
                className="input"
                value={moduleId}
                onChange={(event) => setModuleId(event.target.value)}
              >
                {modules.map((mod) => (
                  <option key={mod.id} value={mod.id}>
                    {mod.title}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-preset-audio">
                Audio language tags
              </label>
              <input
                id="st-preset-audio"
                className="input mono"
                type="text"
                value={audioLangs}
                onChange={(event) => setAudioLangs(event.target.value)}
                placeholder="eng, jpn"
              />
              <span className="field-hint">Comma-separated; the first tag becomes the default audio track.</span>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-preset-subs">
                Subtitle language tags
              </label>
              <input
                id="st-preset-subs"
                className="input mono"
                type="text"
                value={subLangs}
                onChange={(event) => setSubLangs(event.target.value)}
                placeholder="eng, spa"
              />
              <span className="field-hint">Comma-separated; the first tag becomes the default subtitle track.</span>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-preset-dest">
                Destination category
              </label>
              <input
                id="st-preset-dest"
                className="input"
                type="text"
                value={destCategory}
                onChange={(event) => setDestCategory(event.target.value)}
                placeholder="e.g. Movies"
              />
            </div>
            <ToggleRow
              label="Convert audio to Opus"
              hint="Applies when the chosen module supports Opus."
              checked={opusEnabled}
              onChange={setOpusEnabled}
            />
            {error ? (
              <p className="field-error" role="alert">
                {error}
              </p>
            ) : null}
            <div className="st-save-row">
              <button type="submit" className="btn btn-primary" disabled={saving || name.trim() === ''}>
                {saving ? 'Saving…' : 'Save preset'}
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => {
                  setFormOpen(false);
                  resetForm();
                }}
              >
                Cancel
              </button>
            </div>
          </form>
        ) : (
          <div className="st-form-toggle">
            <button type="button" className="btn" onClick={() => setFormOpen(true)}>
              <Icon name="add" size={16} />
              New preset
            </button>
          </div>
        )}
      </div>
    </section>
  );
}

export function SettingsTab({ health, settings, presets, authRequired, onSettingsSaved, onPresetsChanged, onLogout }) {
  // The form is the saved settings merged with local edits; edits reset
  // after a successful save so a fresh backend snapshot always wins.
  const [overrides, setOverrides] = useState(null);
  const form = useMemo(
    () => ({ ...formFromSettings(settings), ...(overrides ?? {}) }),
    [settings, overrides],
  );
  const [apiKey, setApiKey] = useState('');
  const [userToken, setUserToken] = useState('');
  const [savingSettings, setSavingSettings] = useState(false);
  const [settingsMessage, setSettingsMessage] = useState(null);
  const [settingsError, setSettingsError] = useState(null);
  const [loggingOut, setLoggingOut] = useState(false);
  const [textScale, setTextScale] = useState(() => loadTextScale() || DEFAULT_TEXT_SCALE);

  const handleTextScale = useCallback((scale) => {
    saveTextScale(scale);
    applyTextScale(scale);
    setTextScale(scale);
  }, []);

  const setField = useCallback((key, value) => {
    setOverrides((prev) => ({ ...(prev ?? {}), [key]: value }));
  }, []);

  const secretStatus = useCallback((key) => {
    const value = settings?.[key];
    if (!value || String(value).trim() === '') return 'Not configured';
    return isMaskedSecret(value) ? `Configured (${String(value)})` : 'Configured';
  }, [settings]);

  const handleSaveSettings = useCallback(
    async (event) => {
      event.preventDefault();
      if (savingSettings) return;
      setSavingSettings(true);
      setSettingsError(null);
      setSettingsMessage(null);
      const patch = {
        auto_audio: Boolean(form.auto_audio),
        auto_subs: Boolean(form.auto_subs),
        enable_max_offset: Boolean(form.enable_max_offset),
        max_offset: Number(form.max_offset) || 0,
        opus_mode: form.opus_mode === 'always' ? 'always' : 'off',
        opus_bitrate: Number(form.opus_bitrate) || 128,
        opus_downmix: Boolean(form.opus_downmix),
      };
      // Only transmit credentials the user actually typed; masked previews
      // are never echoed back and raw secrets are never logged.
      if (apiKey.trim() !== '' && !isMaskedSecret(apiKey)) {
        patch.opensubtitles_api_key = apiKey.trim();
      }
      if (userToken.trim() !== '' && !isMaskedSecret(userToken)) {
        patch.opensubtitles_token = userToken.trim();
      }
      try {
        const result = await api.saveSettings(patch);
        setApiKey('');
        setUserToken('');
        setOverrides(null);
        setSettingsMessage('Settings saved.');
        await onSettingsSaved?.(result);
      } catch (err) {
        setSettingsError(err?.message ?? 'Could not save settings.');
      } finally {
        setSavingSettings(false);
      }
    },
    [form, apiKey, userToken, savingSettings, onSettingsSaved],
  );

  const handleLogout = useCallback(async () => {
    if (loggingOut) return;
    setLoggingOut(true);
    try {
      await api.logout();
    } catch {
      // Even a failed logout request should drop the local session state.
    }
    onLogout?.();
  }, [loggingOut, onLogout]);

  const tools = useMemo(() => {
    const map = health?.tools && typeof health.tools === 'object' ? health.tools : null;
    if (!map) return null;
    return TOOL_NAMES.map((name) => ({ name, status: map[name] ?? null }));
  }, [health]);

  return (
    <div>
      <style>{STYLES}</style>
      <h1 className="view-title">Settings</h1>
      <p className="view-desc">
        Shared configuration, quick presets, and the bundled toolchain status.
      </p>

      <section aria-label="Display">
        <h2 className="section-label">Display</h2>
        <div className="st-card">
          <div className="st-text-scale-row">
            <div className="st-toggle-label">
              <strong>Text size &amp; zoom</strong>
              <span>Adjusts text size across the mobile interface.</span>
            </div>
            <div className="st-segmented" role="group" aria-label="Text size">
              {TEXT_SCALE_OPTIONS.map((option) => (
                <button
                  key={option.id}
                  type="button"
                  className="st-segmented-btn"
                  aria-pressed={textScale === option.id}
                  onClick={() => handleTextScale(option.id)}
                >
                  {option.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </section>

      <section aria-label="Sync and audio settings">
        <h2 className="section-label">Sync & Audio</h2>
        <form className="st-card" onSubmit={handleSaveSettings}>
          <ToggleRow
            label="Automatic audio sync"
            hint="Run waveform cross-correlation before merging."
            checked={form.auto_audio}
            onChange={(value) => setField('auto_audio', value)}
          />
          <ToggleRow
            label="Automatic subtitle sync"
            hint="Align subtitles with ffsubsync."
            checked={form.auto_subs}
            onChange={(value) => setField('auto_subs', value)}
          />
          <ToggleRow
            label="Limit maximum offset"
            hint="Clamp sync adjustments to a safe range."
            checked={form.enable_max_offset}
            onChange={(value) => setField('enable_max_offset', value)}
          />
          <div className="st-grid">
            <div className="field">
              <label className="field-label" htmlFor="st-max-offset">
                Maximum offset (seconds)
              </label>
              <input
                id="st-max-offset"
                className="input mono"
                type="number"
                step="1"
                min="1"
                value={form.max_offset}
                disabled={!form.enable_max_offset}
                onChange={(event) => setField('max_offset', event.target.value)}
              />
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-opus-mode">
                Opus mode
              </label>
              <select
                id="st-opus-mode"
                className="input"
                value={form.opus_mode}
                onChange={(event) => setField('opus_mode', event.target.value)}
              >
                <option value="off">Off</option>
                <option value="always">Always convert</option>
              </select>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-opus-bitrate">
                Opus bitrate (kbps)
              </label>
              <input
                id="st-opus-bitrate"
                className="input mono"
                type="number"
                step="16"
                min="32"
                max="512"
                value={form.opus_bitrate}
                disabled={form.opus_mode !== 'always'}
                onChange={(event) => setField('opus_bitrate', event.target.value)}
              />
            </div>
          </div>
          <ToggleRow
            label="Opus downmix to stereo"
            hint="Collapse multichannel audio before encoding."
            checked={form.opus_downmix}
            disabled={form.opus_mode !== 'always'}
            onChange={(value) => setField('opus_downmix', value)}
          />

          <h2 className="section-label">OpenSubtitles</h2>
          <p className="st-secret-status">
            API key: {secretStatus('opensubtitles_api_key')}
          </p>
          <p className="st-secret-status">
            User token: {secretStatus('opensubtitles_token')}
          </p>
          <div className="st-grid">
            <div className="field">
              <label className="field-label" htmlFor="st-os-key">
                New API key
              </label>
              <input
                id="st-os-key"
                className="input mono"
                type="password"
                autoComplete="off"
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder="Leave blank to keep current"
              />
            </div>
            <div className="field">
              <label className="field-label" htmlFor="st-os-token">
                New user token
              </label>
              <input
                id="st-os-token"
                className="input mono"
                type="password"
                autoComplete="off"
                value={userToken}
                onChange={(event) => setUserToken(event.target.value)}
                placeholder="Leave blank to keep current"
              />
            </div>
          </div>

          {settingsError ? (
            <p className="field-error" role="alert">
              {settingsError}
            </p>
          ) : null}
          {settingsMessage ? (
            <p className="st-status st-status-ok" role="status">
              {settingsMessage}
            </p>
          ) : null}
          <div className="st-save-row">
            <button type="submit" className="btn btn-primary" disabled={savingSettings}>
              <Icon name="check" size={16} />
              {savingSettings ? 'Saving…' : 'Save settings'}
            </button>
          </div>
        </form>
      </section>

      <PresetManager presets={presets} onPresetsChanged={onPresetsChanged} />

      <section aria-label="Bundled tools">
        <h2 className="section-label">Bundled Tools</h2>
        <div className="st-card">
          <div className="settings-row">
            <span className="row-label">Backend version</span>
            <span className="row-value">{health?.version ? `v${health.version}` : 'unreachable'}</span>
          </div>
          {tools === null ? (
            <p className="field-hint">Tool status unavailable until the backend responds.</p>
          ) : (
            tools.map(({ name, status }) => (
              <div key={name} className="st-tool-row">
                <span className="st-tool-name">{name}</span>
                {status?.found ? (
                  <span className="st-status st-status-ok">
                    <Icon name="check" size={14} />
                    available
                  </span>
                ) : (
                  <span className="st-status st-status-bad">missing</span>
                )}
                {status?.path ? <span className="st-tool-path">{status.path}</span> : null}
              </div>
            ))
          )}
          {authRequired ? (
            <div className="st-save-row">
              <button
                type="button"
                className="btn btn-danger"
                disabled={loggingOut}
                onClick={handleLogout}
              >
                <Icon name="close" size={16} />
                {loggingOut ? 'Signing out…' : 'Log out'}
              </button>
            </div>
          ) : null}
        </div>
      </section>
    </div>
  );
}

export default SettingsTab;