#Requires -Version 7.3
<#
.SYNOPSIS
Build and prepare private M2/M6 evidence without starting audio devices.
.DESCRIPTION
Runs host checks, generated measurement fixtures and one unpaced memory replay
per block size. The only device query is the anonymous WASAPI inventory. This
script never arms a route or qualifies physical protection or wired stability.
Use a new output directory for every attempt; failed evidence is retained.
#>
[CmdletBinding()]
param([string]$OutputDirectory)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (!$IsWindows) { throw 'This preparation entry point requires Windows x64 and MSVC.' }
$repo = Split-Path $PSScriptRoot -Parent
if (!$OutputDirectory) {
    $stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssZ')
    $suffix = [guid]::NewGuid().ToString('N').Substring(0, 8)
    $OutputDirectory = Join-Path $repo "target/m2-m6-prep-$stamp-$suffix"
}
$destination = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $destination) { throw 'Use a new output directory; existing evidence is never overwritten.' }
$null = New-Item -ItemType Directory -Path $destination
$logs = Join-Path $destination 'logs'
$fixtures = Join-Path $destination 'fixtures'
$null = New-Item -ItemType Directory -Path $logs, $fixtures
$checks = [Collections.Generic.List[object]]::new()
$started = [DateTime]::UtcNow.ToString('o')
$revision = $null
$treeState = $null
$complete = $false
$terminalFailure = $null
$script:preparationStage = 'prerequisites'
$sourceBefore = $null
$sourcesUnchanged = $null
$build = Join-Path $repo 'build/m2-m6-prep'

function Invoke-Recorded {
    param(
        [string]$Name,
        [string]$Program,
        [string[]]$Arguments = @(),
        [string]$Kind = 'host_check',
        [switch]$AllowFailure
    )
    $script:preparationStage = $Name
    Write-Host "Running $Name"
    $watch = [Diagnostics.Stopwatch]::StartNew()
    try {
        $lines = @(& $Program @Arguments 2>&1)
        $code = $LASTEXITCODE
    }
    catch {
        $lines = @($_.Exception.Message)
        $code = -1
    }
    $watch.Stop()
    $content = ($lines | ForEach-Object { $_.ToString() }) -join "`n"
    $content | Set-Content -LiteralPath (Join-Path $logs "$Name.log") -Encoding utf8NoBOM
    $checks.Add([ordered]@{
        name = $Name; kind = $Kind; exit_code = $code
        elapsed_seconds = $watch.Elapsed.TotalSeconds; log = "logs/$Name.log"
        program = $Program; arguments = $Arguments
    })
    if ($code -ne 0 -and !$AllowFailure) { throw "Preparation stopped at $Name; retain its log and investigate." }
    return $content
}

function Write-Json {
    param([object]$Value, [string]$Path)
    $Value | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $Path -Encoding utf8NoBOM
}

function Get-SourceIdentity {
    # NUL-separated names avoid ambiguous spaces, quoting or line breaks.
    $names = & git ls-files --cached --others --exclude-standard -z
    if ($LASTEXITCODE -ne 0) { throw 'Could not enumerate the source snapshot.' }
    foreach ($name in (($names -join "`n").Split([char]0, [StringSplitOptions]::RemoveEmptyEntries) | Sort-Object -Unique)) {
        $path = Join-Path $repo $name
        if ([IO.Path]::GetFullPath($path).StartsWith($destination + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            continue # A custom, non-ignored evidence directory is not source.
        }
        [ordered]@{ path = $name; sha256 = if (Test-Path -LiteralPath $path -PathType Leaf) {
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        } else { $null } }
    }
}

Push-Location $repo
try {
    foreach ($tool in 'git', 'cargo', 'rustc', 'python', 'cmake', 'ctest', 'ninja') {
        $null = Get-Command $tool -ErrorAction Stop
    }
    . (Join-Path $PSScriptRoot 'Enter-Msvc.ps1')
    $revision = (Invoke-Recorded 'revision' 'git' @('rev-parse', 'HEAD') -Kind 'provenance').Trim()
    $treeState = Invoke-Recorded 'working-tree' 'git' @('status', '--porcelain=v1') -Kind 'provenance'
    $script:preparationStage = 'source-snapshot-before'
    $sourceBefore = @(Get-SourceIdentity)
    Write-Json $sourceBefore (Join-Path $destination 'sources-before.json')
    $null = Invoke-Recorded 'rust-version' 'rustc' @('-Vv') -Kind 'provenance'
    $null = Invoke-Recorded 'cargo-version' 'cargo' @('-V') -Kind 'provenance'
    $null = Invoke-Recorded 'python-version' 'python' @('--version') -Kind 'provenance'
    $null = Invoke-Recorded 'cmake-version' 'cmake' @('--version') -Kind 'provenance'
    $null = Invoke-Recorded 'ninja-version' 'ninja' @('--version') -Kind 'provenance'
    $null = Invoke-Recorded 'format' 'cargo' @('fmt', '--all', '--', '--check')
    $null = Invoke-Recorded 'clippy' 'cargo' @('clippy', '--workspace', '--all-features', '--all-targets', '--locked', '--', '-D', 'warnings')
    $null = Invoke-Recorded 'rust-debug' 'cargo' @('test', '--workspace', '--all-features', '--locked')
    $null = Invoke-Recorded 'rust-release' 'cargo' @('test', '--release', '--workspace', '--all-features', '--locked')
    $null = Invoke-Recorded 'm6-analyzer-tests' 'python' @('-B', 'tests/m6_measure_test.py')
    $null = Invoke-Recorded 'm2-trace-tests' 'python' @('-B', 'tests/m2_trace_check_test.py')
    $null = Invoke-Recorded 'cmake-configure' 'cmake' @('-S', '.', '-B', $build, '-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release')
    $targets = @('anovahear-stream', 'm2_simulate', 'm0_consumer', 'm2_bridge_test',
        'm2_session_test', 'm2_trace_test', 'm6_abi_test', 'm6_route_test', 'm2_format_test')
    $null = Invoke-Recorded 'cmake-build' 'cmake' (@('--build', $build, '--config', 'Release', '--target') + $targets)
    $null = Invoke-Recorded 'ctest' 'ctest' @('--test-dir', $build, '-C', 'Release', '--output-on-failure',
        '--no-tests=error', '-R', '^(m0_cpp_abi|m2_bridge|m2_session|m2_trace|m6_abi|m6_route|m2_format|m2_requires_opt_in)$')
    $cargoTarget = Join-Path $repo 'target'
    $null = Invoke-Recorded 'lab-build' 'cargo' @('build', '--release', '--locked', '-p', 'anovahear-lab', '--target-dir', $cargoTarget)
    $lab = Join-Path $cargoTarget 'release/anovahear-lab.exe'
    $probe = Join-Path $fixtures 'probe.wav'
    $split = Join-Path $fixtures 'synthetic-split.wav'
    $a = Join-Path $fixtures 'synthetic-a.wav'
    $b = Join-Path $fixtures 'synthetic-b.wav'
    $null = Invoke-Recorded 'probe' $lab @('probe', $probe) -Kind 'generated_fixture'
    $null = Invoke-Recorded 'synthetic-split' $lab @('synthetic', $split, '0', '1') -Kind 'generated_fixture'
    $null = Invoke-Recorded 'synthetic-a' $lab @('synthetic', $a, '288', '4') -Kind 'generated_fixture'
    $null = Invoke-Recorded 'synthetic-b' $lab @('synthetic', $b, '144', '2') -Kind 'generated_fixture'
    $calibration = (Invoke-Recorded 'synthetic-calibration' $lab @('calibrate', $split) -Kind 'generated_fixture') | ConvertFrom-Json
    $delay = (Invoke-Recorded 'synthetic-delay' $lab @('delay', $a, '0') -Kind 'generated_fixture') | ConvertFrom-Json
    $placement = (Invoke-Recorded 'synthetic-placement' $lab @('placement', $a, $b) -Kind 'generated_fixture') | ConvertFrom-Json
    $script:preparationStage = 'synthetic-m2-assertions'
    if ($calibration.calibration_frames -ne 0 -or $delay.worst_ms -ne 6 -or $delay.range_frames -ne 0 -or
        $delay.excess_over_5_ms -ne 1 -or [Math]::Abs($placement.median_speaker_minus_listener_db - 6.020599913279624) -gt 0.000001) {
        throw 'The generated measurement results did not meet the frozen M2 arithmetic criteria.'
    }
    # These deliberately artificial calibration values test arithmetic only.
    $csv = [Text.StringBuilder]::new("frame,code`n")
    for ($frame = 0; $frame -lt 9648; $frame++) {
        $code = if ($frame -lt 4800) { if ($frame % 2 -eq 0) { 3 } else { -4 } }
            elseif ($frame -lt 4847) { 0 } elseif ($frame -eq 4847) { -8 }
            else { if ($frame % 2 -eq 0) { 1 } else { -1 } }
        $null = $csv.Append("$frame,$code`n")
    }
    $load = Join-Path $fixtures 'synthetic-load.csv'
    [IO.File]::WriteAllText($load, $csv.ToString(), [Text.UTF8Encoding]::new($false))
    $electrical = (Invoke-Recorded 'synthetic-load' 'python' @('-B', 'scripts/m6_measure.py', $load,
        '--rate-hz', '48000', '--frames', '9648', '--bits', '16', '--volts-per-code', '0.25',
        '--load-ohm', '8', '--event-frame', '4800', '--settled-frame', '4848', '--residual-v', '0.25') -Kind 'generated_fixture') | ConvertFrom-Json
    $script:preparationStage = 'synthetic-m6-assertions'
    if ($electrical.capture.peak_v -ne 2 -or $electrical.capture.peak_frame -ne 4847 -or
        $electrical.settled.rms_v -ne 0.25 -or $electrical.mute.quiet_after_frames -ne 48 -or
        !$electrical.mute.settled_within_limit) { throw 'The generated M6 arithmetic fixture failed.' }
    Write-Json ([ordered]@{ evidence = 'synthetic_only'; calibration = $calibration; delay = $delay;
        placement = $placement; electrical = $electrical }) (Join-Path $fixtures 'analysis.json')

    # Querying mix formats neither opens a stream nor proves a shared clock.
    $stream = Join-Path $build 'anovahear-stream.exe'
    $null = Invoke-Recorded 'endpoint-inventory' $stream @('inventory') -Kind 'inventory_only' -AllowFailure
    foreach ($block in 48, 96) {
        $trace = Join-Path $destination "simulation-$block"
        $null = Invoke-Recorded "simulation-$block" (Join-Path $build 'm2_simulate.exe') @("$block", $trace) -Kind 'unpaced_simulation' -AllowFailure
        $null = Invoke-Recorded "trace-$block" 'python' @('-B', 'scripts/m2_trace_check.py', $trace) -Kind 'offline_trace_check' -AllowFailure
    }
    $script:preparationStage = 'source-snapshot-after'
    $sourceAfter = @(Get-SourceIdentity)
    Write-Json $sourceAfter (Join-Path $destination 'sources-after.json')
    $sourcesUnchanged = ($sourceBefore | ConvertTo-Json -Depth 4 -Compress) -ceq ($sourceAfter | ConvertTo-Json -Depth 4 -Compress)
    if (!$sourcesUnchanged) { throw 'Source files changed during preparation; retain this mixed-revision attempt and investigate.' }
    $complete = $true
}
catch {
    $terminalFailure = [ordered]@{ stage = $script:preparationStage; reason = $_.Exception.Message }
    throw
}
finally {
    $failed = @($checks | Where-Object { $_.exit_code -ne 0 } | ForEach-Object { $_.name })
    Write-Json ([ordered]@{
        schema_version = 1; started_utc = $started; finished_utc = [DateTime]::UtcNow.ToString('o')
        base_revision = $revision; working_tree = $treeState
        host = [ordered]@{ os = [Environment]::OSVersion.VersionString; architecture = [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString(); powershell = $PSVersionTable.PSVersion.ToString() }
        preparation_completed = $complete; failed_checks = $failed; terminal_failure = $terminalFailure
        sources_unchanged = $sourcesUnchanged; checks = $checks.ToArray()
        audio_stream_started = $false; physical_acceptance = 'blocked'
        first_dependency = 'Verify independent limiting and fail-open hard mute on an instrumented isolated load with the host disconnected.'
        evidence_scope = 'Host checks, generated fixtures, endpoint format inventory and unpaced memory replay only. Raw local logs may contain build paths; do not publish them.'
    }) (Join-Path $destination 'preparation.json')
    $trials = foreach ($name in @('independent_limit', 'hard_mute_with_continuing_drive', 'marker_watchdog',
        'power_loss_restore', 'brownout_reset', 'startup_restart', 'invalid_setup', 'starvation_deadline',
        'overload', 'disconnect_recovery', 'wired_delay_48', 'wired_delay_96', 'stability_48', 'stability_96', 'microphone_placement')) {
        [ordered]@{ criterion = $name; status = 'unverified'; repetitions = $null; evidence = @(); observations = $null }
    }
    Write-Json ([ordered]@{
        schema_version = 1; status = 'blocked'; evidence_type = 'physical_bench_record_pending'
        route = [ordered]@{ local_alias = $null; interface_model = $null; driver_revision = $null; shared_clock_evidence = $null;
            capture_connector = $null; render_connector = $null; fixed_gain_chain = $null; alternate_feeds_disabled = $null;
            independent_protection = $null; load_ohm = $null; load_rating_w = $null; load_uncertainty = $null }
        measurement = [ordered]@{ recorder_model = $null; probe_models = $null; simultaneous_event_marker = $null;
            range = $null; bandwidth_hz = $null; coupling = $null; rate_hz = $null; adc_bits = $null;
            calibration_date = $null; volts_per_code = $null; uncertainty = $null; pre_post_calibration = $null }
        predeclared_limits = [ordered]@{ peak_v = $null; sustained_rms_v = $null; load_power_w = $null; residual_v = $null;
            transient_v = $null; time_to_silence_ms = $null; marker_cadence_ms = $null; watchdog_timeout_ms = $null;
            rail_window_v = $null; observation_window_s = $null; rationale = $null }
        trials = @($trials)
        privacy = 'Keep serial numbers, endpoint identities, raw captures and personal information out of checked-in reports.'
        guidance = 'docs/M2-M6-BENCH.md; null means unknown, never zero or pass. Duplicate trial records for channels, block sizes and repetitions. No numerical synthetic setting is a physical limit.'
    }) (Join-Path $destination 'bench-record.json')
    Pop-Location
    Write-Host "Private preparation evidence: $destination"
}
if ($failed.Count -gt 0) { throw 'One or more preparation checks failed; inspect preparation.json. Do not retry away a failed trace.' }
