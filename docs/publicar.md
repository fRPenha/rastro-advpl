# Publicar uma versão

Passos do mantenedor para publicar a v0.1.0. Faça na ordem: cada passo
depende do anterior.

## 1. Pendência de propriedade intelectual (Q-001)

Só continue com a Q-001 resolvida e registrada. Sem isso, nada vai para o
GitHub.

## 2. Criar o repositório e o remoto

Crie o repositório **público** no GitHub. O `curl | sh` e o `irm | iex` do
README baixam da release sem autenticação, então um repositório privado não
serve.

```bash
git remote add origin https://github.com/<dono>/rastro.git
```

## 3. Conferir `repository`

O `repository` do `Cargo.toml` define a URL que os instaladores usam. Ele
precisa ser a URL do repositório do passo 2.

```bash
grep '^repository' Cargo.toml
```

Se mudou, corrija o `Cargo.toml` e as URLs de instalação do `README.md`, rode
`dist plan` e faça commit.

## 4. Push

```bash
git push -u origin main
```

## 5. CI verde

No GitHub, aba Actions, o workflow `CI` do push precisa ficar verde:

- job `check` nos 3 SO (Linux, macOS, Windows): fmt, clippy e test;
- job `corpus`: index e `verify --fresh` no corpus público. O resumo do job
  mostra a saída do `rastro index`.

Não siga com CI vermelho.

## 6. Tag

```bash
git tag v0.1.0
git push origin v0.1.0
```

A tag dispara o workflow `Release` (gerado pelo `dist`).

## 7. Release

O workflow `Release` compila os 5 targets, gera os instaladores e publica a
release `v0.1.0` com o texto da seção `0.1.0` do `CHANGELOG.md`. Confira na
página da release os arquivos `rastro-cli-installer.sh`,
`rastro-cli-installer.ps1` e um arquivo por target.

## 8. Instalar nos 3 SO a partir da release

Numa máquina limpa de cada SO, rode o comando do README e confira:

Linux e macOS:

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/<dono>/rastro/releases/latest/download/rastro-cli-installer.sh | sh
rastro --version
```

Windows (PowerShell):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/<dono>/rastro/releases/latest/download/rastro-cli-installer.ps1 | iex"
rastro --version
```

As três saídas precisam ser `rastro 0.1.0`.
