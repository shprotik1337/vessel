param(
    [switch]$Fast
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

Write-Host "==> [1/5] Проверка чистоты публичного дерева и отсутствия секретов..."
$forbiddenPaths = @("AGENTS.md", "GEMINI.md", ".agents/", "deploy.py", "deploy/", "apps/vessel-server/", ".private/", "vessel-rpc.gif", "vesselserver.zip")
$trackedFiles = git ls-files
foreach ($f in $trackedFiles) {
    foreach ($forb in $forbiddenPaths) {
        if ($f -eq $forb -or $f.StartsWith($forb)) {
            throw "Запрещённый приватный путь в индексе Git: $f"
        }
    }
}

$secretRegex = '-----BEGIN [A-Z ]*PRIVATE KEY-----|\bvsl_(acc|ref|usr)_[A-Za-z0-9_-]{20,}|VESSEL_VAULT_KEY\s*=\s*[0-9a-fA-F]{32,}|AQAA[A-Za-z0-9_-]{30,}'
$skipExts = @(".png", ".jpg", ".jpeg", ".gif", ".ico", ".exe", ".dll", ".lib", ".pdb", ".db", ".wasm", ".zip")
foreach ($rel in $trackedFiles) {
    $full = Join-Path $RepoRoot $rel
    if (-not (Test-Path $full -PathType Leaf)) { continue }
    $ext = [System.IO.Path]::GetExtension($rel).ToLowerInvariant()
    if ($skipExts -contains $ext) { continue }
    $text = [System.IO.File]::ReadAllText($full)
    if ($text -match $secretRegex) {
        throw "Обнаружен потенциальный секрет ($($Matches[0].Substring(0, [Math]::Min(12, $Matches[0].Length)))...) в $rel"
    }
}
Write-Host "OK: секреты в отслеживаемых файлах не найдены."

Write-Host "==> [2/5] Проверка детерминизма и контрактов spec/..."
node (Join-Path $RepoRoot "spec\generate-vectors.mjs") --check
if ($LASTEXITCODE -ne 0) { throw "spec/generate-vectors.mjs --check завершился с ошибкой." }
node (Join-Path $RepoRoot "spec\verify-contracts.mjs")
if ($LASTEXITCODE -ne 0) { throw "spec/verify-contracts.mjs завершился с ошибкой." }

if ($Fast) {
    Write-Host "==> Режим -Fast: сборка фронта, cargo tree и unit-тесты пропущены."
    exit 0
}

Write-Host "==> [3/5] Сборка и проверка типов фронтенда (apps/vessel-gui)..."
Push-Location (Join-Path $RepoRoot "apps\vessel-gui")
try {
    npm.cmd run build
    if ($LASTEXITCODE -ne 0) { throw "npm.cmd run build завершился с ошибкой." }
} finally {
    Pop-Location
}

Write-Host "==> [4/5] Проверка изоляции зависимостей клиента (INV-PRV-2: нет deno_core/v8/botguard)..."
$env:CARGO_INCREMENTAL = "0"
$treeOut = cargo tree --locked -p vessel -e normal 2>&1 | Out-String
if ($LASTEXITCODE -ne 0) {
    Write-Host $treeOut
    throw "cargo tree -p vessel завершился с ошибкой."
}
foreach ($forbiddenCrate in @("deno_core", "v8 ", "rustypipe-botguard", "yandex-music")) {
    if ($treeOut -match [regex]::Escape($forbiddenCrate)) {
        throw "Нарушение INV-PRV-2: запрещённый крейт '$forbiddenCrate' попал в клиентский граф зависимостей!"
    }
}
Write-Host "OK: V8 и серверные провайдеры отсутствуют в графе клиента."

Write-Host "==> [5/5] Тесты ядра (no-default-features и полные lib-тесты)..."
$pdbFiles = Get-ChildItem (Join-Path $RepoRoot "target\debug\deps\vessel_core*.pdb") -ErrorAction SilentlyContinue
if ($pdbFiles) {
    $pdbFiles | Remove-Item -Force -ErrorAction SilentlyContinue
}
cargo test --locked -p vessel-core --no-default-features --lib -- --test-threads=1
if ($LASTEXITCODE -ne 0) { throw "cargo test --no-default-features не прошёл." }

cargo test --locked -p vessel-core --lib -- --test-threads=1
if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel-core --lib не прошёл." }

Write-Host "ALL CHECKS PASSED."
