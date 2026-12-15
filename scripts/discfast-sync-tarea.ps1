# Registers (or updates) the scheduled task "DiscFast - Sincronizar con Yapfast" for the current user: it runs
# scripts\discfast-sync.py 5 minutes after logon and every 2 hours, with no window.
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\discfast-sync-tarea.ps1
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$python = (Get-Command python.exe).Source
$pythonw = Join-Path (Split-Path -Parent $python) 'pythonw.exe'
if (-not (Test-Path $pythonw)) { throw "No encuentro pythonw.exe junto a $python" }
$user = "$env:USERDOMAIN\$env:USERNAME"

$accion = New-ScheduledTaskAction -Execute $pythonw -Argument "`"$repo\scripts\discfast-sync.py`"" -WorkingDirectory $repo
$alEntrar = New-ScheduledTaskTrigger -AtLogOn -User $user
$alEntrar.Delay = 'PT5M'
$cada2h = New-ScheduledTaskTrigger -Once -At (Get-Date).Date.AddHours(1) -RepetitionInterval (New-TimeSpan -Hours 2)
$ajustes = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
  -ExecutionTimeLimit (New-TimeSpan -Hours 4) -MultipleInstances IgnoreNew
$quien = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName 'DiscFast - Sincronizar con Yapfast' -Action $accion -Trigger $alEntrar, $cada2h `
  -Settings $ajustes -Principal $quien -Description 'Recoge del mini PC las versiones nuevas de Yapfast y publica DiscFast (docs\discfast-sync-bot.md)' -Force | Out-Null
Get-ScheduledTask -TaskName 'DiscFast - Sincronizar con Yapfast' | Select-Object TaskName, State
