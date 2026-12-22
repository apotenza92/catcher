# Read the request from stdin so prompts and paths never become command arguments.
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
$request = [Console]::In.ReadToEnd() | ConvertFrom-Json
$target = [int]$request.target
$draft = [string]$request.draft
$files = @($request.files)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CaptureWindow {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
}
'@
$apps = @('T3 Code','ChatGPT','Claude','Hermes Agent')
$app = $apps[$target]
$processes = @('^(T3 Code( \(Nightly\))?|t3-code(-nightly)?)$','^(ChatGPT|Codex)$','^Claude$','^(Hermes Agent|Hermes|hermes-agent)$')
$labels = @('new thread','ask chatgpt|ask anything|message chatgpt','write your prompt to claude|message claude|how can i help|reply to claude','message hermes')
$sendNames = @('^(Submit message|Send message)$','^(Send|Send prompt|Send message)$','^(Send message|Send)$','^Send$')
$tree = [System.Windows.Automation.TreeWalker]::ControlViewWalker
$desktop = [System.Windows.Automation.AutomationElement]
$clip = [System.Windows.Forms.Clipboard]
$keys = [System.Windows.Forms.SendKeys]
$sequence = [CaptureWindow]::GetClipboardSequenceNumber()
$expected = if ($draft.Length) { $draft } else { [IO.Path]::GetFileName($files[0]) }

function Normalize-Text([string]$s) { return $s.Replace("`r`n","`n") }
function Read-Composer($node) {
    $pattern = $null
    if ($node.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern)) {
        return Normalize-Text $pattern.Current.Value
    }
    if ($node.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern,[ref]$pattern)) {
        return Normalize-Text ($pattern.DocumentRange.GetText(-1).TrimEnd([char]13))
    }
    throw 'Cannot read composer'
}
function Assert-Target {
    if ($target -eq 3 -and (!$selection.Current.IsSelected -or ($env:CATCHER_HERMES_ZONE -and $agents[0].Current.Name -cne $env:CATCHER_HERMES_ZONE))) {throw 'Main chat changed'}
    if ([CaptureWindow]::GetForegroundWindow() -ne $window -or
        [CaptureWindow]::GetClipboardSequenceNumber() -ne $sequence -or
        ![System.Windows.Automation.Automation]::Compare($field,$desktop::FocusedElement) -or !$field.Current.HasKeyboardFocus) {
        throw 'Focus or clipboard changed'
    }
}
function Read-Controls {
    $root = $field
    $result = @{Files=@(); Send=$null; Busy=$false}
    for ($level=1; $level -le 7; $level++) {
        $root = $tree.GetParent($root)
        if (!$root -or $root.Current.ControlType.ProgrammaticName -in 'ControlType.Window','ControlType.Document') {break}
        $result = @{Files=@(); Send=$null; Busy=$false}
        $todo = [Collections.Queue]::new()
        $todo.Enqueue($root)
        $budget = 160
        while ($todo.Count) {
            $item = $todo.Dequeue()
            if ([System.Windows.Automation.Automation]::Compare($field,$item)) {continue}
            switch ($item.Current.ControlType.ProgrammaticName) {
                'ControlType.ProgressBar' { $result.Busy = $true }
                'ControlType.Button' {
                    $name = $item.Current.Name
                    if ($name -match '^Remove (.+)$') { $result.Files += $Matches[1] }
                    if ($name -match $sendNames[$target] -and $item.Current.IsEnabled) {
                        if ($result.Send) { $result.Busy = $true }
                        $result.Send = $item
                    }
                }
            }
            for ($child=$tree.GetFirstChild($item); $child; $child=$tree.GetNextSibling($child)) {
                if (--$budget -le 0) {throw 'Composer scope too large'}
                $todo.Enqueue($child)
            }
        }
        if ($result.Send -and ($result.Files.Count -or $level -ge 4 -or $target -eq 1)) {break}
    }
    return $result
}
function Test-Ready($controls,[string]$value) {
    if (!$controls.Send -or $controls.Busy -or $controls.Files.Count -ne $files.Count) {return $false}
    $pending = [Collections.Generic.List[string]]::new()
    foreach ($file in $files) {$pending.Add([IO.Path]::GetFileName($file))}
    $annotated = $draft
    foreach ($name in $controls.Files) {
        $annotated += " `n`n$name"
        if ($pending.Remove($name)) {continue}
        if ($target -eq 3 -and $name -match '^image_[a-f0-9]{6}\.png$' -and $pending.Remove('image.png')) {continue}
        if ($target -eq 2 -and $pending.Remove(($name -replace '^\d{10,}_',''))) {continue}
        if ($target -eq 1 -and $name -match '\.webp$') {
            $original = $pending | Where-Object {$_ -match '\.(png|jpe?g)$' -and [IO.Path]::ChangeExtension($_,'webp') -ceq $name} | Select-Object -First 1
            if ($original -and $pending.Remove($original)) {continue}
        }
        return $false
    }
    return ($value -ceq $draft -or $value -ceq "$draft`n" -or
        ($target -eq 0 -and $files.Count -and $value -ceq "$annotated "))
}

$entry = Get-StartApps | Where-Object { $_.Name -eq $app -or $_.Name -eq "$app (Nightly)" } | Select-Object -First 1
if (!$entry) {exit 1}
Start-Process explorer.exe ("shell:AppsFolder\" + $entry.AppID)
$clock = [Diagnostics.Stopwatch]::StartNew()
$window = [IntPtr]::Zero
while ($clock.Elapsed.TotalSeconds -lt 25) {
    Start-Sleep -Milliseconds 100
    $front = [CaptureWindow]::GetForegroundWindow()
    if ($front -eq [IntPtr]::Zero) {continue}
    $root = $desktop::FromHandle($front)
    $process = Get-Process -Id $root.Current.ProcessId
    if ($process.ProcessName -notmatch $processes[$target]) {continue}
    if ($window -eq [IntPtr]::Zero) {
        if (!$root.Current.IsEnabled -or [CaptureWindow]::GetForegroundWindow() -ne $front) {continue}
        $window = $front
        if ($target -eq 3) {
            $type = [System.Windows.Automation.ControlType]
            $property = $desktop::ControlTypeProperty
            $scope = [System.Windows.Automation.TreeScope]::Descendants
            $tabs = $root.FindAll($scope,[System.Windows.Automation.PropertyCondition]::new($property,$type::TabItem))
            $agents = @($tabs | Where-Object {
                $pattern = $null
                (!$env:CATCHER_HERMES_ZONE -or $_.Current.Name -ceq $env:CATCHER_HERMES_ZONE) -and
                    $_.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern,[ref]$pattern) -and $pattern.Current.IsSelected
            })
            if (!$agents.Count) { $window=[IntPtr]::Zero; continue }
            if ($agents.Count -ne 1) {exit 1}
            $selection = $agents[0].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
        } elseif ($target -eq 0) { $keys::SendWait('^%n') } else { $keys::SendWait('^n') }
        Start-Sleep -Milliseconds 350
        continue
    }
    $candidate = $desktop::FocusedElement
    if ($target -eq 3 -and $selection.Current.IsSelected -and $candidate.Current.Name -ne 'Message Hermes') {
        $edit = $root.FindFirst($scope,[System.Windows.Automation.PropertyCondition]::new($desktop::NameProperty,'Message Hermes'))
        if ($edit) { $edit.SetFocus() }
        continue
    }
    if (!$candidate -or $candidate.Current.IsPassword -or !$candidate.Current.HasKeyboardFocus -or
        $candidate.Current.ControlType.ProgrammaticName -notin 'ControlType.Edit','ControlType.Document' -or
        $candidate.Current.Name -notmatch $labels[$target]) {continue}
    if ((Read-Composer $candidate).Trim().Length) {continue}
    $field = $candidate
    $window = $front
    break
}
if (!$field) {exit 1}
Assert-Target
if ((Normalize-Text ($clip::GetText())) -cne $expected -or (Read-Controls).Files.Count) {exit 1}
if ($draft.Length) {
    Assert-Target
    $keys::SendWait('^v')
    for ($i=0;$i -lt 50;$i++) {
        Start-Sleep -Milliseconds 50
        Assert-Target
        $value = Read-Composer $field
        if ($value -ceq $draft -or $value -ceq "$draft`n") {break}
    }
    if ($i -eq 50) {exit 1}
}
if ($files.Count) {
    $list = [Collections.Specialized.StringCollection]::new()
    foreach ($file in $files) {
        if (![IO.File]::Exists($file)) {exit 1}
        [void]$list.Add($file)
    }
    Assert-Target
    $clip::SetFileDropList($list)
    $sequence = [CaptureWindow]::GetClipboardSequenceNumber()
    Assert-Target
    $keys::SendWait('^v')
}
$clock.Restart()
$ready = $null
while ($clock.Elapsed.TotalSeconds -lt 30) {
    Start-Sleep -Milliseconds 80
    Assert-Target
    $controls = Read-Controls
    if (!(Test-Ready $controls (Read-Composer $field))) { $ready=$null; continue }
    if ($files.Count -and !$ready) {$ready=[Diagnostics.Stopwatch]::StartNew(); continue}
    if ($files.Count -and $ready.Elapsed.TotalMilliseconds -lt 250) {continue}
    $invoke = $controls.Send.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    Assert-Target
    $invoke.Invoke()
    # Never retry an invocation when acknowledgement is slow.
    for ($i=0;$i -lt 45;$i++) {
        Start-Sleep -Milliseconds 80
        Assert-Target
        if (!(Read-Composer $field).Trim().Length -and !(Read-Controls).Files.Count) {exit 0}
    }
    exit 1
}
exit 1
