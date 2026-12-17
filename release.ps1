# Builds target\release\dunes.exe for others. Rust writes the folders of the PC it ran on into
# the program, user name included. This puts short names in their place.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$flags = "--remap-path-prefix=$env:USERPROFILE=home",
    "--remap-path-prefix=$rustup=rustup",
    "--remap-path-prefix=$cargo=cargo",
    "--remap-path-prefix=$PSScriptRoot=dunes"
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
# The same for the C files of QuickJS.
$env:CC_SHELL_ESCAPED_FLAGS = '1'
$env:CFLAGS = "'/d1trimfile:$PSScriptRoot\'"
# App IDs for Connect, one DUNES_NAME=value per line. Git ignores this file.
if (Test-Path .env) {
    foreach ($line in Get-Content .env) {
        if ($line -match '^\s*(DUNES_[A-Z_]+)\s*=\s*(\S+)\s*$') { Set-Item "Env:$($Matches[1])" $Matches[2] }
    }
}
try { cargo build --release --locked }
finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS, Env:CFLAGS, Env:CC_SHELL_ESCAPED_FLAGS }
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$exe = Join-Path $PSScriptRoot 'target\release\dunes.exe'
$bytes = [IO.File]::ReadAllBytes($exe)
$user = Split-Path $env:USERPROFILE -Leaf
foreach ($code in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
    if ($code.GetString($bytes) -match [regex]::Escape("\$user\")) {
        throw "The folder of $user is still inside $exe. Do not share it."
    }
}
# Under this name Dunes installs itself.
$setup = Join-Path $PSScriptRoot 'target\release\Dunes-Setup.exe'
Copy-Item $exe $setup -Force
"Ready: $exe and $setup"
