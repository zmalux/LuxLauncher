# Minecraft em Rust

O jogo que o LuxLauncher abre em "Em Rust". Ele é o [Horizon](https://github.com/horizon-rust/horizon), feito pela equipe do Horizon e seus colaboradores, com as mudanças que estão em [`patches/`](patches):

1. **Servidores da 1.16.5 até a 1.20.1.** O Horizon entra em servidores a partir da 1.20.2. O patch converte os pacotes das versões antigas.
2. **Cada versão, da 1.16.5 até a 26.4, de verdade.** Mundos, estruturas, blocos, itens, receitas e texturas dela, e as regras que já foram portadas. O programa `lux-prepare` monta os recursos com o Minecraft daquela versão do próprio jogador, a partir dos que o Horizon prepara para a 26.4.1.
3. **A entrada do LuxLauncher.** A animação ao abrir e o cenário da tela inicial, com o crédito ao Horizon ali e em Opções > Créditos.

O que muda e a licença estão em [`NOTICE.md`](NOTICE.md). O Horizon é LGPL 3.0 ou posterior, e estas mudanças também.

## Compilar

```bash
rust/source.sh ../lux-rust     # baixa o Horizon e aplica os patches
cd ../lux-rust
export HORIZON_GAME_BUILD_ID=32847fd831fbc510add5a2596e3350a8df2d0790   # esta pasta não é um repositório git
cargo build --release --locked -p horizon-game --no-default-features --features audio,controllers --bin horizon-client
cargo build --release --locked -p lux-versions
```

O GitHub faz isso em [`rust-game.yml`](../.github/workflows/rust-game.yml) quando algo muda aqui. Para publicar uma versão nova do jogo, aumente o número em [`build.txt`](build.txt), espere o lançamento `rust-<número>` aparecer e atualize o número e o SHA-256 em [`rust_game.rs`](../launcher/src/core/rust_game.rs). Com `-test` depois do número, ele só compila e joga sozinho para conferir ([`check/play.py`](check/play.py)).
