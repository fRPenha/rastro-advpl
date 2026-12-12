# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/).
Versões seguem [SemVer](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Adicionado

- MCP `investigar` agrupa evidências por símbolo, pagina candidatos e pode
  incluir impacto estático.

- `brief` e MCP sinalizam referências textuais em ações literais de
  `aRotina`, em seção separada das chamadas confirmadas. O diagnóstico
  informa destinos dinâmicos e preserva a seleção de `dead-code`.

## [0.1.0] - 2026-12-03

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
- `rastro impacto <símbolo>`: quem é afetado por uma mudança, por nível
  (`--niveis`, padrão 2; `--limit` por nível, padrão 30). Nível 1 inclui
  tabela, campo, `MV_` e dicionário; avisa quando há chamada dinâmica.
- `rastro caminho <de> <para>`: caminho mais curto de chamadas, com arquivo e
  linha de cada salto (`--max`, padrão 10). Sem caminho, sai com 1.
- `rastro hubs`: símbolos com mais chamadores distintos (`--top`, padrão 20).
- MCP: ferramentas `impacto`, `caminho` e `hubs`; `dead_code` aceita `limit`
  e `resumo`.
- `rastro dead-code --limit N` (padrão 100, 0 = todos) e `--resumo`.

- `rastro index <dir> --dict <pasta>`: lê o dicionário SX (SX2, SX3, SIX, SX6,
  SX7, SX9) e o menu em CSV. O `brief` de tabela, campo e `MV_` mostra as
  colunas do dicionário; função chamada em validação ou gatilho mostra a
  origem em "Chamado por"; função do menu ganha a seção "Menu".
- `docs/dicionario.md`: colunas aceitas e `SELECT` de exportação para Oracle,
  SQL Server e PostgreSQL.
- `rastro dead-code <dir>`: User Functions e Static Functions sem chamador,
  com nível (alto, médio, baixo) e motivo. `--nivel` filtra; `--json` gera
  uma linha por candidato. Ferramenta MCP `dead_code` com o mesmo texto.
- `rastro index <dir> --uso <arquivo.jsonl>`: log de uso real. Rotina com
  execução sai da lista; sem execução em 90 dias ou mais de log, sobe para
  alto.
- `[[entrada]] padrao = "<glob>"` nas regras de `<dir>/.rastro/rules/`:
  pontos de entrada que não são candidatos.
- `docs/dead-code.md`: níveis, formato do JSONL e exportação do log do
  appserver e do Graylog.
- `rastro doc <dir> <símbolo>`: documentação da função por LLM (Anthropic,
  OpenRouter ou Ollama), com a chave do usuário. Opt-in por `RASTRO_LLM`.
  O doc fica em cache no índice; mudar uma função invalida só o doc dela.
  `--todos` conta frescos, velhos e ausentes; `--limite N` gera em lote.
  Ferramenta MCP `doc` que só lê o cache.
- `docs/doc.md`: provedores, variáveis, privacidade e cache.
- `rastro serve [--dir <dir>] [--bind <ip:porta>]`: painel web (símbolos,
  código morto, busca) e API JSON em `127.0.0.1:7979`. Só GET, filtro de
  `Host` contra DNS rebinding, aviso fora do loopback.
- `rastro export-site <dir> --out <pasta> [--com-fonte]`: o mesmo painel
  como site estático. O corpo das funções só entra com `--com-fonte`.
- `docs/painel.md`: rotas da API, segurança e site estático.
- Busca por trecho: `rastro search`, MCP `search` e o painel acham trecho de
  código, literal e texto do dicionário, sem diferença de maiúscula, e
  mostram a dona `(em CHAVE)`. Trecho com menos de 3 caracteres recebe aviso
  no stderr.
- Painel abre na busca; achado clicável leva ao brief da dona ou da chave.
  Rota `/api/k/<texto>` e, no site, `data/k/` e `data/busca.js`.
- `--tema <css>` em `serve` e `export-site`: CSS que sobrepõe o estilo padrão.

### Alterado

- `rastro index` não desce mais em pasta oculta (`.git`, `.claude` e outras;
  antes só pulava `.rastro`). Worktrees em `.claude/worktrees/` duplicavam os fontes.
- `rastro index` respeita `.gitignore` e `.ignore` (crate `ignore`), mesmo fora de
  repositório git.
- `rastro dead-code` mostra até 100 candidatos por padrão, do nível alto ao
  baixo, e diz quantos ficaram de fora. Use `--limit 0` para a lista
  inteira.
- `rastro verify --fresh` também confere os CSVs do dicionário e o log de uso.
- Item de menu sem `U_` liga à User Function de mesmo nome.
- O schema do índice mudou: o próximo `rastro index` recria o índice.
- O índice ganhou a tabela `docs`. Reindexar não apaga os docs em cache.
- O índice ganhou o FTS trigram, as linhas de código e o índice `edges_src`.
  O próximo `rastro index` recria o índice.
