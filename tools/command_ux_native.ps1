# Native Bevy pointer trials. Use a debug build (cargo build -p ech_app)
# in a fresh PowerShell with the installed V3 map. Some probes are debug only.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string[]]$Cases
)
$Binary = (Resolve-Path -LiteralPath $Binary -ErrorAction Stop).Path
$reviews = [ordered]@{
    'mission' = @('contain', 'mission', 'A', '1920', '1')
    'recovery' = @('stalled', 'recovery', 'A', '1920', '1')
    'inspect' = @('adaptive', 'inspect', 'B', '1920', '1.15')
    'reduce' = @('reduce', 'mission-state', 'A', '1920', '1')
    'reconnect' = @('reconnect', 'mission-state', 'A', '1920', '1')
    'sectors' = @('sectors', 'mission-state', 'A', '1920', '1')
    'ai-a' = @('adaptive', 'adaptive', 'B', '1920', '1')
    'ai-b' = @('adaptive', 'adaptive', 'A', '1920', '1')
    'small' = @('contain', 'mission', 'A', '1280', '0.85')
    'transfer' = @('milan', '', 'A', '1920', '1')
    'continued' = @('continued', '', 'A', '1920', '1')
    'stalled' = @('stalled', '', 'A', '1920', '1')
    'pending' = @('', '', 'A', '1920', '1')
}
$strength = @('weak','local-small','reserve','reinforce','contact','advantage-large','human-A','human-B')
$movement = @('ux','uxline','direct-march-join','direct-march-army-move','direct-march-advance','direct-march-release','pointer','direct-march-regiment','direct-march-organic','direct-march-brigade','direct-march-direct','browser','stack','rapidA','rapidB','handoffA','handoffB','legacy','march-full','march-duty','march-release','march-join','march-army-move','march-advance','hostile-click','march-partial','march-load','march-two')
$stability = @('stable-flow','stable-ux-hold-front','stable-ux-active-transfer','stable-ux-held-transfer','stable-ux-idle-army','stable-ux-multi','stable-march-pending','stable-corps','stable-army','stable-multi','stable-ctrl','stable-cards','stable-oob')
$stability += @('stable-tray-actions','stable-army-full-shelf','stable-army-full-oob','stable-army-full-hq','stable-army-full-tray')
$stability += @('stable-tactical-flow-a','stable-tactical-flow-b','stable-tactical-division')
$tactical12 = @('v12-vacant','v12-defended','v12-piacenza','v12-broad','v12-penetrate','v12-review','v12-loan','v12-transfer')
$stability += @($tactical12 | ForEach-Object { "stable-$_" })
$stability += @('stable-v12-piacenza-live-a','stable-v12-piacenza-live-b','stable-v12-piacenza-compact','stable-v12-vacant-running','stable-v12-loan-single')
$stability += @('stable-depth-a','stable-depth-b','stable-progress-a','stable-resistance-a','stable-resistance-b','stable-live-a','stable-live-b','stable-border-a','stable-border-b')
$movement += @('tactical-live','tactical-border','tactical-group','tactical-piacenza','tactical-advance')
$participation = @('participation-A','participation-B')
$all = $stability + $movement + @($reviews.Keys) + $strength + $participation
if (!$Cases) { $Cases = $all }
$failed = 0
foreach ($case in $Cases) {
    if ($case -notin $all) { throw "Unknown case $case" }
    $dir = Join-Path $OutputDirectory $case
    if (Test-Path -LiteralPath $dir) { throw "Use a fresh capture directory for $case" }
    $env:ECH_SAVE_DIRECTORY="$dir-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
    New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    foreach ($variable in @(
        'ECH_FREE_PLAY_SIDE', 'ECH_FREE_PLAY_OPPONENT', 'ECH_OPPONENT_RELOAD',
        'ECH_OPPONENT_ROUTE', 'ECH_MILAN_TRANSFER_REVIEW', 'ECH_OPERATIONAL_V3_ROUTE',
        'ECH_OPERATIONAL_V3_REQUIRE_SUCCESS', 'ECH_COMMAND_UX_CAPTURE', 'ECH_FORMATION_MARCH_CAPTURE',
        'ECH_REVIEW_BROWSER_CAPTURE', 'ECH_FRONTAGE_REVIEW', 'ECH_MARCH_REVIEW_CAPTURE',
        'ECH_RELOCATION_CAPTURE', 'ECH_REINFORCEMENT_CAPTURE', 'ECH_RAPID_ROUTE',
        'ECH_HANDOFF_ROUTE', 'ECH_HANDOFF_PENDING', 'ECH_REINFORCEMENT_SCALE',
        'ECH_REINFORCEMENT_COUNTRY', 'ECH_REINFORCEMENT_CORPS_FIRST', 'ECH_COMMAND_INPUT_CAPTURE',
        'ECH_COMMAND_INPUT_FIXTURE', 'ECH_ADVANCE_ROUTE', 'ECH_STABILITY_ROUTE',
        'ECH_FRONTLINE_PARTICIPATION_CAPTURE','ECH_V12_UI_SCALE','ECH_V12_VIEW'
    )) {
        [Environment]::SetEnvironmentVariable($variable, $null, 'Process')
    }
    $env:ECH_STRATEGIC_WIDTH='1920'
    $arguments=@('--scenario=free-play','--faction=A')
    if ($case -in $participation) {
        $env:ECH_FRONTLINE_PARTICIPATION_CAPTURE = $dir
        $arguments=@('--scenario=free-play',"--faction=$($case.Split('-')[1])")
    } elseif ($case -in $strength -or $reviews.Contains($case)) {
        $env:ECH_REINFORCEMENT_CAPTURE = $dir
        $env:ECH_OPERATIONAL_V3_REQUIRE_SUCCESS = '1'
        if ($case -in $strength) {
            $takeover = $case -like 'human-*'
            $side = if ($case -eq 'human-B') {'B'} else {'A'}
            $env:ECH_STRATEGIC_WIDTH = if ($case -like '*small') {'1280'} else {'1920'}
            $env:ECH_REINFORCEMENT_SCALE = if ($case -like '*small') {'0.85'} elseif ($case -like '*large') {'1.15'} else {'1'}
            if ($takeover) {
                $env:ECH_OPPONENT_ROUTE = $env:ECH_FREE_PLAY_OPPONENT = $env:ECH_OPPONENT_RELOAD = '1'
            } else {
                $env:ECH_OPERATIONAL_V3_ROUTE = 'strength'
                $env:ECH_FRONTAGE_REVIEW = $case.Split('-')[0]
            }
        } else {
            $key,$route,$side,$width,$scale = $reviews[$case]
            $env:ECH_STRATEGIC_WIDTH = $width
            $env:ECH_REINFORCEMENT_SCALE = $scale
            $env:ECH_FRONTAGE_REVIEW = $key
            $env:ECH_OPERATIONAL_V3_ROUTE = $route
            if ($key -eq 'adaptive') { $env:ECH_FREE_PLAY_OPPONENT='1' }
            if ($case -eq 'transfer') { $env:ECH_MILAN_TRANSFER_REVIEW='1' }
            if ($case -eq 'pending') { $env:ECH_HANDOFF_ROUTE=$env:ECH_HANDOFF_PENDING='1' }
        }
        $env:ECH_FREE_PLAY_SIDE = $env:ECH_REINFORCEMENT_COUNTRY = $side
        $arguments=@('--scenario=free-play',"--faction=$side")
    } elseif ($case -in $stability) {
        $route = $case.Substring(7)
        $env:ECH_STABILITY_ROUTE = $route
        $env:ECH_FORMATION_MARCH_CAPTURE = $dir
        if ($route -in $tactical12) { $env:ECH_FRONTAGE_REVIEW = $route }
        if ($route -eq 'v12-vacant-running') { $env:ECH_FRONTAGE_REVIEW = 'v12-vacant' }
        if ($route -eq 'v12-piacenza-live-b') {
            $env:ECH_FREE_PLAY_SIDE = 'B'
            $arguments = @('--scenario=free-play','--faction=B')
        }
        if ($route -eq 'v12-piacenza-compact') {
            $env:ECH_FRONTAGE_REVIEW = 'v12-piacenza'
            $env:ECH_STRATEGIC_WIDTH = '1280'
            $env:ECH_V12_UI_SCALE = '1.25'
            $env:ECH_V12_VIEW = 'formations'
        }
        if ($route -in @('army-full-oob','army-full-tray','tactical-flow-b','depth-b','resistance-b','live-b','border-b')) {
            $env:ECH_FREE_PLAY_SIDE = 'B'
            $arguments = @('--scenario=free-play','--faction=B')
        }
        if ($route -in @('army-full-hq','army-full-tray','live-b','border-b')) {
            $env:ECH_STRATEGIC_WIDTH = '1280'
        }
        if ($route -like 'ux-*' -or $route -eq 'march-pending') {
            $env:ECH_FRONTAGE_REVIEW = $route
        }
    } elseif ($case -like 'ux*') {
        $env:ECH_COMMAND_UX_CAPTURE = '1'
        $env:ECH_FORMATION_MARCH_CAPTURE = $dir
        if ($case -eq 'uxline') { $env:ECH_FRONTAGE_REVIEW = 'march-join' }
    } elseif ($case -like 'rapid*' -or $case -like 'handoff*') {
        $env:ECH_REINFORCEMENT_CAPTURE = $dir
        if ($case -like 'rapid*') {
            $env:ECH_RAPID_ROUTE = '1'
        } else {
            $env:ECH_HANDOFF_ROUTE = $env:ECH_HANDOFF_PENDING = '1'
        }
        if ($case -like '*B') {
            $env:ECH_REINFORCEMENT_COUNTRY = 'B'
            $env:ECH_STRATEGIC_WIDTH = '1280'
            $env:ECH_REINFORCEMENT_SCALE = '1.25'
        }
    } elseif ($case -eq 'hostile-click') {
        $env:ECH_ADVANCE_ROUTE = '1'
        $env:ECH_FRONTAGE_REVIEW = 'march-direct'
        $env:ECH_FORMATION_MARCH_CAPTURE = $dir
    } elseif ($case -eq 'pointer') {
        $env:ECH_FORMATION_MARCH_CAPTURE = $dir
    } elseif ($case -like 'direct-*') {
        $env:ECH_FRONTAGE_REVIEW = $case.Substring(7)
        $env:ECH_FORMATION_MARCH_CAPTURE = $dir
    } elseif ($case -eq 'browser') {
        $env:ECH_REVIEW_BROWSER_CAPTURE = $dir
        $arguments = @()
    } elseif ($case -eq 'legacy') {
        $env:ECH_RELOCATION_CAPTURE = $dir
    } elseif ($case -eq 'stack') {
        $env:ECH_COMMAND_INPUT_CAPTURE = $dir
        $env:ECH_COMMAND_INPUT_FIXTURE = 'stack'
        $arguments = @('--scenario=italy')
    } else {
        $env:ECH_FRONTAGE_REVIEW = $case
        $env:ECH_MARCH_REVIEW_CAPTURE = $dir
    }
    & $Binary @arguments *> "$dir.log"
    $code = $LASTEXITCODE
    "Run $case exited $code" | Tee-Object -FilePath (Join-Path $OutputDirectory 'results.txt') -Append
    if ($code) { $failed++; Get-Content -LiteralPath "$dir.log" -Tail 10 }
}
exit $failed
