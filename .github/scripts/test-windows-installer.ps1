$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System.Runtime.InteropServices;
public static class NativeMouse {
    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")]
    public static extern void mouse_event(uint flags, uint x, uint y, uint data, System.UIntPtr extra);
}
'@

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

function Find-Control($Parent, $ControlType, $Name) {
    $typeProperty = [System.Windows.Automation.AutomationElement]::ControlTypeProperty
    $condition = [System.Windows.Automation.PropertyCondition]::new($typeProperty, $ControlType)
    $Parent.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition) |
        Where-Object { $_.Current.Name -like $Name } |
        Select-Object -First 1
}

function Click-Control($Control) {
    $bounds = $Control.Current.BoundingRectangle
    if ($bounds.IsEmpty) { throw "No screen coordinates for $($Control.Current.Name)." }
    if (![NativeMouse]::SetCursorPos([int]($bounds.X + $bounds.Width / 2), [int]($bounds.Y + $bounds.Height / 2))) {
        throw "Could not move the cursor to $($Control.Current.Name)."
    }
    # The pet updates native click-through regions as the cursor moves.
    Start-Sleep -Milliseconds 250
    [NativeMouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 75
    [NativeMouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}

function Enter-Text($Control, $Text) {
    Click-Control $Control
    [System.Windows.Forms.SendKeys]::SendWait($Text)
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
$button = [System.Windows.Automation.ControlType]::Button
$edit = [System.Windows.Automation.ControlType]::Edit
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

    Click-Control $petButton
    $quickAdd = Wait-For 'the Quick add button' { Find-Control $pet $button '*Quick add' }
    Click-Control $quickAdd
    $quick = Wait-For 'the Quick add window' {
        Find-Element $root Children $nameProperty "Quick add $([char]0x00b7) Petling"
    }
    $title = Wait-For 'the Reminder field' { Find-Control $quick $edit 'Reminder' }
    $when = Wait-For 'the When field' { Find-Control $quick $edit 'When' }
    $add = Wait-For 'the Add reminder button' { Find-Control $quick $button 'Add reminder' }

    $reminder = 'Windows installer smoke test'
    Enter-Text $title $reminder
    Enter-Text $when 'in 1 min'
    Click-Control $add
    Wait-For 'Quick add to close after saving' {
        !(Find-Element $root Children $nameProperty "Quick add $([char]0x00b7) Petling")
    } | Out-Null
    Write-Host 'Saved a one-time reminder from Quick add.'

    Wait-For 'the due reminder on the desktop' { Find-NamedChild $pet $reminder } 90 | Out-Null
    $done = Wait-For 'the Done button' { Find-Control $pet $button '*Done' }
    Click-Control $done
    Wait-For 'the completed reminder to close' { !(Find-NamedChild $pet $reminder) } | Out-Null
    Write-Host 'The reminder fired and was completed.'
} catch {
    if ($pet) {
        Write-Host 'Visible Petling controls at failure:'
        $pet.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
            Where-Object { $_.Current.Name } |
            ForEach-Object { Write-Host "$($_.Current.ControlType.ProgrammaticName): $($_.Current.Name)" }
    }
    throw
} finally {
    Get-Process petling -ErrorAction SilentlyContinue | Stop-Process -Force
}

$uninstaller = Join-Path $installDir 'uninstall.exe'
$result = Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait -PassThru
if ($result.ExitCode -ne 0) { throw "Uninstaller failed with exit code $($result.ExitCode)." }
if (Test-Path -LiteralPath $binary) { throw 'Uninstall left the application executable behind.' }
if (Test-Path -LiteralPath $shortcut.FullName) { throw 'Uninstall left the Start menu shortcut behind.' }
Write-Host 'Uninstalled the app and removed its Start menu shortcut.'
