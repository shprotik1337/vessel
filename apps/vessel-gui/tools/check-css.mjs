import fs from "node:fs";
import path from "node:path";

const guiRoot = path.resolve(import.meta.dirname, "..");
const srcDir = path.join(guiRoot, "src");
const legacyStylesPath = path.join(srcDir, "styles.css");
const domainStylesDir = path.join(srcDir, "styles");
const authCssPath = path.join(srcDir, "components", "auth", "auth.css");
const customAssetsCssPath = path.join(srcDir, "customization", "customAssets.css");

const MAX_BASE_IMPORTANT = 0;
const MAX_AUTH_IMPORTANT = 3;
// В @layer themes !important нужен только там, где правило спорит с инлайновым style={{…}} компонента
// или стилями вне слоёв (.blyrics-*): без него тема проигрывает. Базовый CSS слой тем перебивает сам.
// Потолок равен текущему числу: уменьшать, перенося инлайновые стили компонентов в CSS.
const MAX_THEME_IMPORTANT = {
  "sugar-kitty": 122,
  "digital-rain": 156,
  "industrial-press": 109,
  "opium-archive": 80,
  "frutiger-aero": 55,
};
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

function stripCssComments(src) {
  return src.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "));
}

/**
 * Проверяет, что весь файл (после комментариев и ведущих @charset/@import) целиком обёрнут
 * в один или несколько верхнеуровневых блоков `@layer <name> { ... }`.
 */
function hasOnlyTopLevelLayerBlocks(cleanCss, expectedLayerName = null) {
  let i = 0;
  let foundLayer = false;
  const n = cleanCss.length;
  const skipWs = () => {
    while (i < n && /\s/.test(cleanCss[i])) i += 1;
  };
  while (i < n) {
    skipWs();
    if (i >= n) break;
    if (cleanCss.startsWith("@charset", i) || cleanCss.startsWith("@import", i)) {
      const semi = cleanCss.indexOf(";", i);
      if (semi === -1) return false;
      i = semi + 1;
      continue;
    }
    const rest = cleanCss.slice(i);
    // Допускаем верхнеуровневое объявление порядка слоёв `@layer a, b, c;`
    const orderMatch = /^@layer\s+[a-zA-Z0-9_,\s-]+\s*;/.exec(rest);
    if (orderMatch) {
      i += orderMatch[0].length;
      continue;
    }
    const m = /^@layer\s+([a-zA-Z0-9_-]+)\s*\{/.exec(rest);
    if (!m) return false;
    if (expectedLayerName && m[1] !== expectedLayerName) return false;
    foundLayer = true;
    i += m[0].length;
    let depth = 1;
    let inStr = null;
    while (i < n && depth > 0) {
      const ch = cleanCss[i];
      if (inStr) {
        if (ch === "\\" && i + 1 < n) {
          i += 2;
          continue;
        }
        if (ch === inStr) inStr = null;
      } else if (ch === '"' || ch === "'") {
        inStr = ch;
      } else if (ch === "{") {
        depth += 1;
      } else if (ch === "}") {
        depth -= 1;
      }
      i += 1;
    }
    if (depth !== 0) return false;
  }
  return foundLayer;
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
  const rawText = fs.readFileSync(file, "utf8");
  const text = stripCssComments(rawText);
  const rel = path.relative(guiRoot, file);
  const count = (text.match(/!important/g) ?? []).length;
  totalBaseImportant += count;
  combinedBaseText += `\n${text}`;

  // Строгие правила для новых доменных файлов в src/styles/**
  if (file !== legacyStylesPath) {
    const isEntryIndex = path.basename(file) === "index.css";
    const hasLayerBlock = hasOnlyTopLevelLayerBlocks(text);
    if (!isEntryIndex && !hasLayerBlock) {
      console.error(
        `CSS LAYER VIOLATION: ${rel} must wrap all rules inside top-level @layer blocks (tokens/base/components/pages/modes).`,
      );
      process.exit(1);
    }
    // Правило CSS Cascade Level 5: внутри @layer недопустим !important (иначе инверсия перебьёт скины).
    if (hasLayerBlock && count > 0) {
      console.error(
        `CSS LAYER VIOLATION: ${rel} uses @layer block with ${count} !important declaration(s). Remove all !important before wrapping in @layer.`,
      );
      process.exit(1);
    }

    // Запрет новых сырых z-index >= 50 в доменных файлах (требуются var(--z-*)).
    const lines = text.split(/\r?\n/);
    const skipSurfaceColorCheck =
      rel.endsWith("00-tokens.css") || rel.replace(/\\/g, "/").endsWith("pages/fullscreen.css");
    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      const zMatch = line.match(/\bz-index\s*:\s*(\d+)/);
      if (zMatch && Number(zMatch[1]) >= 50) {
        console.error(
          `CSS Z-INDEX VIOLATION: raw z-index >= 50 in ${rel}:${i + 1} (${line.trim()}). Use var(--z-*) token instead.`,
        );
        process.exit(1);
      }
      if (
        !skipSurfaceColorCheck &&
        /^\s*(?:background|background-color|border-color)\s*:\s*(?:#(?:121216|18181b|141416|1a1a1e|090b10)\b|rgba\(\s*14\s*,\s*14\s*,\s*18\b|rgba\(\s*20\s*,\s*20\s*,\s*24\b)/i.test(
          line,
        )
      ) {
        console.error(
          `CSS SURFACE COLOR VIOLATION: hardcoded dark surface color in ${rel}:${i + 1} (${line.trim()}). Use theme CSS variables instead.`,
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
  const authCss = stripCssComments(fs.readFileSync(authCssPath, "utf8"));
  if (!hasOnlyTopLevelLayerBlocks(authCss, "overrides")) {
    console.error("CSS LAYER VIOLATION: auth.css must be wrapped entirely in @layer overrides { ... }");
    process.exit(1);
  }
  authImportant = (authCss.match(/!important/g) ?? []).length;
  if (authImportant > MAX_AUTH_IMPORTANT) {
    console.error(
      `CSS QUARANTINE FAILED: auth.css !important count (${authImportant}) exceeds ceiling ${MAX_AUTH_IMPORTANT}`,
    );
    process.exit(1);
  }
  const authLines = authCss.split(/\r?\n/);
  for (let i = 0; i < authLines.length; i += 1) {
    const zMatch = authLines[i].match(/\bz-index\s*:\s*(\d+)/);
    if (zMatch && Number(zMatch[1]) >= 50) {
      console.error(
        `CSS Z-INDEX VIOLATION: raw z-index >= 50 in auth.css:${i + 1} (${authLines[i].trim()}). Use var(--z-*) token instead.`,
      );
      process.exit(1);
    }
  }
}

// 2b. Карантин на customization/customAssets.css (0 !important, 0 raw z-index >= 50, @layer overrides)
if (fs.existsSync(customAssetsCssPath)) {
  const customCss = stripCssComments(fs.readFileSync(customAssetsCssPath, "utf8"));
  if (!hasOnlyTopLevelLayerBlocks(customCss, "overrides")) {
    console.error("CSS LAYER VIOLATION: customAssets.css must be wrapped entirely in @layer overrides { ... }");
    process.exit(1);
  }
  const customImportant = (customCss.match(/!important/g) ?? []).length;
  if (customImportant > 0) {
    console.error(
      `CSS QUARANTINE FAILED: customAssets.css must have 0 !important (found ${customImportant})`,
    );
    process.exit(1);
  }
  const customLines = customCss.split(/\r?\n/);
  for (let i = 0; i < customLines.length; i += 1) {
    const zMatch = customLines[i].match(/\bz-index\s*:\s*(\d+)/);
    if (zMatch && Number(zMatch[1]) >= 50) {
      console.error(
        `CSS Z-INDEX VIOLATION: raw z-index >= 50 in customAssets.css:${i + 1} (${customLines[i].trim()}). Use var(--z-*) token instead.`,
      );
      process.exit(1);
    }
  }
}

// 3. Контроль потолка !important и z-index >= 50 для ВСЕХ премиум-скинов (src/themes/* и src/themes/premium/*)
const themesDir = path.join(srcDir, "themes");
const premiumThemesDir = path.join(themesDir, "premium");
const themeSummary = [];
const discoveredThemeEntries = [];
for (const rootDir of [themesDir, premiumThemesDir]) {
  if (!fs.existsSync(rootDir)) continue;
  for (const ent of fs.readdirSync(rootDir, { withFileTypes: true })) {
    if (!ent.isDirectory()) continue;
    if (rootDir === themesDir && ent.name === "premium") continue;
    const tDir = path.join(rootDir, ent.name);
    if (collectFiles(tDir, (f) => f.endsWith(".css")).length > 0) {
      discoveredThemeEntries.push({ name: ent.name, dir: tDir });
    }
  }
}
discoveredThemeEntries.sort((a, b) => a.name.localeCompare(b.name));

for (const { name: themeName, dir: tDir } of discoveredThemeEntries) {
  const ceiling = Object.prototype.hasOwnProperty.call(MAX_THEME_IMPORTANT, themeName)
    ? MAX_THEME_IMPORTANT[themeName]
    : 0;
  const tIndexPath = path.join(tDir, "styles", "index.css");
  if (fs.existsSync(tIndexPath)) {
    const tIndexText = stripCssComments(fs.readFileSync(tIndexPath, "utf8"));
    for (const m of tIndexText.matchAll(/@import\s+[^;]+;/g)) {
      if (!/\blayer\s*\(\s*themes\s*\)/.test(m[0])) {
        console.error(
          `CSS LAYER VIOLATION: theme "${themeName}" styles/index.css import missing layer(themes): ${m[0]}`,
        );
        process.exit(1);
      }
    }
  }
  const tFiles = collectFiles(tDir, (name) => name.endsWith(".css"));
  let tCount = 0;
  for (const tf of tFiles) {
    const text = stripCssComments(fs.readFileSync(tf, "utf8"));
    const rel = path.relative(guiRoot, tf);
    tCount += (text.match(/!important/g) ?? []).length;
    const tLines = text.split(/\r?\n/);
    for (let i = 0; i < tLines.length; i += 1) {
      const zMatch = tLines[i].match(/\bz-index\s*:\s*(\d+)/);
      if (zMatch && Number(zMatch[1]) >= 50) {
        console.error(
          `CSS Z-INDEX VIOLATION: raw z-index >= 50 in ${rel}:${i + 1} (${tLines[i].trim()}). Use var(--z-*) token instead.`,
        );
        process.exit(1);
      }
    }
  }
  if (tCount > ceiling) {
    console.error(
      `CSS THEME QUARANTINE FAILED: theme "${themeName}" !important count (${tCount}) exceeds ceiling ${ceiling}`,
    );
    process.exit(1);
  }
  themeSummary.push(`${themeName}=${tCount}/${ceiling}`);
}

// 4. Все *.module.css (0 !important, 0 захардкоженных цветов темы, 0 сырых z-index >= 50)
const modules = collectFiles(srcDir, (name) => name.endsWith(".module.css"));
for (const file of modules) {
  const text = stripCssComments(fs.readFileSync(file, "utf8"));
  const rel = path.relative(guiRoot, file);
  // Вне слоёв модуль перебивает любую тему: @layer themes проигрывает стилям без слоя.
  if (!hasOnlyTopLevelLayerBlocks(text, "modules")) {
    console.error(`CSS LAYER VIOLATION: ${rel} must be wrapped entirely in @layer modules { ... }`);
    process.exit(1);
  }
  if (text.includes("!important")) {
    console.error(`CSS MODULE VIOLATION: !important is forbidden in ${rel}`);
    process.exit(1);
  }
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
  `OK: CSS quarantine passed (base !important=${totalBaseImportant}/${MAX_BASE_IMPORTANT} across ${baseCssFiles.length} file(s), auth.css=${authImportant}/${MAX_AUTH_IMPORTANT}, themes=[${themeSummary.join(", ")}], ${modules.length} module CSS file(s) clean).`,
);
