# A stray quote in PATH breaks the batch setup used by Developer PowerShell.
# Normalize entries only in this process, leaving the system PATH unchanged.
$env:Path = ($env:Path.Split(';') | ForEach-Object { $_.Trim('"') }) -join ';'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install the MSVC x64 C++ tools and Windows SDK' }
& (Join-Path $vs 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
if ($env:VSCMD_ARG_TGT_ARCH -ne 'x64') { throw 'MSVC x64 environment required' }
$env:CXX = 'cl'
