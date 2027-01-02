// Unified API/WebSocket client for the SyncForge headless web backend.

const POLL_INTERVAL_MS = 5000;

export class ApiError extends Error {
  constructor(status, message) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

// Derives the app base path (e.g. `/`, `/app/`) from the document URL so the
// client keeps working behind reverse proxies that nest the SPA under a
// subpath. Relative asset URLs (Vite `base: './'`) resolve against the same
// directory.
export function getBasePath() {
  if (typeof window === 'undefined') return '/';
  const { pathname } = window.location;
  if (pathname.endsWith('/')) return pathname;
  const lastSlash = pathname.lastIndexOf('/');
  return lastSlash <= 0 ? '/' : pathname.slice(0, lastSlash + 1);
}

function apiUrl(path) {
  return `${getBasePath()}api/${path}`;
}

async function parseBody(response) {
  if (response.status === 204) return null;
  const text = await response.text();
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

async function request(path, { method = 'GET', body, form } = {}) {
  const init = { method, credentials: 'same-origin' };
  if (form) {
    init.body = form;
  } else if (body !== undefined) {
    init.headers = { 'Content-Type': 'application/json' };
    init.body = JSON.stringify(body);
  }
  const response = await fetch(apiUrl(path), init);
  const payload = await parseBody(response);
  if (!response.ok) {
    const message =
      payload && typeof payload === 'object' && payload.error
        ? payload.error
        : `request failed (${response.status})`;
    throw new ApiError(response.status, message);
  }
  return payload;
}

// Connects to the backend event stream. Falls back to REST polling of the
// job list when the WebSocket cannot be established or drops. Returns a
// disconnect function.
export function connectEvents(onEvent, onStatus) {
  if (typeof window === 'undefined' || typeof WebSocket === 'undefined') {
    if (onStatus) onStatus('unsupported');
    return () => {};
  }

  let socket = null;
  let pollTimer = null;
  let disposed = false;

  const emitStatus = (status) => {
    if (onStatus) onStatus(status);
  };

  const stopPolling = () => {
    if (pollTimer !== null) {
      clearTimeout(pollTimer);
      pollTimer = null;
    }
  };

  const startPolling = () => {
    if (pollTimer !== null || disposed) return;
    emitStatus('polling');
    const poll = async () => {
      pollTimer = null;
      if (disposed) return;
      try {
        const jobs = await api.listJobs();
        if (onEvent) onEvent({ type: 'queue_snapshot', jobs });
      } catch {
        // Transient failures: keep polling.
      }
      if (!disposed) pollTimer = setTimeout(poll, POLL_INTERVAL_MS);
    };
    pollTimer = setTimeout(poll, POLL_INTERVAL_MS);
  };

  const connect = () => {
    if (disposed) return;
    const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    try {
      socket = new WebSocket(`${protocol}//${window.location.host}${getBasePath()}api/events`);
    } catch {
      startPolling();
      return;
    }
    socket.onopen = () => {
      stopPolling();
      emitStatus('connected');
    };
    socket.onmessage = (event) => {
      try {
        if (onEvent) onEvent(JSON.parse(event.data));
      } catch {
        // Ignore malformed frames.
      }
    };
    socket.onclose = () => {
      socket = null;
      if (disposed) return;
      emitStatus('disconnected');
      startPolling();
    };
    socket.onerror = () => {
      if (socket) socket.close();
    };
  };

  connect();

  return () => {
    disposed = true;
    stopPolling();
    if (socket) {
      socket.onclose = null;
      socket.onerror = null;
      socket.close();
      socket = null;
    }
  };
}

export const api = {
  health: () => request('health'),
  authStatus: () => request('auth/status'),
  login: (password) => request('auth/login', { method: 'POST', body: { password } }),
  logout: () => request('auth/logout', { method: 'POST' }),
  mounts: () => request('mounts'),
  listFs: (path) =>
    request(path ? `fs/list?path=${encodeURIComponent(path)}` : 'fs/list'),
  mkdir: (parent, name) => request('fs/mkdir', { method: 'POST', body: { parent, name } }),
  deleteSource: (path, confirmed) =>
    request('fs/delete-source', { method: 'POST', body: { path, confirmed } }),
  analyze: (path) => request('inspect/analyze', { method: 'POST', body: { path } }),
  match: (targetPath, sourcePath, sourceKind) =>
    request('match', {
      method: 'POST',
      body: { target: targetPath, source: sourcePath, sourceKind },
    }),
  namingPreview: (payload) => request('naming/preview', { method: 'POST', body: payload }),
  uploadSubtitle: (file) => {
    const form = new FormData();
    form.append('file', file);
    return request('subtitles/upload', { method: 'POST', form });
  },
  searchOpenSubtitles: (payload) =>
    request('opensubtitles/search', { method: 'POST', body: payload }),
  downloadOpenSubtitle: (payload) =>
    request('opensubtitles/download', { method: 'POST', body: payload }),
  listJobs: () => request('jobs'),
  createJob: (spec) => request('jobs', { method: 'POST', body: spec }),
  getJob: (id) => request(`jobs/${encodeURIComponent(id)}`),
  cancelJob: (id) => request(`jobs/${encodeURIComponent(id)}/cancel`, { method: 'POST' }),
  clearJobHistory: () => request('jobs/history', { method: 'DELETE' }),
  getSettings: () => request('settings'),
  saveSettings: (settings) => request('settings', { method: 'PUT', body: settings }),
  listPresets: () => request('presets'),
  savePreset: (preset) => request('presets', { method: 'POST', body: preset }),
  deletePreset: (id) => request(`presets/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  connectEvents,
};