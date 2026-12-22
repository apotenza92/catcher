# Exercise the helper's actual matching logic without opening apps or sending messages.
$ErrorActionPreference = 'Stop'
$source = Get-Content -Raw "$PSScriptRoot/../../native/windows/capture.ps1"
$block = [scriptblock]::Create($source)
$matcher = $block.Ast.Find({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Test-Ready'}, $true)
. ([scriptblock]::Create($matcher.Extent.Text))
$draft = 'Test'
$files = @('C:\sample.png')
$controls = @{Files=@('sample.png'); Send=$true; Busy=$false}
foreach ($target in 0..3) {
    if (!(Test-Ready $controls 'Test')) { throw "Did not accept $target" }
    if (Test-Ready $controls 'Changed') { throw 'Accepted an edit' }
    $controls.Busy=$true
    if (Test-Ready $controls 'Test') {throw 'Accepted upload in progress'}
    $controls.Busy=$false
    $controls.Files=@()
    if (Test-Ready $controls 'Test') {throw 'Accepted missing file'}
    $controls.Files=@('sample.png')
}
$target=0
if (!(Test-Ready $controls "Test `n`nsample.png ")) {throw 'T3 inline token'}
$target=1
$controls.Files=@('sample.webp')
if (!(Test-Ready $controls 'Test')) {throw 'ChatGPT WebP'}
$target=2
$controls.Files=@('1797909595289_sample.png')
if (!(Test-Ready $controls 'Test')) {throw 'Claude prefix'}
$target=3
$files=@('C:\image.png')
$controls.Files=@('image_4e93f1.png')
if (!(Test-Ready $controls 'Test')) {throw 'Hermes suffix'}
$controls.Files=@('image_unrelated.png')
if (Test-Ready $controls 'Test') {throw 'Wrong Hermes image'}
'Windows composer matching passed'
