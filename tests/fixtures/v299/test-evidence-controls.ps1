param([Parameter(Mandatory=$true)][string]$Parser,[Parameter(Mandatory=$true)][string]$OutputDir)
$ErrorActionPreference='Stop'
[IO.Directory]::CreateDirectory($OutputDir)|Out-Null
$suites = @('src/lib.rs','tests/demo.rs','doctest/b3')
# Compact representative stream: headers arrive ahead of prior suite stdout,
# and two different suites have the same bare case name.
$discovery = @(
    '     Running unittests src\lib.rs (target/lib.exe)',
    '     Running tests\demo.rs (target/demo.exe)',
    'alpha: test',
    'same: test',
    '2 tests, 0 benchmarks',
    'same: test',
    '   Doc-tests b3',
    '1 test, 0 benchmarks',
    '0 tests, 0 benchmarks'
) -join [Environment]::NewLine
$footer2='test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'
$footer1='test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'
$footer0='test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'
$execution = @(
    '     Running unittests src\lib.rs (target/lib.exe)',
    'running 2 tests',
    'test same has been running for over 60 seconds',
    'test same ... ok',
    'test alpha ... ok',
    $footer2,
    '     Running tests\demo.rs (target/demo.exe)',
    'running 1 test',
    'test same ... ok',
    $footer1,
    '   Doc-tests b3',
    'running 0 tests',
    $footer0
) -join [Environment]::NewLine
$utf8 = New-Object Text.UTF8Encoding($false)
$count = 0
function Hash-File([string]$path) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($hash.ComputeHash([IO.File]::ReadAllBytes($path))).Replace('-','').ToLowerInvariant() }
    finally { $hash.Dispose() }
}
function Check-Case(
    [string]$name,[string]$d,[string]$e,[string]$classification,[int]$rc,
    [int]$dRc=0,[int]$eRc=0,[string]$state='Completed',
    [string[]]$required=@('src/lib.rs::same','tests/demo.rs::same','alpha'),
    [string[]]$expectedSuites=$suites
) {
    $dPath=Join-Path $OutputDir "$name-discovery.log"
    $ePath=Join-Path $OutputDir "$name-execution.log"
    [IO.File]::WriteAllText($dPath,$d,$utf8)
    [IO.File]::WriteAllText($ePath,$e,$utf8)
    $beforeD=(Hash-File $dPath)
    $beforeE=(Hash-File $ePath)
    $beforeCount=@(Get-ChildItem -LiteralPath $OutputDir -Force).Count
    $out=& $Parser -DiscoveryLog $dPath -ExecutionLog $ePath -DiscoveryExitCode $dRc -ExecutionExitCode $eRc -ExecutionState $state -ExpectedSuites $expectedSuites -RequiredCases $required
    $actualRc=$LASTEXITCODE
    $result=$out|ConvertFrom-Json
    if ($actualRc -ne $rc -or $result.classification -cne $classification -or $result.authority -cne 'DIAGNOSTIC_ONLY') { throw "$name wrong outcome: RC=$actualRc output=$out" }
    if ($rc -eq 0) {
        if ($result.discovered -ne 3 -or $result.executed -ne 3 -or $result.required_matched -ne $required.Count) { throw "$name wrong inventory parity" }
        if ($result.discovery_sha256 -cne $beforeD -or $result.execution_sha256 -cne $beforeE -or $result.parser_sha256 -cne (Hash-File $Parser)) { throw "$name wrong provenance" }
    }
    if ((Hash-File $dPath) -cne $beforeD -or (Hash-File $ePath) -cne $beforeE) { throw "$name mutated original evidence" }
    if (@(Get-ChildItem -LiteralPath $OutputDir -Force).Count -ne $beforeCount) { throw "$name unexpectedly created an artifact" }
    $script:count++
    Write-Output "$name RC=$actualRc $classification"
}
Check-Case interleaved $discovery $execution VERIFIED_PASS 0
# Keep valid per-case interleaving, including repeat progress for an unfinished
# case after another case has already terminated, and wrapped announcement/footer.
Check-Case progress-other-case-after-terminal $discovery ($execution.Replace('test alpha ... ok',('test alpha has been running for over 60 seconds'+[Environment]::NewLine+'test alpha has been running for over 90 seconds'+[Environment]::NewLine+'test alpha ... ok'))) VERIFIED_PASS 0
$wrappedHeader='     Running unittests'+[Environment]::NewLine+'src\lib.rs'+[Environment]::NewLine+'(target/Program Files (x86)/lib.exe)'
Check-Case wrapped-header-footer ($discovery.Replace('     Running unittests src\lib.rs (target/lib.exe)',$wrappedHeader)) ($execution.Replace('     Running unittests src\lib.rs (target/lib.exe)',$wrappedHeader).Replace($footer2,$footer2.Replace('; 0 measured;',(';' + [Environment]::NewLine + '0 measured;')))) VERIFIED_PASS 0
Check-Case incomplete-header-open ($discovery.Replace('(target/lib.exe)','(')) $execution EVIDENCE_PARSER_FAILURE 1
Check-Case incomplete-header-close $discovery ($execution.Replace('(target/lib.exe)','(target/lib.exe')) EVIDENCE_PARSER_FAILURE 1
Check-Case progress-after-own-terminal $discovery ($execution.Replace('test alpha ... ok',('test same has been running for over 90 seconds'+[Environment]::NewLine+'test alpha ... ok'))) EVIDENCE_PARSER_FAILURE 1
Check-Case ambiguous-required $discovery $execution EVIDENCE_PARSER_FAILURE 1 -required @('same')
Check-Case missing-required $discovery $execution INCOMPLETE_EVIDENCE 2 -required @('not-discovered')
Check-Case duplicate-required $discovery $execution EVIDENCE_PARSER_FAILURE 1 -required @('alpha','alpha')
Check-Case duplicate-alias-required $discovery $execution EVIDENCE_PARSER_FAILURE 1 -required @('alpha','src/lib.rs::alpha')
Check-Case duplicate-suite $discovery $execution EVIDENCE_PARSER_FAILURE 1 -expectedSuites @('src/lib.rs','src/lib.rs','doctest/b3')
Check-Case duplicate-case ($discovery.Replace('alpha: test','same: test')) ($execution.Replace('test alpha ... ok','test same ... ok')) EVIDENCE_PARSER_FAILURE 1
Check-Case suite-reordered ($discovery.Replace('src\lib.rs','tests\other.rs')) $execution EVIDENCE_PARSER_FAILURE 1
Check-Case extra-announcement ($discovery + [Environment]::NewLine + '     Running invalid target') $execution EVIDENCE_PARSER_FAILURE 1
Check-Case duration-valid-integer-decimal $discovery ($execution.Replace($footer2,$footer2.Replace('0.00s','12s')).Replace($footer1,$footer1.Replace('0.00s','12.34s'))) VERIFIED_PASS 0
Check-Case duration-dot-only $discovery ($execution.Replace($footer2,$footer2.Replace('0.00s','.s'))) INCOMPLETE_EVIDENCE 2
Check-Case duration-multiple-dots $discovery ($execution.Replace($footer2,$footer2.Replace('0.00s','0.0.0s'))) INCOMPLETE_EVIDENCE 2
Check-Case duration-leading-dot $discovery ($execution.Replace($footer2,$footer2.Replace('0.00s','.5s'))) INCOMPLETE_EVIDENCE 2
Check-Case duration-trailing-dot $discovery ($execution.Replace($footer2,$footer2.Replace('0.00s','1.s'))) INCOMPLETE_EVIDENCE 2
Check-Case footer-truncated $discovery ($execution.Replace($footer0,'')) INCOMPLETE_EVIDENCE 2
Check-Case suite-missing ($discovery.Replace('   Doc-tests b3','')) $execution INCOMPLETE_EVIDENCE 2
Check-Case extra-footer $discovery ($execution+[Environment]::NewLine+$footer0) EVIDENCE_PARSER_FAILURE 1
Check-Case extra-malformed-footer $discovery ($execution+[Environment]::NewLine+'test result: ok nonsense') EVIDENCE_PARSER_FAILURE 1
Check-Case count-mismatch ($discovery.Replace('2 tests, 0 benchmarks','1 test, 0 benchmarks')) $execution EVIDENCE_PARSER_FAILURE 1
Check-Case running-count-mismatch $discovery ($execution.Replace('running 2 tests','running 3 tests')) EVIDENCE_PARSER_FAILURE 1
Check-Case running-count-missing $discovery ($execution.Replace('running 2 tests','')) EVIDENCE_PARSER_FAILURE 1
Check-Case running-count-duplicate $discovery ($execution.Replace('running 2 tests',('running 2 tests'+[Environment]::NewLine+'running 2 tests'))) EVIDENCE_PARSER_FAILURE 1
Check-Case running-count-malformed $discovery ($execution.Replace('running 2 tests','running two tests')) EVIDENCE_PARSER_FAILURE 1
Check-Case running-count-after-last-footer $discovery ($execution+[Environment]::NewLine+'running 0 tests') EVIDENCE_PARSER_FAILURE 1
Check-Case running-count-after-first-test $discovery ($execution.Replace(('running 2 tests'+[Environment]::NewLine+'test same has been running for over 60 seconds'),('test same has been running for over 60 seconds'+[Environment]::NewLine+'running 2 tests'))) EVIDENCE_PARSER_FAILURE 1
Check-Case progress-unknown $discovery ($execution.Replace('test same has been running','test surprise has been running')) EVIDENCE_PARSER_FAILURE 1
Check-Case progress-cross-suite $discovery ($execution.Replace('test same has been running for over 60 seconds','').Replace('running 1 test',('running 1 test'+[Environment]::NewLine+'test alpha has been running for over 60 seconds'))) EVIDENCE_PARSER_FAILURE 1
Check-Case progress-after-last-footer $discovery ($execution+[Environment]::NewLine+'test same has been running for over 60 seconds') EVIDENCE_PARSER_FAILURE 1
Check-Case extra-event $discovery ($execution+[Environment]::NewLine+'test surprise ... ok') EVIDENCE_PARSER_FAILURE 1
Check-Case malformed-event $discovery ($execution+[Environment]::NewLine+'test surprise ...') EVIDENCE_PARSER_FAILURE 1
Check-Case case-mismatch $discovery ($execution.Replace('test alpha ... ok','test ALPHA ... ok')) EVIDENCE_PARSER_FAILURE 1
Check-Case skipped $discovery ($execution.Replace($footer2,$footer2.Replace('0 ignored','1 ignored'))) EVIDENCE_PARSER_FAILURE 1
Check-Case benchmark ($discovery.Replace('2 tests, 0 benchmarks','2 tests, 1 benchmark')) $execution EVIDENCE_PARSER_FAILURE 1
Check-Case real-test-failure $discovery ($execution.Replace($footer2,'test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s')) PRODUCT_TEST_FAILURE 1 -eRc 101
Check-Case contradictory-failure $discovery ($execution.Replace($footer2,'test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s')) EVIDENCE_PARSER_FAILURE 1
Check-Case nonzero-completed $discovery $execution RUNNER_FAILURE 1 -eRc 7
Check-Case discovery-failed $discovery $execution RUNNER_FAILURE 1 -dRc 9
Check-Case runner-failed $discovery $execution RUNNER_FAILURE 1 -state RunnerFailed
Check-Case canceled $discovery $execution CANCELED_EXECUTION 2 -state Canceled
Check-Case interrupted $discovery $execution INCOMPLETE_EVIDENCE 2 -state Interrupted
Check-Case empty-log $discovery '' INCOMPLETE_EVIDENCE 2
if ($count -ne 46) { throw "Expected 46 cases, got $count" }
Write-Output "T008_CONTROLS_OK: cases=$count"
