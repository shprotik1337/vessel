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
      // Вытаскиваем `.class-name` из селектора (включая составные `.a.b`, исключая десятичные числа)
      const re = /(?<![0-9])\.([a-zA-Z_-][a-zA-Z0-9_-]*)/g;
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

// 1. Собираем корпус РЕАЛЬНЫХ классов (из CSS-селекторов и className/class/classList в TSX/TS/HTML),
// а не произвольных идентификаторов переменных/комментариев.
const nonThemeCssFiles = collectFiles(srcDir, (name, full) => {
  const rel = path.relative(srcDir, full).replace(/\\/g, "/");
  return !rel.startsWith("themes/") && name.endsWith(".css");
});
const nonThemeCodeFiles = collectFiles(srcDir, (name, full) => {
  const rel = path.relative(srcDir, full).replace(/\\/g, "/");
  if (rel.startsWith("themes/")) return false;
  return name.endsWith(".ts") || name.endsWith(".tsx");
});
const indexHtml = path.join(guiRoot, "index.html");
if (fs.existsSync(indexHtml)) nonThemeCodeFiles.push(indexHtml);

// Также учитываем классы из src/themes/ThemeSlot.tsx и общих превью вне конкретных скинов
const sharedThemeFiles = collectFiles(themesDir, (name, full) => {
  const rel = path.relative(themesDir, full).replace(/\\/g, "/");
  return !rel.includes("/styles/") && (name.endsWith(".tsx") || name.endsWith(".ts"));
});

function extractRealClassesFromCode(text) {
  const out = new Set();
  const addTokens = (raw) => {
    for (const tok of raw.split(/\s+/)) {
      if (/^[a-zA-Z_-][a-zA-Z0-9_-]*$/.test(tok)) {
        out.add(tok);
      }
    }
  };
  // Статические className="..." / class="..."
  for (const m of text.matchAll(/\bclass(?:Name)?\s*=\s*["']([^"']+)["']/g)) {
    addTokens(m[1]);
  }
  // Динамические className={...} с корректным подсчётом вложенных фигурных скобок
  const cnRe = /\bclassName\s*=\s*\{/g;
  let cnMatch;
  while ((cnMatch = cnRe.exec(text)) !== null) {
    let i = cnMatch.index + cnMatch[0].length;
    let depth = 1;
    let inStr = null;
    while (i < text.length && depth > 0) {
      const ch = text[i];
      if (inStr) {
        if (ch === "\\" && i + 1 < text.length) {
          i += 2;
          continue;
        }
        if (inStr === "`" && ch === "$" && text[i + 1] === "{") {
          // Template interpolation inside backtick
          depth += 1;
          i += 2;
          continue;
        }
        if (ch === inStr) inStr = null;
      } else if (ch === '"' || ch === "'" || ch === "`") {
        inStr = ch;
      } else if (ch === "{") {
        depth += 1;
      } else if (ch === "}") {
        depth -= 1;
      }
      i += 1;
    }
    const expr = text.slice(cnMatch.index + cnMatch[0].length, i - 1);
    for (const s of expr.matchAll(/["']([^"']+)["']/g)) {
      addTokens(s[1]);
    }
    for (const t of expr.matchAll(/`([^`]*)`/g)) {
      const stripped = t[1].replace(/\$\{[^}]*\}/g, " ");
      addTokens(stripped);
    }
  }
  // classList.add/remove/toggle/contains("...")
  for (const m of text.matchAll(/classList\.(?:add|remove|toggle|contains)\s*\(([^)]+)\)/g)) {
    for (const s of m[1].matchAll(/["']([^"']+)["']/g)) {
      addTokens(s[1]);
    }
  }
  // querySelector / closest(".foo")
  for (const m of text.matchAll(/(?:querySelector(?:All)?|closest|matches)\s*\(\s*["']([^"']+)["']\s*\)/g)) {
    for (const c of m[1].matchAll(/\.([a-zA-Z_-][a-zA-Z0-9_-]*)/g)) {
      out.add(c[1]);
    }
  }
  return out;
}

const realClassCorpus = new Set();

for (const cssFile of nonThemeCssFiles) {
  const css = fs.readFileSync(cssFile, "utf8");
  for (const cls of extractSelectorClasses(css)) {
    realClassCorpus.add(cls);
  }
}

for (const file of [...nonThemeCodeFiles, ...sharedThemeFiles]) {
  const text = fs.readFileSync(file, "utf8");
  for (const cls of extractRealClassesFromCode(text)) {
    realClassCorpus.add(cls);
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
    if (realClassCorpus.has(cls)) continue;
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
