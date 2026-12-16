# La AppImage de Linux de una release, compilada en GitHub Actions (.github/workflows/linux.yml).
# start: la lanza sobre main. fetch: espera a que acabe y la deja en -Out.
param(
    [Parameter(Mandatory)][ValidateSet('start', 'fetch')][string]$Mode,
    [Parameter(Mandatory)][string]$Tag,
    [string]$Repo = 'PoxiiTV/DiscFast',
    [string]$Out = 'dist'
)
$title = "Linux $Tag"
if ($Mode -eq 'start') {
    gh workflow run linux.yml --repo $Repo --ref main -f "tag=$Tag"
    exit $LASTEXITCODE
}
$run = $null
for ($i = 0; $i -lt 30 -and -not $run; $i++) {
    # Entre parentesis: PowerShell 5.1 pasa la lista entera como un solo objeto.
    $runs = (gh run list --repo $Repo --workflow linux.yml --limit 20 --json databaseId,displayTitle,createdAt | ConvertFrom-Json)
    $run = $runs | Where-Object { $_.displayTitle -eq $title } |
        Sort-Object createdAt -Descending | Select-Object -First 1
    if (-not $run) { Start-Sleep -Seconds 10 }
}
if (-not $run) { Write-Host "[DiscFast] No encuentro la compilacion de Linux de $Tag."; exit 1 }
$url = "https://github.com/$Repo/actions/runs/$($run.databaseId)"
Write-Host "[DiscFast] Esperando a Linux: $url"
gh run watch $run.databaseId --repo $Repo --exit-status --interval 60 | Out-Null
if ($LASTEXITCODE) { Write-Host "[DiscFast] Fallo la compilacion de Linux: $url"; exit 1 }
Remove-Item (Join-Path $Out '*.AppImage') -ErrorAction SilentlyContinue
gh run download $run.databaseId --repo $Repo -n linux -D $Out
exit $LASTEXITCODE
