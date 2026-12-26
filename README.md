# Hardware Battery v0.2

Aplicativo nativo para a bandeja do Windows 10/11 x86-64 que mostra a bateria de Redragon M916-PRO-1K (CompX), 8BitDo Ultimate 2 via XInput e Sony DualSense USB/Bluetooth. O primeiro uso habilita a inicialização com o Windows; o app lê os dispositivos ao abrir e atualiza a bandeja após conexões e desconexões. A preferência manual de inicialização é preservada.

## Uso

Execute `hardware-battery.exe` para abrir o aplicativo residente na bandeja. O comando `hardware-battery.exe --probe` faz uma sondagem segura dos dispositivos HID e slots XInput e imprime metadados sem expor caminhos ou números de série. O código de saída é `0` para sondagem completa, `1` para resultado parcial/erro e `2` para argumentos inválidos.

Ao baixar a versão Windows, mantenha `hardware-battery.exe` e `SHA256SUMS.txt` juntos e confira a integridade com `certutil -hashfile hardware-battery.exe SHA256` comparando o resultado com a linha correspondente no arquivo de checksums.

As configurações do usuário ficam em `%APPDATA%\hardware-battery\config.toml`. O menu da bandeja permite atualizar, abrir configurações, alternar a inicialização com o Windows e sair.

## Desenvolvimento

Use `CARGO_TARGET_DIR` fora do repositório. Com Rust instalado:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
