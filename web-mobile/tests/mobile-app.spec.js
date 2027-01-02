// Mobile PWA end-to-end suite for the compiled `web-mobile` app.
//
// The app talks to a headless backend over `/api/*` (fetch) and
// `/api/events` (WebSocket with REST polling fallback). Every test installs
// a mocked backend: HTTP routes are served by `page.route`, the event
// stream by `page.routeWebSocket` (which broadcasts job snapshots the same
// way the real backend would). Assertions only use accessibility roles,
// labels, layout geometry, and observed API requests — never private
// component state or CSS class names.

import { test, expect } from '@playwright/test';

const SOURCE_ROOT = '/downloads';
const DEST_ROOT = '/library';
const LOGIN_PASSWORD = 'open-sesame';

// --- fixture data ------------------------------------------------------------

const MOUNTS = [
  { id: 'src', kind: 'source', path: SOURCE_ROOT, label: 'Downloads' },
  { id: 'dest', kind: 'dest', path: DEST_ROOT, label: 'Library' },
];

const HEALTH = {
  version: '3.5.5',
  tools: {
    mkvmerge: { found: true, path: '/usr/bin/mkvmerge' },
    mkvextract: { found: true, path: '/usr/bin/mkvextract' },
    mkvpropedit: { found: true, path: '/usr/bin/mkvpropedit' },
    ffmpeg: { found: true, path: '/usr/bin/ffmpeg' },
    ffsubsync: { found: true, path: '/usr/bin/ffsubsync' },
  },
};

// Mirrors the real backend defaults: audio/subtitle sync on, offset 1s.
const DEFAULT_SETTINGS = {
  auto_audio: true,
  auto_subs: true,
  enable_max_offset: false,
  max_offset: 1,
  opus_mode: 'off',
  opus_bitrate: 128,
  opus_downmix: true,
};

const ANIME_PRESET = {
  name: 'Anime batch',
  spec: {
    module: 'stream_manager',
    video: '',
    sub: '',
    output: '',
    settings: { opus_mode: 'always', opus_bitrate: 192, opus_downmix: true },
    options: {
      groupSelections: {
        '0': { singles: { default_audio: 'eng', default_sub: 'eng' } },
      },
      opusMode: 'always',
    },
    destCategory: '',
    collisionPolicy: 'suffix',
  },
};

function dirEntry(name, extra = {}) {
  return {
    name,
    path: `${extra.parent ?? SOURCE_ROOT}/${name}`,
    is_dir: true,
    size_bytes: 0,
    ...extra,
  };
}

function fileEntry(name, extra = {}) {
  return {
    name,
    path: `${extra.parent ?? SOURCE_ROOT}/${name}`,
    is_dir: false,
    size_bytes: 1_500_000_000,
    ...extra,
  };
}

const FS_TREE = {
  [SOURCE_ROOT]: [
    dirEntry('Batch.Show.S01', {
      detected_title: 'Batch Show S01',
      multi_group: true,
      video_count: 12,
      sub_count: 2,
      audio_langs: ['eng', 'jpn'],
      sub_langs: ['eng'],
    }),
    fileEntry('Show.S01E01.mkv', { detected_title: 'Show S01 E01', audio_langs: ['eng'], sub_langs: ['eng'] }),
    fileEntry('Show.S01E02.mkv', { detected_title: 'Show S01 E02', audio_langs: ['eng', 'jpn'], sub_langs: ['eng'] }),
    dirEntry('Subs'),
    ...Array.from({ length: 8 }, (_, index) => {
      const episode = `E${String(index + 3).padStart(2, '0')}`;
      return fileEntry(`Show.S01${episode}.mkv`, { detected_title: `Show S01 ${episode}` });
    }),
  ],
  [`${SOURCE_ROOT}/Batch.Show.S01`]: Array.from({ length: 12 }, (_, index) => {
    const episode = `E${String(index + 1).padStart(2, '0')}`;
    return fileEntry(`Batch.Show.S01${episode}.mkv`, {
      parent: `${SOURCE_ROOT}/Batch.Show.S01`,
      detected_title: `Batch Show S01 ${episode}`,
    });
  }),
  [`${SOURCE_ROOT}/Subs`]: [
    fileEntry('batch.eng.srt', { parent: `${SOURCE_ROOT}/Subs`, size_bytes: 2048 }),
  ],
  [DEST_ROOT]: [
    dirEntry('Movies', { parent: DEST_ROOT }),
    dirEntry('Series', { parent: DEST_ROOT }),
  ],
  [`${DEST_ROOT}/Movies`]: [dirEntry('Batch Show (2026)', { parent: `${DEST_ROOT}/Movies` })],
  [`${DEST_ROOT}/Series`]: [],
};

function baseName(path) {
  const trimmed = String(path ?? '').replace(/\/+$/, '');
  const index = trimmed.lastIndexOf('/');
  return index >= 0 ? trimmed.slice(index + 1) || trimmed : trimmed;
}

function listFs(path) {
  return FS_TREE[path] ?? [];
}

// Track layout for the analyzed sources: group 0 carries the English/Japanese
// audio pair plus English/Italian subtitles, group 1 swaps them.
function tracksForGroup(index) {
  if (index === 0) {
    return [
      { id: 0, type: 'video', codec: 'HEVC', properties: { track_name: 'Video' } },
      { id: 1, type: 'audio', codec: 'AAC', properties: { language: 'eng', track_name: 'English Audio' } },
      { id: 2, type: 'audio', codec: 'AAC', properties: { language: 'jpn', track_name: 'Japanese Audio' } },
      { id: 8, type: 'subtitles', codec: 'SubRip/SRT', properties: { language: 'eng', track_name: 'English subtitles' } },
      { id: 9, type: 'subtitles', codec: 'SubRip/SRT', properties: { language: 'ita', track_name: 'Italian subtitles', default_track: true } },
    ];
  }
  return [
    { id: 0, type: 'video', codec: 'HEVC', properties: { track_name: 'Video' } },
    { id: 1, type: 'audio', codec: 'AAC', properties: { language: 'eng', track_name: 'English Audio' } },
    { id: 3, type: 'audio', codec: 'AAC', properties: { language: 'fre', track_name: 'French Audio' } },
    { id: 8, type: 'subtitles', codec: 'SubRip/SRT', properties: { language: 'spa', track_name: 'Spanish subtitles' } },
  ];
}

function analyzeFixture(path) {
  const directoryEntries = FS_TREE[path];
  const files = directoryEntries
    ? directoryEntries
        .filter((entry) => !entry.is_dir && entry.name.endsWith('.mkv'))
        .map((entry) => entry.name)
    : [baseName(path)];
  const singleFile = files.length === 1;
  const groups = singleFile
    ? [{ index: 0, files, tracks: tracksForGroup(0) }]
    : [
        { index: 0, files: files.slice(0, 6), tracks: tracksForGroup(0) },
        { index: 1, files: files.slice(6), tracks: tracksForGroup(1) },
      ];
  return { path, totalFiles: files.length, groups };
}

// Naming preview: the Movies category always collides on the first file so
// the collision warning + policy picker become observable.
function namingPreviewFixture(body) {
  const destCategory = body.destCategory ?? '';
  const folderName = 'Batch Show (2026)';
  const folderPath = `${destCategory}/${folderName}`;
  const hasCollision = destCategory === `${DEST_ROOT}/Movies`;
  const files = (body.files ?? []).map((file, index) => ({
    origPath: file,
    origName: baseName(file),
    outName: `Batch Show (2026) ${String(index + 1).padStart(2, '0')}.mkv`,
    collision: hasCollision && index === 0,
  }));
  return {
    folderPath,
    folderExists: false,
    files,
    collisions: hasCollision ? [`${folderPath}/Batch Show (2026) 01.mkv`] : [],
  };
}

const RUNNING_JOB = {
  id: 'run-1',
  status: 'running',
  percent: 42,
  currentFile: 'Batch.Show.S01E03.mkv',
  fileIndex: 3,
  totalFiles: 12,
  createdAt: '2026-12-30T09:00:00.000Z',
  logs: ['mkvmerge v102 (Little Houses) 64-bit', 'Progress: 42%'],
  spec: { module: 'stream_manager', video: `${SOURCE_ROOT}/Batch.Show.S01/Batch.Show.S01E03.mkv` },
};

const COMPLETED_JOB = {
  id: 'done-1',
  status: 'completed',
  percent: 100,
  createdAt: '2026-12-30T08:00:00.000Z',
  logs: ['Task completed. 1 file(s) processed.'],
  spec: { module: 'set_default', video: `${SOURCE_ROOT}/Show.S01E01.mkv` },
};

// Worst-case content for the horizontal-overflow checks: an active running
// job whose filename is long enough to push a naive layout past 375px at
// 145% text scale.
const LONG_FILENAME =
  'Batch.Show.S01E03.1080p.BluRay.x265-RenamedByAVeryLongReleaseGroupName.mkv';
const LONG_NAME_RUNNING_JOB = {
  ...RUNNING_JOB,
  currentFile: LONG_FILENAME,
  spec: { ...RUNNING_JOB.spec, video: `${SOURCE_ROOT}/Batch.Show.S01/${LONG_FILENAME}` },
};

// --- mocked backend ----------------------------------------------------------

function createBackendState(overrides = {}) {
  return {
    authRequired: false,
    authenticated: true,
    loginPassword: LOGIN_PASSWORD,
    health: HEALTH,
    mounts: MOUNTS,
    settings: { ...DEFAULT_SETTINGS },
    presets: [ANIME_PRESET],
    jobs: [],
    jobSeq: 1,
    // Live WebSocket handles used to broadcast job snapshots.
    sockets: [],
    // Observability: every API call plus per-endpoint captures.
    apiCalls: [],
    jobSpecs: [],
    cancelCalls: [],
    deleteSourceCalls: [],
    matchCalls: [],
    previewCalls: [],
    searchCalls: [],
    downloadCalls: [],
    uploadCalls: [],
    ...overrides,
  };
}

function broadcast(state) {
  const snapshot = JSON.stringify({ type: 'queue_snapshot', jobs: state.jobs });
  for (const socket of state.sockets) {
    try {
      socket.send(snapshot);
    } catch {
      // Socket already closed; polling fallback keeps the UI fresh.
    }
  }
}

function mockEventSocket(page, state) {
  // Clean WebSocket mock: the connection "opens" against the route and the
  // app receives an initial queue snapshot. If it ever drops, the app's REST
  // polling fallback (GET /api/jobs) is routed as well.
  page.routeWebSocket('**/api/events', (ws) => {
    state.sockets.push(ws);
    ws.send(JSON.stringify({ type: 'queue_snapshot', jobs: state.jobs }));
  });
}

async function routeApi(page, state) {
  await page.route('**/api/**', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname;
    const method = request.method();
    state.apiCalls.push(`${method} ${path}`);

    const json = (payload, status = 200) =>
      route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(payload) });
    const noContent = () => route.fulfill({ status: 204 });

    if (path === '/api/auth/status' && method === 'GET') {
      return json({ authRequired: state.authRequired, authenticated: state.authenticated });
    }
    if (path === '/api/auth/login' && method === 'POST') {
      const body = request.postDataJSON() ?? {};
      if (body.password === state.loginPassword) {
        state.authenticated = true;
        return json({ ok: true });
      }
      return json({ error: 'invalid password' }, 401);
    }
    if (path === '/api/auth/logout' && method === 'POST') return noContent();
    if (path === '/api/health' && method === 'GET') return json(state.health);
    if (path === '/api/mounts' && method === 'GET') return json({ mounts: state.mounts });
    if (path === '/api/settings' && method === 'GET') return json(state.settings);
    if (path === '/api/settings' && method === 'PUT') {
      state.settings = { ...state.settings, ...(request.postDataJSON() ?? {}) };
      return json(state.settings);
    }
    if (path === '/api/presets' && method === 'GET') return json(state.presets);
    if (path === '/api/presets' && method === 'POST') {
      const preset = request.postDataJSON();
      state.presets.push(preset);
      return json(preset);
    }
    if (path.startsWith('/api/presets/') && method === 'DELETE') {
      const name = decodeURIComponent(path.slice('/api/presets/'.length));
      state.presets = state.presets.filter((preset) => preset.name !== name);
      return noContent();
    }
    if (path === '/api/fs/list' && method === 'GET') {
      return json({ entries: listFs(url.searchParams.get('path') ?? '') });
    }
    if (path === '/api/fs/mkdir' && method === 'POST') {
      const body = request.postDataJSON() ?? {};
      const parent = body.parent ?? DEST_ROOT;
      return json({ status: 'created', path: `${parent}/${body.name ?? ''}` });
    }
    if (path === '/api/fs/delete-source' && method === 'POST') {
      state.deleteSourceCalls.push(request.postDataJSON() ?? {});
      return noContent();
    }
    if (path === '/api/inspect/analyze' && method === 'POST') {
      return json(analyzeFixture(request.postDataJSON()?.path));
    }
    if (path === '/api/match' && method === 'POST') {
      const body = request.postDataJSON() ?? {};
      state.matchCalls.push(body);
      // Two pairs so the adjacent-source swap is observable; the second pair
      // exercises the "unmatched items" rendering with one leftover source.
      return json({
        pairs: [
          {
            episodeKey: 'S01E01',
            target: body.target,
            source: body.source,
            targetName: baseName(body.target),
            sourceName: baseName(body.source),
          },
          {
            episodeKey: 'S01E02',
            target: `${SOURCE_ROOT}/Show.S01E02.mkv`,
            source: `${SOURCE_ROOT}/Show.S01E03.mkv`,
            targetName: 'Show.S01E02.mkv',
            sourceName: 'Show.S01E03.mkv',
          },
        ],
        unmatchedTargets: [],
        unmatchedSources: [`${SOURCE_ROOT}/Show.S01E04.mkv`],
      });
    }
    if (path === '/api/naming/preview' && method === 'POST') {
      const body = request.postDataJSON() ?? {};
      state.previewCalls.push(body);
      return json(namingPreviewFixture(body));
    }
    if (path === '/api/subtitles/upload' && method === 'POST') {
      state.uploadCalls.push(request.headers()['content-type'] ?? '');
      return json({
        path: '/tmp/syncforge/uploads/batch.eng.srt',
        name: 'batch.eng.srt',
        sizeBytes: 2048,
      });
    }
    if (path === '/api/opensubtitles/search' && method === 'POST') {
      state.searchCalls.push(request.postDataJSON() ?? {});
      return json({
        subtitles: [
          {
            file_id: 'os-1',
            file_name: 'Batch.Show.S01.1080p.WEB-DL.eng.srt',
            language: 'eng',
            format: 'srt',
            download_count: 1234,
            hearing_impaired: false,
          },
        ],
      });
    }
    if (path === '/api/opensubtitles/download' && method === 'POST') {
      state.downloadCalls.push(request.postDataJSON() ?? {});
      const saved = '/tmp/syncforge/uploads/Batch.Show.S01.1080p.WEB-DL.eng.srt';
      // The real backend emits both camelCase and snake_case field names.
      return json({
        status: 'saved',
        path: saved,
        outputPath: saved,
        output_path: saved,
        fileId: 'os-1',
        file_id: 'os-1',
        fileName: 'Batch.Show.S01.1080p.WEB-DL.eng.srt',
        file_name: 'Batch.Show.S01.1080p.WEB-DL.eng.srt',
      });
    }
    if (path === '/api/jobs' && method === 'GET') return json(state.jobs);
    if (path === '/api/jobs' && method === 'POST') {
      const spec = request.postDataJSON() ?? {};
      const job = {
        id: `job-${state.jobSeq++}`,
        status: 'queued',
        percent: 0,
        createdAt: new Date().toISOString(),
        spec,
        logs: [],
      };
      state.jobs = [job, ...state.jobs];
      state.jobSpecs.push(spec);
      broadcast(state);
      return json(job);
    }
    if (path === '/api/jobs/history' && method === 'DELETE') {
      const terminal = new Set(['completed', 'failed', 'cancelled', 'interrupted']);
      const before = state.jobs.length;
      state.jobs = state.jobs.filter((job) => !terminal.has(job.status));
      const removed = before - state.jobs.length;
      broadcast(state);
      return json({ removed });
    }
    const cancelMatch = path.match(/^\/api\/jobs\/([^/]+)\/cancel$/);
    if (cancelMatch && method === 'POST') {
      const id = decodeURIComponent(cancelMatch[1]);
      state.cancelCalls.push(id);
      state.jobs = state.jobs.map((job) => (job.id === id ? { ...job, status: 'cancelled' } : job));
      broadcast(state);
      return json({ status: 'cancelled' });
    }
    return json({ error: `unmocked route: ${method} ${path}` }, 404);
  });
}

// Collects uncaught page errors and console errors. "Failed to load resource"
// entries are filtered out: they are console noise from intentionally mocked
// non-2xx responses (the 401 login flow) which the UI handles explicitly.
function watchErrors(page) {
  const errors = [];
  page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    if (message.text().includes('Failed to load resource')) return;
    errors.push(`console: ${message.text()}`);
  });
  return errors;
}

let backend;
let errors;

test.beforeEach(async ({ page }) => {
  backend = createBackendState();
  mockEventSocket(page, backend);
  await routeApi(page, backend);
  errors = watchErrors(page);
});

test.afterEach(() => {
  expect(errors, 'no uncaught page or console errors during the flow').toEqual([]);
});

// --- acceptance criterion 1: pinned shell & zero overflow ---------------------

test('header and bottom dock stay pinned while scrolling every tab with zero horizontal overflow', async ({ page }) => {
  // Seed history so the Queue tab is tall enough to scroll.
  backend.jobs = Array.from({ length: 12 }, (_, index) => ({
    ...COMPLETED_JOB,
    id: `hist-${index}`,
    createdAt: `2026-12-30T0${index}:00:00.000Z`,
  }));

  await page.goto('/');
  const header = page.getByRole('banner');
  const dock = page.getByRole('navigation', { name: 'Primary' });
  const main = page.getByRole('main');
  await expect(header).toBeVisible();

  for (const [tab, title] of [
    ['Files', 'Files'],
    ['Modules', 'Processing Modules'],
    ['Queue', 'Queue'],
    ['Settings', 'Settings'],
  ]) {
    await dock.getByRole('button', { name: tab, exact: true }).click();
    await expect(main.getByRole('heading', { name: title, exact: true })).toBeVisible();

    // Zero horizontal overflow on every tab.
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow, `no horizontal overflow on the ${tab} tab`).toBeLessThanOrEqual(0);

    // Pinned chrome: header and dock bounding boxes must not move.
    const headerBox = await header.boundingBox();
    const dockBox = await dock.boundingBox();
    await expect
      .poll(() => main.evaluate((element) => element.scrollHeight - element.clientHeight))
      .toBeGreaterThan(0);

    await main.hover();
    await page.mouse.wheel(0, 600);
    await expect.poll(() => main.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);

    const headerAfter = await header.boundingBox();
    const dockAfter = await dock.boundingBox();
    expect(headerAfter.y, `header stays pinned on ${tab}`).toBe(headerBox.y);
    expect(dockAfter.y, `dock stays pinned on ${tab}`).toBe(dockBox.y);
  }
});

// --- acceptance criterion 2: 3-step workflow, multi-group, presets, collision --

test('guided workflow runs a multi-group batch through presets, groups, Opus, destination, collision and enqueue', async ({ page }) => {
  await page.goto('/');
  const dock = page.getByRole('navigation', { name: 'Primary' });
  await dock.getByRole('button', { name: 'Files', exact: true }).click();

  const multiGroupRow = page.getByRole('listitem').filter({ hasText: 'Multi-group' });
  await expect(multiGroupRow).toBeVisible();
  await multiGroupRow.getByRole('button', { name: 'Sync', exact: true }).click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  await expect(wizard).toBeVisible();
  await expect(wizard).toContainText('Batch.Show.S01');

  // Apply the saved preset (stream_manager + Opus always @ 192 kbps).
  await wizard.getByRole('button', { name: /Anime batch/ }).click();
  await expect(wizard.getByRole('button', { name: 'Jump to Review' })).toBeVisible();

  // Step 2: track analysis with a multi-group switcher.
  await wizard.getByRole('button', { name: 'Continue' }).click();
  const groupTabs = wizard.getByRole('group', { name: 'Track groups' });
  await expect(groupTabs.getByRole('button', { name: 'Group 1 (6)' })).toBeVisible();
  await expect(groupTabs.getByRole('button', { name: 'Group 2 (6)' })).toBeVisible();
  await expect(groupTabs.getByRole('button', { name: 'Group 1 (6)' })).toHaveAttribute('aria-pressed', 'true');

  await groupTabs.getByRole('button', { name: 'Group 2 (6)' }).click();
  await expect(groupTabs.getByRole('button', { name: 'Group 2 (6)' })).toHaveAttribute('aria-pressed', 'true');
  await expect(wizard).toContainText('French Audio');
  await expect(wizard).not.toContainText('Japanese Audio');

  await groupTabs.getByRole('button', { name: 'Group 1 (6)' }).click();
  await expect(wizard).toContainText('Japanese Audio');

  // Toggle a subtitle track off (keep -> drop).
  const subtitleRow = wizard.getByRole('listitem').filter({ hasText: '#8' });
  const keepBox = subtitleRow.getByRole('checkbox');
  await expect(keepBox).toBeChecked();
  await keepBox.click();
  await expect(keepBox).not.toBeChecked();
  await expect(subtitleRow).toContainText('Drop this track');

  // Opus controls appear for this (applicable) module and carry preset values.
  const opusSection = wizard.getByRole('region', { name: 'Opus audio conversion' });
  await expect(opusSection).toBeVisible();
  await expect(
    wizard.getByRole('checkbox', { name: 'Convert audio tracks to Opus' }),
  ).toBeChecked();
  await expect(wizard.getByRole('combobox', { name: 'Opus bitrate' })).toHaveValue('192');

  // Step 3: Radarr/Sonarr destination, live preview, collision policy.
  await wizard.getByRole('button', { name: 'Continue' }).click();
  const destination = wizard.getByRole('region', { name: 'Destination', exact: true });
  await expect(destination).toBeVisible();
  await wizard.getByRole('button', { name: 'Movies', exact: true }).click();
  await expect(wizard).toContainText('/library/Movies');
  await expect(wizard.getByText('matches preview', { exact: true })).toBeVisible();
  await expect(wizard).toContainText('/library/Movies/Batch Show (2026)');
  await expect(wizard).toContainText('will be created');
  await expect(wizard.getByText('collision', { exact: true }).first()).toBeVisible();

  const collisionAlert = wizard.getByRole('alert');
  await expect(collisionAlert).toContainText('1 existing target found');
  await collisionAlert.getByRole('radio', { name: 'Overwrite (atomic)' }).check();
  await expect
    .poll(() => backend.previewCalls.some((call) => call.collisionPolicy === 'overwrite'))
    .toBe(true);

  // Enqueue -> confirm modal -> lands on the Queue tab.
  await wizard.getByRole('button', { name: 'Queue job' }).click();
  const confirmDialog = wizard.getByRole('dialog', { name: 'Confirm & queue job' });
  await expect(confirmDialog).toBeVisible();
  await expect(confirmDialog).toContainText('/library/Movies/Batch Show (2026)');
  await expect(confirmDialog).toContainText('will be created');
  await confirmDialog.getByRole('button', { name: 'Confirm & queue' }).click();
  await expect(page.getByRole('heading', { name: 'Queue', exact: true })).toBeVisible();
  await expect(page.getByRole('main').getByText('Remove & Filter Tracks')).toBeVisible();
  await expect(page.getByRole('main').getByText('queued', { exact: true })).toBeVisible();

  const queueButton = dock.getByRole('button', { name: /^Queue/ });
  await expect(queueButton).toContainText('1');

  const spec = backend.jobSpecs[0];
  expect(spec.module).toBe('stream_manager');
  expect(spec.video).toBe(`${SOURCE_ROOT}/Batch.Show.S01`);
  // Shared settings defaults are forwarded alongside the module's Opus config.
  expect(spec.settings).toEqual({
    auto_audio: true,
    auto_subs: true,
    enable_max_offset: false,
    max_offset: 1,
    opus_mode: 'always',
    opus_bitrate: 192,
    opus_downmix: true,
  });
  expect(spec.options.opusMode).toBe('always');
  expect(spec.options.groupSelections['0'].keep).toEqual(['1', '2', '9']);
  expect(spec.options.groupSelections['0'].singles).toEqual({ default_audio: 'eng', default_sub: 'eng' });
  expect(spec.uploads).toEqual([]);
  expect(spec.destCategory).toBe(`${DEST_ROOT}/Movies`);
  expect(spec.collisionPolicy).toBe('overwrite');
});

// --- acceptance criterion 3a: 2-input pairing with tap-to-swap -----------------

test('injection module pairs two inputs and swaps a pair on tap', async ({ page }) => {
  await page.goto('/');
  await page
    .getByRole('button', { name: 'Launch Waveform Audio Sync & Merge' })
    .click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  const sourceSection = wizard.getByRole('region', { name: 'Source' });
  await sourceSection.getByRole('button', { name: /Show S01 E01/ }).click();
  await expect(sourceSection).toContainText(`${SOURCE_ROOT}/Show.S01E01.mkv`);

  const secondSection = wizard.getByRole('region', { name: 'Second input' });
  await secondSection.getByRole('button', { name: /Show S01 E02/ }).click();

  // Episode pairing preview from POST /api/match.
  await expect(wizard).toContainText('Episode pairing');
  expect(backend.matchCalls).toEqual([
    { target: `${SOURCE_ROOT}/Show.S01E01.mkv`, source: `${SOURCE_ROOT}/Show.S01E02.mkv` },
  ]);

  const pairRow = wizard.getByRole('listitem').filter({ hasText: 'S01E01' });
  await expect(pairRow).toContainText('Target');
  await expect(pairRow).toContainText('Source');
  // Labels render uppercase via CSS; match case-insensitively.
  expect(await pairRow.innerText()).toMatch(
    /target[\s\S]*Show\.S01E01\.mkv[\s\S]*source[\s\S]*Show\.S01E02\.mkv/i,
  );

  // Unmatched matcher sources are surfaced below the pair list.
  await expect(wizard).toContainText('Unmatched');
  await expect(wizard).toContainText('Show.S01E04.mkv');

  // Tap-to-swap exchanges the SOURCE of this pair with the source of the
  // adjacent pair; targets stay bound to their own episode keys.
  await wizard.getByRole('button', { name: 'Swap pair 1' }).click();
  expect(await pairRow.innerText()).toMatch(
    /target[\s\S]*Show\.S01E01\.mkv[\s\S]*source[\s\S]*Show\.S01E03\.mkv/i,
  );
  const secondPairRow = wizard.getByRole('listitem').filter({ hasText: 'S01E02' });
  expect(await secondPairRow.innerText()).toMatch(
    /target[\s\S]*Show\.S01E02\.mkv[\s\S]*source[\s\S]*Show\.S01E02\.mkv/i,
  );
});

// --- acceptance criterion 3b: subtitle sources for sync_subs -------------------

test('sync_subs accepts a phone subtitle upload and an OpenSubtitles search result', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Launch Sync Subtitle Files to Audio' }).click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  await wizard
    .getByRole('region', { name: 'Source' })
    .getByRole('button', { name: /Show S01 E01/ })
    .click();

  const subtitleSection = wizard.getByRole('region', { name: 'Subtitle input' });

  // Mounted subtitle file channel: navigate to /downloads/Subs and pick the .srt.
  await subtitleSection.getByRole('button', { name: /Subs/ }).click();
  await subtitleSection.getByRole('button', { name: /batch\.eng\.srt/ }).click();
  await expect(subtitleSection.getByText('mount', { exact: true })).toBeVisible();

  // Phone upload channel: multipart POST /api/subtitles/upload with a .srt.
  await subtitleSection.getByRole('button', { name: 'Upload from phone' }).click();
  await page.setInputFiles('input[type="file"]', {
    name: 'batch.eng.srt',
    mimeType: 'application/x-subrip',
    buffer: Buffer.from('1\n00:00:01,000 --> 00:00:02,000\nHello\n'),
  });
  await expect(subtitleSection.getByText('upload', { exact: true })).toBeVisible();
  expect(backend.uploadCalls).toHaveLength(1);
  expect(backend.uploadCalls[0]).toMatch(/^multipart\/form-data/);

  // OpenSubtitles channel: search modal section + download.
  await subtitleSection.getByRole('button', { name: 'OpenSubtitles' }).click();
  await subtitleSection.getByLabel('Search query').fill('Batch Show');
  await subtitleSection.getByRole('button', { name: 'Search', exact: true }).click();
  await expect(subtitleSection).toContainText('Batch.Show.S01.1080p.WEB-DL.eng.srt');
  expect(backend.searchCalls).toEqual([
    { query: 'Batch Show', filePath: `${SOURCE_ROOT}/Show.S01E01.mkv` },
  ]);

  await subtitleSection.getByRole('button', { name: 'Get', exact: true }).click();
  await expect(subtitleSection.getByText('opensubtitles', { exact: true })).toBeVisible();
  expect(backend.downloadCalls).toEqual([{ fileId: 'os-1', subFormat: 'srt' }]);
});

// --- acceptance criterion 4: in-place review modules ---------------------------

test('set_default edits track flags in Step 2 and reviews in-place without a destination picker', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Launch Set Default & Forced Flags' }).click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  await wizard
    .getByRole('region', { name: 'Source' })
    .getByRole('button', { name: /Show S01 E01/ })
    .click();

  // Opus controls are not applicable to this module.
  await expect(wizard.getByRole('region', { name: 'Opus audio conversion' })).toHaveCount(0);

  await wizard.getByRole('button', { name: 'Continue' }).click();
  const flags = wizard.getByRole('region', { name: 'Default and forced flags' });
  await expect(flags).toBeVisible();
  await flags.getByRole('combobox', { name: 'Default audio track' }).selectOption('1');
  await flags.getByRole('combobox', { name: 'Default subtitle track' }).selectOption('8');
  await flags.getByRole('combobox', { name: 'Forced subtitle track' }).selectOption('9');

  await wizard.getByRole('button', { name: 'Continue' }).click();
  // Step 3 is an in-place Review: no destination folder picker.
  await expect(wizard).toContainText('3. Review');
  const review = wizard.getByRole('region', { name: 'Review' });
  await expect(review).toContainText('Files are modified in-place');
  const configuredFlags = wizard.getByRole('region', { name: 'Configured flags' });
  await expect(configuredFlags).toContainText('Default audio track');
  await expect(configuredFlags.getByText('#1', { exact: true })).toBeVisible();
  await expect(configuredFlags.getByText('#8', { exact: true })).toBeVisible();
  await expect(configuredFlags.getByText('#9', { exact: true })).toBeVisible();
  await expect(wizard.getByRole('region', { name: 'Destination category' })).toHaveCount(0);

  await wizard.getByRole('button', { name: 'Queue job' }).click();
  const confirmDialog = wizard.getByRole('dialog', { name: 'Confirm & queue job' });
  await expect(confirmDialog).toBeVisible();
  await expect(confirmDialog).toContainText('In-place edit');
  await confirmDialog.getByRole('button', { name: 'Confirm & queue' }).click();
  const spec = backend.jobSpecs[0];
  expect(spec.module).toBe('set_default');
  expect(spec.video).toBe(`${SOURCE_ROOT}/Show.S01E01.mkv`);
  expect(spec.output).toBe('');
  expect(spec.options.groupSelections['0'].singles).toEqual({
    default_audio: '1',
    default_sub: '8',
    forced_sub: '9',
  });
});

test('edit_metadata edits track metadata in Step 2 and reviews the edits in-place', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Launch Edit Track Metadata (Batch)' }).click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  await wizard
    .getByRole('region', { name: 'Source' })
    .getByRole('button', { name: /Show S01 E01/ })
    .click();
  await wizard.getByRole('button', { name: 'Continue' }).click();

  const subtitleRow = wizard.getByRole('listitem').filter({ hasText: '#8' });
  await subtitleRow.getByLabel('Language code').fill('spa');
  await subtitleRow.getByLabel('Track name').fill('Spanish dub');

  await wizard.getByRole('button', { name: 'Continue' }).click();
  await expect(wizard).toContainText('3. Review');
  const edits = wizard.getByRole('region', { name: 'Configured metadata edits' });
  await expect(edits).toContainText('#8');
  await expect(edits).toContainText('spa');
  await expect(edits).toContainText('Spanish dub');
  await expect(wizard.getByRole('region', { name: 'Destination category' })).toHaveCount(0);
});

// --- review-gap coverage: 2-input enqueue, job_log streaming, settings persistence

test('injection enqueues both inputs with shared settings defaults and toggled import booleans', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Launch Waveform Audio Sync & Merge' }).click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  await wizard
    .getByRole('region', { name: 'Source' })
    .getByRole('button', { name: /Show S01 E01/ })
    .click();
  await wizard
    .getByRole('region', { name: 'Second input' })
    .getByRole('button', { name: /Show S01 E02/ })
    .click();

  // Step 2 renders the injection sync/import confirmations; the batch track
  // selectors probe the SECONDARY input's analyzed tracks (enabled once the
  // secondary analysis lands). The injection module has no reference-audio
  // selector: the backend never prompts for one.
  await wizard.getByRole('button', { name: 'Continue' }).click();
  const options = wizard.getByRole('region', { name: 'Sync and import options' });
  await expect(options).toBeVisible();
  await expect(
    options.getByRole('checkbox', { name: 'Import audio from the source' }),
  ).toBeChecked();
  await expect(
    wizard.getByRole('combobox', { name: /Reference audio track/ }),
  ).toHaveCount(0);
  const targetAudioSelect = wizard.getByRole('combobox', {
    name: 'Target audio track',
  });
  await expect(targetAudioSelect).toBeVisible();
  await expect(targetAudioSelect).toBeEnabled();
  const targetSubSelect = wizard.getByRole('combobox', {
    name: 'Target subtitle track',
  });
  await expect(targetSubSelect).toBeVisible();
  await expect(targetSubSelect).toBeEnabled();

  // Toggle one boolean off so the change is recorded in groupSelections.
  await options.getByRole('checkbox', { name: 'Import audio from the source' }).uncheck();

  await wizard.getByRole('button', { name: 'Continue' }).click();
  await wizard.getByRole('button', { name: 'Movies', exact: true }).click();
  await wizard.getByRole('button', { name: 'Queue job' }).click();
  const confirmDialog = wizard.getByRole('dialog', { name: 'Confirm & queue job' });
  await expect(confirmDialog).toBeVisible();
  await confirmDialog.getByRole('button', { name: 'Confirm & queue' }).click();

  const spec = backend.jobSpecs[0];
  expect(spec.module).toBe('injection');
  expect(spec.video).toBe(`${SOURCE_ROOT}/Show.S01E01.mkv`);
  // The secondary input travels as `sub`; no managed uploads for mounted files.
  expect(spec.sub).toBe(`${SOURCE_ROOT}/Show.S01E02.mkv`);
  expect(spec.uploads).toEqual([]);
  expect(spec.settings).toEqual({
    auto_audio: true,
    auto_subs: true,
    enable_max_offset: false,
    max_offset: 1,
    opus_mode: 'off',
    opus_bitrate: 128,
    opus_downmix: true,
  });
  expect(spec.options.groupSelections['0'].booleans).toEqual({ import_audio: false });
});

test('live job_log frames append to the running job console', async ({ page }) => {
  backend.jobs = [RUNNING_JOB];
  await page.goto('/');

  const dock = page.getByRole('navigation', { name: 'Primary' });
  await dock.getByRole('button', { name: /^Queue/ }).click();
  const runningSection = page.getByRole('region', { name: 'Running jobs' });
  const logToggle = runningSection.getByRole('button', { name: /Show log|Hide log/ });
  await logToggle.click();
  await expect(runningSection).toContainText('mkvmerge v102 (Little Houses) 64-bit');

  // Broadcast a live log frame the same way the backend would, once the
  // event socket has connected.
  await expect
    .poll(() => backend.sockets.length)
    .toBeGreaterThan(0);
  const frame = JSON.stringify({
    type: 'job_log',
    job_id: 'run-1',
    line: '[ffsubsync] aligning Batch.Show.S01E03.mkv',
  });
  for (const socket of backend.sockets) {
    socket.send(frame);
  }

  await expect(runningSection).toContainText('[ffsubsync] aligning Batch.Show.S01E03.mkv');
});

test('SettingsTab persists toggled defaults, forwards the offset step, and confirms the save', async ({ page }) => {
  await page.goto('/');
  const dock = page.getByRole('navigation', { name: 'Primary' });
  await dock.getByRole('button', { name: 'Settings', exact: true }).click();

  const main = page.getByRole('main');
  await expect(main.getByRole('switch', { name: 'Automatic audio sync' })).toBeChecked();
  await expect(main.getByRole('switch', { name: 'Opus downmix to stereo' })).toBeChecked();
  await expect(main.getByLabel('Maximum offset (seconds)')).toHaveAttribute('step', '1');

  await main.getByRole('switch', { name: 'Automatic audio sync' }).uncheck();
  await main.getByRole('button', { name: 'Save settings' }).click();

  await expect
    .poll(() => backend.settings.auto_audio)
    .toBe(false);
  await expect(main).toContainText('Settings saved.');
  expect(backend.apiCalls.some((call) => call === 'PUT /api/settings')).toBe(true);
});

// --- acceptance criterion 5: queue lifecycle and Delete source confirmation ----

test('running job shows progress hairline and badge, stops on demand, and Delete source requires native confirmation', async ({ page }) => {
  backend.jobs = [RUNNING_JOB, COMPLETED_JOB];
  await page.goto('/');

  const dock = page.getByRole('navigation', { name: 'Primary' });
  const queueButton = dock.getByRole('button', { name: /^Queue/ });

  // 2px hairline progress bar along the header + Queue badge.
  const hairline = page.getByRole('progressbar', { name: 'Active job progress' });
  await expect(hairline).toBeVisible();
  await expect(hairline).toHaveAttribute('aria-valuenow', '42');
  const hairlineBox = await hairline.boundingBox();
  expect(Math.round(hairlineBox.height)).toBe(2);
  await expect(queueButton).toContainText('1');

  await queueButton.click();
  const runningSection = page.getByRole('region', { name: 'Running jobs' });
  await expect(runningSection).toBeVisible();
  await expect(runningSection.getByRole('progressbar', { name: 'Job progress' })).toHaveAttribute(
    'aria-valuenow',
    '42',
  );
  await expect(runningSection).toContainText('42%');
  await expect(runningSection).toContainText('Batch.Show.S01E03.mkv');

  // Expand the console log.
  // The toggle flips to "Hide log" once expanded, so match either label.
  const logToggle = runningSection.getByRole('button', { name: /Show log|Hide log/ });
  await logToggle.click();
  await expect(logToggle).toHaveAttribute('aria-expanded', 'true');
  await expect(runningSection).toContainText('mkvmerge v102 (Little Houses) 64-bit');

  // Stop task -> cancel request + job leaves the active set.
  await runningSection.getByRole('button', { name: 'Stop task' }).click();
  expect(backend.cancelCalls).toEqual(['run-1']);
  await expect(page.getByRole('progressbar', { name: 'Active job progress' })).toHaveCount(0);
  await expect(queueButton).not.toContainText('1');
  await expect(page.getByRole('region', { name: 'Running jobs' })).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Job history' })).toContainText('cancelled');

  // Delete source on a completed job opens a native <dialog> confirmation.
  const history = page.getByRole('region', { name: 'Job history' });
  const deleteButton = history.getByRole('button', { name: 'Delete source' });
  await expect(deleteButton).toBeVisible();
  await deleteButton.click();

  const dialog = page.getByRole('dialog', { name: 'Delete source confirmation' });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(`${SOURCE_ROOT}/Show.S01E01.mkv`);

  // Cancel must not issue the delete request.
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  expect(backend.deleteSourceCalls).toHaveLength(0);

  // Confirm must POST /api/fs/delete-source with confirmed: true.
  await deleteButton.click();
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Delete' }).click();
  expect(backend.deleteSourceCalls).toEqual([
    { path: `${SOURCE_ROOT}/Show.S01E01.mkv`, confirmed: true },
  ]);
  await expect(dialog).toBeHidden();
  await expect(deleteButton).toHaveCount(0);
});

// --- acceptance criterion 6: password login flow -------------------------------

test('LoginView blocks the app until the password login succeeds', async ({ page }) => {
  backend.authRequired = true;
  backend.authenticated = false;
  await page.goto('/');

  // The shell (dock + workspace) is blocked behind the login screen.
  await expect(page.getByRole('navigation', { name: 'Primary' })).toHaveCount(0);
  await expect(page.getByRole('heading', { name: 'SyncForge' })).toBeVisible();
  const password = page.getByLabel('Password');
  await expect(password).toBeVisible();
  await expect(page.getByRole('button', { name: 'Sign in' })).toBeDisabled();

  // No workspace APIs are called before authentication.
  expect(backend.apiCalls.some((call) => call.startsWith('GET /api/health'))).toBe(false);

  // Wrong password shows the inline error.
  await password.fill('wrong-password');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.locator('body')).toContainText('Incorrect password. Try again.');
  await expect(page.getByRole('navigation', { name: 'Primary' })).toHaveCount(0);

  // Correct password unlocks the workspace.
  await password.fill(LOGIN_PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('navigation', { name: 'Primary' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Processing Modules' })).toBeVisible();
  await expect
    .poll(() => backend.apiCalls.some((call) => call.startsWith('GET /api/health')))
    .toBe(true);
});

// --- MAT-48: header brand button navigates home from every tab ---------------

test('header brand button returns to the Modules home from Files, Queue, and Settings', async ({ page }) => {
  await page.goto('/');
  const dock = page.getByRole('navigation', { name: 'Primary' });
  const brand = page.getByRole('button', { name: /syncforge home/i });
  await expect(brand).toBeVisible();

  for (const [tab, title] of [
    ['Files', 'Files'],
    ['Queue', 'Queue'],
    ['Settings', 'Settings'],
  ]) {
    await dock.getByRole('button', { name: tab, exact: true }).click();
    await expect(page.getByRole('main').getByRole('heading', { name: title, exact: true })).toBeVisible();

    await brand.click();
    await expect(
      page.getByRole('main').getByRole('heading', { name: 'Processing Modules', exact: true }),
    ).toBeVisible();
    await expect(dock.getByRole('button', { name: 'Modules', exact: true })).toHaveAttribute(
      'aria-current',
      'page',
    );
  }
});

// --- MAT-48: text size option applies, persists, and never overflows ----------

test('text size 130% and 145% scale text immediately, persist across reload, and keep zero overflow at 375x812', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  // Seed the running long-filename job so the 145% pass exercises the Queue
  // tab's worst-case layout (it survives the reload below via the mock state).
  backend.jobs = [LONG_NAME_RUNNING_JOB];
  await page.goto('/');
  const dock = page.getByRole('navigation', { name: 'Primary' });

  const baseFontSize = await page.evaluate(() =>
    parseFloat(getComputedStyle(document.body).fontSize),
  );

  await dock.getByRole('button', { name: 'Settings', exact: true }).click();
  const group = page.getByRole('group', { name: 'Text size' });
  await expect(group).toBeVisible();
  await expect(group.getByRole('button', { name: '100%', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  // 130%: the computed body font-size grows immediately (no save step).
  await group.getByRole('button', { name: '130%', exact: true }).click();
  await expect(group.getByRole('button', { name: '130%', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect
    .poll(() => page.evaluate(() => parseFloat(getComputedStyle(document.body).fontSize)))
    .toBeGreaterThan(baseFontSize);
  await expect(page.locator('html')).toHaveAttribute('data-text-scale', '130');

  // Persistence: a full reload restores the saved scale from localStorage.
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-text-scale', '130');
  await expect
    .poll(() => page.evaluate(() => parseFloat(getComputedStyle(document.body).fontSize)))
    .toBeGreaterThan(baseFontSize);
  await dock.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(
    page.getByRole('group', { name: 'Text size' }).getByRole('button', { name: '130%', exact: true }),
  ).toHaveAttribute('aria-pressed', 'true');

  // 145%: scaled text must still fit the 375px viewport on every tab, with
  // the long-filename running job active. Both the document and the scrolling
  // workspace must stay within their visible width.
  await page
    .getByRole('group', { name: 'Text size' })
    .getByRole('button', { name: '145%', exact: true })
    .click();
  await expect(page.locator('html')).toHaveAttribute('data-text-scale', '145');

  for (const [tab, title] of [
    ['Files', 'Files'],
    ['Modules', 'Processing Modules'],
    ['Queue', 'Queue'],
    ['Settings', 'Settings'],
  ]) {
    // Prefix match: the running job adds a badge, making the dock button's
    // accessible name "Queue 1" instead of "Queue".
    await dock.getByRole('button', { name: new RegExp(`^${tab}`) }).click();
    await expect(page.getByRole('main').getByRole('heading', { name: title, exact: true })).toBeVisible();
    const overflow = await page.evaluate(() => {
      const main = document.querySelector('main.workspace');
      return {
        document: document.documentElement.scrollWidth - window.innerWidth,
        workspace: main.scrollWidth - main.clientWidth,
      };
    });
    expect(
      overflow.document,
      `no horizontal overflow on the ${tab} tab at 145% text scale`,
    ).toBeLessThanOrEqual(0);
    expect(
      overflow.workspace,
      `no workspace overflow on the ${tab} tab at 145% text scale`,
    ).toBeLessThanOrEqual(0);
  }
});

// --- MAT-48: shell fills the viewport edge-to-edge ----------------------------

test('shell fills the viewport edge-to-edge with the dock flush to the bottom', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/');

  // The shell renders only after the auth/status fetch resolves.
  await expect(page.getByRole('navigation', { name: 'Primary' })).toBeVisible();

  const metrics = await page.evaluate(() => {
    const dock = document.querySelector('nav[aria-label="Primary"]');
    const shell = dock.parentElement;
    const shellRect = shell.getBoundingClientRect();
    const dockRect = dock.getBoundingClientRect();
    return {
      shellTop: shellRect.top,
      shellBottom: shellRect.bottom,
      dockBottom: dockRect.bottom,
      innerWidth: window.innerWidth,
      innerHeight: window.innerHeight,
    };
  });

  expect(metrics.shellTop).toBe(0);
  expect(Math.round(metrics.shellBottom)).toBe(metrics.innerHeight);
  expect(Math.round(metrics.dockBottom)).toBe(metrics.innerHeight);
  expect(Math.round(metrics.shellBottom) - Math.round(metrics.dockBottom)).toBe(0);
});

test('new category is staged without calling mkdir until confirmed in the final dialog', async ({
  page,
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Launch Remove & Filter Tracks' }).click();

  const wizard = page.getByRole('region', { name: 'Workflow wizard' });
  await wizard.getByRole('button', { name: /Show\.S01E01\.mkv/ }).click();
  await wizard.getByRole('button', { name: 'Continue' }).click();
  await wizard.getByRole('button', { name: 'Continue' }).click();

  const catInput = wizard.getByRole('textbox', { name: 'New category name' });
  await catInput.fill('Anime');
  await wizard.getByRole('button', { name: 'New category' }).click();

  // Category is staged with "(new)" and "will be created", never created on disk yet.
  await expect(wizard.getByRole('button', { name: 'Anime (new)' })).toBeVisible();
  await expect(wizard.getByText('will be created').first()).toBeVisible();
  expect(backend.apiCalls).not.toContain('POST /api/fs/mkdir');

  // Open confirmation dialog, cancel first -> nothing is enqueued.
  await wizard.getByRole('button', { name: 'Queue job' }).click();
  const confirmDialog = wizard.getByRole('dialog', { name: 'Confirm & queue job' });
  await expect(confirmDialog).toBeVisible();
  await expect(confirmDialog).toContainText('/library/Anime');
  await expect(confirmDialog).toContainText('Folders that will be created');
  await confirmDialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(confirmDialog).toHaveCount(0);
  expect(backend.jobSpecs).toHaveLength(0);

  // Confirm -> job is enqueued with the staged destCategory, still no mkdir call.
  await wizard.getByRole('button', { name: 'Queue job' }).click();
  await confirmDialog.getByRole('button', { name: 'Confirm & queue' }).click();
  await expect.poll(() => backend.jobSpecs.length).toBe(1);
  expect(backend.jobSpecs[0].destCategory).toBe('/library/Anime');
  expect(backend.apiCalls).not.toContain('POST /api/fs/mkdir');
});

test('desktop layout uses a left navigation rail, centered wizard dialog, and stable brand button', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/');

  const nav = page.getByRole('navigation', { name: 'Primary' });
  const main = page.getByRole('main');
  await expect(nav).toBeVisible();
  await expect(main).toBeVisible();

  const navBox = await nav.boundingBox();
  const mainBox = await main.boundingBox();
  expect(navBox.width).toBeLessThanOrEqual(260);
  expect(mainBox.x).toBeGreaterThanOrEqual(navBox.x + navBox.width - 2);

  // Brand button hugs its content instead of spanning the whole header.
  const brandBtn = page.getByRole('button', { name: 'SyncForge home' });
  const brandBox = await brandBtn.boundingBox();
  expect(brandBox.width).toBeLessThan(260);

  // Open wizard -> centered modal card narrower than the viewport.
  await page.getByRole('button', { name: 'Launch Remove & Filter Tracks' }).click();
  const wizardPanel = page.locator('.wizard-panel');
  await expect(wizardPanel).toBeVisible();
  const panelBox = await wizardPanel.boundingBox();
  expect(panelBox.width).toBeLessThan(1200);
  expect(panelBox.x).toBeGreaterThan(100);

  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBe(0);
});

test('clear history removes finished jobs without deleting source files', async ({ page }) => {
  backend.jobs = [RUNNING_JOB, COMPLETED_JOB];
  await page.goto('/');

  const nav = page.getByRole('navigation', { name: 'Primary' });
  await nav.getByRole('button', { name: /^Queue/ }).click();

  await expect(page.getByRole('region', { name: 'Running jobs' })).toBeVisible();
  const history = page.getByRole('region', { name: 'Job history' });
  await expect(history).toBeVisible();

  await history.getByRole('button', { name: 'Clear history' }).click();

  await expect(history).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Running jobs' })).toBeVisible();
  expect(backend.apiCalls).toContain('DELETE /api/jobs/history');
  expect(backend.deleteSourceCalls).toHaveLength(0);
});