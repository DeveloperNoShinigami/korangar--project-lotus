<#
.SYNOPSIS
    Registers the Korangar dev client's built-in MCP server and the korangar-mcp skill with the AI agents installed on this machine.

.DESCRIPTION
    The MCP server only exists in the DEV build of Korangar (cargo feature `mcp`). The player build has no MCP code.

    The server is plain, agent-agnostic MCP:
      - Streamable HTTP:  http://127.0.0.1:<Port>/mcp    (any client that supports HTTP MCP servers)
      - stdio:            through a generic stdio->HTTP bridge (e.g. GRF Editor's McpStdioBridge.exe), passed with -BridgeExe

    This script only adds convenience registrations for clients it detects. Each existing config file is
    backed up to <file>.bak-korangar before it is changed. Nothing is downloaded. Re-running is safe.

    Skills (Agent Skills format, a folder with SKILL.md) are copied to ~/.agents/skills and to the
    skill folders of detected clients (~/.claude/skills, ~/.codex/skills).

    Adapters: Claude Code, Codex, Claude Desktop (stdio bridge, only with -BridgeExe), Cursor, Gemini CLI, VS Code, Windsurf.
    Any other MCP client: point it at the HTTP URL printed at the end.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File mcp\install.ps1
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File mcp\install.ps1 -Only claude-code,codex
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File mcp\install.ps1 -Uninstall
#>
param(
    [int]$Port = 17424,
    [string]$ServerName = 'korangar-dev',
    [string]$ClientExe,
    [string]$BridgeExe,
    [string]$ClaudeExe,
    [string[]]$Only,
    [string[]]$Skip = @(),
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$skillName = 'korangar-mcp'
$repoRoot = Split-Path -Parent $PSScriptRoot
$skillSource = Join-Path $PSScriptRoot "skills\$skillName"
$url = "http://127.0.0.1:$Port/mcp"
$stateDir = Join-Path $env:LOCALAPPDATA 'Korangar'
$stateFile = Join-Path $stateDir 'agent-install.json'
$home_ = $env:USERPROFILE
$codexHome = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $home_ '.codex' }

function Write-Step([string]$text) { Write-Host "==> $text" -ForegroundColor Cyan }
function Want([string]$id) { (-not $Only -or $Only -contains $id) -and -not ($Skip -contains $id) }

if (-not $ClientExe) {
    # Source layout: <repo>\mcp\install.ps1, dev build in <repo>\target\release.
    $ClientExe = @('target\release\korangar-dev.exe', 'target\release\korangar.exe') |
        ForEach-Object { Join-Path $repoRoot $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
}

# ---------------------------------------------------------------- helpers

function Backup([string]$file) {
    if ((Test-Path $file) -and -not (Test-Path "$file.bak-korangar")) { Copy-Item $file "$file.bak-korangar" }
}

function Write-Utf8([string]$file, [string]$text) {
    New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
    [IO.File]::WriteAllText($file, $text, (New-Object Text.UTF8Encoding($false)))
}

# Adds/replaces (or removes) $name under the JSON object path $container, e.g. @('mcpServers').
function Set-JsonEntry([string]$file, [string[]]$container, [string]$name, $value) {
    $root = $null
    if (Test-Path $file) { $raw = [IO.File]::ReadAllText($file); if ($raw.Trim()) { $root = $raw | ConvertFrom-Json } }
    if ($null -eq $root) {
        if ($Uninstall) { return }
        $root = New-Object psobject
    }
    $node = $root
    foreach ($key in $container) {
        if (-not $node.PSObject.Properties[$key]) {
            if ($Uninstall) { return }
            $node | Add-Member -NotePropertyName $key -NotePropertyValue (New-Object psobject)
        }
        $node = $node.$key
    }
    if ($node.PSObject.Properties[$name]) { $node.PSObject.Properties.Remove($name) }
    if (-not $Uninstall) { $node | Add-Member -NotePropertyName $name -NotePropertyValue $value }
    Backup $file
    Write-Utf8 $file ($root | ConvertTo-Json -Depth 64)
    Write-Host ("    {0} '{1}' in {2}" -f $(if ($Uninstall) { 'removed' } else { 'set' }), $name, $file)
}

function Install-Skill([string]$skillsRoot) {
    $target = Join-Path $skillsRoot $skillName
    if (Test-Path $target) { Remove-Item -Recurse -Force $target }
    if ($Uninstall) { Write-Host "    removed skill $target"; return }
    New-Item -ItemType Directory -Force $skillsRoot | Out-Null
    Copy-Item -Recurse $skillSource $target
    Write-Host "    skill -> $target"
}

function Find-Claude {
    if ($ClaudeExe) { return $ClaudeExe }
    $cmd = Get-Command claude -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    # The Claude desktop app bundles the CLI; pick the newest version.
    Get-ChildItem (Join-Path $env:APPDATA 'Claude\claude-code') -Filter claude.exe -Recurse -ErrorAction SilentlyContinue |
        Sort-Object { try { [version]$_.Directory.Name } catch { [version]'0.0' } } -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}

# The client must run with the korangar\ folder as working directory, so the bridge does not launch it.
$stdioArgs = @('--url', $url, '--discovery', (Join-Path $stateDir 'mcp.json'))

# ---------------------------------------------------------------- skills

if (Want 'skills') {
    Write-Step 'Skills (Agent Skills format)'
    Install-Skill (Join-Path $home_ '.agents\skills')
    if (Test-Path (Join-Path $home_ '.claude')) { Install-Skill (Join-Path $home_ '.claude\skills') }
    if (Test-Path $codexHome) { Install-Skill (Join-Path $codexHome 'skills') }
}

# ---------------------------------------------------------------- client adapters

if (Want 'claude-code') {
    $claude = Find-Claude
    if ($claude) {
        Write-Step 'Claude Code (HTTP)'
        # Native stderr must not become a terminating error in Windows PowerShell 5.
        $previous = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            & $claude mcp remove $ServerName --scope user 2>&1 | Out-Null
            if (-not $Uninstall) {
                & $claude mcp add --transport http --scope user $ServerName $url 2>&1 | ForEach-Object { "    $_" }
                if ($LASTEXITCODE -ne 0) { throw "claude mcp add failed ($LASTEXITCODE)" }
            }
        }
        finally { $ErrorActionPreference = $previous }
        Write-Host "    $(if ($Uninstall) { 'unregistered' } else { 'registered' }) '$ServerName' (user scope)"
    }
}

if ((Want 'codex') -and (Test-Path $codexHome)) {
    Write-Step 'Codex (HTTP)'
    $config = Join-Path $codexHome 'config.toml'
    $content = if (Test-Path $config) { [IO.File]::ReadAllText($config) } else { '' }
    $pattern = '(?ms)^\[mcp_servers\.' + [regex]::Escape($ServerName) + '\]\s*$.*?(?=^\[|\z)'
    $content = [regex]::Replace($content, $pattern, '').TrimEnd() + "`r`n"
    if (-not $Uninstall) { $content += "`r`n[mcp_servers.$ServerName]`r`nurl = `"$url`"`r`n" }
    Backup $config
    Write-Utf8 $config $content
    Write-Host "    $(if ($Uninstall) { 'removed' } else { 'set' }) [mcp_servers.$ServerName] in $config"
}

$claudeDesktop = Join-Path $env:APPDATA 'Claude\claude_desktop_config.json'
if ((Want 'claude-desktop') -and (Test-Path (Split-Path $claudeDesktop))) {
    Write-Step 'Claude Desktop (stdio bridge)'
    if ($BridgeExe -or $Uninstall) {
        Set-JsonEntry $claudeDesktop @('mcpServers') $ServerName ([pscustomobject]@{ command = $BridgeExe; args = $stdioArgs })
    }
    else { Write-Warning 'No stdio bridge given (-BridgeExe <path to McpStdioBridge.exe>); skipped.' }
}

if ((Want 'cursor') -and (Test-Path (Join-Path $home_ '.cursor'))) {
    Write-Step 'Cursor (HTTP)'
    Set-JsonEntry (Join-Path $home_ '.cursor\mcp.json') @('mcpServers') $ServerName ([pscustomobject]@{ url = $url })
}

if ((Want 'gemini') -and (Test-Path (Join-Path $home_ '.gemini'))) {
    Write-Step 'Gemini CLI (HTTP)'
    Set-JsonEntry (Join-Path $home_ '.gemini\settings.json') @('mcpServers') $ServerName ([pscustomobject]@{ httpUrl = $url })
}

if ((Want 'vscode') -and (Test-Path (Join-Path $env:APPDATA 'Code\User'))) {
    Write-Step 'VS Code (HTTP)'
    Set-JsonEntry (Join-Path $env:APPDATA 'Code\User\mcp.json') @('servers') $ServerName ([pscustomobject]@{ type = 'http'; url = $url })
}

if ((Want 'windsurf') -and (Test-Path (Join-Path $home_ '.codeium\windsurf'))) {
    Write-Step 'Windsurf (HTTP)'
    Set-JsonEntry (Join-Path $home_ '.codeium\windsurf\mcp_config.json') @('mcpServers') $ServerName ([pscustomobject]@{ serverUrl = $url })
}

# ---------------------------------------------------------------- client location record

if ($Uninstall) {
    if (Test-Path $stateFile) { Remove-Item -Force $stateFile }
    Write-Step 'Uninstalled.'
    return
}

New-Item -ItemType Directory -Force $stateDir | Out-Null
[ordered]@{
    server        = $ServerName
    url           = $url
    exe           = $ClientExe
    working_dir   = (Join-Path $repoRoot 'korangar')
    bridge        = $BridgeExe
    skill         = $skillName
    installed_utc = (Get-Date).ToUniversalTime().ToString('o')
} | ConvertTo-Json | Set-Content -Encoding UTF8 $stateFile
if (-not $ClientExe) { Write-Warning 'Korangar dev build not found; build it with: cargo build --release --features mcp"' }

Write-Step 'Done. Any other MCP client can use:'
Write-Host "    HTTP : $url"
if ($BridgeExe) { Write-Host ("    stdio: `"{0}`" {1}" -f $BridgeExe, (($stdioArgs | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join ' ')) }
