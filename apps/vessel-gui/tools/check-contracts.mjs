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

for (const provider of ['"soundcloud"', '"yandex_music"', '"deezer"', '"spotify"', '"youtube_music"', '"local"']) {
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

// 3. Ensure legacy `token` field was removed from ImageProxyConfig in types.ts
const imgProxyBlock = tsTypes.match(/export interface ImageProxyConfig\s*\{[\s\S]*?\}/);
if (!imgProxyBlock || imgProxyBlock[0].includes("token")) {
  console.error("CONTRACT DRIFT: ImageProxyConfig in src/api/types.ts must not expose token");
  process.exit(1);
}

console.log("OK: Rust <-> TS DTO contracts match cleanly.");
