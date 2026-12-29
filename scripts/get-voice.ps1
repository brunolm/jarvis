#Requires -Version 7
$ErrorActionPreference = 'Stop'

$environment = Join-Path $PSScriptRoot '..\voice-env'
$python = Join-Path $environment 'Scripts\python.exe'

uv venv $environment --python 3.12 --allow-existing
if ($LASTEXITCODE) { throw 'Could not create the Python environment' }

# transformers 5.24 breaks the Qwen3-TTS tokenizer, so it is pinned. Without a pin, uv picks a numba too old for Python 3.12.
uv pip install --python $python 'torch==2.11.0+cu126' 'torchaudio==2.11.0+cu126' 'faster-qwen3-tts==0.5.4' 'transformers==5.15.1' 'numba==0.68.1' 'llvmlite==0.50.0' `
    --extra-index-url https://download.pytorch.org/whl/cu126 --index-strategy unsafe-best-match
if ($LASTEXITCODE) { throw 'Could not install the voice packages' }

& $python -c "from huggingface_hub import snapshot_download; print(snapshot_download('Qwen/Qwen3-TTS-12Hz-1.7B-Base'))"
if ($LASTEXITCODE) { throw 'Could not download the voice model' }
