# Uso do Rastro

Referência de cada subcomando. Os exemplos rodam a partir da raiz do repo,
sobre as fixtures sintéticas de `fixtures/advpl`.

`rastro --help` lista os subcomandos. Subcomando desconhecido imprime a mesma
lista no stderr e sai com código 2.

## rastro index

```
rastro index <dir> [--dict <pasta>] [--uso <arquivo.jsonl>]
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

`--dict <pasta>` lê também o dicionário SX e o menu em CSV
([dicionario.md](dicionario.md)). O stdout ganha uma linha com as linhas lidas
de cada CSV:

```bash
rastro index fixtures/advpl --dict fixtures/dict
```

```
dicionário: menu.csv 1, six.csv 1, sx2.csv 1, sx3.csv 3, sx6.csv 1, sx7.csv 1, sx9.csv 1
```

O caminho fica gravado no índice: o próximo `rastro index <dir>` relê a mesma
pasta. CSV sem coluna obrigatória sai com código 2 e cita o arquivo e a coluna.

`--uso <arquivo.jsonl>` lê o log de uso real das rotinas
([dead-code.md](dead-code.md)). O stdout ganha a linha `uso: N execuções`.
Linha inválida vira aviso no stderr, com o número da linha. O caminho também
fica gravado no índice. Arquivo inexistente sai com código 1, como a pasta do
`--dict`.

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

### Referências textuais de menu

Reindexe para ver **Referenciado por texto** no `brief` do CLI ou MCP.
O índice reconhece a ação literal em `aAdd(aRotina, {...})` e nas linhas
literais de `aRotina := {{...}}`. O formato reconhecido é
`{título, ação, número, número}`. A ação `ExecBlock("NOME")` aceita até dois
argumentos booleanos literais. Um nome exato na mesma posição aparece
separadamente como **Nome em ação de menu (baixa certeza)** se corresponder à
chave global exata. Por exemplo, uma ação `"DEMO"` pode apontar para
`Function DEMO`. Para sinalizar `User Function DEMO` pelo nome da ação,
use `"U_DEMO"`. Nas expressões `ExecBlock`, a forma literal com ou sem
`U_` continua aceita.

Comentários, menus em regiões condicionais de compilação e destinos ambíguos
ficam fora. A evidência indica texto associado ao símbolo. Chamadas confirmadas,
impacto e seleção de candidatos de `dead-code` usam as arestas existentes.
O `brief` também conta chamadas dinâmicas da rotina, inclusive `ExecBlock`
com concatenação no primeiro argumento. Essa contagem é um diagnóstico
adicional e mantém a classificação legada das arestas para essas expressões.
Em índices antigos, reindexe para
incluir a contagem adicional e as referências de menu.

### Com dicionário

Índice feito com `--dict` (ver [dicionario.md](dicionario.md)) completa o
brief com as colunas do dicionário. Tabela mostra os índices (SIX), os
relacionamentos (SX9) e o total de campos; campo mostra os gatilhos (SX7).

```bash
rastro brief ZZ1_COD --dir fixtures/advpl
```

```
# ZZ1_COD

- tipo: campo (SX3)
- origem: dict:sx3.csv:3
- X3_ARQUIVO: ZZ1
- X3_CAMPO: ZZ1_COD
- X3_TIPO: C
- X3_TAMANHO: 6
...
- X3_VALID: U_RFXDIC01(M->ZZ1_COD)

## Gatilhos (SX7)

- `ZZ1_COD#001`: X7_REGRA=U_RFXDIC02(M->ZZ1_COD), X7_CDOMIN=ZZ1_DESC
```

Função chamada numa validação ou num gatilho mostra a origem em "Chamado por",
no formato `CAMPO:COLUNA`. Função do menu ganha a seção "Menu":

```bash
rastro brief U_RFXDIC03 --dir fixtures/advpl
```

```
# U_RFXDIC03

- tipo: user
- arquivo: dicionario.prw
- linhas: 11-14

## Menu

- `SIGAFAT > Atualizações > Cadastros > Teste ZZ1` (dict:menu.csv:2)
...
```

## rastro search

```
rastro search <texto> [--dir <dir>] [--limit N]
```

Busca um trecho de texto, sem diferença de maiúscula, em:

- chaves de símbolo e literais (`string`);
- linhas de código (`code`), inclusive comentário;
- títulos e descrições do dicionário (`dict`), se o índice tem `--dict`;
- chamadas de função cujo nome começa pelo texto (`call`).

Imprime uma linha por achado: `arquivo:linha  tipo  texto  (em DONA)`. A
dona é o símbolo que contém a linha. Fora de função, a linha não tem
`(em ...)`. `--limit` corta o número de achados (padrão 20).

O trecho precisa de 3 ou mais caracteres. Com menos, o comando escreve
`digite 3 ou mais caracteres` no stderr e sai com 0.

| Código | Significado |
|---|---|
| 0 | busca feita, mesmo sem achado |
| 2 | uso errado, índice ausente ou erro de banco |

```bash
rastro search "nA + nB" --dir fixtures/advpl --limit 2
```

```
command_translate.prw:16  code  Return nA + nB  (em U_RFXCMD02)
static_function.prw:9  code  Return nA + nB  (em FSOMA@static_function.prw)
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

Confere se o índice está em dia com os fontes, com os CSVs do dicionário
(se houver) e com a versão, o schema do banco e as regras do Rastro. Serve para CI e para um agente saber se pode confiar no índice.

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

## rastro impacto

```
rastro impacto <símbolo> [--dir <dir>] [--niveis N] [--limit N] [--json]
```

Lista quem é afetado por uma mudança no símbolo, por nível. Nível 1: tudo
que usa o alvo (chamada, ExecAuto, menu, tabela, campo, `MV_`, validação ou
gatilho do dicionário). Níveis seguintes: quem chama os do nível anterior.
O alvo aceita chave, nome ou símbolo externo, como o `brief`.

- `--niveis N`: profundidade (padrão 2).
- `--limit N`: itens por nível (padrão 30, 0 = todos). O título do nível
  mostra o total, mesmo quando corta.
- `--json`: uma linha JSON por símbolo, `{nivel, chave, tipo, arquivo, linha}`.
  A última linha é sempre o resumo
  `{"total","mostrados","limite","por_nivel","fontes_dinamicas"}`: se
  `mostrados` for menor que `total`, houve corte; `por_nivel` diz o total e
  os mostrados de cada nível.

Ciclo de chamadas não repete nem trava. Se algum fonte tem chamada dinâmica
(macro, `&`), a saída avisa que o resultado pode estar incompleto.

| Código | Significado |
|---|---|
| 0 | impacto gerado, com ou sem afetados |
| 1 | símbolo não encontrado |
| 2 | uso errado, índice ausente ou erro de banco |

Com o índice das fixtures feito com `--dict fixtures/dict`:

```bash
rastro impacto U_RFXDIC02 --dir fixtures/advpl
```

```
# Impacto de `U_RFXDIC02`: 2 símbolo(s) em até 2 nível(is)

## Nível 1 (2)

- `ZZ1_DESC:X3_RELACAO` (expr, dict:sx3.csv:4)
- `ZZ1_COD#001:X7_REGRA` (expr, dict:sx7.csv:2)

Aviso: 1 fonte(s) com chamada dinâmica; o impacto pode estar incompleto.
```

## rastro caminho

```
rastro caminho <de> <para> [--dir <dir>] [--max N] [--json]
```

Mostra o caminho mais curto de `<de>` até `<para>`, um salto por linha, com
o arquivo e a linha de cada chamada. `--max N` limita os saltos (padrão 10).
`--json`: uma linha por salto, `{de, para, arquivo, linha}`.
Sem caminho: mensagem no stderr e saída 1.

```bash
rastro caminho U_RFXTAB01 SA1 --dir fixtures/advpl
```

```
# Caminho de `U_RFXTAB01` até `SA1`: 1 salto(s)

1. `U_RFXTAB01` → `SA1` (tabela_parametro.prw:6)
```

## rastro hubs

```
rastro hubs [--dir <dir>] [--top N] [--json]
```

Lista os símbolos com mais chamadores distintos (padrão 20), com o número
de chamadores e de chamadas que cada um faz. Mostra onde uma mudança tem
mais alcance. `--json`: uma linha por símbolo,
`{chave, tipo, arquivo, linha, chamadores, chamadas}`.

```bash
rastro hubs --top 3 --dir fixtures/advpl
```

```
# Hubs: 3 símbolo(s) com mais chamadores distintos

- `U_RFXDIC02` (user, dicionario.prw:8): 2 chamador(es), faz 1 chamada(s)
- `U_RFXDIC01` (user, dicionario.prw:5): 1 chamador(es), faz 1 chamada(s)
- `U_RFXUSR02` (user, user_function.prw:9): 1 chamador(es), faz 1 chamada(s)
```

## rastro dead-code

```
rastro dead-code <dir> [--nivel alto|medio|baixo] [--limit N] [--resumo] [--json]
```

Lista User Functions e Static Functions sem chamador, agrupadas por nível
(alto, médio, baixo), com `arquivo:linha` e motivo. Níveis, pontos de
entrada e log de uso: [dead-code.md](dead-code.md). Não altera nenhum fonte.

| Código | Significado |
|---|---|
| 0 | lista gerada, com ou sem candidatos |
| 2 | uso errado, índice ausente ou erro de banco |

```bash
rastro dead-code fixtures/advpl --nivel alto
```

```
# Código morto: 1 candidato(s)

## Alto

- `FNUNCACHAMADA@static_function.prw` (static_function.prw:11): sem chamador em fontes; dicionário e menu não indexados

Com uso real: 0
Excluídos por padrão de entrada: 0
Excluídos por anotação TLPP: 0
Fontes com chamada dinâmica: 1
```

Função TLPP com anotação logo acima da declaração (`@TestFixture`, `@Get`,
`@Post`…) não entra: quem chama é o framework (runner de teste, REST).

`--limit N` corta a lista no total (padrão 100, 0 = todos), na ordem de
nível: o alto vem primeiro. A última linha diz quantos ficaram de fora:
"- … e mais K (use --limit 0)". `--resumo` mostra só a contagem por nível e
os fontes com mais candidatos. `--json` troca o Markdown por uma linha JSON
por candidato, com o mesmo limite. A última linha é sempre o resumo
`{"total","mostrados","com_uso","entradas","anotadas","fontes_dinamicas"}`.

## rastro doc

```
rastro doc <dir> <símbolo> [--forcar]
rastro doc <dir> --todos [--limite N] [--forcar]
```

Documentação de uma função gerada por LLM, em cache no índice. Opt-in: sem
`RASTRO_LLM`, nada é enviado e o comando sai com 1. Provedores, privacidade,
cache e lote: [doc.md](doc.md). Não altera nenhum fonte.

| Código | Significado |
|---|---|
| 0 | doc impresso ou lote concluído |
| 1 | símbolo ausente ou ambíguo, sem `RASTRO_LLM`, ou erro do provedor |
| 2 | uso errado, config inválida, índice ausente ou fonte alterado desde o índice |

## rastro serve

```
rastro serve [--dir <dir>] [--bind <ip:porta>] [--tema <css>]
```

Painel web e API JSON sobre o índice de `<dir>` (padrão: a pasta atual), em
`http://127.0.0.1:7979/`. Não tem autenticação. `--bind` fora do loopback
mostra aviso no stderr. Rotas, segurança e site estático: [painel.md](painel.md).

Sai com código 2 em uso errado, índice ausente ou porta ocupada.

## rastro export-site

```
rastro export-site <dir> --out <pasta> [--com-fonte] [--tema <css>]
```

Grava o painel como site estático em `<pasta>`. A pasta precisa estar vazia
ou não existir. O corpo das funções só entra com `--com-fonte`. Imprime
`Símbolos: N`. Detalhes: [painel.md](painel.md).

| Código | Significado |
|---|---|
| 0 | site gravado |
| 2 | uso errado, índice ausente, pasta com conteúdo, fonte alterado desde o índice ou erro ao gravar |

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
| `investigar` | `text`, `limite`, `offset`, `impacto` | página de candidatos, evidências e impacto estático opcional |
| `dead_code` | `nivel`, `limit` (padrão 100), `resumo` (opcionais) | o mesmo Markdown do `rastro dead-code` |
| `impacto` | `symbol`, `niveis`, `limit` (opcionais) | o mesmo Markdown do `rastro impacto` |
| `caminho` | `from`, `to`, `max` (opcional) | o mesmo Markdown do `rastro caminho`; sem caminho, uma linha que diz isso |
| `hubs` | `top` (opcional) | o mesmo Markdown do `rastro hubs` |
| `doc` | `symbol` | o doc em cache e o estado (fresco ou velho); sem cache, o comando que gera. Nunca chama o LLM |
| `query` | `sql` | resultado de um `SELECT` no índice (SQLite), até 200 linhas separadas por TAB; escrita volta erro. A descrição da ferramenta traz o schema |

### Investigação composta

Exemplo: `{"text":"MARCADOR","limite":3,"impacto":true}`. Para uma consulta
simples, use `search` ou `brief`.

A operação aceita texto de 3 a 160 caracteres, páginas de 1 a 3 candidatos
(padrão 2) e até duas evidências por candidato. Cada busca admite até 2.000
ocorrências textuais e 2.000 chamadas por prefixo. Chamadas vêm antes de menções.
Dentro de cada grupo, os candidatos com mais chamadores estáticos vêm primeiro.
`busca_limitada` sinaliza que algum teto cortou ocorrências. A paginação cobre
os candidatos da amostra. Passe `proximo_offset` como `offset` até receber
`null`. Use o mesmo índice entre páginas.

A resposta sinaliza chaves ambíguas. Com `impacto: true`, inclui até dois
níveis de impacto e avisa quando não encontra chamador estático. Referências
textuais e destinos dinâmicos podem indicar usos fora do grafo.

Para lotes, um cliente pode chamar várias ferramentas e deduplicar candidatos
pela tupla (chave, arquivo, linha). Ao agrupar, faça a união das evidências
pela tupla (arquivo, linha, tipo, trecho). O servidor recebe dados declarativos.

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
