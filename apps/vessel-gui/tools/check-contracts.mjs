import fs from "node:fs";
import path from "node:path";

const guiRoot = path.resolve(import.meta.dirname, "..");
const repoRoot = path.resolve(guiRoot, "..", "..");

const tsContracts = fs.readFileSync(
  path.join(guiRoot, "src", "api", "generated", "contracts.ts"),
  "utf8",
);
const protocolDir = path.join(repoRoot, "src", "protocol");
const rustProtocol = fs
  .readdirSync(protocolDir)
  .filter((f) => f.endsWith(".rs"))
  .sort()
  .map((f) => fs.readFileSync(path.join(protocolDir, f), "utf8"))
  .join("\n");
const rustModel = fs.readFileSync(path.join(repoRoot, "src", "model.rs"), "utf8");
const tsTypes = fs.readFileSync(path.join(guiRoot, "src", "api", "types.ts"), "utf8");
const tauriLibRs = fs.readFileSync(path.join(guiRoot, "src-tauri", "src", "lib.rs"), "utf8");

function assertContains(haystack, needle, label) {
  if (!haystack.includes(needle)) {
    console.error(`CONTRACT DRIFT: missing ${needle} in ${label}`);
    process.exit(1);
  }
}

// 1. Enum variants match Rust model.rs & protocol.rs
for (const role of ['"user"', '"moderator"', '"admin"']) {
  assertContains(tsContracts, role, "contracts.ts UserRole");
}
for (const variant of ["User", "Moderator", "Admin"]) {
  assertContains(rustProtocol, variant, "src/protocol.rs UserRole");
}

for (const status of [
  '"active"',
  '"trialing"',
  '"past_due"',
  '"canceled"',
  '"expired"',
  '"revoked"',
]) {
  assertContains(tsContracts, status, "contracts.ts SubscriptionStatus");
}

for (const provider of ['"soundcloud"', '"yandex_music"', '"deezer"', '"spotify"', '"youtube_music"', '"vk_music"', '"local"']) {
  assertContains(tsContracts, provider, "contracts.ts ProviderKind");
  assertContains(rustModel, provider.replace(/"/g, ""), "src/model.rs ProviderKind");
}

// 2. AccountEntitlements & PlanInfo field parity
for (const field of [
  "user_id",
  "role",
  "plan_code",
  "plan_name",
  "status",
  "is_paid",
  "provider",
  "current_period_end_ms",
  "features",
  "max_room_members",
  "custom_profile_theme",
  "animated_avatar",
  "animated_banner",
  "custom_status_emoji",
]) {
  assertContains(tsContracts, field, "contracts.ts AccountEntitlements");
  assertContains(rustProtocol, `pub ${field}:`, "src/protocol/");
}

// 3. Key core DTOs (TrackRef, Playlist, RoomDetail) parity
for (const field of ["provider", "id", "title", "artists", "duration_ms", "artwork_url", "web_url"]) {
  assertContains(tsTypes, field, "types.ts TrackRef");
  assertContains(rustModel, `pub ${field}:`, "src/model.rs TrackRef");
}
for (const field of ["id", "title", "tracks", "cover_url", "is_album", "artist_name"]) {
  assertContains(tsTypes, field, "types.ts Playlist");
  assertContains(rustModel, `pub ${field}:`, "src/model.rs Playlist");
}
for (const field of ["summary", "members", "suggestions"]) {
  assertContains(tsTypes, field, "types.ts RoomDetail");
  assertContains(rustProtocol, `pub ${field}:`, "src/protocol/ RoomDetail");
}

// 4. Ensure legacy `token` field was removed from ImageProxyConfig in types.ts
const imgProxyBlock = tsTypes.match(/export interface ImageProxyConfig\s*\{[\s\S]*?\}/);
if (!imgProxyBlock || imgProxyBlock[0].includes("token")) {
  console.error("CONTRACT DRIFT: ImageProxyConfig in src/api/types.ts must not expose token");
  process.exit(1);
}

// 5. Verify every Tauri IPC command invoked in src/api/commands/*.ts exists in lib.rs generate_handler!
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

for (const file of commandFiles) {
  const src = fs.readFileSync(path.join(commandsDir, file), "utf8");
  const re = /\binvoke(?:Command)?(?:<[^>]*>)?\s*\(\s*["']([a-z0-9_]+)["']/g;
  let m;
  while ((m = re.exec(src)) !== null) {
    const cmd = m[1];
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

console.log(
  `OK: Rust <-> TS DTO & IPC contracts match cleanly (${invokedCommands.size} invoked commands verified against ${registeredCommands.size} Rust handlers).`,
);
