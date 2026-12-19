param(
    [switch]$Fast,
    [string]$ReleaseProof = '',
    [string]$VerifyReleaseProof = '',
    [string]$RepoRoot = ''
)

$ErrorActionPreference = 'Stop'
$callerCwd = (Get-Location).Path
$resolveCallerPath = {
    param([string]$RawPath)
    if ([IO.Path]::IsPathRooted($RawPath)) {
        [IO.Path]::GetFullPath($RawPath)
    } else {
        [IO.Path]::GetFullPath((Join-Path $callerCwd $RawPath))
    }
}
$releaseProofAbs = if ($ReleaseProof) { & $resolveCallerPath $ReleaseProof } else { '' }
$verifyProofAbs = if ($VerifyReleaseProof) { & $resolveCallerPath $VerifyReleaseProof } else { '' }
$repoRoot = if ($RepoRoot) {
    (Resolve-Path -LiteralPath $RepoRoot).Path
} else {
    (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
}
Push-Location $repoRoot
$timings = @()
$isolatedWt = $null
$prevTargetDir = $env:CARGO_TARGET_DIR

function Invoke-GitCaptured {
    param([string[]]$GitArgs)
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $out = & git @GitArgs 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    return [pscustomobject]@{
        ExitCode = $code
        Output   = ($out | Out-String).Trim()
    }
}

function Get-GitHeadSha {
    param([string]$Dir)
    $res = Invoke-GitCaptured @('-C', $Dir, 'rev-parse', '--verify', 'HEAD')
    if ($res.ExitCode -ne 0) {
        throw "RELEASE_PROOF_GIT_FAIL: git rev-parse HEAD failed ($($res.Output))"
    }
    $sha = $res.Output
    if ($sha -notmatch '^[0-9a-f]{40}$') {
        throw "RELEASE_PROOF_GIT_FAIL: invalid HEAD SHA '$sha'"
    }
    return $sha
}

function Assert-GitClean {
    param([string]$Dir, [string]$Context)
    $res = Invoke-GitCaptured @('-C', $Dir, 'status', '--porcelain', '--untracked-files=all', '--ignore-submodules=none')
    if ($res.ExitCode -ne 0) {
        throw "RELEASE_PROOF_GIT_FAIL: git status failed during $Context ($($res.Output))"
    }
    if ($res.Output.Length -gt 0) {
        throw "RELEASE_PROOF_DIRTY: working tree must be clean ($Context)"
    }
}

function Get-CrateVersion {
    param([string]$Dir)
    $tomlPath = Join-Path $Dir 'Cargo.toml'
    $lockPath = Join-Path $Dir 'Cargo.lock'
    if (-not (Test-Path -LiteralPath $tomlPath) -or -not (Test-Path -LiteralPath $lockPath)) {
        throw "RELEASE_PROOF_VERSION_FAIL: missing Cargo.toml or Cargo.lock in $Dir"
    }
    $inPkg = $false
    $tomlVer = ''
    foreach ($line in (Get-Content -LiteralPath $tomlPath)) {
        if ($line -match '^\s*\[([^\]]+)\]\s*$') {
            $inPkg = ($Matches[1].Trim() -eq 'package')
            continue
        }
        if ($inPkg -and $line -match '^\s*version\s*=\s*"([^"]+)"') {
            $tomlVer = $Matches[1]
            break
        }
    }
    if (-not $tomlVer) { throw 'RELEASE_PROOF_VERSION_FAIL: failed to parse [package].version from Cargo.toml' }
    $lockRaw = Get-Content -Raw -LiteralPath $lockPath
    if ($lockRaw -notmatch '(?ms)\[\[package\]\]\s*\r?\nname\s*=\s*"b3"\s*\r?\nversion\s*=\s*"([^"]+)"') {
        throw 'RELEASE_PROOF_VERSION_FAIL: failed to parse b3 version from Cargo.lock'
    }
    $lockVer = $Matches[1]
    if ($tomlVer -ne $lockVer) {
        throw "RELEASE_PROOF_VERSION_MISMATCH: Cargo.toml=$tomlVer Cargo.lock=$lockVer"
    }
    if ($tomlVer -notmatch '^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)?$') {
        throw "RELEASE_PROOF_VERSION_INVALID: '$tomlVer'"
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
    if ($verifyProofAbs) {
        if (-not (Test-Path -LiteralPath $verifyProofAbs -PathType Leaf)) {
            throw "RELEASE_PROOF_MISSING: $verifyProofAbs"
        }
        $allowedKeys = @('schema', 'head_sha', 'version', 'dirty', 'fmt', 'clippy', 'context_strict', 'cargo_test')
        $kv = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([System.StringComparer]::Ordinal)
        $lineNo = 0
        foreach ($line in (Get-Content -LiteralPath $verifyProofAbs)) {
            $lineNo++
            $t = $line.TrimEnd("`r").Trim()
            if (-not $t -or $t.StartsWith('#')) { continue }
            $idx = $t.IndexOf('=')
            if ($idx -le 0) {
                throw "RELEASE_PROOF_MALFORMED: line $lineNo missing key=value"
            }
            $k = $t.Substring(0, $idx)
            $v = $t.Substring($idx + 1)
            if (-not $v) {
                throw "RELEASE_PROOF_MALFORMED: line $lineNo empty value for '$k'"
            }
            if ($allowedKeys -cnotcontains $k) {
                throw "RELEASE_PROOF_MALFORMED: unexpected field '$k' on line $lineNo"
            }
            if ($kv.ContainsKey($k)) {
                throw "RELEASE_PROOF_DUPLICATE_KEY: duplicate field '$k' on line $lineNo"
            }
            $kv[$k] = $v
        }
        foreach ($req in $allowedKeys) {
            if (-not $kv.ContainsKey($req)) {
                throw "RELEASE_PROOF_MISSING_FIELD: missing required field '$req'"
            }
        }
        if ($kv['schema'] -cne 'b3-release-proof-v1') {
            throw "RELEASE_PROOF_INVALID: bad schema '$($kv['schema'])'"
        }
        if ($kv['head_sha'] -cnotmatch '^[0-9a-f]{40}$') {
            throw "RELEASE_PROOF_MALFORMED: invalid head_sha '$($kv['head_sha'])'"
        }
        if ($kv['version'] -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)?$') {
            throw "RELEASE_PROOF_MALFORMED: invalid version '$($kv['version'])'"
        }
        if ($kv['dirty'] -cne 'false') {
            throw "RELEASE_PROOF_DIRTY_FIELD: expected dirty=false, got '$($kv['dirty'])'"
        }
        foreach ($checkKey in @('fmt', 'clippy', 'context_strict', 'cargo_test')) {
            if ($kv[$checkKey] -cne 'PASS') {
                throw "RELEASE_PROOF_INCOMPLETE: $checkKey=$($kv[$checkKey])"
            }
        }
        Assert-GitClean -Dir $repoRoot -Context 'verify-release-proof'
        $headSha = Get-GitHeadSha -Dir $repoRoot
        $ver = Get-CrateVersion -Dir $repoRoot
        if ($kv['head_sha'] -cne $headSha) {
            throw "RELEASE_PROOF_STALE: proof head_sha=$($kv['head_sha']) != HEAD=$headSha"
        }
        if ($kv['version'] -cne $ver) {
            throw "RELEASE_PROOF_MISMATCH: proof version=$($kv['version']) != crate=$ver"
        }
        Write-Host "RELEASE_PROOF_OK: head_sha=$headSha version=$ver"
        return
    }

    if ($Fast -and $releaseProofAbs) {
        throw 'Cannot combine -Fast with -ReleaseProof; full verification is required for release proofs.'
    }

    $preHead = $null
    $preVer = $null
    $workDir = $repoRoot
    if ($releaseProofAbs) {
        Assert-GitClean -Dir $repoRoot -Context 'pre-verify'
        $preHead = Get-GitHeadSha -Dir $repoRoot
        $preVer = Get-CrateVersion -Dir $repoRoot
        $isolatedWt = Join-Path ([IO.Path]::GetTempPath()) ("b3-release-proof-wt-$PID-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
        $wtRes = Invoke-GitCaptured @('-C', $repoRoot, 'worktree', 'add', '--detach', $isolatedWt, $preHead)
        if ($wtRes.ExitCode -ne 0) {
            $isolatedWt = $null
            throw "RELEASE_PROOF_GIT_FAIL: failed to create isolated snapshot worktree ($($wtRes.Output))"
        }
        $workDir = $isolatedWt
        if (-not $env:CARGO_TARGET_DIR) {
            $env:CARGO_TARGET_DIR = Join-Path $repoRoot 'target'
        }
        Set-Location $workDir
    }

    Invoke-PreflightStep 'cargo fmt --all -- --check' { cargo fmt --all -- --check }
    Invoke-PreflightStep 'cargo clippy --all-targets -- -D warnings' { cargo clippy --all-targets -- -D warnings }

    $b3Name = if ($IsLinux -or $IsMacOS) { 'b3' } else { 'b3.exe' }
    $targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $workDir 'target' }

    if ($Fast) {
        Invoke-PreflightStep 'cargo build --bin b3' { cargo build --bin b3 }
        $b3Bin = [IO.Path]::Combine($targetRoot, 'debug', $b3Name)
        Invoke-PreflightStep 'b3 context measure --strict' { & $b3Bin context measure --strict }
        Invoke-PreflightStep 'cargo test --lib --test eval_contracts' { cargo test --lib --test eval_contracts }
    } else {
        Invoke-PreflightStep 'cargo build --release' { cargo build --release }
        $b3Bin = [IO.Path]::Combine($targetRoot, 'release', $b3Name)
        Invoke-PreflightStep 'b3 context measure --strict' { & $b3Bin context measure --strict }
        Invoke-PreflightStep 'cargo test' { cargo test }
    }

    if ($releaseProofAbs) {
        Assert-GitClean -Dir $workDir -Context 'post-verify-snapshot'
        $snapHead = Get-GitHeadSha -Dir $workDir
        if ($snapHead -cne $preHead) {
            throw "RELEASE_PROOF_DRIFT: snapshot HEAD changed ($preHead -> $snapHead)"
        }
        Assert-GitClean -Dir $repoRoot -Context 'post-verify-repo'
        $postHead = Get-GitHeadSha -Dir $repoRoot
        $postVer = Get-CrateVersion -Dir $repoRoot
        if ($postHead -cne $preHead) {
            throw "RELEASE_PROOF_DRIFT: repo HEAD changed during verification ($preHead -> $postHead)"
        }
        if ($postVer -cne $preVer) {
            throw "RELEASE_PROOF_DRIFT: crate version changed during verification ($preVer -> $postVer)"
        }
        $parent = Split-Path -Parent $releaseProofAbs
        if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        $body = @(
            'schema=b3-release-proof-v1'
            "head_sha=$preHead"
            "version=$preVer"
            'dirty=false'
            'fmt=PASS'
            'clippy=PASS'
            'context_strict=PASS'
            'cargo_test=PASS'
        ) -join "`n"
        Set-Content -LiteralPath $releaseProofAbs -Value "$body`n" -NoNewline -Encoding Ascii
        Write-Host "RELEASE_PROOF_WRITTEN: $releaseProofAbs (head_sha=$preHead version=$preVer)"
    }

    Write-Host "`n=== Preflight Summary ==="
    $timings | Format-Table -AutoSize
} finally {
    if ($null -eq $prevTargetDir) {
        Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_TARGET_DIR = $prevTargetDir
    }
    Pop-Location
    if ($isolatedWt -and (Test-Path -LiteralPath $isolatedWt)) {
        $null = Invoke-GitCaptured @('-C', $repoRoot, 'worktree', 'remove', '--force', $isolatedWt)
        if (Test-Path -LiteralPath $isolatedWt) {
            Remove-Item -LiteralPath $isolatedWt -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
