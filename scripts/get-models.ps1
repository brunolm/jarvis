#Requires -Version 7
$ErrorActionPreference = 'Stop'

$models = Join-Path $PSScriptRoot '..\models'
$runtime = Join-Path $models 'whisper-cuda'

function Get-VerifiedFile($Url, $Name, $Sha256) {
    $target = Join-Path $models $Name
    if ((Test-Path $target) -and (Get-FileHash $target -Algorithm SHA256).Hash -eq $Sha256) { return $target }

    Write-Host "Downloading $Name"
    Invoke-WebRequest $Url -OutFile $target
    if ((Get-FileHash $target -Algorithm SHA256).Hash -ne $Sha256) {
        Remove-Item $target
        throw "Checksum mismatch for $Name"
    }
    $target
}

New-Item -ItemType Directory -Force $models | Out-Null

Get-VerifiedFile 'https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx' `
    'silero_vad.onnx' '9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6' | Out-Null
Get-VerifiedFile 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin' `
    'ggml-small.en-q5_1.bin' 'bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30' | Out-Null

if (-not (Test-Path "$runtime\Release\whisper-server.exe")) {
    $archive = Get-VerifiedFile 'https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-win-cuda-12.4.0-x64.zip' `
        'whisper-cuda.zip' '34f872ce724ca1ff0a4afca481853e5ee74250f8cb22153e499f953562846039'
    Expand-Archive $archive $runtime -Force
    Remove-Item $archive
}

Write-Host "Models ready in $(Resolve-Path $models)"
