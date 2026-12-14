# Ferrite: Start menu and desktop shortcuts for dist\Ferrite.exe,
# showing the vinyl logo built into the exe.
$exe = Join-Path $PSScriptRoot '..\..\dist\Ferrite.exe' | Resolve-Path | Select-Object -ExpandProperty Path
$shell = New-Object -ComObject WScript.Shell
$targets = @(
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'Ferrite.lnk'),
    (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Ferrite.lnk')
)
foreach ($path in $targets) {
    if (Test-Path $path) { Remove-Item $path -Force }
    $link = $shell.CreateShortcut($path)
    $link.TargetPath = $exe
    $link.WorkingDirectory = Split-Path $exe
    # The icon built into the exe, so the shortcut always matches the program.
    $link.IconLocation = "$exe,0"
    $link.Description = 'Ferrite'
    $link.Save()
    Write-Host "Made $path"
}
# Ask Explorer to drop its cached icons so the new logo shows.
ie4uinit.exe -show
