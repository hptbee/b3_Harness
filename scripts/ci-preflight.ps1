param(
    [switch]$Fast,
    [string]$ReleaseProof = '',
    [string]$VerifyReleaseProof = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $repoRoot
$timings = @()

function Get-CrateVersion {
    $tomlLine = (Get-Content -LiteralPath (Join-Path $repoRoot 'Cargo.toml') | Where-Object { $_ -match '^\s*version\s*=\s*"([^"]+)"' } | Select-Object -First 1)
    if (-not $tomlLine -or $tomlLine -notmatch '"([^"]+)"') { throw 'Failed to parse version from Cargo.toml' }
    $tomlVer = $Matches[1]
    $lockRaw = Get-Content -Raw -LiteralPath (Join-Path $repoRoot 'Cargo.lock')
    if ($lockRaw -notmatch '(?ms)\[\[package\]\]\s*\r?\nname\s*=\s*"b3"\s*\r?\nversion\s*=\s*"([^"]+)"') {
        throw 'Failed to parse b3 version from Cargo.lock'
    }
    $lockVer = $Matches[1]
    if ($tomlVer -ne $lockVer) {
        throw "Version mismatch: Cargo.toml=$tomlVer Cargo.lock=$lockVer"
    }
    return $tomlVer
}

function Invoke-PreflightStep {
    param(
        [string]$Name,
        [scriptblock]$Action
    )
    Write-Host "=== $Name ==="
    $t0 = Get-Date
    & $Action
    $code = $LASTEXITCODE
    $sec = [math]::Round(((Get-Date) - $t0).TotalSeconds, 2)
    $script:timings += [pscustomobject]@{ Step = $Name; Sec = $sec; Exit = $code }
    if ($code -ne 0) {
        $script:timings | Format-Table -AutoSize
        throw "Preflight step failed: $Name (exit $code)"
    }
}

try {
    if ($VerifyReleaseProof) {
        if (-not (Test-Path -LiteralPath $VerifyReleaseProof)) {
            throw "RELEASE_PROOF_MISSING: $VerifyReleaseProof"
        }
        $kv = @{}
        foreach ($line in (Get-Content -LiteralPath $VerifyReleaseProof)) {
            $t = $line.Trim()
            if (-not $t -or $t.StartsWith('#')) { continue }
            $idx = $t.IndexOf('=')
            if ($idx -gt 0) { $kv[$t.Substring(0, $idx)] = $t.Substring($idx + 1) }
        }
        $headSha = (& git rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or -not $headSha) { throw 'RELEASE_PROOF_FAIL: unable to resolve HEAD' }
        $dirty = (& git status --porcelain)
        if ($LASTEXITCODE -ne 0) { throw 'RELEASE_PROOF_FAIL: git status failed' }
        if ($dirty) { throw 'RELEASE_PROOF_DIRTY: working tree must be clean' }
        $ver = Get-CrateVersion
        if ($kv['schema'] -ne 'b3-release-proof-v1') { throw "RELEASE_PROOF_INVALID: bad schema '$($kv['schema'])'" }
        if ($kv['head_sha'] -ne $headSha) { throw "RELEASE_PROOF_STALE: proof head_sha=$($kv['head_sha']) != HEAD=$headSha" }
        if ($kv['version'] -ne $ver) { throw "RELEASE_PROOF_MISMATCH: proof version=$($kv['version']) != crate=$ver" }
        foreach ($req in @('fmt', 'clippy', 'context_strict', 'cargo_test')) {
            if ($kv[$req] -ne 'PASS') { throw "RELEASE_PROOF_INCOMPLETE: $req=$($kv[$req])" }
        }
        Write-Host "RELEASE_PROOF_OK: head_sha=$headSha version=$ver"
        return
    }

    if ($Fast -and $ReleaseProof) {
        throw 'Cannot combine -Fast with -ReleaseProof; full verification is required for release proofs.'
    }

    Invoke-PreflightStep 'cargo fmt --all -- --check' { cargo fmt --all -- --check }
    Invoke-PreflightStep 'cargo clippy --all-targets -- -D warnings' { cargo clippy --all-targets -- -D warnings }

    $b3Name = if ($IsLinux -or $IsMacOS) { 'b3' } else { 'b3.exe' }

    if ($Fast) {
        Invoke-PreflightStep 'cargo build --bin b3' { cargo build --bin b3 }
        $b3Bin = [IO.Path]::Combine($repoRoot, 'target', 'debug', $b3Name)
        Invoke-PreflightStep 'b3 context measure --strict' { & $b3Bin context measure --strict }
        Invoke-PreflightStep 'cargo test --lib --test eval_contracts' { cargo test --lib --test eval_contracts }
    } else {
        Invoke-PreflightStep 'cargo build --release' { cargo build --release }
        $b3Bin = [IO.Path]::Combine($repoRoot, 'target', 'release', $b3Name)
        Invoke-PreflightStep 'b3 context measure --strict' { & $b3Bin context measure --strict }
        Invoke-PreflightStep 'cargo test' { cargo test }
    }

    if ($ReleaseProof) {
        $dirty = (& git status --porcelain)
        if ($LASTEXITCODE -ne 0) { throw 'RELEASE_PROOF_FAIL: git status failed' }
        if ($dirty) { throw 'RELEASE_PROOF_DIRTY: commit or clean working tree before emitting release proof' }
        $headSha = (& git rev-parse HEAD).Trim()
        $ver = Get-CrateVersion
        $parent = Split-Path -Parent $ReleaseProof
        if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        $body = @(
            'schema=b3-release-proof-v1'
            "head_sha=$headSha"
            "version=$ver"
            'dirty=false'
            'fmt=PASS'
            'clippy=PASS'
            'context_strict=PASS'
            'cargo_test=PASS'
        ) -join "`n"
        Set-Content -LiteralPath $ReleaseProof -Value "$body`n" -NoNewline -Encoding Ascii
        Write-Host "RELEASE_PROOF_WRITTEN: $ReleaseProof (head_sha=$headSha version=$ver)"
    }

    Write-Host "`n=== Preflight Summary ==="
    $timings | Format-Table -AutoSize
} finally {
    Pop-Location
}
