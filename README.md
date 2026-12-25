# Hardware Battery v0.1

Aplicativo nativo para a bandeja do Windows 10/11 x86-64 que mostra bateria de controles e mouse compatíveis. A v0.1 inclui suporte a Redragon M916-PRO-1K (CompX), 8BitDo Ultimate 2 via XInput e Sony DualSense USB/Bluetooth. Dispositivos XInput genéricos também aparecem identificados pelo slot.

## Uso

Execute `hardware-battery.exe` para abrir o aplicativo residente na bandeja. O comando `hardware-battery.exe --probe` faz uma sondagem segura dos dispositivos HID e slots XInput e imprime metadados sem expor caminhos ou números de série. O código de saída é `0` para sondagem completa, `1` para resultado parcial/erro e `2` para argumentos inválidos.

As configurações do usuário ficam em `%APPDATA%\hardware-battery\config.toml`. O menu da bandeja permite atualizar, abrir configurações, alternar a inicialização com o Windows e sair.

## Desenvolvimento

Use `CARGO_TARGET_DIR` fora do repositório. Com Rust instalado:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
