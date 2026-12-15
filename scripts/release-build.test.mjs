import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

function extractBashStep(workflow, stepName) {
  const step = workflow.split(`    - name: ${stepName}`)[1]?.split('\n    - name:')[0];
  const run = step?.split('      run: |')[1]?.trimEnd().split('\n').slice(1)
    .map(line => line.slice(8)).join('\n');
  assert.ok(run, `Workflow step "${stepName}" must expose a Bash run block`);
  return run;
}

function substituteRunnerVars(script, { runnerOs, arch, osLabel }) {
  return script
    .replaceAll('${{ runner.os }}', runnerOs)
    .replaceAll('${{ matrix.arch }}', arch)
    .replaceAll('${{ matrix.os_label }}', osLabel);
}

async function runWorkflowBuildAndPackage(t, { runnerOs, arch, osLabel }) {
  const directory = await mkdtemp(path.join(tmpdir(), `syncforge-release-${osLabel}-`));
  t.after(() => rm(directory, { recursive: true, force: true }));

  const tauriConf = await readFile(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8');
  const { version } = JSON.parse(tauriConf);
  await mkdir(path.join(directory, 'src-tauri'), { recursive: true });
  await writeFile(path.join(directory, 'src-tauri/tauri.conf.json'), JSON.stringify({ version }));

  const workflow = await readFile(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  const buildRun = substituteRunnerVars(
    extractBashStep(workflow, 'Build Tauri application and standalone syncforge-cli'),
    { runnerOs, arch, osLabel },
  );
  const packageRun = substituteRunnerVars(
    extractBashStep(workflow, 'Package executables and signed update bundles'),
    { runnerOs, arch, osLabel },
  );

  const harness = `
set -euo pipefail
npx() {
  if [[ "$*" == *"tauri build"* ]]; then
    if [[ "$*" == *"--target aarch64-apple-darwin"* ]]; then
      mkdir -p target/aarch64-apple-darwin/release/bundle/macos/SyncForge.app/Contents/MacOS
      printf 'arm64 GUI\\n' > target/aarch64-apple-darwin/release/bundle/macos/SyncForge.app/Contents/MacOS/SyncForge
      printf 'arm64 app archive\\n' > target/aarch64-apple-darwin/release/bundle/macos/SyncForge.app.tar.gz
      printf 'arm64 app sig\\n' > target/aarch64-apple-darwin/release/bundle/macos/SyncForge.app.tar.gz.sig
    elif [[ "$*" == *"--bundles nsis"* ]]; then
      mkdir -p target/release/bundle/nsis
      printf 'win GUI\\n' > target/release/SyncForge.exe
      printf 'win setup\\n' > target/release/bundle/nsis/SyncForge_${version}_${arch}-setup.exe
      printf 'win setup sig\\n' > target/release/bundle/nsis/SyncForge_${version}_${arch}-setup.exe.sig
    elif [[ "$*" == *"--bundles appimage,deb,rpm"* ]]; then
      mkdir -p target/release/bundle/appimage target/release/bundle/deb target/release/bundle/rpm
      printf 'linux GUI\\n' > target/release/SyncForge
      printf 'linux appimage\\n' > target/release/bundle/appimage/SyncForge_${version}.AppImage
      printf 'linux appimage sig\\n' > target/release/bundle/appimage/SyncForge_${version}.AppImage.sig
      printf 'linux deb\\n' > target/release/bundle/deb/SyncForge_${version}.deb
      printf 'linux rpm\\n' > target/release/bundle/rpm/SyncForge-${version}-1.rpm
    else
      echo "Unexpected tauri build args: $*" >&2; return 1
    fi
  else
    echo "Unexpected npx invocation: $*" >&2; return 1
  fi
}
cargo() {
  if [[ "$*" == *"--target aarch64-apple-darwin"* ]]; then
    mkdir -p target/aarch64-apple-darwin/release
    printf 'standalone macos cli\\n' > target/aarch64-apple-darwin/release/syncforge-cli
  elif [[ "${runnerOs}" == "Windows" ]]; then
    mkdir -p target/release
    printf 'standalone win cli\\n' > target/release/syncforge-cli.exe
  else
    mkdir -p target/release
    printf 'standalone linux cli\\n' > target/release/syncforge-cli
  fi
}
codesign() {
  printf 'codesign %s\\n' "$*" >> codesign.log
}
ditto() {
  local dest="\${@: -1}"
  printf 'mac app zip\\n' > "$dest"
}
lipo() {
  echo "lipo must not be called" >&2; return 1
}
`;

  const bash = process.platform === 'win32' ? 'C:/Program Files/Git/bin/bash.exe' : 'bash';
  const result = spawnSync(bash, ['--noprofile', '--norc', '-c', `${harness}\n${buildRun}\n${packageRun}`], {
    cwd: directory,
    env: {
      ...process.env,
      TAURI_SIGNING_PRIVATE_KEY: 'test-signing-key',
      GITHUB_REF_NAME: `v${version}`,
    },
    encoding: 'utf8',
  });
  assert.equal(result.status, 0, result.stderr || result.error?.message);

  const distFiles = (await readdir(path.join(directory, 'dist'))).sort();
  return { directory, version, distFiles };
}

test('tauri.conf.json includes app, nsis, deb, rpm, and appimage bundle targets', async () => {
  const conf = JSON.parse(await readFile(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
  for (const target of ['app', 'nsis', 'deb', 'rpm', 'appimage']) {
    assert.ok(conf.bundle.targets.includes(target), `Missing bundle target: ${target}`);
  }
});

test('release workflow defines 5-target matrix and drops macOS x86_64 and lipo', async () => {
  const workflow = await readFile(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  for (const needle of ['windows-latest', 'windows-11-arm', 'ubuntu-22.04', 'ubuntu-22.04-arm', 'macos-latest']) {
    assert.ok(workflow.includes(needle), `Missing runner in release.yml: ${needle}`);
  }
  assert.equal(workflow.includes('x86_64-apple-darwin'), false, 'release.yml must not reference x86_64-apple-darwin');
  assert.equal(workflow.includes('universal-apple-darwin'), false, 'release.yml must not reference universal-apple-darwin');
  assert.equal(/\blipo\b/.test(workflow), false, 'release.yml must not invoke lipo');
});

for (const arch of ['x64', 'arm64']) {
  test(`Linux ${arch} release produces AppImage+.sig, deb, rpm, and CLI tarball with no bare GUI binary`, async t => {
    const { version, distFiles } = await runWorkflowBuildAndPackage(t, {
      runnerOs: 'Linux',
      arch,
      osLabel: `Linux-${arch}`,
    });
    assert.deepEqual(distFiles, [
      `SyncForge-Linux-${arch}-${version}.AppImage`,
      `SyncForge-Linux-${arch}-${version}.AppImage.sig`,
      `SyncForge-Linux-${arch}-${version}.deb`,
      `SyncForge-Linux-${arch}-${version}.rpm`,
      `syncforge-cli-Linux-${arch}-${version}.tar.gz`,
    ].sort());
  });

  test(`Windows ${arch} release produces setup.exe+.sig, portable.exe, and CLI exe`, async t => {
    const { version, distFiles } = await runWorkflowBuildAndPackage(t, {
      runnerOs: 'Windows',
      arch,
      osLabel: `Windows-${arch}`,
    });
    assert.deepEqual(distFiles, [
      `SyncForge-Windows-${arch}-${version}-portable.exe`,
      `SyncForge-Windows-${arch}-${version}-setup.exe`,
      `SyncForge-Windows-${arch}-${version}-setup.exe.sig`,
      `syncforge-cli-Windows-${arch}-${version}.exe`,
    ].sort());
  });
}

test('macOS AppleSilicon release packages aarch64-apple-darwin only and verifies codesign', async t => {
  const { directory, version, distFiles } = await runWorkflowBuildAndPackage(t, {
    runnerOs: 'macOS',
    arch: 'AppleSilicon',
    osLabel: 'macOS-AppleSilicon',
  });
  assert.deepEqual(distFiles, [
    `SyncForge-macOS-AppleSilicon-${version}-app.zip`,
    `SyncForge-macOS-AppleSilicon-${version}.tar.gz`,
    `SyncForge-macOS-AppleSilicon-${version}.tar.gz.sig`,
    `syncforge-cli-macOS-AppleSilicon-${version}.tar.gz`,
  ].sort());
  const codesignLog = await readFile(path.join(directory, 'codesign.log'), 'utf8');
  assert.match(codesignLog, /codesign --verify --deep --strict .*aarch64-apple-darwin.*SyncForge\.app/);
});
