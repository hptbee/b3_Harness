# Read-only Cargo log comparison for evidence producers. Never emits a native receipt.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$DiscoveryLog,
    [Parameter(Mandatory=$true)][string]$ExecutionLog,
    [Parameter(Mandatory=$true)][int]$DiscoveryExitCode,
    [Parameter(Mandatory=$true)][int]$ExecutionExitCode,
    [Parameter(Mandatory=$true)][ValidateSet('Completed','Canceled','Interrupted','RunnerFailed')][string]$ExecutionState,
    [Parameter(Mandatory=$true)][string[]]$ExpectedSuites,
    [string[]]$RequiredCases = @()
)
$ErrorActionPreference = 'Stop'
$report = [ordered]@{
    schema = 'b3-cargo-log-diagnostic-v1'
    authority = 'DIAGNOSTIC_ONLY'
    classification = 'INCOMPLETE_EVIDENCE'
    discovery_exit = $DiscoveryExitCode
    execution_exit = $ExecutionExitCode
    execution_state = $ExecutionState
    discovery_sha256 = $null
    execution_sha256 = $null
    parser_sha256 = $null
    discovered = 0
    executed = 0
    required = $RequiredCases.Count
    required_matched = 0
    detail = ''
}
function Finish([string]$classification, [string]$detail, [int]$code) {
    $report.classification = $classification
    $report.detail = $detail
    $report | ConvertTo-Json -Depth 4 -Compress
    exit $code
}
function Hash-Bytes([byte[]]$bytes) {
    $h = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($h.ComputeHash($bytes)).Replace('-','').ToLowerInvariant() }
    finally { $h.Dispose() }
}
function Read-Log([string]$path) {
    $f = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        $length = $f.Length
        if ($length -le 0 -or $length -gt 16777216) { throw 'Missing, empty or oversized evidence' }
        $bytes = New-Object byte[] ([int]$length)
        $offset = 0
        while ($offset -lt $bytes.Length) {
            $n = $f.Read($bytes, $offset, $bytes.Length - $offset)
            if ($n -eq 0) { throw 'Evidence truncated during read' }
            $offset += $n
        }
        if ($f.ReadByte() -ne -1) { throw 'Evidence changed during read' }
        $utf8 = New-Object Text.UTF8Encoding($false,$true)
        return [pscustomobject]@{
            Text = $utf8.GetString($bytes).TrimStart([char]0xfeff)
            Hash = Hash-Bytes $bytes
        }
    } finally { $f.Dispose() }
}
function Parse-Log([string]$raw, [bool]$discovery) {
    # Cargo's stderr suite announcements can arrive ahead of the preceding
    # libtest stdout block after stream merging. Pair ORDERED announcements
    # with ORDERED groups delimited by authoritative terminal footer counts;
    # never use the latest seen announcement as the test's suite.
    $headerPattern = '(?m)^[ \t]*Running[ \t\r\n]+(?:unittests[ \t\r\n]+)?((?:src|tests)[\\/][^\r\n ()]+\.rs)[ \t\r\n]+\([ \t]*[^\s)][^\r\n]*\)[ \t]*\r?$|^[ \t]*Doc-tests[ \t\r\n]+([A-Za-z0-9_-]+)[ \t]*\r?$'
    $headers = @([regex]::Matches($raw,$headerPattern) | ForEach-Object {
        if ($_.Groups[1].Success) { $_.Groups[1].Value.Replace('\','/') }
        else { 'doctest/' + $_.Groups[2].Value }
    })
    if ([regex]::Matches($raw,'(?m)^[ \t]*(?:Running|Doc-tests)\b').Count -ne $headers.Count) { throw 'Malformed or additional suite announcements' }
    if ($headers.Count -lt $ExpectedSuites.Count) { throw 'INCOMPLETE: suite announcements' }
    if ($headers.Count -ne $ExpectedSuites.Count) { throw 'Malformed or additional suite announcements' }
    for ($i=0; $i -lt $headers.Count; $i++) {
        if ($headers[$i] -cne $ExpectedSuites[$i]) { throw 'Unexpected or reordered suite announcements' }
    }
    $namePattern = if ($discovery) { '(?m)^([^\r\n]+): test\r?$' } else { '(?m)^test ([^\r\n]+) \.\.\. ok\r?$' }
    $footerPattern = if ($discovery) {
        '(?m)^(\d+) tests?, (\d+) benchmarks?\r?$'
    } else {
        # The existing PowerShell capture may wrap a footer across lines.
        '(?m)^test result: ok\. (\d+) passed;\s*(\d+) failed;\s*(\d+) ignored;\s*(\d+) measured;\s*(\d+) filtered out;\s*finished in [0-9]+(?:\.[0-9]+)?s\s*$'
    }
    $footers = [regex]::Matches($raw,$footerPattern)
    if ($footers.Count -lt $headers.Count) { throw 'INCOMPLETE: suite footers' }
    $footerCandidates = if ($discovery) { [regex]::Matches($raw,'(?m)^\d+ tests?\b').Count } else { [regex]::Matches($raw,'(?m)^test result:').Count }
    if ($footers.Count -ne $headers.Count -or $footerCandidates -ne $footers.Count) { throw 'Malformed or additional suite footers' }
    # The execution start count is a second independent standard output
    # witness. Each footer-delimited group needs exactly one start count,
    # before its first progress or terminal test event. Count all candidates
    # globally, including malformed or trailing records.
    $runningPattern = '(?m)^running (\d+) tests?\r?$'
    $progressPattern = '(?m)^test ([^\r\n]+) has been running for over \d+ seconds\r?$'
    $progressCount = 0
    if (!$discovery -and [regex]::Matches($raw,'(?m)^running\b').Count -ne $headers.Count) { throw 'Missing, malformed or additional execution starts' }
    $all = New-Object 'System.Collections.Generic.List[string]'
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    $start = 0
    for ($i=0; $i -lt $footers.Count; $i++) {
        $footer = $footers[$i]
        $group = $raw.Substring($start, $footer.Index-$start)
        $names = [regex]::Matches($group,$namePattern)
        if ($names.Count -ne [int]$footer.Groups[1].Value) { throw 'Suite footer/name count mismatch' }
        if (!$discovery) {
            $running = [regex]::Matches($group,$runningPattern)
            $progress = [regex]::Matches($group,$progressPattern)
            if ($running.Count -ne 1 -or [int]$running[0].Groups[1].Value -ne $names.Count) { throw 'Execution start/footer/name count mismatch' }
            if (($names.Count -gt 0 -and $running[0].Index -gt $names[0].Index) -or ($progress.Count -gt 0 -and $running[0].Index -gt $progress[0].Index)) { throw 'Execution event precedes suite start' }
            # Both progress and terminal records originate in the same libtest
            # stdout stream. Preserve interleaving of distinct cases, but each
            # case must report progress before its own terminal record.
            $terminalIndices = New-Object 'System.Collections.Generic.Dictionary[string,int]' ([StringComparer]::Ordinal)
            foreach ($name in $names) {
                $identity = $name.Groups[1].Value
                if ($terminalIndices.ContainsKey($identity)) { throw 'Duplicate suite-qualified identity' }
                $terminalIndices.Add($identity,$name.Index)
            }
            foreach ($event in $progress) {
                $identity = $event.Groups[1].Value
                if (!$terminalIndices.ContainsKey($identity)) { throw 'Progress event missing terminal identity in its suite' }
                if ($event.Index -gt $terminalIndices[$identity]) { throw 'Progress event after terminal identity in its suite' }
            }
            $progressCount += $progress.Count
        }
        for ($j=2; $j -lt $footer.Groups.Count; $j++) {
            if ($footer.Groups[$j].Value -ne '0') { throw 'Nonzero failure, exclusion, or benchmark count' }
        }
        if ($names.Count -gt 20000 -or $all.Count + $names.Count -gt 20000) { throw 'Test inventory limit exceeded' }
        foreach ($name in $names) {
            $test = $name.Groups[1].Value
            if ($test.Length -gt 1024 -or $test -match '[\x00-\x1f\x7f]') { throw 'Malformed test identity' }
            $qualified = $headers[$i] + '::' + $test
            if (!$seen.Add($qualified)) { throw 'Duplicate suite-qualified identity' }
            $all.Add($qualified)
        }
        $start = $footer.Index+$footer.Length
    }
    if ([regex]::IsMatch($raw.Substring($start),$namePattern)) { throw 'Test identity after final footer' }
    if (!$discovery -and [regex]::Matches($raw,$progressPattern).Count -ne $progressCount) { throw 'Progress event after final footer' }
    # Reject unexpected test-like records, not merely valid parsed records.
    # This protects a diagnostic from contradictory or malformed extra events.
    $rawNames = [regex]::Matches($raw,$namePattern).Count
    $candidateNames = if ($discovery) {
        [regex]::Matches($raw,'(?m)^.+: (?:test|benchmark)\b[^\r\n]*').Count
    } else {
        [regex]::Matches($raw,'(?m)^test (?!result:)(?![^\r\n]+ has been running for over \d+ seconds\r?$)[^\r\n]*').Count
    }
    if ($rawNames -ne $all.Count -or $candidateNames -ne $all.Count) { throw 'Unexpected or malformed test event' }
    return [pscustomobject]@{ Names=$all.ToArray(); IdentitySet=$seen }
}
if ($ExecutionState -eq 'Canceled') { Finish 'CANCELED_EXECUTION' 'Caller reports cancellation; no execution acceptance' 2 }
if ($ExecutionState -eq 'Interrupted') { Finish 'INCOMPLETE_EVIDENCE' 'Caller reports interruption; no execution acceptance' 2 }
if ($ExecutionState -eq 'RunnerFailed' -or $DiscoveryExitCode -ne 0) { Finish 'RUNNER_FAILURE' 'Caller reports runner or discovery failure' 1 }
try {
    $report.parser_sha256 = Hash-Bytes ([IO.File]::ReadAllBytes($PSCommandPath))
    $discovery = Read-Log $DiscoveryLog
    $execution = Read-Log $ExecutionLog
    $report.discovery_sha256 = $discovery.Hash
    $report.execution_sha256 = $execution.Hash
} catch {
    Finish 'INCOMPLETE_EVIDENCE' 'Cannot read complete bounded UTF-8 evidence' 2
}
if ($ExecutionExitCode -ne 0) {
    if ($execution.Text -match '(?m)^test result: FAILED\.') { Finish 'PRODUCT_TEST_FAILURE' 'Nonzero caller exit and reported test failure' 1 }
    Finish 'RUNNER_FAILURE' 'Nonzero caller execution exit without established test failure' 1
}
if ($execution.Text -match '(?m)^test result: FAILED\.') { Finish 'EVIDENCE_PARSER_FAILURE' 'Reported test failure contradicts caller exit zero' 1 }
try {
    if ($ExpectedSuites.Count -eq 0 -or $ExpectedSuites.Count -gt 1024) { throw 'Expected suite inventory required' }
    $expected = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($suite in $ExpectedSuites) {
        if ($suite -notmatch '^(?:(?:src|tests)/[^\x00-\x20:]+\.rs|doctest/[A-Za-z0-9_-]+)$' -or !$expected.Add($suite)) { throw 'Invalid or duplicate expected suite' }
    }
    $d = Parse-Log $discovery.Text $true
    $e = Parse-Log $execution.Text $false
    $report.discovered = $d.Names.Count
    $report.executed = $e.Names.Count
    if ($d.Names.Count -eq 0) { throw 'INCOMPLETE: empty inventory' }
    if (!$d.IdentitySet.SetEquals($e.IdentitySet)) { throw 'Suite-qualified discovery/execution mismatch' }
    $requiredSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    $resolvedSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    if ($RequiredCases.Count -gt 20000) { throw 'Required identity limit exceeded' }
    foreach ($required in $RequiredCases) {
        if (!$requiredSeen.Add($required)) { throw 'Duplicate requested identity' }
        $matches = @($d.Names | Where-Object {
            $_ -ceq $required -or $_.Substring($_.IndexOf('::')+2) -ceq $required
        })
        if ($matches.Count -eq 0) { throw 'INCOMPLETE: required identity missing' }
        if ($matches.Count -ne 1) { throw 'Ambiguous required identity' }
        if (!$resolvedSeen.Add($matches[0])) { throw 'Duplicate resolved required identity' }
        $report.required_matched++
    }
} catch {
    # Preserve only bounded, fixed parser diagnostics; never echo input log text.
    if ($_.Exception.Message.StartsWith('INCOMPLETE:')) { Finish 'INCOMPLETE_EVIDENCE' 'Incomplete suite or required evidence' 2 }
    Finish 'EVIDENCE_PARSER_FAILURE' 'Parsing, suite completeness or exact identity comparison failed' 1
}
Finish 'VERIFIED_PASS' 'Diagnostic parity only; native receipt authority is unchanged' 0
