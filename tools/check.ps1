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
        "apps/vessel-gui/src/themes/premium", "apps/vessel-gui/src/themes/premium/",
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
        if ($norm -match '(^|/)deploy[^/]*\.py$' -or $norm -match '^release_notes.*\.md$' -or
            $norm -match '^docs\.' -or
            ($norm -match '(^|/)\.env(\.|$)' -and $norm -notmatch '\.env\.example$') -or
            $norm -match '\.(db|db-shm|db-wal|sqlite|sqlite3|log|pem|key|rar|7z)$') {
            throw "Запрещённый служебный/секретный файл в индексе Git: $f"
        }
    }

    $secretRegex = '(?i)(-----BEGIN [A-Z ]*PRIVATE KEY-----|VESSEL_VAULT_KEY\s*=\s*["'']?[0-9a-f]{32,}|VESSEL_RELEASE_SIGNING_KEY\s*=\s*["'']?[0-9a-f]{32,}|(?-i:\bvsl_(?:acc|ref|usr)_[A-Za-z0-9_+/=-]{20,}|\bvsl_dev_[A-Za-z0-9_+/=-]{16,}|\by0_[A-Za-z0-9_-]{20,}|AQAA[A-Za-z0-9_-]{30,}|VSLDPAPI1[A-Za-z0-9+/=]{16,}|\bsp_dc=[A-Za-z0-9._-]{20,}|\bghp_[A-Za-z0-9]{20,}|\bgithub_pat_[A-Za-z0-9_]{20,}))'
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

    $bundledFfmpeg = Join-Path $RepoRoot "apps\vessel-gui\src-tauri\resources\ffmpeg.exe"
    $expectedFfmpegSha256 = "04E1307997530F9CF2FE35CBA2CA7E8875CA91DA02F89D6C7243DF819C94AD00"
    if (Test-Path -LiteralPath $bundledFfmpeg -PathType Leaf) {
        $actualFfmpegHash = (Get-FileHash -LiteralPath $bundledFfmpeg -Algorithm SHA256).Hash.ToUpperInvariant()
        if ($actualFfmpegHash -ne $expectedFfmpegSha256) {
            throw "Нарушение целостности bundled ffmpeg.exe: SHA-256 $actualFfmpegHash != $expectedFfmpegSha256"
        }
        Write-Host "OK: bundled ffmpeg.exe SHA-256 верифицирован."
    } elseif ($PublicCi) {
        throw "Отсутствует обязательный bundled ffmpeg.exe для релизной проверки: $bundledFfmpeg"
    }

    Write-Host "==> [2/5] Проверка детерминизма и контрактов spec/..."
    node (Join-Path $RepoRoot "spec\generate-vectors.mjs") --check
    if ($LASTEXITCODE -ne 0) { throw "spec/generate-vectors.mjs --check завершился с ошибкой." }
    node (Join-Path $RepoRoot "spec\verify-contracts.mjs")
    if ($LASTEXITCODE -ne 0) { throw "spec/verify-contracts.mjs завершился с ошибкой." }
    if (-not $PublicCi -and (Test-Path -LiteralPath (Join-Path $RepoRoot "docs\README.md")) -and (Test-Path -LiteralPath (Join-Path $RepoRoot "tools\check-docs.mjs"))) {
        node (Join-Path $RepoRoot "tools\check-docs.mjs")
        if ($LASTEXITCODE -ne 0) { throw "tools/check-docs.mjs обнаружил расхождения в docs/." }
    }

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
        & $npmBin run typecheck:tests
        if ($LASTEXITCODE -ne 0) { throw "Frontend tests typecheck (tsconfig.test.json) завершился с ошибкой." }
        & $npmBin run lint:css
        if ($LASTEXITCODE -ne 0) { throw "Frontend CSS quarantine check завершился с ошибкой." }
        & $npmBin run check:themes
        if ($LASTEXITCODE -ne 0) { throw "Frontend theme DOM contracts check завершился с ошибкой." }
        & $npmBin run check:contracts
        if ($LASTEXITCODE -ne 0) { throw "Frontend DTO contracts check завершился с ошибкой." }
        & $npmBin run test
        if ($LASTEXITCODE -ne 0) { throw "Frontend unit tests завершились с ошибкой." }
    } finally {
        Pop-Location
    }

    $hasServerWorkspace = Test-Path -LiteralPath (Join-Path $RepoRoot "apps\vessel-server\Cargo.toml")

    # Проверка синхронности версий workspace-крейтов (vessel-core, vessel-protocol, vessel-common, vessel, vessel-server).
    $rootVer = if ((Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw) -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "" }
    $crateManifests = @(
        "crates\vessel-protocol\Cargo.toml",
        "crates\vessel-common\Cargo.toml",
        "apps\vessel-gui\src-tauri\Cargo.toml"
    )
    if ($hasServerWorkspace -and -not $PublicCi) {
        $crateManifests += "apps\vessel-server\Cargo.toml"
    }
    foreach ($cm in $crateManifests) {
        $cmPath = Join-Path $RepoRoot $cm
        $cmVer = if ((Get-Content $cmPath -Raw) -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "" }
        if ($cmVer -ne $rootVer) {
            throw "Рассинхронизация версии workspace: $cm ($cmVer) != Cargo.toml ($rootVer)"
        }
    }
    $pkgJson = Get-Content (Join-Path $RepoRoot "apps\vessel-gui\package.json") -Raw | ConvertFrom-Json
    if ($pkgJson.version -ne $rootVer) {
        throw "Рассинхронизация версии фронтенда: apps/vessel-gui/package.json ($($pkgJson.version)) != Cargo.toml ($rootVer)"
    }
    $tauriConf = Get-Content (Join-Path $RepoRoot "apps\vessel-gui\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
    if ($tauriConf.version -ne $rootVer) {
        throw "Рассинхронизация версии Tauri: apps/vessel-gui/src-tauri/tauri.conf.json ($($tauriConf.version)) != Cargo.toml ($rootVer)"
    }

    function Invoke-CargoTree([string[]]$CargoArgs) {
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        $out = (& cargo tree @CargoArgs 2>&1 | Out-String)
        $code = $LASTEXITCODE
        $ErrorActionPreference = $prevEap
        return @{ Output = $out; ExitCode = $code }
    }

    Write-Host "==> [4/5] Проверка изоляции зависимостей и сборки клиента vessel (INV-C1 / INV-PRV-2)..."
    $env:CARGO_INCREMENTAL = "0"
    $treeRes = Invoke-CargoTree @("--locked", "-p", "vessel")
    $treeOut = $treeRes.Output
    if ($treeRes.ExitCode -ne 0) {
        Write-Host $treeOut
        throw "cargo tree -p vessel завершился с ошибкой."
    }
    $forbiddenCratesRegex = '(?m)\b(vessel-providers|deno_core|v8|rustypipe-botguard|yandex-music|blowfish|cbc|md5|aes)\s+v[0-9]'
    if ($treeOut -match $forbiddenCratesRegex) {
        throw "Нарушение INV-C1/INV-PRV-2: запрещённый серверный крейт '$($Matches[1])' обнаружен в графе зависимостей клиента vessel!"
    }
    Write-Host "OK: vessel-providers, V8 и серверные крейты отсутствуют во всех типах зависимостей клиента vessel."

    cargo check --locked -p vessel
    if ($LASTEXITCODE -ne 0) { throw "cargo check -p vessel завершился с ошибкой." }

    $coreTreeRes = Invoke-CargoTree @("--locked", "-p", "vessel-core")
    $coreTreeOut = $coreTreeRes.Output
    if ($coreTreeRes.ExitCode -ne 0) {
        Write-Host $coreTreeOut
        throw "cargo tree -p vessel-core завершился с ошибкой."
    }
    if ($coreTreeOut -match '(?m)\bopen\s+v[0-9]') {
        throw "Неиспользуемый крейт 'open' обнаружен в графе зависимостей vessel-core!"
    }

    if ($hasServerWorkspace -and -not $PublicCi) {
        $serverTreeRes = Invoke-CargoTree @("--locked", "--manifest-path", (Join-Path $RepoRoot "apps\vessel-server\Cargo.toml"), "-p", "vessel-server")
        $serverTreeOut = $serverTreeRes.Output
        if ($serverTreeRes.ExitCode -ne 0) {
            Write-Host $serverTreeOut
            throw "cargo tree -p vessel-server завершился с ошибкой."
        }
        $forbiddenServerCratesRegex = '(?m)\b(vessel-core|cpal|symphonia|keyring|directories|open)\s+v[0-9]'
        if ($serverTreeOut -match $forbiddenServerCratesRegex) {
            throw "Нарушение изоляции сервера: клиентский/десктопный крейт '$($Matches[1])' обнаружен в графе зависимостей vessel-server!"
        }
        Write-Host "OK: vessel-core и десктопные крейты (cpal/symphonia/keyring/directories/open) отсутствуют в графе vessel-server."
    }

    Write-Host "==> [5/5] Тесты клиента и матрица фич ядра (lib + integration tests)..."
    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RepoRoot "target" }
    $depsDir = Join-Path $targetDir "debug\deps"
    if (Test-Path -LiteralPath $depsDir) {
        Get-ChildItem -LiteralPath $depsDir -Filter "vessel_core*.pdb" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
        Get-ChildItem -LiteralPath $depsDir -Filter "vessel-*.pdb" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    }
    cargo test --locked -p vessel --lib -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel --lib не прошёл." }

    cargo test --locked -p vessel-protocol --features ts-bindings --lib -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel-protocol (--features ts-bindings) не прошёл." }

    cargo test --locked -p vessel-common --lib -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel-common не прошёл." }

    cargo test --locked -p vessel-core --no-default-features --lib --tests -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "cargo test --no-default-features не прошёл." }

    cargo test --locked -p vessel-core --lib --tests -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "cargo test -p vessel-core не прошёл." }

    Write-Host "ALL CHECKS PASSED."
} finally {
    if ($null -eq $PrevIncremental) { Remove-Item Env:CARGO_INCREMENTAL -ErrorAction SilentlyContinue } else { $env:CARGO_INCREMENTAL = $PrevIncremental }
    Set-Location $PrevLocation
}
