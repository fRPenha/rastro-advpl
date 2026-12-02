# Documentação por LLM

`rastro doc` gera a documentação de uma função com um LLM que você escolhe e
paga (BYOK). O texto fica em cache no índice. Mudar o fonte invalida só o doc
da função que mudou.

```bash
export RASTRO_LLM=ollama
export RASTRO_LLM_MODEL=qwen2.5-coder
rastro index <fontes>
rastro doc <fontes> U_RFXSTA01
```

O Rastro não altera nenhum fonte.

## Privacidade

Sem `RASTRO_LLM`, nada sai da máquina: o comando para antes de abrir conexão.
Com `RASTRO_LLM`, cada geração envia ao provedor:

- o corpo da função (linhas do fonte);
- o `brief` da função: quem chama, o que chama, tabelas, campos e `MV_`.

Para código que não pode sair da empresa, use Ollama na sua máquina ou num
servidor interno. Antes de usar um provedor externo, confira a política de
dados dele e a da sua empresa.

A chave fica só na variável de ambiente. O Rastro não grava a chave no índice
nem a mostra em mensagem de erro.

## Provedores

| `RASTRO_LLM` | Chave | URL padrão |
|---|---|---|
| `anthropic` | `ANTHROPIC_API_KEY` | `https://api.anthropic.com/v1/messages` |
| `openrouter` | `OPENROUTER_API_KEY` | `https://openrouter.ai/api/v1/chat/completions` |
| `ollama` | nenhuma | `http://localhost:11434/v1/chat/completions` |

| Variável | Obrigatória | Uso |
|---|---|---|
| `RASTRO_LLM` | sim | provedor; sem ela, nada é enviado |
| `RASTRO_LLM_MODEL` | sim | nome do modelo no provedor |
| `RASTRO_LLM_URL` | não | troca a URL padrão (Ollama em outro host, proxy, gateway compatível) |

`openrouter` e `ollama` usam o formato chat completions. Outro serviço nesse
formato funciona com `RASTRO_LLM=ollama` e `RASTRO_LLM_URL` apontando para
ele, desde que não peça chave.

## Cache e frescor

O doc fica na tabela `docs` de `<fontes>/.rastro/index.db`, com o hash do
corpo da função. Estados:

| Estado | Quando | O que o `rastro doc` faz |
|---|---|---|
| fresco | hash do corpo igual ao do doc | imprime o cache, sem pedido HTTP |
| velho | a função mudou depois do doc | gera de novo |
| ausente | sem doc | gera |

Mudar uma função deixa velho só o doc dela. As outras funções do mesmo fonte
seguem frescas. `--forcar` gera de novo mesmo com doc fresco.

O comando lê o fonte do disco. Se o fonte mudou depois do último
`rastro index`, ele para com erro e pede `rastro index <fontes>`.

## Lote

```bash
rastro doc fixtures/advpl --todos
```

Só conta, sem enviar nada:

```
Documentáveis: 28
Frescos: 0
Velhos: 0
Ausentes: 28
```

Documentável é User Function, Static Function, Function ou método.

```bash
rastro doc <fontes> --todos --limite 20
```

Gera até 20 docs velhos ou ausentes e para:

```
Geradas: 20
Em cache: 20
Faltam: 112
```

Rode de novo para seguir. O limite controla o custo de cada rodada.

## Códigos de saída

| Código | Significado |
|---|---|
| 0 | doc impresso ou lote concluído |
| 1 | símbolo ausente ou ambíguo, sem `RASTRO_LLM`, ou erro do provedor |
| 2 | uso errado, config inválida, índice ausente ou fonte alterado desde o índice |

Erro HTTP mostra a URL, o status e o começo da resposta.

## MCP

A ferramenta `doc` (entrada: `symbol`) só lê o cache. Ela nunca chama o LLM.
Devolve o texto com o estado (fresco ou velho) ou diz que não há doc e qual
comando gera.

## Limitações

- O doc é texto de LLM: pode errar. Confira com o código antes de usar em
  decisão.
- Função com o mesmo nome em fontes diferentes precisa da chave completa
  (`FSOMA@static_function.prw`). O erro lista as chaves.
- O prompt é fixo. Mudar o prompt numa versão nova deixa todos os docs
  velhos.
