# Rastro

Indexa fontes Protheus ADVPL/TLPP e responde quem chama quem, que tabelas,
campos e parâmetros `MV_` cada função usa, e onde um texto aparece.
Funciona pela linha de comando e como servidor MCP para agentes de IA.

O índice é um arquivo SQLite em `<dir>/.rastro/index.db`. Nada sai da sua
máquina. A única exceção é `rastro doc`, que é opt-in: só envia código ao
LLM que você configurar ([docs/doc.md](docs/doc.md)).

## Instalação

Linux e macOS:

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/fRPenha/rastro-advpl/releases/latest/download/rastro-cli-installer.sh | sh
```

Windows (PowerShell):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/fRPenha/rastro-advpl/releases/latest/download/rastro-cli-installer.ps1 | iex"
```

Os instaladores põem o binário `rastro` em `$CARGO_HOME/bin` (padrão
`~/.cargo/bin`). Para compilar do fonte com o Rust estável:

```bash
cargo install --path crates/rastro-cli
```

Confira:

```bash
rastro --version
```

## Uso rápido

Os exemplos usam as fixtures sintéticas do próprio repo.

```bash
rastro index fixtures/advpl
rastro brief U_RFXUSR02 --dir fixtures/advpl
rastro search MV_RFXDIAS --dir fixtures/advpl
rastro verify --fresh --dir fixtures/advpl
rastro dead-code fixtures/advpl
rastro impacto U_RFXDIC02 --dir fixtures/advpl
rastro hubs --dir fixtures/advpl
rastro doc fixtures/advpl --todos
rastro serve --dir fixtures/advpl
```

`rastro serve` abre um painel em `http://127.0.0.1:7979/`. `rastro
export-site` grava o mesmo painel como site estático
([docs/painel.md](docs/painel.md)).

`rastro brief U_RFXUSR02 --dir fixtures/advpl` imprime:

```markdown
# U_RFXUSR02

- tipo: user
- arquivo: user_function.prw
- linhas: 9-10

## Chamado por

- `U_RFXUSR01` (user_function.prw:6)

## Chama

- `UPPER` (linha 10)

## Includes

- `PROTHEUS.CH` (linha 3)
```

Para ligar o servidor MCP no Claude Code:

```bash
claude mcp add rastro -- rastro mcp --dir /caminho/dos/fontes
```

Todos os subcomandos, argumentos e códigos de saída estão em
[docs/uso.md](docs/uso.md).

## Para agentes de IA

Se um usuário pedir para instalar ou usar o Rastro, siga estes passos.

1. **Confira se já está instalado:** `rastro --version`. Se responder, pule
   para o passo 3.
2. **Instale** com o instalador da seção [Instalação](#instalação). Se não
   houver release para a plataforma, compile do fonte (precisa do Rust
   estável):

   ```bash
   cargo install --git https://github.com/fRPenha/rastro-advpl rastro-cli
   ```

3. **Pergunte ao usuário a pasta dos fontes** ADVPL/TLPP. Não suponha. Use
   caminho absoluto.
4. **Indexe:** `rastro index <dir>`. O índice fica em `<dir>/.rastro/`. Se a
   pasta for um repo git, sugira ao usuário incluir `.rastro/` no
   `.gitignore`. Avisos de colisão saem no stderr e não impedem o uso.
   Opcional: se o usuário tiver o dicionário SX e o menu em CSV, indexe com
   `rastro index <dir> --dict <pasta>`. O SQL para exportar os CSVs está em
   [docs/dicionario.md](docs/dicionario.md). Não conecte no banco do usuário
   por conta própria: peça a ele os CSVs.
5. **Registre o servidor MCP** no cliente do usuário. No Claude Code:

   ```bash
   claude mcp add rastro -- rastro mcp --dir <dir>
   ```

   Em outros clientes MCP, use a configuração equivalente:

   ```json
   { "mcpServers": { "rastro": { "command": "rastro", "args": ["mcp", "--dir", "<dir>"] } } }
   ```

   Sem cliente MCP, use a CLI (`rastro brief`, `rastro search`).
6. **Teste:** `rastro verify --fresh --dir <dir>` deve sair com código 0 e
   imprimir `índice em dia`. Depois chame a ferramenta `brief` com uma
   função que o usuário conheça.

Ao responder perguntas sobre os fontes:

- Use `brief` para um símbolo (quem chama, o que chama, tabelas, campos,
  `MV_`), `search` para texto e `query` para SQL só leitura no índice. A
  descrição da `query` traz o schema.
- Use `impacto` para saber o que uma mudança atinge (por nível),
  `caminho` para ver como A chega a B e `hubs` para achar os símbolos com
  mais chamadores. Prefira essas ferramentas a montar CTE na `query`.
- Use `dead_code` para candidatos a código morto (padrão: 100 itens;
  `resumo` dá só as contagens). É lista para revisão
  humana, não ordem de apagar: leia o nível e o motivo
  ([docs/dead-code.md](docs/dead-code.md)).
- Use `doc` para ler a documentação em cache de uma função. Ela não gera
  doc: sem cache, diga ao usuário o comando `rastro doc` que a ferramenta
  sugere ([docs/doc.md](docs/doc.md)).
- Antes de confiar no índice, rode `rastro verify --fresh --dir <dir>`.
  Código 1 = desatualizado: rode `rastro index <dir>` de novo.
- Não rode `rastro doc` nem configure `RASTRO_LLM` sem o usuário pedir: o
  comando envia código ao provedor.
- O Rastro roda só na máquina do usuário. Não envie fontes nem o
  `index.db` para serviço externo.

Detalhes de cada comando e ferramenta: [docs/uso.md](docs/uso.md).

## Dados de cliente

O repo recusa fonte ADVPL fora de `fixtures/` e fixture sem o marcador
`rastro-fixture: synthetic` nas 3 primeiras linhas (`cargo test` falha).
Fontes reais de teste ficam em `corpus/`, que o git ignora. Veja
[CONTRIBUTING.md](CONTRIBUTING.md).

## Licença

O Rastro tem licença dupla: MIT OR Apache-2.0. Quem usa o código segue a que preferir. Os textos estão em `LICENSE-MIT` e `LICENSE-APACHE`.
