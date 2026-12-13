param(
    [switch]$Fast,
    [switch]$PublicCi
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$PrevLocation = Get-Location
$PrevIncremental = $env:CARGO_INCREMENTAL

try {
    Set-Location $RepoRoot

    Write-Host "==> [1/5] Проверка чистоты публичного дерева и отсутствия секретов..."
    $trackedFiles = git -c core.quotepath=false ls-files
    if ($LASTEXITCODE -ne 0) { throw "git ls-files завершился с ошибкой." }

    $forbiddenExactOrPrefix = @(
        "agents.md", "gemini.md", "claude.md",
        "docs/", "roadmap.md", "tasks.md", "contributing.md",
        "spec/readme.md", "spec/contracts.md",
        ".agents/", ".private/", ".claude/", ".codex/", ".skills/", ".gitnexus/",
        "scratch/", "scripts/", "deploy/",
        "apps/vessel-server", "apps/vessel-server/",
        "vessel-rpc.gif", "vesselserver.zip",
        "server.toml", "vessel-server.toml", "guest_accounts.toml", "vault.key", "secrets.json"
    )

    foreach ($f in $trackedFiles) {
        $norm = $f.Replace('\', '/').ToLowerInvariant()
        foreach ($forb in $forbiddenExactOrPrefix) {
            if ($forb.EndsWith("/")) {
                if ($norm.StartsWith($forb)) { throw "Запрещённый приватный путь в индексе Git: $f" }
            } elseif ($norm -eq $forb -or $norm.StartsWith("$forb/")) {
                throw "Запрещённый приватный путь в индексе Git: $f"
            }
        }
        if ($norm -match '^deploy.*\.py$' -or $norm -match '^release_notes.*\.md$' -or
            ($norm -match '(^|/)\.env(\.|$)' -and $norm -notmatch '\.env\.example$') -or
            $norm -match '\.(db|db-shm|db-wal|sqlite|sqlite3|log|pem|key)$') {
            throw "Запрещённый служебный/секретный файл в индексе Git: $f"
        }
    }

    $secretRegex = '(?i)(-----BEGIN [A-Z ]*PRIVATE KEY-----|VESSEL_VAULT_KEY\s*=\s*["'']?[0-9a-f]{32,}|VESSEL_RELEASE_SIGNING_KEY\s*=\s*["'']?[0-9a-f]{32,}|(?-i:\bvsl_(?:acc|ref|usr)_[A-Za-z0-9_+/=-]{20,}|\bvsl_dev_[A-Za-z0-9_+/=-]{16,}|\by0_[A-Za-z0-9_-]{20,}|AQAA[A-Za-z0-9_-]{30,}|VSLDPAPI1[A-Za-z0-9+/=]{16,}))'
    $skipExts = @(".png", ".jpg", ".jpeg", ".gif", ".ico", ".exe", ".dll", ".lib", ".pdb", ".db", ".sqlite", ".sqlite3", ".wasm", ".zip")
    foreach ($rel in $trackedFiles) {
        $full = Join-Path $RepoRoot $rel
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { continue }
        $ext = [System.IO.Path]::GetExtension($rel).ToLowerInvariant()
        if ($skipExts -contains $ext) { continue }
        $text = [System.IO.File]::ReadAllText($full)
        if ($text -match $secretRegex) {
            throw "Обнаружен потенциальный секрет в отслеживаемом файле $rel"
        }
    }
    Write-Host "OK: секреты в отслеживаемых файлах не найдены."

    Write-Host "==> [2/5] Проверка детерминизма и контрактов spec/..."
    node (Join-Path $RepoRoot "spec\generate-vectors.mjs") --check
    if ($LASTEXITCODE -ne 0) { throw "spec/generate-vectors.mjs --check завершился с ошибкой." }
    node (Join-Path $RepoRoot "spec\verify-contracts.mjs")
    if ($LASTEXITCODE -ne 0) { throw "spec/verify-contracts.mjs завершился с ошибкой." }

    if ($Fast) {
        Write-Host "==> Режим -Fast: сборка фронта, проверка Cargo-графа и unit/integration тесты пропущены."
        exit 0
    }

    Write-Host "==> [3/5] Сборка, контракты, CSS-карантин и тесты фронтенда (apps/vessel-gui)..."
    Push-Location (Join-Path $RepoRoot "apps\vessel-gui")
    try {
        $npmBin = if (Get-Command npm.cmd -ErrorAction SilentlyContinue) { "npm.cmd" } else { "npm" }
        & $npmBin run build
        if ($LASTEXITCODE -ne 0) { throw "Frontend build завершился с ошибкой." }
        & $npmBin run lint:css
        if ($LASTEXITCODE -ne 0) { throw "Frontend CSS quarantine check завершился с ошибкой." }
        & $npmBin run check:contracts
        if ($LASTEXITCODE -ne 0) { throw "Frontend DTO contracts check завершился с ошибкой." }
        & $npmBin run test
        if ($LASTEXITCODE -ne 0) { throw "Frontend unit tests завершились с ошибкой." }
    } finally {
        Pop-Location
    }

    $hasServerWorkspace = Test-Path -LiteralPath (Join-Path $RepoRoot "apps\vessel-server\Cargo.toml")
    if (-not $hasServerWorkspace) {
        Write-Warning "Отсутствует apps/vessel-server/Cargo.toml (чистый публичный клон). Для Cargo в публичном клоне уберите `"apps/vessel-server`" из members корневого Cargo.toml аналогично .github/workflows/ci.yml."
    }

    Write-Host "==> [4/5] Проверка изоляции зависимостей и сборки клиента vessel (INV-PRV-2)..."
    $env:CARGO_INCREMENTAL = "0"
    $treeOut = if ($PublicCi) {
        cargo tree -p vessel 2>&1 | Out-String
    } else {
        cargo tree --locked -p vessel 2>&1 | Out-String
    }
    if ($LASTEXITCODE -ne 0) {
        Write-Host $treeOut
        throw "cargo tree -p vessel завершился с ошибкой."
    }
    $forbiddenCratesRegex = '(?m)\b(deno_core|v8|rustypipe-botguard|yandex-music|blowfish|cbc|md5|aes)\s+v[0-9]'
    if ($treeOut -match $forbiddenCratesRegex) {
        throw "Нарушение INV-PRV-2: запрещённый серверный крейт '$($Matches[1])' обнаружен в графе зависимостей клиента vessel!"
    }
    Write-Host "OK: V8 и серверные крейты отсутствуют во всех типах зависимостей клиента vessel."

    if ($PublicCi) { cargo check -p vessel } else { cargo check --locked -p vessel }
    if ($LASTEXITCODE -ne 0) { throw "cargo check -p vessel завершился с ошибкой." }

    $coreTreeOut = if ($PublicCi) {
        cargo tree -p vessel-core 2>&1 | Out-String
    } else {
        cargo tree --locked -p vessel-core 2>&1 | Out-String
    }
    if ($LASTEXITCODE -ne 0) {
        Write-Host $coreTreeOut
        throw "cargo tree -p vessel-core завершился с ошибкой."
    }
    if ($coreTreeOut -match '(?m)\bopen\s+v[0-9]') {
        throw "Неиспользуемый крейт 'open' обнаружен в графе зависимостей vessel-core!"
    }

    if ($hasServerWorkspace -and -not $PublicCi) {
        $serverTreeOut = cargo tree --locked -p vessel-server 2>&1 | Out-String
        if ($LASTEXITCODE -ne 0) {
            Write-Host $serverTreeOut
            throw "cargo tree -p vessel-server завершился с ошибкой."
        }
        $forbiddenServerCratesRegex = '(?m)\b(cpal|symphonia|keyring|directories|open)\s+v[0-9]'
        if ($serverTreeOut -match $forbiddenServerCratesRegex) {
            throw "Нарушение изоляции сервера: десктопный крейт '$($Matches[1])' обнаружен в графе зависимостей vessel-server!"
        }
        Write-Host "OK: десктопные крейты (cpal/symphonia/keyring/directories/open) отсутствуют в графе vessel-server."
    }

    Write-Host "==> [5/5] Тесты клиента и матрица фич ядра (lib + integration tests)..."
    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RepoRoot "target" }
    $depsDir = Join-Path $targetDir "debug\deps"
    if (Test-Path -LiteralPath $depsDir) {
        Get-ChildItem -LiteralPath $depsDir -Filter "vessel_core*.pdb" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
        Get-ChildItem -LiteralPath $depsDir -Filter "vessel-*.pdb" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    }
    if ($PublicCi) {
        cargo test -p vessel --lib -- --test-threads=1
    } else {
        cargo test --locked -p vessel --lib -- --test-threads=1
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel --lib не прошёл." }

    if ($PublicCi) {
        cargo test -p vessel-core --no-default-features --lib --tests -- --test-threads=1
    } else {
        cargo test --locked -p vessel-core --no-default-features --lib --tests -- --test-threads=1
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo test --no-default-features не прошёл." }

    if ($PublicCi) {
        cargo test -p vessel-core --no-default-features --features desktop-client --lib --tests -- --test-threads=1
    } else {
        cargo test --locked -p vessel-core --no-default-features --features desktop-client --lib --tests -- --test-threads=1
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo test --features desktop-client не прошёл." }

    if ($PublicCi) {
        cargo check -p vessel-core --no-default-features --features server-providers --tests
    } else {
        cargo check --locked -p vessel-core --no-default-features --features server-providers --tests
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo check --features server-providers не прошёл." }

    if ($PublicCi) {
        cargo test -p vessel-core --lib --tests -- --test-threads=1
    } else {
        cargo test --locked -p vessel-core --lib --tests -- --test-threads=1
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel-core не прошёл." }

    Write-Host "ALL CHECKS PASSED."
} finally {
    if ($null -eq $PrevIncremental) { Remove-Item Env:CARGO_INCREMENTAL -ErrorAction SilentlyContinue } else { $env:CARGO_INCREMENTAL = $PrevIncremental }
    Set-Location $PrevLocation
}
