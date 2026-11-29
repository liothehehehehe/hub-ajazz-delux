param(
    [Parameter(Mandatory)]
    [string] $Installer
)

$ErrorActionPreference = 'Stop'
$installDir = Join-Path $env:RUNNER_TEMP 'hub-install-test'
$startMenu = [Environment]::GetFolderPath('Programs', 'DoNotVerify')
$desktop = [Environment]::GetFolderPath('DesktopDirectory', 'DoNotVerify')
$runKey = 'HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run'
$runValue = 'Hub-AJAZZ-Delux'
$shortcut = 'Hub AJAZZ + Delux.lnk'
$shell = New-Object -ComObject WScript.Shell
$target = Join-Path $installDir 'Hub-AJAZZ-Delux.exe'
$uninstaller = Join-Path $installDir 'unins000.exe'

function Install-Hub([string[]] $extraArguments) {
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', "/DIR=""$installDir""") + $extraArguments
    $process = Start-Process -FilePath $Installer -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "O instalador retornou $($process.ExitCode)." }
    if (!(Test-Path -LiteralPath $target)) { throw 'O executável instalado não foi encontrado.' }
}

function Test-Shortcut([string] $folder, [string] $arguments = '') {
    $path = Join-Path $folder $shortcut
    if (!(Test-Path -LiteralPath $path)) { throw "Atalho ausente em $folder." }
    $link = $shell.CreateShortcut($path)
    if ($link.TargetPath -ne $target -or $link.Arguments -ne $arguments) {
        throw "Atalho incorreto em $folder."
    }
}

function Test-ShortcutRemoved([string] $folder) {
    if (Test-Path -LiteralPath (Join-Path $folder $shortcut)) {
        throw "O atalho ainda está presente em $folder."
    }
}

function Get-StartupCommand {
    [Microsoft.Win32.Registry]::GetValue($runKey, $runValue, $null)
}

try {
    Install-Hub @()
    Test-Shortcut $startMenu
    Test-Shortcut $desktop
    if ((Get-StartupCommand) -ne ('"{0}" --hub' -f $target)) {
        throw 'A abertura automática não aponta para o executável instalado.'
    }
    Write-Host 'Instalação padrão, atalhos e abertura automática verificados.'

    Install-Hub @('/TASKS=desktopicon')
    Test-Shortcut $desktop
    if (Get-StartupCommand) { throw 'A abertura automática permaneceu ativa.' }
    Write-Host 'A opção de desativar a abertura automática foi verificada.'
    Install-Hub @('/TASKS=desktopicon,launchwithwindows')
} finally {
    if (Test-Path -LiteralPath $uninstaller) {
        $process = Start-Process -FilePath $uninstaller -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "O desinstalador retornou $($process.ExitCode)." }
    }
}
Test-ShortcutRemoved $startMenu
Test-ShortcutRemoved $desktop
if (Get-StartupCommand) { throw 'A abertura automática permaneceu após a desinstalação.' }
if (Test-Path -LiteralPath $target) { throw 'O executável permaneceu após a desinstalação.' }
Write-Host 'Desinstalação e remoção dos atalhos verificadas.'
