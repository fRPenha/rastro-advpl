# Código morto e uso real

`rastro dead-code` lista User Functions e Static Functions sem chamador. Cada
candidato tem um nível de confiança e o motivo. O Rastro não apaga, não edita
e não move fonte: a decisão é sua.

```bash
rastro index <fontes> --dict <pasta-dos-csv> --uso <uso.jsonl>
rastro dead-code <fontes>
```

`--dict` e `--uso` são opcionais, mas sem eles o nível cai. O índice precisa
existir: rode `rastro index` antes.

## O que é candidato

Símbolo `user` ou `static` sem aresta `call`, `execauto` ou `menu` vinda de
outro símbolo. Contam como chamador:

- chamada de outra função, em qualquer fonte;
- `ExecBlock` e `MsExecAuto` com nome literal;
- expressão do dicionário (`X3_VALID`, `X7_REGRA` etc.), com `--dict`;
- item de menu, com `--dict`.

Chamada recursiva não conta. Classe e método ficam de fora: a chamada de
método resolve só por nome.

## Níveis

| Nível | Quando |
|---|---|
| alto | `static` em fonte sem chamada dinâmica; ou `user` sem execução num log de uso que cobre 90 dias ou mais |
| médio | `user` sem log de uso; ou `static` em fonte com chamada dinâmica |
| baixo | `user` em fonte com chamada dinâmica; ou há chamada dinâmica a `U_` no índice e não há log de uso |

Chamada dinâmica é macro (`&cFunc`) ou `ExecBlock`, `ExistBlock` e `Eval`
com nome que não é texto literal. Ela pode chamar qualquer função, por isso
rebaixa o nível.

O motivo diz o que foi checado e o que faltou, por exemplo:

```
- `U_RFXMOR01` (morto.prw:5): sem chamador em fontes, dicionário e menu; sem log de uso
```

Sem `--dict`, o motivo diz "dicionário e menu não indexados".

O rodapé traz três contagens:

```
Com uso real: 1
Excluídos por padrão de entrada: 1
Fontes com chamada dinâmica: 1
```

## Opções

| Opção | Efeito |
|---|---|
| `--nivel alto\|medio\|baixo` | mostra só o nível informado e os acima dele |
| `--json` | uma linha JSON por candidato: `{nivel, chave, arquivo, linha, motivo}` |

```bash
rastro dead-code fixtures/advpl --nivel alto --json
```

```json
{"arquivo":"static_function.prw","chave":"FNUNCACHAMADA@static_function.prw","linha":11,"motivo":"sem chamador em fontes, dicionário e menu","nivel":"alto"}
```

Código de saída 0 com ou sem candidatos; 2 para opção inválida ou índice
ausente.

## Pontos de entrada

Ponto de entrada é chamado pelo Protheus, não pelo seu código. Declare o
padrão do nome em `<fontes>/.rastro/rules/<qualquer>.toml`:

```toml
[[entrada]]
padrao = "MT*"

[[entrada]]
padrao = "A010TOK"
```

O padrão aceita `*` (qualquer texto) e `?` (um caractere), sem diferença de
caixa, e vale para o nome sem `U_`. O Rastro não traz lista embutida dos
pontos de entrada do padrão.

## Uso real

O log de uso diz quais rotinas rodaram de fato. Rotina com execução sai da
lista e conta em "Com uso real". Rotina sem execução num log que cobre 90
dias ou mais sobe para alto.

Formato: JSON Lines, uma execução por linha.

```json
{"rotina": "U_RFXSTA01", "fonte": "static_function.prw", "data": "2026-11-30"}
```

| Campo | Obrigatório | Regra |
|---|---|---|
| `rotina` | sim | sem diferença de caixa; sem `U_`, liga à User Function de mesmo nome |
| `fonte` | não | só informativo |
| `data` | não | `AAAA-MM-DD`; data e hora ISO também servem |

- A janela do log vai da menor à maior `data`. Sem `data`, a janela é
  desconhecida e a rotina sem execução não sobe de nível.
- Linha inválida (JSON quebrado ou sem `rotina`) gera aviso no stderr com o
  número da linha. O índice segue.
- O caminho fica no índice: o próximo `rastro index <fontes>` relê o mesmo
  arquivo. `rastro verify --fresh` confere o arquivo também.

## Exportar o uso

O Rastro não lê log direto. Gere o JSONL com a ferramenta que você já usa.
Os exemplos abaixo partem de log fictício: ajuste a expressão ao formato do
seu ambiente.

### Log de console do appserver

O console só traz o nome da rotina se o ambiente registra a entrada (por
exemplo, `ConOut` no início da rotina). Para linhas que começam com a data e
citam a rotina:

```
2026-08-01 10:00:01 [thread 12] inicio U_RFXSTA01
```

```bash
grep -hoE '[0-9]{4}-[0-9]{2}-[0-9]{2}.*U_[A-Za-z0-9_]+' console*.log \
  | sed -E 's/^([0-9-]{10}).*(U_[A-Za-z0-9_]+)$/{"data":"\1","rotina":"\2"}/' \
  > uso.jsonl
```

Data no formato `DD/MM/AAAA`: troque a expressão da data por
`[0-9]{2}/[0-9]{2}/[0-9]{4}` e monte `AAAA-MM-DD` no `sed`.

### Graylog

Exporte a busca em JSON pela API ou pela tela. Com a resposta da API de
busca (`messages[].message`) e um campo que guarda a rotina (aqui,
`rotina`):

```bash
jq -c '.messages[].message
       | select(.rotina)
       | {rotina: .rotina, data: (.timestamp[0:10])}' busca.json > uso.jsonl
```

Troque `.rotina` pelo nome do campo no seu stream. Se a rotina estiver só no
texto da mensagem, extraia com `capture`:

```bash
jq -c '.messages[].message
       | (.message | capture("(?<r>U_[A-Za-z0-9_]+)")?) as $m
       | select($m)
       | {rotina: $m.r, data: (.timestamp[0:10])}' busca.json > uso.jsonl
```

## Limitações

- Chamada montada em tempo de execução (macro, `ExecBlock` com variável) não
  vira aresta: o nível cai, mas o candidato pode estar vivo.
- Função chamada só por JOB, Schedule, REST ou WebService não tem chamador
  nos fontes. Use o log de uso ou declare o padrão em `[[entrada]]`.
- O log cobre só o período exportado. Rotina anual (fechamento, inventário)
  pode não aparecer em 90 dias.
