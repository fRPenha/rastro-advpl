# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/).
Versões seguem [SemVer](https://semver.org/lang/pt-BR/).

## [0.1.0] - 2026-11-30

Primeira versão pública.

### Adicionado

- Parser próprio de ADVPL/TLPP: decode UTF-8 e cp1252, diretivas `#include`,
  `#if`, `#command`/`#translate`, `BeginSQL` e classes TLPP.
- `rastro index <dir>`: índice SQLite incremental (hash blake3) em
  `<dir>/.rastro/index.db`, com busca FTS5 e motor de regras em TOML.
- `rastro brief <símbolo>`: resumo Markdown com definição, chamadores e chamados.
  Símbolo externo (função padrão, tabela, campo, `MV_`) mostra quem o usa.
- `rastro search <texto>`: busca nos fontes indexados, inclusive chamadas por
  prefixo do nome.
- Avisos do `rastro index` (colisão de nome) no stderr; o stdout traz a contagem.
- Índice compacto: arestas e FTS guardam o id do arquivo. Índice de versão
  anterior é recriado no próximo `rastro index`.
- `rastro verify --fresh`: confere se o índice está em dia com os fontes e as regras.
- `rastro mcp`: servidor MCP por stdio, só leitura, com as ferramentas
  `brief`, `search` e `query` (SQL só leitura).
- `rastro bench <dir>`: mede o parser num diretório de fontes.
- Instaladores `curl | sh` (Linux, macOS) e `irm | iex` (Windows).
