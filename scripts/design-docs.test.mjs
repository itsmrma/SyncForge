import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '..');
const designDir = path.join(rootDir, 'design', 'v1');

const REQUIRED_DOCS = [
  '00-project-specification.md',
  '01-open-questions-and-answers.md',
  '02-requirements.md',
  '03-adr-definition.md',
  '04-architecture.md',
  '05-data-model.md',
  '06-contracts.md',
  '07-software-design.md',
  '08-implementation-plan.md',
];

const REQUIRED_ADRS = [
  'ADR-0001.md',
  'ADR-0002.md',
  'ADR-0003.md',
  'ADR-0004.md',
  'ADR-0005.md',
  'ADR-0006.md',
  'ADR-0007.md',
];

function listMarkdownFiles(dir) {
  const results = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...listMarkdownFiles(full));
    } else if (entry.isFile() && entry.name.endsWith('.md')) {
      results.push(full);
    }
  }
  return results.sort();
}

function readDesignFile(relPath) {
  return fs.readFileSync(path.join(designDir, relPath), 'utf8');
}

test('design/v1 contains all required project design documents and ADRs', () => {
  for (const doc of REQUIRED_DOCS) {
    const full = path.join(designDir, doc);
    assert.ok(fs.existsSync(full), `Missing required design document: design/v1/${doc}`);
  }
  for (const adr of REQUIRED_ADRS) {
    const full = path.join(designDir, 'adr', adr);
    assert.ok(fs.existsSync(full), `Missing required ADR: design/v1/adr/${adr}`);
  }
});

test('Mermaid diagrams contain zero requirement, contract, ADR, or section identifiers', () => {
  const forbiddenPatterns = [
    /\b(?:FR|QR|CON|ASM|OUT)-\d+\b/,
    /\bC-\d+\b/,
    /\bADR-\d{4}\b/,
    /\b(?:SPEC|OQ|REQ|ADRD)\.\d+/,
  ];

  for (const file of listMarkdownFiles(designDir)) {
    const rel = path.relative(rootDir, file);
    const content = fs.readFileSync(file, 'utf8');
    const mermaidBlocks = [...content.matchAll(/```mermaid\r?\n([\s\S]*?)```/g)];
    for (const [idx, match] of mermaidBlocks.entries()) {
      const block = match[1];
      for (const pattern of forbiddenPatterns) {
        const hit = block.match(pattern);
        assert.equal(
          hit,
          null,
          `${rel} mermaid block #${idx + 1} contains forbidden identifier "${hit?.[0]}"`
        );
      }
    }
  }
});

test('design/v1 documents only reference earlier documents (backward-only)', () => {
  const linkRegex = /\[[^\]]*\]\(([^)#\s]+)(?:#[^)\s]*)?\)/g;

  for (const doc of REQUIRED_DOCS) {
    const docNum = Number.parseInt(doc.slice(0, 2), 10);
    const content = readDesignFile(doc);
    for (const match of content.matchAll(linkRegex)) {
      const target = match[1];
      if (target.startsWith('http://') || target.startsWith('https://')) continue;
      const base = path.basename(target);
      const numMatch = base.match(/^(\d{2})-/);
      if (numMatch) {
        const targetNum = Number.parseInt(numMatch[1], 10);
        assert.ok(
          targetNum < docNum,
          `design/v1/${doc} has non-backward link to "${target}"`
        );
      }
      if (target.startsWith('adr/') && docNum < 3) {
        assert.fail(`design/v1/${doc} links forward to ADR "${target}"`);
      }
    }
  }

  for (const adr of REQUIRED_ADRS) {
    const adrNum = Number.parseInt(adr.slice(4, 8), 10);
    const content = readDesignFile(path.join('adr', adr));
    for (const match of content.matchAll(linkRegex)) {
      const target = match[1];
      if (target.startsWith('http://') || target.startsWith('https://')) continue;
      const base = path.basename(target);
      const numMatch = base.match(/^(\d{2})-/);
      if (numMatch) {
        const targetNum = Number.parseInt(numMatch[1], 10);
        assert.ok(
          targetNum <= 3,
          `design/v1/adr/${adr} links forward to "${target}" (ADRs may only reference 00..03)`
        );
      }
      const adrMatch = base.match(/^ADR-(\d{4})\.md$/);
      if (adrMatch) {
        const targetAdrNum = Number.parseInt(adrMatch[1], 10);
        assert.ok(
          targetAdrNum < adrNum,
          `design/v1/adr/${adr} links forward to "${target}"`
        );
      }
    }
  }
});

test('every FR and QR in 02-requirements.md is traced in 04-architecture.md and 08-implementation-plan.md', () => {
  const reqContent = readDesignFile('02-requirements.md');
  const archContent = readDesignFile('04-architecture.md');
  const planContent = readDesignFile('08-implementation-plan.md');

  const reqIds = [...reqContent.matchAll(/^\|\s*((?:FR|QR)-\d{2})\s*\|/gm)].map((m) => m[1]);
  assert.ok(reqIds.length >= 15, `Expected at least 15 FR/QR IDs, found ${reqIds.length}`);

  for (const id of reqIds) {
    assert.ok(archContent.includes(id), `Requirement ${id} is missing from 04-architecture.md`);
    assert.ok(planContent.includes(id), `Requirement ${id} is missing from 08-implementation-plan.md`);
  }
});

test('every open point in 02-requirements.md section 7 is addressed in 03-adr-definition.md', () => {
  const reqContent = readDesignFile('02-requirements.md');
  const adrdContent = readDesignFile('03-adr-definition.md');

  const section7 = reqContent.split('## 7. Open Points for the Design')[1] || '';
  const openPoints = [...section7.matchAll(/^\|\s*(7\.\d+)\s*\|/gm)].map((m) => m[1]);
  assert.ok(openPoints.length >= 5, `Expected at least 5 open points, found ${openPoints.length}`);

  for (const point of openPoints) {
    assert.ok(
      adrdContent.includes(`REQ.${point}`),
      `Open point REQ.${point} is missing from 03-adr-definition.md`
    );
  }
});

test('every contract C-xx in 06-contracts.md is referenced in 07-software-design.md or 08-implementation-plan.md', () => {
  const ctrContent = readDesignFile('06-contracts.md');
  const swdContent = readDesignFile('07-software-design.md');
  const planContent = readDesignFile('08-implementation-plan.md');

  const contractIds = [...new Set([...ctrContent.matchAll(/\b(C-\d{2})\b/g)].map((m) => m[1]))];
  assert.ok(contractIds.length >= 10, `Expected at least 10 contracts, found ${contractIds.length}`);

  for (const id of contractIds) {
    assert.ok(
      swdContent.includes(id) || planContent.includes(id),
      `Contract ${id} is not referenced in 07-software-design.md or 08-implementation-plan.md`
    );
  }
});

test('README.md and AGENTS.md point to design/v1/', () => {
  const readme = fs.readFileSync(path.join(rootDir, 'README.md'), 'utf8');
  const agents = fs.readFileSync(path.join(rootDir, 'AGENTS.md'), 'utf8');
  assert.ok(readme.includes('design/v1/'), 'README.md must link to design/v1/');
  assert.ok(agents.includes('design/v1/'), 'AGENTS.md must point to design/v1/');
});
