# Painel web

O Rastro tem um painel no navegador. Ele abre na busca: digite um trecho de
código, uma mensagem ou um título de campo e clique no achado para ver o
brief da dona. As outras abas são símbolos e código morto. Há dois modos:

| Modo | Comando | Para quê |
|---|---|---|
| servidor local | `rastro serve` | consulta na sua máquina |
| site estático | `rastro export-site` | pasta para abrir sem servidor ou publicar internamente |

Os dois só leem o índice. O Rastro não altera nenhum fonte.

## rastro serve

```bash
rastro index fixtures/advpl
rastro serve --dir fixtures/advpl
```

```
rastro serve: http://127.0.0.1:7979/
```

Abra o endereço no navegador. `Ctrl+C` para o servidor.

O servidor abre o índice a cada pedido. Depois de um `rastro index` novo,
basta recarregar a página.

### Segurança

- Escuta só em `127.0.0.1` por padrão. Não tem autenticação.
- `--bind <ip:porta>` troca o endereço. Fora do loopback, o comando mostra um
  aviso no stderr: qualquer máquina que alcance a porta lê o índice e o
  corpo das funções.
- Em loopback, pedido com cabeçalho `Host` que não seja `127.0.0.1`,
  `localhost` ou `[::1]` recebe 403. Isso bloqueia DNS rebinding.
- Só aceita GET. Outro método recebe 405.
- As respostas levam `Content-Security-Policy`, `X-Content-Type-Options:
  nosniff` e `Cache-Control: no-store`.

### API

Todas as rotas devolvem JSON.

| Rota | Devolve |
|---|---|
| `GET /api/simbolos` | lista `[{id, kind, name, key, file, line}]` |
| `GET /api/s/<id>` | símbolo com `brief`, `doc` (cache), `fonte` (corpo) e `aviso` |
| `GET /api/dead` | `{candidatos: [...], com_uso, entradas, dinamicos}` |
| `GET /api/busca?q=<texto>&limit=<n>` | `[{file, line, kind, text, dono}]`; `dono` é `{id, key, kind}` ou `null`; `limit` padrão 50, máximo 500 |
| `GET /api/k/<texto>` | brief da chave (`MV_`, tabela, campo, função); 404 se a chave não existe |

`doc` é `null` sem doc em cache, ou `{estado, texto}` com estado `fresco` ou
`velho`. O painel nunca chama o LLM: gere o doc com `rastro doc`
([doc.md](doc.md)).

`fonte` é o corpo da função lido do disco. Se o fonte mudou desde o último
`rastro index`, `fonte` vem `null` e `aviso` explica.

Rota desconhecida recebe 404.

### Tema

`--tema <arquivo.css>` serve o arquivo em `/tema.css`, e o painel o liga
depois do estilo padrão. Sobreponha as variáveis CSS, por exemplo:

```css
:root { --acc: #c2185b; }
```

Sem `--tema`, `/tema.css` recebe 404.

## rastro export-site

```bash
rastro export-site fixtures/advpl --out site [--com-fonte] [--tema <css>]
```

```
Símbolos: 29
```

Grava na pasta `site`:

```
site/
  index.html
  data/simbolos.js
  data/dead.js
  data/s/<id>.js
  data/k/<hash>.js
  data/busca.js
```

Abra `site/index.html` direto no navegador (`file://`) ou copie a pasta para
um servidor web interno. Cada arquivo de `data/` é um script, então o painel
abre sem servidor.

- Sem `--com-fonte`, o site traz brief, doc em cache e código morto, mas não
  o corpo das funções. Com `--com-fonte`, traz também o corpo.
- A busca roda no navegador sobre `data/busca.js`. Sem `--com-fonte`,
  `busca.js` traz só literais e dicionário, sem linhas de código. Com
  `--com-fonte`, traz também as linhas de código.
- `data/k/<hash>.js` guarda o brief de cada texto que é chave. O nome é o
  FNV-1a do texto.
- `--tema <arquivo.css>` copia o arquivo para `tema.css`.
- A pasta de saída precisa estar vazia ou não existir. Pasta com conteúdo
  sai com código 2 e nada é gravado. O Rastro não apaga nada nela.

Antes de publicar o site, confira se o código pode sair da sua máquina. Com
`--com-fonte`, quem abre o site lê o corpo das funções.

## Códigos de saída

| Código | Significado |
|---|---|
| 0 | site gravado |
| 2 | uso errado, índice ausente, porta ocupada, pasta de saída com conteúdo, fonte alterado desde o índice ou erro ao gravar |

O `export-site` lê o corpo de cada função do disco. Se um fonte mudou desde o
último `rastro index`, o comando para e pede `rastro index <fontes>`.
