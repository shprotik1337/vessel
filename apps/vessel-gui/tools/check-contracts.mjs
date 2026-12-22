import fs from "node:fs";
import path from "node:path";

const guiRoot = path.resolve(import.meta.dirname, "..");
const repoRoot = path.resolve(guiRoot, "..", "..");

const tsContracts = fs.readFileSync(
  path.join(guiRoot, "src", "api", "generated", "contracts.ts"),
  "utf8",
);
const tsTypes = fs.readFileSync(path.join(guiRoot, "src", "api", "types.ts"), "utf8");
const tsWorkshop = fs.readFileSync(
  path.join(guiRoot, "src", "api", "commands", "workshop.ts"),
  "utf8",
);
const tauriLibRs = fs.readFileSync(path.join(guiRoot, "src-tauri", "src", "lib.rs"), "utf8");

function assertContains(haystack, needle, label) {
  if (!haystack.includes(needle)) {
    console.error(`CONTRACT DRIFT: missing ${needle} in ${label}`);
    process.exit(1);
  }
}

function assertNotContains(haystack, needle, label) {
  if (haystack.includes(needle)) {
    console.error(`CONTRACT DRIFT: unexpected ${needle} in ${label}`);
    process.exit(1);
  }
}

// 1. Verify contracts.ts is auto-generated from crates/vessel-protocol via ts-rs (no bigint)
assertContains(
  tsContracts,
  "AUTO-GENERATED from `crates/vessel-protocol` via `ts-rs`",
  "contracts.ts header",
);
assertNotContains(tsContracts, "bigint", "contracts.ts (must use number for JSON timestamps/counts)");

// 2. Verify canonical types are generated in contracts.ts and re-exported without manual duplication
for (const typeName of [
  "CanonicalProviderKind",
  "ProviderKind",
  "TrackRef",
  "Playlist",
  "UserRole",
  "SubscriptionStatus",
  "AccountEntitlements",
  "ServerInfo",
  "ServerCompatibility",
  "RoomDetail",
  "RoomWsServerMsg",
  "CommunityWsServerMsg",
  "PlatformChartsResponse",
  "WorkshopKind",
  "WorkshopItem",
  "RegisterRequest",
  "LoginRequest",
  "GeniusArtistResponse",
  "FullState",
  "StatePlaybackSlice",
  "StateQueueSlice",
  "StateLibrarySlice",
  "StateHistorySlice",
  "StatePlaylistsSlice",
  "StateSessionSlice",
  "PlayerState",
  "AccountState",
  "HistoryEntry",
  "ImageProxyConfig",
  "VerifiedUpdateInfo",
  "EqualizerBandDto",
  "GlobalHotkey",
]) {
  assertContains(tsContracts, `export type ${typeName} =`, `contracts.ts ${typeName}`);
}

assertContains(tsTypes, 'from "./generated/contracts"', "src/api/types.ts re-export");
assertContains(tsWorkshop, 'from "../generated/contracts"', "src/api/commands/workshop.ts re-export");
for (const forbiddenManualDup of [
  "export interface TrackRef",
  "export interface RoomDetail",
  "export interface CommunityUser",
  "export interface PlatformChartsResponse",
  "export interface FullState",
  "export interface PlayerState",
  "export interface HistoryEntry",
  "export interface ImageProxyConfig",
  "export interface AuthResult",
  "export interface StorageStats",
  "export interface RegisterRequest",
  "export interface LoginRequest",
]) {
  assertNotContains(tsTypes, forbiddenManualDup, "src/api/types.ts (manual DTO duplicate)");
}
assertNotContains(tsWorkshop, "export interface WorkshopItem", "src/api/commands/workshop.ts (manual DTO duplicate)");

// 3. Ensure legacy `token` field is absent from generated ImageProxyConfig in contracts.ts
const imgProxyBlock = tsContracts.match(/export type ImageProxyConfig\s*=\s*\{[\s\S]*?\};/);
if (!imgProxyBlock || imgProxyBlock[0].includes("token")) {
  console.error("CONTRACT DRIFT: ImageProxyConfig in generated contracts.ts must not expose token");
  process.exit(1);
}

// 4. Verify every Tauri IPC command invoked in src/api/commands/*.ts exists in lib.rs generate_handler!
const handlerMatch = tauriLibRs.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
if (!handlerMatch) {
  console.error("CONTRACT DRIFT: could not locate tauri::generate_handler![...] in src-tauri/src/lib.rs");
  process.exit(1);
}
const registeredCommands = new Set(
  handlerMatch[1]
    .replace(/\/\/[^\n]*/g, "")
    .split(",")
    .map((entry) => entry.trim())
    .filter(Boolean)
    .map((entry) => {
      const parts = entry.split("::");
      return parts[parts.length - 1];
    }),
);

const commandsDir = path.join(guiRoot, "src", "api", "commands");
const commandFiles = fs.readdirSync(commandsDir).filter((f) => f.endsWith(".ts") && f !== "index.ts");
const invokedCommands = new Set();
const missingCommands = [];

function extractInvokedCommands(src) {
  const cmds = [];
  const callRe = /\binvoke(?:Command)?\b/g;
  let m;
  while ((m = callRe.exec(src)) !== null) {
    let i = m.index + m[0].length;
    while (i < src.length && /\s/.test(src[i])) i += 1;
    // Пропускаем вложенные дженерики `<Record<string, Array<Foo>>>` с подсчётом глубины.
    if (src[i] === "<") {
      let depth = 1;
      i += 1;
      while (i < src.length && depth > 0) {
        if (src[i] === "<") depth += 1;
        else if (src[i] === ">") depth -= 1;
        i += 1;
      }
      while (i < src.length && /\s/.test(src[i])) i += 1;
    }
    if (src[i] !== "(") continue;
    i += 1;
    while (i < src.length && /\s/.test(src[i])) i += 1;
    const quote = src[i];
    if (quote !== '"' && quote !== "'") continue;
    i += 1;
    const start = i;
    while (i < src.length && src[i] !== quote) i += 1;
    const cmd = src.slice(start, i);
    if (/^[a-z0-9_]+$/.test(cmd)) {
      cmds.push(cmd);
    }
  }
  return cmds;
}

for (const file of commandFiles) {
  const src = fs.readFileSync(path.join(commandsDir, file), "utf8");
  for (const cmd of extractInvokedCommands(src)) {
    invokedCommands.add(cmd);
    if (!registeredCommands.has(cmd)) {
      missingCommands.push(`${file}: ${cmd}`);
    }
  }
}

if (missingCommands.length > 0) {
  console.error("CONTRACT DRIFT: frontend invokes unregistered Tauri command(s):");
  for (const item of missingCommands) {
    console.error(`  - ${item}`);
  }
  process.exit(1);
}

// 4b. Reverse-drift: every registered Tauri command must be invoked by frontend `src/api/commands/*.ts`
const orphanedHandlers = [];
for (const cmd of registeredCommands) {
  if (!invokedCommands.has(cmd)) {
    orphanedHandlers.push(cmd);
  }
}
if (orphanedHandlers.length > 0) {
  console.error("CONTRACT DRIFT (reverse): Rust generate_handler! contains uninvoked Tauri command(s):");
  for (const cmd of orphanedHandlers) {
    console.error(`  - ${cmd}`);
  }
  process.exit(1);
}

// 5. Enforce window isolation: forbid global `.emit(` (including multi-line) and enforce `.emit_to("main", ...)`
function walkRsFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkRsFiles(full));
    } else if (entry.isFile() && entry.name.endsWith(".rs")) {
      out.push(full);
    }
  }
  return out;
}

function stripRustComments(src) {
  let out = "";
  let i = 0;
  const n = src.length;
  while (i < n) {
    const ch = src[i];
    const next = i + 1 < n ? src[i + 1] : "";
    // Line comment
    if (ch === "/" && next === "/") {
      while (i < n && src[i] !== "\n") {
        out += " ";
        i += 1;
      }
      continue;
    }
    // Nested block comment (Rust supports nesting /* /* */ */)
    if (ch === "/" && next === "*") {
      let depth = 1;
      out += "  ";
      i += 2;
      while (i < n && depth > 0) {
        if (src[i] === "/" && i + 1 < n && src[i + 1] === "*") {
          depth += 1;
          out += "  ";
          i += 2;
        } else if (src[i] === "*" && i + 1 < n && src[i + 1] === "/") {
          depth -= 1;
          out += "  ";
          i += 2;
        } else {
          out += src[i] === "\n" ? "\n" : " ";
          i += 1;
        }
      }
      continue;
    }
    // Raw string literals: r"...", r#"..."#, br#"..."#
    if ((ch === "r" || (ch === "b" && next === "r")) && (i === 0 || !/[A-Za-z0-9_]/.test(src[i - 1]))) {
      let j = ch === "b" ? i + 2 : i + 1;
      let hashes = 0;
      while (j < n && src[j] === "#") {
        hashes += 1;
        j += 1;
      }
      if (j < n && src[j] === '"') {
        out += src.slice(i, j + 1);
        i = j + 1;
        const closing = '"' + "#".repeat(hashes);
        while (i < n) {
          if (src.startsWith(closing, i)) {
            out += closing;
            i += closing.length;
            break;
          }
          out += src[i];
          i += 1;
        }
        continue;
      }
    }
    // Normal string literal
    if (ch === '"') {
      out += ch;
      i += 1;
      while (i < n) {
        const c = src[i];
        out += c;
        i += 1;
        if (c === "\\" && i < n) {
          out += src[i];
          i += 1;
        } else if (c === '"') {
          break;
        }
      }
      continue;
    }
    out += ch;
    i += 1;
  }
  return out;
}

const tauriSrcDir = path.join(guiRoot, "src-tauri", "src");
const forbiddenGlobalEmits = [];
const forbiddenEmitTargets = [];
for (const rsFile of walkRsFiles(tauriSrcDir)) {
  const rel = path.relative(tauriSrcDir, rsFile).replace(/\\/g, "/");
  const raw = fs.readFileSync(rsFile, "utf8");
  const clean = stripRustComments(raw);
  for (const m of clean.matchAll(/\.\s*emit\s*\(/g)) {
    const lineNum = clean.slice(0, m.index).split(/\r?\n/).length;
    forbiddenGlobalEmits.push(`${rel}:${lineNum}`);
  }
  for (const m of clean.matchAll(/\.\s*emit_to\s*\(\s*([^,]+),/g)) {
    const target = m[1].trim();
    if (target !== '"main"') {
      const lineNum = clean.slice(0, m.index).split(/\r?\n/).length;
      forbiddenEmitTargets.push(`${rel}:${lineNum} (target=${target})`);
    }
  }
}

if (forbiddenGlobalEmits.length > 0) {
  console.error('SECURITY DRIFT: global `.emit(` is forbidden in src-tauri/src (use `.emit_to("main", ...)`):');
  for (const item of forbiddenGlobalEmits) {
    console.error(`  - ${item}`);
  }
  process.exit(1);
}

if (forbiddenEmitTargets.length > 0) {
  console.error('SECURITY DRIFT: `.emit_to(...)` must target `"main"` in src-tauri/src:');
  for (const item of forbiddenEmitTargets) {
    console.error(`  - ${item}`);
  }
  process.exit(1);
}

// 6. Enforce zero `any` across ALL of `src/**/*.{ts,tsx}` and `seq` monotonic slice contracts.
assertContains(tsContracts, "seq: number", "contracts.ts FullState.seq");
assertContains(tsContracts, "export type StateHistorySlice =", "contracts.ts StateHistorySlice");

function walkTsFiles(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkTsFiles(full));
    } else if (entry.isFile() && (entry.name.endsWith(".ts") || entry.name.endsWith(".tsx"))) {
      out.push(full);
    }
  }
  return out;
}

const srcRootDir = path.join(guiRoot, "src");
const forbiddenAny = [];
for (const tsFile of walkTsFiles(srcRootDir)) {
  const rel = path.relative(srcRootDir, tsFile).replace(/\\/g, "/");
  const lines = fs.readFileSync(tsFile, "utf8").split(/\r?\n/);
  lines.forEach((line, idx) => {
    const trimmed = line.trim();
    if (trimmed.startsWith("//") || trimmed.startsWith("*")) return;
    if (/:\s*any\b|<[^>\n]*\bany\b|\bany\[\]|\bas\s+any\b|\|\s*any\b|=>\s*any\b/.test(trimmed)) {
      forbiddenAny.push(`${rel}:${idx + 1}: ${trimmed}`);
    }
  });
}

if (forbiddenAny.length > 0) {
  console.error("CONTRACT DRIFT: forbidden `any` detected in frontend src/:");
  for (const item of forbiddenAny) {
    console.error(`  - ${item}`);
  }
  process.exit(1);
}

console.log(
  `OK: Rust <-> TS ts-rs contracts, bidirectional IPC (${invokedCommands.size}/${registeredCommands.size}), zero any across src/ & strict emit_to("main") verified cleanly.`,
);
