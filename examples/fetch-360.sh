#!/bin/sh
set -eu
dest=$1
base=https://huggingface.co/onnx-community/SmolLM2-360M-Instruct-ONNX/resolve/fe7c7db4c8921c9e3fa1c65cfd296fb3b1b1a8f9
mkdir -p "$dest"
cd "$dest"
for item in tokenizer.json onnx/model_quantized.onnx; do
    file=$(basename "$item")
    if [ ! -e "$file" ]; then
        curl --proto '=https' -fsSL --retry 3 --max-time 180 "$base/$item" -o "$file.part"
        mv "$file.part" "$file"
    fi
done
sha256sum tokenizer.json model_quantized.onnx
echo '5ee6c8dc6791050d8779687a16c8167643a234e00ea41e06a92e05f88003dbb3  model_quantized.onnx' | sha256sum -c -
echo '7d27c493c729a66ecefc837280b05d948b1ed50d130eebdbf911b1b36cf38ed7  tokenizer.json' | sha256sum -c -
