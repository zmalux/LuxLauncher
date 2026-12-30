# Minecraft em Rust

O jogo que o LuxLauncher abre em "Em Rust". Ele é o [Horizon](https://github.com/horizon-rust/horizon), feito pela equipe do Horizon e seus colaboradores, com as mudanças que estão em [`patches/`](patches):

1. **Servidores da 1.16.5 até a 1.20.1.** O Horizon entra em servidores a partir da 1.20.2. O patch converte os pacotes das versões antigas.
2. **A entrada do LuxLauncher.** Logo, cenário, tela de carregamento, ícone e nome, com o crédito ao Horizon na tela inicial e em Opções > Créditos.

O que muda e a licença estão em [`NOTICE.md`](NOTICE.md). O Horizon é LGPL 3.0 ou posterior, e estas mudanças também.

## Compilar

```bash
rust/source.sh ../lux-rust     # baixa o Horizon e aplica os patches
cd ../lux-rust
export HORIZON_GAME_BUILD_ID=32847fd831fbc510add5a2596e3350a8df2d0790   # esta pasta não é um repositório git
cargo build --release --locked -p horizon-game --no-default-features --features audio,controllers --bin horizon-client
```

O GitHub faz isso em [`rust-game.yml`](../.github/workflows/rust-game.yml) quando algo muda aqui. Para publicar uma versão nova do jogo, aumente o número em [`build.txt`](build.txt), espere o lançamento `rust-<número>` aparecer e atualize o número e o SHA-256 em [`RustService.cs`](../LuxLauncher/Core/RustService.cs).
