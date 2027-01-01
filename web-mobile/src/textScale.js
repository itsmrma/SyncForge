// Persistent text size / zoom helper for the mobile PWA. The chosen scale is
// stored in localStorage and applied as a `data-text-scale` attribute on the
// root element; `styles.css` scales the root font-size proportionally.

export const TEXT_SCALE_OPTIONS = [
  { id: '100', label: '100%', name: 'Default' },
  { id: '115', label: '115%', name: 'Large' },
  { id: '130', label: '130%', name: 'Extra Large' },
  { id: '145', label: '145%', name: 'Max' },
];

export const DEFAULT_TEXT_SCALE = '100';

const STORAGE_KEY = 'syncforge.text-scale';

export function loadTextScale() {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    return TEXT_SCALE_OPTIONS.some((option) => option.id === saved)
      ? saved
      : DEFAULT_TEXT_SCALE;
  } catch {
    // localStorage can throw in private browsing or sandboxed contexts.
    return DEFAULT_TEXT_SCALE;
  }
}

export function saveTextScale(scale) {
  try {
    window.localStorage.setItem(STORAGE_KEY, scale);
  } catch {
    // Persistence is best-effort; the session still applies the scale.
  }
}

export function applyTextScale(scale) {
  const root = document.documentElement;
  if (scale === DEFAULT_TEXT_SCALE) {
    // No attribute at 100% so the OS text scale stays in control.
    root.removeAttribute('data-text-scale');
  } else {
    root.dataset.textScale = scale;
  }
}