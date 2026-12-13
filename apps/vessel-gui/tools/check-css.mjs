import fs from "node:fs";
import path from "node:path";

const guiRoot = path.resolve(import.meta.dirname, "..");
const srcDir = path.join(guiRoot, "src");
const stylesPath = path.join(srcDir, "styles.css");

const MAX_LEGACY_IMPORTANT = 1174;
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

const stylesCss = fs.readFileSync(stylesPath, "utf8");
const importantMatches = stylesCss.match(/!important/g) ?? [];
if (importantMatches.length > MAX_LEGACY_IMPORTANT) {
  console.error(
    `CSS QUARANTINE FAILED: styles.css !important count (${importantMatches.length}) exceeds ceiling ${MAX_LEGACY_IMPORTANT}`,
  );
  process.exit(1);
}

for (const token of REQUIRED_Z_TOKENS) {
  if (!stylesCss.includes(`${token}:`)) {
    console.error(`CSS QUARANTINE FAILED: missing ${token} token in src/styles.css :root`);
    process.exit(1);
  }
}

function collectModuleCss(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...collectModuleCss(full));
    } else if (entry.name.endsWith(".module.css")) {
      out.push(full);
    }
  }
  return out;
}

const modules = collectModuleCss(srcDir);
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
  `OK: CSS quarantine passed (styles.css !important=${importantMatches.length}/${MAX_LEGACY_IMPORTANT}, ${modules.length} module CSS file(s) clean).`,
);
