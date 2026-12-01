# REPORT — corpus público (D-002)

- Gramática: AlejandroPerret/tree-sitter-advpl @ `bdc654d` (2026-07-01), compilada localmente, não redistribuída.
- Corpus: 4 repositórios públicos em commit fixo (`fetch-public.sh`), só lidos (P15).
- Reproduzir: `./fetch-public.sh && cargo run --release -- corpus/public --out corpus/out`
- Grep de referência (FR-002): `(?im)^\s*(static\s+|user\s+|main\s+)?function\s+(\w+)` e `(?im)^\s*method\s+(\w+)`.

## Leitura

- 44,91% dos arquivos sem nó de erro: abaixo dos 85% da P2 e dos 95% da P3.
- Recall 68,58%: a gramática lê `Static Function X` como `Static <variável Function>`, e a função se perde (teste `gramatica_perde_static_function`).
- A gramática é plana: `source_file = repeat(token)`, 25 estados. Não há corpo de função, expressão, bloco nem argumento de chamada. Zerar os erros só exige tokens novos no lexer (`;`, `|`, `\`, `@`, `!`, `&`), mas a árvore continuaria sem estrutura para a D-003.
- `#command/#translate` aparecem em só 2 arquivos públicos; a amostra é pequena para julgar.

### Métricas

| Métrica | Valor |
|---|---|
| Arquivos | 1227 |
| Bytes | 8024972 |
| Tempo de parse (s) | 0.91 |
| Arquivos sem nó ERROR/MISSING | 551 (44.91%) |
| Recall de funções (parser ∩ grep / grep) | 3230/4710 (68.58%) |
| Nomes só no parser (fora do grep) | 336 |
| Arquivos com #command/#translate | 2 |
| … desses, com erro | 1 (50.0%) |

### Por faixa de linhas

| Linhas | Arquivos | Com erro |
|---|---|---|
| <100 | 830 | 296 |
| 100-499 | 332 | 315 |
| 500-1999 | 58 | 58 |
| 2000-9999 | 6 | 6 |
| >=10000 | 1 | 1 |

### Por extensão

| Extensão | Arquivos | Com erro |
|---|---|---|
| ch | 4 | 1 |
| prw | 936 | 439 |
| tlpp | 287 | 236 |

### Top 10 tipos de erro (por tipo de nó)

| Tipo | Nós |
|---|---|
| ERROR em source_file (começa com ERROR) | 32985 |
| ERROR folha: caractere ';' | 13934 |
| ERROR folha: caractere 'outro' | 5876 |
| ERROR folha: caractere '|' | 5528 |
| ERROR folha: caractere '\' | 3097 |
| ERROR folha: caractere '@' | 1342 |
| ERROR folha: caractere '!' | 1269 |
| ERROR folha: caractere '&' | 862 |
| ERROR em function_definition (começa com () | 560 |
| ERROR folha: caractere '?' | 513 |
