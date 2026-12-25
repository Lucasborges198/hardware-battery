# Hardware Battery v0.1

Aplicativo de bandeja para Windows 10/11 x86-64, com core Rust portátil organizado em domain/application/ports/adapters.

> Estado de desenvolvimento: esta árvore contém a base de domínio, projeção de bandeja e decoders em teste; os adaptadores nativos Windows e a interface ainda não estão implementados. Não usar como release.

## Desenvolvimento

Use `CARGO_TARGET_DIR` fora do repositório. Com Rust instalado:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

`--probe` e a aplicação de bandeja dependem da implementação dos adaptadores Windows.
