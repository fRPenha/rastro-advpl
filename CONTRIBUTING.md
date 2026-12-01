# Contribuindo

## Fluxo de uma regra nova

Um PR de regra traz duas coisas:

1. A regra em TOML.
2. Uma fixture em `fixtures/` que dispara a regra.

A CI roda a regra no corpus público e mostra os achados no PR.

## Fixtures

- Escreva a fixture à mão. Trecho real anonimizado não vale.
- As 3 primeiras linhas trazem o marcador `rastro-fixture: synthetic`.
- Uma fixture por caso de borda.
- Nunca use fonte, nome de rotina ou caminho de cliente.

`cargo test` falha se achar fonte ADVPL (`.prw .prx .tlpp .ch .aph .apw`)
fora de `fixtures/` ou fixture sem marcador.

## Antes do PR

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Governança

- Um mantenedor decide o merge.
- Quem tiver 3 PRs aceitos pode ser convidado como 2º mantenedor.

## Licença

Ao contribuir, você licencia o código como MIT OR Apache-2.0.
