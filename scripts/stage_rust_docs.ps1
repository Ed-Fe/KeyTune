param(
    # A pasta "docs" do pacote do programa (a que ficará ao lado do KeyTune.exe).
    [Parameter(Mandatory = $true)][string]$DocsDir,
    # Sem o pacote "markdown" do Python não há como gerar o HTML: com esta opção é erro, sem ela é aviso.
    [switch]$RequireHtml,
    [string]$PythonExe = "python"
)

# Põe na pasta docs do pacote em Rust o que a versão em Python também entrega: o manual, os créditos e
# os guias de plugins em Markdown (o programa lê estes) e em HTML (o que abre no navegador). O link
# "plugins.md" do manual, que diz poder ser lido offline, só abre se o guia estiver no pacote.
# Espelha o trecho de documentação de scripts\build_windows_release.ps1. Rode da raiz do repositório.

$ErrorActionPreference = "Stop"

function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$source = Join-Path $repoRoot "docs"
$docs = [System.IO.Path]::GetFullPath($DocsDir)
New-Item -ItemType Directory -Force (Join-Path $docs "changelog") | Out-Null

Write-Step "Copiando manual, créditos, guias de plugins e histórico de mudanças"
# manual.preview* é rascunho. Os guias de desenvolvimento plugin-*.md não vão (a versão em Python também não os leva).
Copy-Item -Path (Join-Path $source "manual.md"), (Join-Path $source "manual.*.md") -Exclude "manual.preview*" -Destination $docs -Force
Copy-Item -Path (Join-Path $source "credits.md"), (Join-Path $source "credits.*.md") -Destination $docs -Force -ErrorAction SilentlyContinue
Copy-Item -Path (Join-Path $source "plugins.md"), (Join-Path $source "plugins.*.md") -Destination $docs -Force -ErrorAction SilentlyContinue
Copy-Item -Path (Join-Path $source "changelog\*.md") -Exclude "unreleased*" -Destination (Join-Path $docs "changelog") -Force

if (-not (Test-Path -LiteralPath (Join-Path $docs "plugins.md"))) {
    throw "O guia de plugins (docs\plugins.md) não entrou no pacote."
}

# find_spec não escreve nada no erro padrão quando falta o pacote (o Windows PowerShell 5.1 trataria isso como falha).
& $PythonExe -c "import importlib.util, sys; sys.exit(0 if importlib.util.find_spec('markdown') else 1)"
if ($LASTEXITCODE -ne 0) {
    $message = "O pacote 'markdown' do Python não está instalado: o manual, os créditos e os guias de plugins ficam só em Markdown, sem a versão em HTML para o navegador. Instale com: python -m pip install markdown==3.11"
    if ($RequireHtml) {
        throw $message
    }
    Write-Warning $message
    return
}

Write-Step "Gerando o HTML do manual, dos créditos e dos guias de plugins"
$render = Join-Path $PSScriptRoot "render_manual.py"
$pages = @(
    Get-ChildItem -Path $docs -File -Filter "*.md" | Where-Object { $_.Name -match '^(manual|credits|plugins)(\.[A-Za-z_]+)?\.md$' }
)
foreach ($page in $pages) {
    $html = Join-Path $docs ($page.BaseName + ".html")
    & $PythonExe $render $page.FullName $html
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao gerar o HTML de $($page.Name)."
    }
    if (-not (Test-Path -LiteralPath $html)) {
        throw "O HTML de $($page.Name) não foi gerado."
    }
}
Write-Host "HTML gerado para $($pages.Count) documentos."
