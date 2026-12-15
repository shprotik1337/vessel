import fs from "node:fs";
import path from "node:path";

const guiRoot = path.resolve(import.meta.dirname, "..");
const srcDir = path.join(guiRoot, "src");
const legacyStylesPath = path.join(srcDir, "styles.css");
const domainStylesDir = path.join(srcDir, "styles");
const authCssPath = path.join(srcDir, "components", "auth", "auth.css");

const MAX_BASE_IMPORTANT = 1174;
const MAX_AUTH_IMPORTANT = 200;
const REQUIRED_Z_TOKENS = [
  "--z-bg",
  "--z-app",
  "--z-content",
  "--z-chrome",
  "--z-popover",
  "--z-drawer",
  "--z-titlebar",
  "--z-island",
  "--z-update-modal",
  "--z-settings",
  "--z-dialog",
  "--z-toast",
  "--z-ctx-menu",
];

function collectFiles(dir, predicate) {
  if (!fs.existsSync(dir)) return [];
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...collectFiles(full, predicate));
    } else if (predicate(entry.name, full)) {
      out.push(full);
    }
  }
  return out;
}

// 1. Базовые стили: src/styles.css (пока существует) + src/styles/**/*.css
const baseCssFiles = [];
if (fs.existsSync(legacyStylesPath)) baseCssFiles.push(legacyStylesPath);
baseCssFiles.push(...collectFiles(domainStylesDir, (name) => name.endsWith(".css")));

if (baseCssFiles.length === 0) {
  console.error("CSS QUARANTINE FAILED: neither src/styles.css nor src/styles/**/*.css found");
  process.exit(1);
}

let totalBaseImportant = 0;
let combinedBaseText = "";
for (const file of baseCssFiles) {
  const text = fs.readFileSync(file, "utf8");
  const rel = path.relative(guiRoot, file);
  const count = (text.match(/!important/g) ?? []).length;
  totalBaseImportant += count;
  combinedBaseText += `\n${text}`;

  // Строгие правила для новых доменных файлов в src/styles/**
  if (file !== legacyStylesPath) {
    // Правило CSS Cascade Level 5: внутри @layer недопустим !important (иначе инверсия перебьёт скины).
    if (/@layer\s+[a-zA-Z0-9_-]+\s*\{/.test(text) && count > 0) {
      console.error(
        `CSS LAYER VIOLATION: ${rel} uses @layer block with ${count} !important declaration(s). Remove all !important before wrapping in @layer.`,
      );
      process.exit(1);
    }

    // Запрет новых сырых z-index >= 50 в доменных файлах (требуются var(--z-*)).
    const lines = text.split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      const zMatch = line.match(/\bz-index\s*:\s*(\d+)/);
      if (zMatch && Number(zMatch[1]) >= 50) {
        console.error(
          `CSS Z-INDEX VIOLATION: raw z-index >= 50 in ${rel}:${i + 1} (${line.trim()}). Use var(--z-*) token instead.`,
        );
        process.exit(1);
      }
    }
  }
}

if (totalBaseImportant > MAX_BASE_IMPORTANT) {
  console.error(
    `CSS QUARANTINE FAILED: base CSS !important count (${totalBaseImportant}) exceeds ceiling ${MAX_BASE_IMPORTANT}`,
  );
  process.exit(1);
}

for (const token of REQUIRED_Z_TOKENS) {
  if (!combinedBaseText.includes(`${token}:`)) {
    console.error(
      `CSS QUARANTINE FAILED: missing ${token} token in base CSS :root (styles.css / src/styles/00-tokens.css)`,
    );
    process.exit(1);
  }
}

// 2. Отдельный карантин на auth.css
let authImportant = 0;
if (fs.existsSync(authCssPath)) {
  const authCss = fs.readFileSync(authCssPath, "utf8");
  authImportant = (authCss.match(/!important/g) ?? []).length;
  if (authImportant > MAX_AUTH_IMPORTANT) {
    console.error(
      `CSS QUARANTINE FAILED: auth.css !important count (${authImportant}) exceeds ceiling ${MAX_AUTH_IMPORTANT}`,
    );
    process.exit(1);
  }
}

// 3. Все *.module.css (0 !important, 0 захардкоженных цветов темы)
const modules = collectFiles(srcDir, (name) => name.endsWith(".module.css"));
for (const file of modules) {
  const text = fs.readFileSync(file, "utf8");
  const rel = path.relative(guiRoot, file);
  if (text.includes("!important")) {
    console.error(`CSS MODULE VIOLATION: !important is forbidden in ${rel}`);
    process.exit(1);
  }
  const lines = text.split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (/box-shadow\s*:/.test(line)) continue;
    if (/#[0-9a-fA-F]{3,8}\b/.test(line) || /\brgba?\s*\(/.test(line)) {
      console.error(
        `CSS MODULE VIOLATION: hardcoded theme color in ${rel}:${i + 1}: ${line.trim()}`,
      );
      process.exit(1);
    }
  }
}

console.log(
  `OK: CSS quarantine passed (base !important=${totalBaseImportant}/${MAX_BASE_IMPORTANT} across ${baseCssFiles.length} file(s), auth.css=${authImportant}/${MAX_AUTH_IMPORTANT}, ${modules.length} module CSS file(s) clean).`,
);
