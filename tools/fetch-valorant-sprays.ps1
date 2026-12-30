# Reproducible fetcher for curated VALORANT official transparent sprays via valorant-api.com (zh-CN)
# Usage: pwsh -File tools/fetch-valorant-sprays.ps1

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $RepoRoot "assets\sprays"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$Curated = @(
    @{ Id = "val_revive_jett";    Uuid = "0acc3505-4e1a-7d1f-2340-90b199ab81f4"; Name = "复活我，捷风！"; Color = "0x38BDF8" },
    @{ Id = "val_clutch";         Uuid = "160c29cc-4595-6487-8e34-2591408063d5"; Name = "拿下！";         Color = "0xFF4655" },
    @{ Id = "val_nice_try";       Uuid = "89565f02-495e-e6f0-5f67-959626122909"; Name = "打得不错";       Color = "0x17E5B4" },
    @{ Id = "val_laugh_cry";      Uuid = "c5bba4e4-4cdc-2274-a025-29bf1c8607a2"; Name = "笑哭了";         Color = "0xFACC15" },
    @{ Id = "val_tears_like";     Uuid = "84ba844f-4240-8c16-4851-2ba490104728"; Name = "含泪点赞";       Color = "0x60A5FA" },
    @{ Id = "val_rich";           Uuid = "9916ef0d-4227-482e-7c6a-7f8714562859"; Name = "有钱爆了";       Color = "0x10B981" },
    @{ Id = "val_kick_weak";      Uuid = "2df9762d-452d-0c80-d1f3-12aa8f6ebcf3"; Name = "不强就踢";       Color = "0xFF4655" },
    @{ Id = "val_error_chicken";  Uuid = "3eb04b78-4968-8e81-4857-b395dbc144f7"; Name = "报错鸡";         Color = "0xF59E0B" },
    @{ Id = "val_hang_in_cat";    Uuid = "e3b99844-449a-d21b-0612-8c95e74d7d9f"; Name = "坚持住！小猫";   Color = "0xFB7185" },
    @{ Id = "val_sova_snack";     Uuid = "0f20c96b-4865-2440-efea-d38eb1d2bf01"; Name = "是猎枭不是夜宵"; Color = "0x38BDF8" },
    @{ Id = "val_walk_dont_run";  Uuid = "b3618996-4966-691c-e8a5-758f500d0992"; Name = "用走的，不要跑"; Color = "0xFF4655" },
    @{ Id = "val_valorant_logo";  Uuid = "0a6db78c-48b9-a32d-c47a-82be597584c1"; Name = "无畏契约";       Color = "0xFF4655" },
    @{ Id = "val_wingman_dance";  Uuid = "711fed4a-4ef5-3a31-1763-af96caec4d38"; Name = "皮蛋萌舞";       Color = "0xA855F7"; HasGif = $true },
    @{ Id = "val_good_boy";       Uuid = "d39fbf07-4088-062a-1bbd-8bb229fd77b2"; Name = "乖狗狗";         Color = "0x17E5B4"; HasGif = $true },
    @{ Id = "val_cool_explosion"; Uuid = "2571e046-4a62-7b64-1a24-3bb06c4562e1"; Name = "勿看爆炸";       Color = "0xF97316"; HasGif = $true },
    @{ Id = "val_box_cat";        Uuid = "ce53f1eb-433e-bef9-fb3b-25811fd9cdf2"; Name = "纸箱小猫";       Color = "0xFBBF24" }
)

Write-Host "Downloading $($Curated.Count) curated VALORANT transparent PNG sprays to $OutDir ..."
foreach ($item in $Curated) {
    $url = "https://media.valorant-api.com/sprays/$($item.Uuid)/fulltransparenticon.png"
    $dst = Join-Path $OutDir "$($item.Id).png"
    Invoke-WebRequest -Uri $url -OutFile $dst -TimeoutSec 20
    $sizeKb = [Math]::Round((Get-Item $dst).Length / 1KB, 1)
    Write-Host "  [OK] $($item.Id).png ($($item.Name)) - ${sizeKb} KB"
    if ($item.HasGif) {
        $gifUrl = "https://media.valorant-api.com/sprays/$($item.Uuid)/animation.gif"
        $gifDst = Join-Path $OutDir "$($item.Id).gif"
        Invoke-WebRequest -Uri $gifUrl -OutFile $gifDst -TimeoutSec 20
        $gifKb = [Math]::Round((Get-Item $gifDst).Length / 1KB, 1)
        Write-Host "  [OK] $($item.Id).gif (animated) - ${gifKb} KB"
    }
}
Write-Host "Done!"
