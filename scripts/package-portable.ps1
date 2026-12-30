param(
    [string]$Version = "1.1.0",
    [string]$OutDir = "dist",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot
try {
    if (-not $SkipBuild) {
        Write-Host "[1/4] Building Release binary (cargo build --release)..."
        cargo build --release
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    $ExeSrc = Join-Path $RepoRoot "target\release\lolping-app.exe"
    if (-not (Test-Path $ExeSrc)) {
        throw "Release binary not found: $ExeSrc"
    }

    $BundleName = "lolPing-v$Version-win-x64-portable"
    $OutRoot = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $RepoRoot $OutDir }
    $StageDir = Join-Path $OutRoot $BundleName
    $ZipPath = Join-Path $OutRoot "$BundleName.zip"

    Write-Host "[2/4] Staging portable package at $StageDir ..."
    if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
    if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

    # Copy executable with friendly product name
    Copy-Item $ExeSrc (Join-Path $StageDir "lolPing.exe") -Force

    # Portable marker file (activates sibling data/ directory)
    @"
lolPing Portable Mode Marker
Keep this file next to lolPing.exe to store config.toml, custom assets, and logs in the local `data\` folder.
Delete this file if you prefer installed mode (%APPDATA%\lolPing-rs).
"@ | Set-Content -Encoding UTF8 (Join-Path $StageDir "portable.txt")

    # Copy only runtime-required asset directories (exclude legacy unused assets/ui/)
    $AssetDirs = @("emotes", "sounds", "sprays", "textures")
    $DstAssets = Join-Path $StageDir "assets"
    New-Item -ItemType Directory -Force -Path $DstAssets | Out-Null
    foreach ($sub in $AssetDirs) {
        $srcSub = Join-Path $RepoRoot "assets\$sub"
        if (-not (Test-Path $srcSub)) {
            throw "Required asset folder missing: $srcSub"
        }
        Copy-Item $srcSub (Join-Path $DstAssets $sub) -Recurse -Force
    }

    # License & Quick Start README
    if (Test-Path (Join-Path $RepoRoot "LICENSE")) {
        Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $StageDir "LICENSE") -Force
    }
    @"
lolPing v$Version (Windows x64 Portable)
========================================

快速开始
--------
1. 解压到任意普通目录（避免放在 Windows 重定向的「文档」目录，以免低级钩子被系统拦截）。
2. 双击运行 lolPing.exe；关闭设置窗口默认缩进系统托盘。

默认快捷键
----------
- Alt + 左键拖拽       : 呼出英雄联盟信号轮盘（左上槽位可呼出二级喷漆轮盘）
- Win + 右键拖拽       : 呼出瓦罗兰特喷漆轮盘（短按直接喷涂）
- Alt + 中键点击       : 精准擦除光标处顶层喷漆
- Ctrl + Alt + Backspace : 一键清空屏幕所有喷漆
- Ctrl + Alt + P       : 全局启用 / 暂停

便携模式说明
------------
- 程序同级存在 portable.txt 时，配置、自定义素材与日志均保存在同级 data\ 目录。
- 整个文件夹可自由复制、移动或改名，不会丢失设置和自定义图片/音效。
- 如需迁移到其他电脑，也可在「通用 → 配置备份与迁移」中一键导出 .zip 迁移包。
"@ | Set-Content -Encoding UTF8 (Join-Path $StageDir "README.txt")

    Write-Host "[3/4] Compressing $ZipPath ..."
    Compress-Archive -Path $StageDir -DestinationPath $ZipPath -CompressionLevel Optimal -Force

    Write-Host "[4/4] Package summary:"
    $exeMB = [math]::Round((Get-Item (Join-Path $StageDir "lolPing.exe")).Length / 1MB, 2)
    $stageFiles = Get-ChildItem $StageDir -Recurse -File
    $stageMB = [math]::Round(($stageFiles | Measure-Object Length -Sum).Sum / 1MB, 2)
    $zipMB = [math]::Round((Get-Item $ZipPath).Length / 1MB, 2)
    $hash = (Get-FileHash $ZipPath -Algorithm SHA256).Hash
    Write-Host "  Executable : lolPing.exe ($exeMB MB)"
    Write-Host "  Unpacked   : $($stageFiles.Count) files ($stageMB MB)"
    Write-Host "  Archive    : $ZipPath ($zipMB MB)"
    Write-Host "  SHA-256    : $hash"
} finally {
    Pop-Location
}
