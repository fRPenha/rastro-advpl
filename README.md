# Rastro

Indexa fontes Protheus ADVPL/TLPP e responde quem chama quem, que tabelas,
campos e parâmetros `MV_` cada função usa, e onde um texto aparece.
Funciona pela linha de comando e como servidor MCP para agentes de IA.

O índice é um arquivo SQLite em `<dir>/.rastro/index.db`. Nada sai da sua
máquina.

## Instalação

Linux e macOS:

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rastro-advpl/rastro/releases/latest/download/rastro-cli-installer.sh | sh
```

Windows (PowerShell):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/rastro-advpl/rastro/releases/latest/download/rastro-cli-installer.ps1 | iex"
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
```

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

## Dados de cliente

O repo recusa fonte ADVPL fora de `fixtures/` e fixture sem o marcador
`rastro-fixture: synthetic` nas 3 primeiras linhas (`cargo test` falha).
Fontes reais de teste ficam em `corpus/`, que o git ignora. Veja
[CONTRIBUTING.md](CONTRIBUTING.md).

## Licença

MIT ou Apache-2.0, à sua escolha. Veja `LICENSE-MIT` e `LICENSE-APACHE`.
