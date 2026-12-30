import { useMemo } from 'react';
import modules, {
  getModule,
  MANAGE_META_IDS,
  SYNC_MERGE_IDS,
  IN_PLACE_MODULES,
  TWO_INPUT_MODULES,
  OPUS_MODULES,
} from '../modules.js';
import { Icon } from '../icons.jsx';

// Scoped styles (styles.css stays shared/read-only for this ticket); all
// classes are prefixed `mt-` to avoid collisions with the global sheet.
const STYLES = `
.mt-presets {
  display: flex;
  gap: 8px;
  min-width: 0;
  overflow-x: auto;
  overscroll-behavior-x: contain;
  padding: 2px;
  scrollbar-width: thin;
}

.mt-preset {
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

.mt-preset:hover {
  border-color: var(--hairline-focus);
}

.mt-preset:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
}

.mt-preset strong {
  min-width: 0;
  font-size: 0.84rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mt-preset-module {
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 0.66rem;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mt-module {
  cursor: pointer;
  transition: border-color 140ms ease;
}

.mt-module:hover {
  border-color: var(--hairline-focus);
}

.mt-module:focus-visible {
  outline: 2px solid var(--indigo-light);
  outline-offset: 2px;
}

.mt-badges {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  min-width: 0;
  margin-top: 7px;
}

.mt-badge {
  display: inline-flex;
  align-items: center;
  padding: 1px 7px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-recessed);
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 0.62rem;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
}

.mt-badge-inplace {
  color: var(--indigo-light);
  border-color: rgba(129, 140, 248, 0.4);
  background: rgba(99, 102, 241, 0.1);
}

.mt-badge-two {
  color: var(--sky);
  border-color: rgba(56, 189, 248, 0.35);
  background: rgba(56, 189, 248, 0.08);
}

.mt-badge-opus {
  color: var(--emerald);
  border-color: rgba(52, 211, 153, 0.35);
  background: rgba(52, 211, 153, 0.08);
}

.mt-go {
  display: inline-flex;
  align-self: center;
  flex-shrink: 0;
  color: var(--text-muted);
}

.mt-note {
  margin-top: 16px;
}
`;

function badgesFor(mod) {
  const badges = [];
  if (IN_PLACE_MODULES.includes(mod.id)) {
    badges.push({ label: 'In-place', className: 'mt-badge mt-badge-inplace' });
  }
  if (TWO_INPUT_MODULES.includes(mod.id)) {
    badges.push({ label: '2 inputs', className: 'mt-badge mt-badge-two' });
  }
  if (OPUS_MODULES.includes(mod.id)) {
    badges.push({ label: 'Opus', className: 'mt-badge mt-badge-opus' });
  }
  return badges;
}

function PresetStrip({ presets, onLaunchPreset }) {
  if (!Array.isArray(presets) || presets.length === 0) return null;
  return (
    <section aria-label="Saved presets">
      <h2 className="section-label">Quick Presets</h2>
      <div className="mt-presets">
        {presets.map((preset, index) => {
          const moduleId = preset?.spec?.module ?? '';
          const mod = getModule(moduleId);
          return (
            <button
              key={preset?.name ?? `preset-${index}`}
              type="button"
              className="mt-preset"
              onClick={() => onLaunchPreset?.(preset)}
            >
              <strong>{preset?.name ?? 'Preset'}</strong>
              <span className="mt-preset-module">
                {mod ? mod.title : moduleId || 'custom'}
              </span>
            </button>
          );
        })}
      </div>
    </section>
  );
}

function ModuleCard({ mod, onLaunchModule }) {
  const badges = badgesFor(mod);
  const handleKeyDown = (event) => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      onLaunchModule?.(mod.id);
    }
  };
  return (
    <li>
      <div
        className="card mt-module"
        role="button"
        tabIndex={0}
        aria-label={`Launch ${mod.title}`}
        onClick={() => onLaunchModule?.(mod.id)}
        onKeyDown={handleKeyDown}
      >
        <span className="card-icon">
          <Icon name={mod.icon} size={20} />
        </span>
        <div className="card-body">
          <strong>{mod.title}</strong>
          <p>{mod.desc}</p>
          {badges.length > 0 ? (
            <div className="mt-badges">
              {badges.map((badge) => (
                <span key={badge.label} className={badge.className}>
                  {badge.label}
                </span>
              ))}
            </div>
          ) : null}
        </div>
        <span className="mt-go" aria-hidden="true">
          <Icon name="sync" size={16} />
        </span>
      </div>
    </li>
  );
}

function ModuleGroup({ title, ids, onLaunchModule }) {
  return (
    <section>
      <h2 className="section-label">{title}</h2>
      <ul className="module-list">
        {ids.map((id) => {
          const mod = getModule(id);
          return mod ? (
            <ModuleCard key={mod.id} mod={mod} onLaunchModule={onLaunchModule} />
          ) : null;
        })}
      </ul>
    </section>
  );
}

export function ModulesTab({ presets, onLaunchModule, onLaunchPreset }) {
  const known = useMemo(
    () => new Set(modules.map((mod) => mod.id)),
    [],
  );

  return (
    <div>
      <style>{STYLES}</style>
      <h1 className="view-title">Processing Modules</h1>
      <p className="view-desc">
        Pick a module to open the guided three-step workflow. You will be
        prompted to choose a file or folder if nothing is selected yet.
      </p>

      <PresetStrip presets={presets} onLaunchPreset={onLaunchPreset} />

      <ModuleGroup title="Manage & Metadata" ids={MANAGE_META_IDS} onLaunchModule={onLaunchModule} />
      <ModuleGroup title="Sync & Merge" ids={SYNC_MERGE_IDS} onLaunchModule={onLaunchModule} />

      {Array.isArray(presets) && presets.some((preset) => !known.has(preset?.spec?.module)) ? (
        <p className="field-hint mt-note">
          Some saved presets reference modules outside this catalog; launching
          them may require manual setup.
        </p>
      ) : null}
    </div>
  );
}