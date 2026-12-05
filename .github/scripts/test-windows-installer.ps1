$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms

function Wait-For($Description, $Check, $Seconds = 30) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    do {
        try {
            $result = & $Check
            if ($result) { return $result }
        } catch [System.Windows.Automation.ElementNotAvailableException] {
            # WebView2 can replace UI Automation elements when the UI changes.
        }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    throw "Timed out waiting for $Description."
}

function Find-Element($Parent, $Scope, $Property, $Value) {
    $condition = [System.Windows.Automation.PropertyCondition]::new($Property, $Value)
    $Parent.FindFirst($Scope, $condition)
}

function Find-NamedChild($Parent, $Name) {
    Find-Element $Parent Descendants ([System.Windows.Automation.AutomationElement]::NameProperty) $Name
}

function Invoke-Button($Button) {
    $Button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

$installer = @(Get-ChildItem 'src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/*-setup.exe')
if ($installer.Count -ne 1) { throw 'Expected exactly one NSIS installer.' }
$installDir = Join-Path $env:LOCALAPPDATA 'Petling'
$result = Start-Process -FilePath $installer[0].FullName -ArgumentList '/S' -Wait -PassThru
if ($result.ExitCode -ne 0) { throw "Installer failed with exit code $($result.ExitCode)." }

$shortcut = Get-ChildItem "$env:APPDATA/Microsoft/Windows/Start Menu/Programs" -Filter 'Petling.lnk' -Recurse |
    Select-Object -First 1
if (!$shortcut) { throw 'Petling Start menu shortcut was not installed.' }
$binary = Join-Path $installDir 'petling.exe'
if (!(Test-Path -LiteralPath $binary)) { throw 'Petling executable was not installed.' }
$version = (Get-Content 'src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json).version
$fileVersion = (Get-Item -LiteralPath $binary).VersionInfo.FileVersion
if ($fileVersion -notin @($version, "$version.0")) { throw "Unexpected executable version $fileVersion." }
Write-Host "Installed Petling $fileVersion with a Start menu shortcut."

$root = [System.Windows.Automation.AutomationElement]::RootElement
$processProperty = [System.Windows.Automation.AutomationElement]::ProcessIdProperty
$nameProperty = [System.Windows.Automation.AutomationElement]::NameProperty
Start-Process -FilePath $shortcut.FullName
try {
    $app = Wait-For 'the installed Petling process' { Get-Process petling -ErrorAction SilentlyContinue }
    $pet = Wait-For 'the Petling desktop window' {
        $condition = [System.Windows.Automation.AndCondition]::new(
            [System.Windows.Automation.PropertyCondition]::new($processProperty, [int]$app.Id),
            [System.Windows.Automation.PropertyCondition]::new($nameProperty, 'Petling')
        )
        $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $condition)
    }
    $petButton = Wait-For 'the rendered pet' { Find-NamedChild $pet 'Petling, scheduled reminders' }
    Write-Host 'Launched the installed app and rendered the pet in WebView2.'

    Invoke-Button $petButton
    $quickAdd = Wait-For 'the Quick add button' { Find-NamedChild $pet "$([char]0xff0b) Quick add" }
    Invoke-Button $quickAdd
    $quick = Wait-For 'the Quick add window' {
        Find-Element $root Children $nameProperty "Quick add $([char]0x00b7) Petling"
    }
    $title = Wait-For 'the Reminder field' { Find-NamedChild $quick 'Reminder' }
    $when = Wait-For 'the When field' { Find-NamedChild $quick 'When' }
    $add = Wait-For 'the Add reminder button' { Find-NamedChild $quick 'Add reminder' }

    $reminder = 'Windows installer smoke test'
    $title.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($reminder)
    $when.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('in 1 min')
    Invoke-Button $add
    Wait-For 'Quick add to close after saving' {
        !(Find-Element $root Children $nameProperty "Quick add $([char]0x00b7) Petling")
    } | Out-Null
    Write-Host 'Saved a one-time reminder from Quick add.'

    Wait-For 'the due reminder on the desktop' { Find-NamedChild $pet $reminder } 90 | Out-Null
    $done = Wait-For 'the Done button' { Find-NamedChild $pet "$([char]0x2713) Done" }
    Invoke-Button $done
    Wait-For 'the completed reminder to close' { !(Find-NamedChild $pet $reminder) } | Out-Null
    Write-Host 'The reminder fired and was completed.'
} finally {
    Get-Process petling -ErrorAction SilentlyContinue | Stop-Process -Force
}

$uninstaller = Join-Path $installDir 'uninstall.exe'
$result = Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait -PassThru
if ($result.ExitCode -ne 0) { throw "Uninstaller failed with exit code $($result.ExitCode)." }
if (Test-Path -LiteralPath $binary) { throw 'Uninstall left the application executable behind.' }
if (Test-Path -LiteralPath $shortcut.FullName) { throw 'Uninstall left the Start menu shortcut behind.' }
Write-Host 'Uninstalled the app and removed its Start menu shortcut.'
