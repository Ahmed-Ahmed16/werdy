param(
    [Parameter(Mandatory = $true)]
    [string]$OutDir
)

# Builds the download page from site/ into $OutDir. The theme, fonts, icons and
# screenshots are copied from where the app and the README keep them, so the
# page never holds a second copy in the repo.

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

$sources = @(
    @{ From = 'site/index.html'; To = 'index.html' },
    @{ From = 'site/site.css'; To = 'site.css' },
    @{ From = 'site/site.js'; To = 'site.js' },
    @{ From = 'crates/werdy-app/assets/tokens.css'; To = 'tokens.css' },
    @{ From = 'crates/werdy-app/public/icons/favicon.svg'; To = 'favicon.svg' },
    @{ From = 'crates/werdy-app/public/apple-touch-icon.png'; To = 'apple-touch-icon.png' },
    @{ From = 'crates/werdy-app/assets/fonts/LICENSE.txt'; To = 'fonts/LICENSE.txt' },
    @{ From = 'crates/werdy-app/assets/fonts/Amiri-LICENSE.txt'; To = 'fonts/Amiri-LICENSE.txt' }
)
foreach ($weight in 'Regular', 'Medium', 'SemiBold', 'Bold') {
    $font = "IBMPlexSansArabic-$weight.woff2"
    $sources += @{ From = "crates/werdy-app/assets/fonts/$font"; To = "fonts/$font" }
}
# tokens.css also names the Amiri faces, so they ship with it (decision 0080).
foreach ($weight in 'Regular', 'Bold') {
    $font = "Amiri-$weight.woff2"
    $sources += @{ From = "crates/werdy-app/assets/fonts/$font"; To = "fonts/$font" }
}
foreach ($shot in 'today-en', 'today-ar', 'reports-en', 'reports-ar-dark', 'cohort-ar', 'deeds-en') {
    $sources += @{ From = "docs/readme/$shot.png"; To = "img/$shot.png" }
}

foreach ($item in $sources) {
    $from = Join-Path $repo $item.From
    if (-not (Test-Path -LiteralPath $from -PathType Leaf)) {
        throw "Missing site file: $($item.From)"
    }
    $to = Join-Path $OutDir $item.To
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to) | Out-Null
    Copy-Item -LiteralPath $from -Destination $to -Force
}
Write-Output "Built the download page in $OutDir ($($sources.Count) files)"
