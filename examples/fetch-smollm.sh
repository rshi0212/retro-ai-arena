#!/bin/sh
set -eu
dest=${1:-target/smollm}
base=https://huggingface.co/onnx-community/SmolLM2-135M-Instruct-ONNX/resolve/b8a5c0f183b78c55955a5364f610c36668b5e681
mkdir -p "$dest"
cd "$dest"
for item in tokenizer.json onnx/model_quantized.onnx; do
    file=${item##*/}
    if [ ! -e "$file" ]; then
        curl --proto '=https' -fsSL --retry 2 --max-time 90 "$base/$item" -o "$file.part"
        mv "$file.part" "$file"
    fi
done
echo '0fab87142e3eb1fcacb881f8282e7473e62ad66920c347b81f088da6fda2da37  model_quantized.onnx' | sha256sum -c -
echo '7d27c493c729a66ecefc837280b05d948b1ed50d130eebdbf911b1b36cf38ed7  tokenizer.json' | sha256sum -c -
