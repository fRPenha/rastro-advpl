# Uso do Rastro

Referência de cada subcomando. Os exemplos rodam a partir da raiz do repo,
sobre as fixtures sintéticas de `fixtures/advpl`.

`rastro --help` lista os subcomandos. Subcomando desconhecido imprime a mesma
lista no stderr e sai com código 2.

## rastro index

```
rastro index <dir>
```

Lê os fontes ADVPL/TLPP de `<dir>` (`.prw .prx .tlpp .ch .aph .apw`) e grava o
índice em `<dir>/.rastro/index.db`. A pasta `.rastro/` ganha um `.gitignore`
próprio, então o índice não entra no git do projeto.

É incremental: só reprocessa arquivo cujo conteúdo mudou (hash blake3).

| Código | Significado |
|---|---|
| 0 | índice gravado |
| 1 | erro ao ler os fontes ou gravar o índice |
| 2 | uso errado |

```bash
rastro index fixtures/advpl
```

```
arquivos: 14 novos, 0 alterados, 0 removidos, 0 inalterados
símbolos: 23, arestas: 48, linhas gravadas: 202, tempo: 7 ms
avisos: 1 (ver stderr)
```

No stderr:

```
aviso: colisão nos 10 primeiros caracteres: U_RFXCOLID: U_RFXCOLIDE1, U_RFXCOLIDE2
```

O tempo varia. Rodar de novo sem mudar nada dá `14 inalterados` e
`linhas gravadas: 0`.

O aviso de colisão aponta User Functions que só diferem depois do 10º
caractere: o Protheus trata os dois nomes como o mesmo. Os avisos vão para o
stderr; o stdout só traz a contagem, então `rastro index <dir> 2>/dev/null`
deixa a saída limpa.

Índice gravado por versão anterior do Rastro (schema diferente) é recriado do
zero no próximo `rastro index`. Até lá, `brief`, `search` e `mcp` param com
"índice de versão anterior em <dir>: rode \`rastro index <dir>\`".

## rastro brief

```
rastro brief <símbolo> [--dir <dir>]
```

Resumo Markdown de um símbolo: tipo, arquivo, linhas, quem chama, o que chama,
tabelas, campos, parâmetros `MV_` e includes. Não mostra código-fonte.

`<símbolo>` aceita a chave (`U_NOME`, `NOME@arquivo.prw` para Static Function,
`CLASSE:METODO`) ou só o nome. Nome com mais de uma candidata lista as chaves
para você escolher. `--dir` é a pasta indexada (padrão: a atual).

Símbolo que não está definido nos fontes (função padrão do Protheus, tabela,
campo, parâmetro `MV_`) também tem resumo: o brief lista quem o usa, a partir
das arestas do índice.

| Código | Significado |
|---|---|
| 0 | resumo impresso (ou lista de candidatas) |
| 1 | símbolo não definido e sem nenhum uso nos fontes |
| 2 | uso errado, índice ausente ou erro de banco |

```bash
rastro brief U_RFXTAB01 --dir fixtures/advpl
```

```markdown
# U_RFXTAB01

- tipo: user
- arquivo: tabela_parametro.prw
- linhas: 5-12

## Chama

- `CVALTOCHAR` (linha 10)

## Tabelas

- `SA1` (linha 6)

## Campos

- `A1_COD` (linha 8)

## Parâmetros MV_

- `MV_RFXATIV` (linha 9)
- `MV_RFXDIAS` (linha 7)

## Includes

- `PROTHEUS.CH` (linha 3)
```

Nome ambíguo:

```bash
rastro brief fSoma --dir fixtures/advpl
```

```markdown
# fSoma: 2 candidatas

Use a chave para escolher uma.


## Candidatas

- `FSOMA@static_function.prw` (static, static_function.prw:8)
- `FSOMA@static_homonima.prw` (static, static_homonima.prw:8)
```

Símbolo externo:

```bash
rastro brief MsExecAuto --dir fixtures/advpl
```

```markdown
# MSEXECAUTO: externo (não definido nos fontes indexados)

## Chamado por

- `U_RFXEXA01` (execauto.prw:9)
```

Tabela, campo e parâmetro saem agrupados por tipo de uso, por exemplo
`## Usado por (table)` no `rastro brief SA1`.

## rastro search

```
rastro search <texto> [--dir <dir>] [--limit N]
```

Busca o texto nas chaves de símbolo e nos literais dos fontes (FTS5) e nas
chamadas de função cujo nome começa pelo texto (tipo `call`). Imprime uma
linha por achado: `arquivo:linha  tipo  texto`. `--limit` corta o número
de achados (padrão 20).

| Código | Significado |
|---|---|
| 0 | busca feita, mesmo sem achado |
| 2 | uso errado, índice ausente ou erro de banco |

```bash
rastro search SA1 --dir fixtures/advpl --limit 2
```

```
alias_campo.prw:7  string  SA1
alias_campo.prw:9  string  SA1
```

Chamadas por prefixo do nome:

```bash
rastro search DBS --dir fixtures/advpl --limit 3
```

```
alias_campo.prw:7  call  DBSELECTAREA
alias_campo.prw:8  call  DBSETORDER
alias_campo.prw:9  call  DBSEEK
```

## rastro verify --fresh

```
rastro verify --fresh [--dir <dir>]
```

Confere se o índice está em dia com os fontes e com a versão, o schema do
banco e as regras do Rastro. Serve para CI e para um agente saber se pode confiar no índice.

| Código | Significado |
|---|---|
| 0 | índice em dia |
| 1 | divergência |
| 2 | uso errado, índice ausente ou erro de banco |

```bash
rastro verify --fresh --dir fixtures/advpl
```

```
índice em dia
```

Na divergência, cada arquivo sai numa linha `alterado: <arquivo>`,
`novo: <arquivo>` ou `removido: <arquivo>`. Versão, schema ou regras
diferentes dão a linha "config: versão, schema ou regras mudaram desde o
index". Tudo termina com a linha
"índice desatualizado: rode \`rastro index <dir>\`".

## rastro mcp

```
rastro mcp [--dir <dir>]
```

Servidor MCP por stdio sobre o índice de `<dir>` (padrão: a pasta atual). Só
lê o índice; rode `rastro index` antes. Sai com código 2 em uso errado.

Ferramentas:

| Ferramenta | Entrada | O que devolve |
|---|---|---|
| `brief` | `symbol` | o mesmo Markdown do `rastro brief` |
| `search` | `text`, `limit` (opcional) | as mesmas linhas do `rastro search` |
| `query` | `sql` | resultado de um `SELECT` no índice (SQLite), até 200 linhas separadas por TAB; escrita volta erro. A descrição da ferramenta traz o schema |

Para ligar no Claude Code:

```bash
claude mcp add rastro -- rastro mcp --dir "$PWD/fixtures/advpl"
```

Troque `$PWD/fixtures/advpl` pela pasta dos seus fontes, já indexada.

## rastro bench

```
rastro bench <dir> [--out <dir>] [--list-failures]
```

Mede o parser num diretório: arquivos sem diagnóstico e recall de funções
contra um grep de referência. Imprime o relatório e grava `REPORT.md` e
`report.json` em `--out` (padrão: `$RASTRO_BENCH_OUT` ou
`~/.cache/rastro-bench`). O relatório traz só números agregados.
`--list-failures` lista no stderr os arquivos com função perdida.

| Código | Significado |
|---|---|
| 0 | gate passou (≥ 95% sem diagnóstico e recall ≥ 99%) |
| 1 | gate falhou |
| 2 | uso errado ou erro ao gravar o relatório |

```bash
rastro bench fixtures/advpl --out target/bench
```

A última linha:

```
Gate P3: PASSOU (sem diagnóstico 100% >= 95%, recall 100% >= 99%)
```
