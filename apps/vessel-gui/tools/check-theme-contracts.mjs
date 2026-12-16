import fs from "node:fs";
import path from "node:path";

/**
 * Guardrail контрактов 4 премиум-скинов (`src/themes/<skin>/styles/*.css`).
 *
 * Гарантирует, что при распиле `styles.css` и рефакторинге React-компонентов
 * ни один не-приватный DOM-класс, на который опираются скины, не будет тихо
 * удалён или переименован.
 */

const guiRoot = path.resolve(import.meta.dirname, "..");
const srcDir = path.join(guiRoot, "src");
const themesDir = path.join(srcDir, "themes");

// Префиксы приватных классов самих скинов (живут внутри ThemeSlot / Preview конкретного скина)
const PRIVATE_THEME_PREFIXES = ["ip-", "fa-", "oa-", "sk-", "dr-"];

// Динамически собираемые классы в TSX (например `dock-${pos}`, `style-${style}`, `view-${view}`)
const DYNAMIC_CLASS_PREFIXES = [
  "dock-",
  "style-",
  "view-",
  "bg-",
  "island-safe-",
  "player-dock-",
  "queue-drawer-",
  "blyrics--",
  "src-",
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

function stripCommentsAndStrings(css) {
  return css
    .replace(/\/\*[\s\S]*?\*\//g, " ")
    .replace(/"(?:\\.|[^"\\])*"/g, '""')
    .replace(/'(?:\\.|[^'\\])*'/g, "''");
}

/**
 * Извлекает имена классов из селекторов CSS (включая нативный CSS Nesting).
 * Игнорирует значения деклараций (`prop: ...;`), at-rules и числовые дроби (`0.5`).
 */
function extractSelectorClasses(cssText) {
  const clean = stripCommentsAndStrings(cssText);
  const classes = new Set();

  // Берём только фрагменты перед `{` (селекторы и at-rule заголовки), отрезая декларации до `;` или `}`
  let buf = "";
  for (let i = 0; i < clean.length; i += 1) {
    const ch = clean[i];
    if (ch === "{") {
      const header = buf.trim();
      buf = "";
      if (!header || header.startsWith("@")) continue;
      // Вытаскиваем `.class-name` из селектора (исключая десятичные числа и псевдоэлементы)
      const re = /(?:^|[\s,+~>()\[\]&:*])\.([a-zA-Z_-][a-zA-Z0-9_-]*)/g;
      let m;
      while ((m = re.exec(header)) !== null) {
        classes.add(m[1]);
      }
    } else if (ch === ";" || ch === "}") {
      buf = "";
    } else {
      buf += ch;
    }
  }
  return classes;
}

// 1. Собираем корпус всех не-темовых исходников (TS/TSX/CSS/HTML) для проверки наличия классов
const nonThemeFiles = [
  ...collectFiles(srcDir, (name, full) => {
    const rel = path.relative(srcDir, full).replace(/\\/g, "/");
    if (rel.startsWith("themes/")) return false;
    return (
      name.endsWith(".ts") ||
      name.endsWith(".tsx") ||
      name.endsWith(".css")
    );
  }),
];
const indexHtml = path.join(guiRoot, "index.html");
if (fs.existsSync(indexHtml)) nonThemeFiles.push(indexHtml);

// Также учитываем классы из src/themes/ThemeSlot.tsx и общих превью вне конкретных скинов
const sharedThemeFiles = collectFiles(themesDir, (name, full) => {
  const rel = path.relative(themesDir, full).replace(/\\/g, "/");
  return !rel.includes("/styles/") && (name.endsWith(".tsx") || name.endsWith(".ts"));
});

const tokenCorpus = new Set();
const identRe = /[a-zA-Z_-][a-zA-Z0-9_-]*/g;

for (const file of [...nonThemeFiles, ...sharedThemeFiles]) {
  const text = fs.readFileSync(file, "utf8");
  let m;
  while ((m = identRe.exec(text)) !== null) {
    tokenCorpus.add(m[0]);
  }
}

// 2. Сканируем CSS всех скинов
const skinCssFiles = collectFiles(themesDir, (name, full) => {
  const rel = path.relative(themesDir, full).replace(/\\/g, "/");
  return rel.includes("/styles/") && name.endsWith(".css");
});

const missing = new Map(); // className -> Set<relFile>
let checkedCount = 0;

for (const file of skinCssFiles) {
  const rel = path.relative(guiRoot, file).replace(/\\/g, "/");
  const css = fs.readFileSync(file, "utf8");
  const classes = extractSelectorClasses(css);

  for (const cls of classes) {
    if (PRIVATE_THEME_PREFIXES.some((p) => cls.startsWith(p))) continue;
    checkedCount += 1;
    if (tokenCorpus.has(cls)) continue;
    if (DYNAMIC_CLASS_PREFIXES.some((p) => cls.startsWith(p))) continue;

    if (!missing.has(cls)) missing.set(cls, new Set());
    missing.get(cls).add(rel);
  }
}

if (missing.size > 0) {
  console.error(
    `THEME CONTRACT FAILED: ${missing.size} orphaned CSS class(es) targeted by skins but missing outside src/themes/*/styles/:`,
  );
  for (const [cls, files] of [...missing.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
    console.error(`  .${cls}  <-- ${[...files].join(", ")}`);
  }
  process.exit(1);
}

console.log(
  `OK: Theme DOM contracts verified (${skinCssFiles.length} skin CSS files, ${checkedCount} class references checked, 0 orphaned).`,
);
