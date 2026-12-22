import fs from 'node:fs';
import path from 'node:path';

// Automated documentation integrity check for Vessel (client + server).
// Checks:
// 1. Version parity in key doc headers vs Cargo.toml.
// 2. No duplicate .agents/docs/ directory.
// 3. Every ADR file in docs/adr/ (and apps/vessel-server/docs/adr/) is indexed in its README.md.
// 4. All markdown links [text](relative-path) inside docs/, AGENTS.md, GEMINI.md, TASKS.md, ROADMAP.md resolve to real files.
// 5. No dead references to removed monoliths (styles.css, src/charts.rs, src/telemetry.rs, src/wave_engine.rs, src/community.rs, src/user_storage.rs, src/protocol.rs, src/config.rs, src/provider/remote.rs) in active docs.

const repoRoot = path.resolve(
  path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')),
  '..'
);

const errors = [];

function readText(absPath) {
  return fs.readFileSync(absPath, 'utf8');
}

function readCargoVersion(relPath) {
  const abs = path.join(repoRoot, relPath);
  if (!fs.existsSync(abs)) return null;
  const m = readText(abs).match(/^\s*version\s*=\s*"([^"]+)"/m);
  return m ? m[1] : null;
}

const clientVersion = readCargoVersion('Cargo.toml');
const serverVersion = readCargoVersion('apps/vessel-server/Cargo.toml');

// 1. No duplicate .agents/docs/
const legacyAgentsDocs = path.join(repoRoot, '.agents', 'docs');
if (fs.existsSync(legacyAgentsDocs)) {
  errors.push('Устаревший дубликат .agents/docs/ всё ещё существует — единый источник правды должен быть в docs/ и apps/vessel-server/docs/.');
}

// 2. Version parity in living root/architecture headers
const versionChecks = [
  ['AGENTS.md', clientVersion],
  ['docs/ARCHITECTURE.md', clientVersion],
  ['ROADMAP.md', clientVersion],
  ['.agents/skills/vessel-ui/SKILL.md', clientVersion],
  ['apps/vessel-server/docs/ARCHITECTURE.md', serverVersion],
  ['apps/vessel-server/docs/README.md', serverVersion],
  ['apps/vessel-server/ROADMAP.md', serverVersion],
];

for (const [rel, expectedVer] of versionChecks) {
  if (!expectedVer) continue;
  const abs = path.join(repoRoot, rel);
  if (!fs.existsSync(abs)) continue;
  const firstLines = readText(abs).split(/\r?\n/).slice(0, 12).join('\n');
  if (!firstLines.includes(`v${expectedVer}`)) {
    errors.push(`${rel}: в заголовке нет актуальной версии v${expectedVer}`);
  }
}

// 3. ADR index completeness
function checkAdrIndex(adrDirRel) {
  const adrDir = path.join(repoRoot, adrDirRel);
  const readmePath = path.join(adrDir, 'README.md');
  if (!fs.existsSync(adrDir) || !fs.existsSync(readmePath)) return;
  const readme = readText(readmePath);
  for (const ent of fs.readdirSync(adrDir, { withFileTypes: true })) {
    if (!ent.isFile() || !/^\d{4}-.+\.md$/.test(ent.name)) continue;
    if (!readme.includes(ent.name)) {
      errors.push(`${adrDirRel}/README.md: отсутствует ссылка на ${ent.name}`);
    }
  }
}

checkAdrIndex('docs/adr');
checkAdrIndex('apps/vessel-server/docs/adr');

// 4. Relative markdown link checker + removed monolith detector on ACTIVE docs (excluding historical plans/reviews/design archives)
const activeFiles = [];
function collectActiveMd(relDir, recursive = true) {
  const absDir = path.join(repoRoot, relDir);
  if (!fs.existsSync(absDir)) return;
  for (const ent of fs.readdirSync(absDir, { withFileTypes: true })) {
    const rel = path.posix.join(relDir.replace(/\\/g, '/'), ent.name);
    if (ent.isDirectory()) {
      // Skip historical archives (plans, reviews, design, research) from monolith-rename lint
      if (!recursive) continue;
      if (['plans', 'reviews', 'design', 'research'].includes(ent.name)) continue;
      collectActiveMd(rel, true);
    } else if (ent.name.endsWith('.md')) {
      activeFiles.push(rel);
    }
  }
}

for (const rootDoc of ['AGENTS.md', 'GEMINI.md', 'TASKS.md', 'ROADMAP.md', 'spec/contracts.md', 'apps/vessel-server/AGENTS.md', 'apps/vessel-server/TASKS.md', 'apps/vessel-server/ROADMAP.md', 'apps/vessel-server/spec/contracts.md', '.agents/skills/vessel-ui/SKILL.md']) {
  if (fs.existsSync(path.join(repoRoot, rootDoc))) activeFiles.push(rootDoc);
}
collectActiveMd('docs', true);
collectActiveMd('apps/vessel-server/docs', true);

const removedMonoliths = [
  { re: /apps\/vessel-gui\/src\/styles\.css\b/, name: 'apps/vessel-gui/src/styles.css (распилен в apps/vessel-gui/src/styles/)' },
  { re: /(?<!apps\/vessel-gui\/src-tauri\/)src\/protocol\.rs\b/, name: 'src/protocol.rs (перенесён в src/protocol/)' },
  { re: /(?<!apps\/vessel-gui\/src-tauri\/)src\/config\.rs\b/, name: 'src/config.rs (перенесён в src/config/)', clientOnly: true },
  { re: /src\/provider\/remote\.rs\b/, name: 'src/provider/remote.rs (перенесён в src/provider/remote/)' },
  { re: /apps\/vessel-server\/src\/(charts|telemetry|wave_engine|community|user_storage)\.rs\b/, name: 'удалённый серверный монолит' },
  { re: /(?:^|[\s`("])src\/(charts|telemetry|wave_engine|community|user_storage)\.rs\b/, name: 'удалённый серверный монолит (src/{charts,telemetry,wave_engine,community,user_storage}.rs)' },
  { re: /VK удалён/i, name: 'устаревшее утверждение «VK удалён»' },
];

const linkRe = /(?<!!)\[[^\]]+\]\(([^)]+)\)/g;

for (const rel of activeFiles) {
  const abs = path.join(repoRoot, rel);
  const text = readText(abs);
  const lines = text.split(/\r?\n/);
  const dir = path.dirname(abs);
  const isAdr = rel.includes('/adr/') && !rel.endsWith('/README.md');

  // Check relative markdown links
  let inFence = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.trim().startsWith('```')) {
      inFence = !inFence;
      continue;
    }
    if (inFence) continue;

    for (const m of line.matchAll(linkRe)) {
      const rawTarget = m[1].trim().split(/\s+/)[0];
      if (!rawTarget || rawTarget.startsWith('#') || /^[a-z][a-z0-9+.-]*:/i.test(rawTarget)) continue;
      const targetNoHash = rawTarget.split('#')[0];
      if (!targetNoHash) continue;
      const resolved = path.resolve(dir, targetNoHash);
      if (!fs.existsSync(resolved)) {
        errors.push(`${rel}:${i + 1}: битая markdown-ссылка (${rawTarget})`);
      }
    }

    // Removed monoliths check (skip immutable historical ADR bodies except README/subsystems/architecture)
    if (!isAdr) {
      // Allow explicit historical notes mentioning "ранее/бывший/распилен/удалён/заменён"
      const isHistoricalNote = /(ранее|бывш|распилен|перенес|вместо|замен[её]н|миграц|до распила|устаревш)/i.test(line);
      if (!isHistoricalNote) {
        for (const rule of removedMonoliths) {
          if (rule.clientOnly && rel.startsWith('apps/vessel-server/')) continue;
          if (rule.re.test(line)) {
            errors.push(`${rel}:${i + 1}: ссылка на ${rule.name}`);
          }
        }
      }
    }
  }
}

if (errors.length > 0) {
  console.error(`check-docs.mjs FAILED (${errors.length} issues):`);
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}

console.log(`OK: docs/check passed (${activeFiles.length} active docs checked, client v${clientVersion}, server v${serverVersion ?? 'n/a'}).`);
