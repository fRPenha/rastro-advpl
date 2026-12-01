#!/usr/bin/env bash
# Baixa gramática e corpus público em commits fixos (P15: GPL só é lido, nunca copiado).
# grammar/ e corpus/ ficam fora do git (.gitignore).
set -euo pipefail
cd "$(dirname "$0")"

fetch() { # <url> <destino> <commit>
  [ -d "$2/.git" ] || git clone -q "$1" "$2"
  git -C "$2" fetch -q origin "$3" 2>/dev/null || true
  git -C "$2" checkout -q "$3"
}

# Gramática sem arquivo LICENSE (MIT só no package.json): uso local, sem redistribuir.
fetch https://github.com/AlejandroPerret/tree-sitter-advpl grammar bdc654dc03c332f04771cbbbed3c3b08309ce556

fetch https://github.com/dan-atilio/AdvPL             corpus/public/dan-atilio_AdvPL             7d275a7476ce08870e238f8e58ce0eb15528f705
fetch https://github.com/saulogm/advpl-excel          corpus/public/saulogm_advpl-excel          4611d4b50d5e9a0c31cea2be10dd8eb6f378d0cc
fetch https://github.com/DNATechByNaldoDJ/fw.webex    corpus/public/DNATechByNaldoDJ_fw.webex    28e768f6717982a36da9f18e90578614fdafed01
fetch https://github.com/imsys/JSON-ADVPL             corpus/public/imsys_JSON-ADVPL             c91040a2a382824371c72533db1c54f2a5731983
