<p align="center"><img src="docs/icon.png" width="120" alt="Ícone do LuxLauncher: um gatinho roxo em pixel art"></p>
<h1 align="center">LuxLauncher</h1>
<p align="center">Um launcher de Minecraft para Windows, roxo e feito em pixel art.</p>

![Página Jogar do LuxLauncher, com um gatinho num jardim noturno em pixel art e o botão Jogar](docs/jogar.png)

## Instalar

Baixe o [`LuxLauncher.App-win-Setup.exe`](https://github.com/zmalux/LuxLauncher/releases/latest/download/LuxLauncher.App-win-Setup.exe) e abra. Ele instala, cria o atalho e abre o launcher. As próximas versões chegam sozinhas: baixam enquanto você usa e entram quando você fecha.

O instalador não tem assinatura digital paga, então o Windows pode mostrar "O Windows protegeu o computador". Clique em **Mais informações** e em **Executar assim mesmo**. Seus mundos ficam em `%LOCALAPPDATA%\LuxLauncher`, uma pasta separada do programa, que a desinstalação não apaga.

## O que ele faz

- **Todas as versões do Minecraft Java**, da primeira de 2009 à snapshot mais nova, com o Java certo baixado sozinho.
- **Fabric, Forge, NeoForge, Quilt e OptiFine** instalados com um clique, já mostrando quais existem para cada versão.
- **Login com a Microsoft** na janela oficial, com várias contas e troca rápida. Também dá para jogar offline com um nick.
- **Mods, modpacks, texturas e shaders do Modrinth**, com os mods de que cada um precisa.
- **Crie seus modpacks**: escolha a versão e o loader, adicione o conteúdo e exporte em `.mrpack`, o formato do Modrinth.
- **Uma página para cada instalação**: ligue, desligue, atualize e remova mods, faça backup dos mundos, veja capturas e registros, e mude memória, imagem e versão.
- **Discord**: seu perfil mostra Minecraft, a versão, o loader e há quanto tempo você está jogando, sem configurar nada.
- **Novidades de cada versão do Minecraft**, para ler dentro do launcher.
- **Skins** com prévia, na conta Microsoft ou só no seu PC.
- **Leve**: é escrito em Rust, abre rápido e usa pouca memória.
- **Minecraft em Rust**, da 1.12 até a 26.4.1, cada versão com o mundo e os itens dela, feito a partir do [Horizon](https://github.com/horizon-rust/horizon).

| Explorar | Nova instalação |
| --- | --- |
| ![Busca de mods no Modrinth](docs/explorar.png) | ![Escolha de versão e loader](docs/nova-instalacao.png) |

## Minecraft em Rust

O [Horizon](https://github.com/horizon-rust/horizon) é um projeto independente que reescreveu o Minecraft 26.4.1 em Rust, feito pela equipe do Horizon e seus colaboradores. O LuxLauncher parte dele para fazer as outras versões em Rust, cada uma com os mundos, os blocos, os itens e as regras dela. As mudanças, o crédito e a licença estão em [`rust/`](rust/README.md).

- Tem todas as versões da **1.12** até a **26.4.1**. Escolha a sua em **Nova instalação** e marque "Em Rust".
- As texturas, os sons e os textos de cada versão saem do seu próprio Minecraft daquela versão, que o launcher baixa da Mojang.
- É preciso ter entrado, no mesmo PC, com uma conta Microsoft que tenha o Minecraft: Java Edition. Depois disso dá para baixar e jogar sozinho com um nick, sem escolher a conta. Servidores pedem a conta.
- O jogo roda sem Java. O Java só é usado uma vez, para preparar os arquivos.
- Mods de Java não funcionam nele. Servidores da 1.19 até a 1.19.2 que exigem chat assinado podem recusar as suas mensagens.
- Não é o Horizon oficial. Problemas com ele devem vir [para cá](https://github.com/zmalux/LuxLauncher/issues), não para o projeto Horizon. O código-fonte completo de cada versão está nos [lançamentos](https://github.com/zmalux/LuxLauncher/releases) `rust-`.

## Criar um modpack

1. Em **Instalações**, clique em **Criar modpack** e escolha a versão do Minecraft e o loader.
2. Clique em **Adicionar conteúdo** para buscar no Modrinth, ou solte arquivos `.jar` e `.zip` na página.
3. Clique em **Exportar modpack** e marque o que vai junto. Mundos e opções pessoais só entram se você marcar.

O que existe no Modrinth vai como link, e o resto vai dentro do arquivo. Para abrir um modpack pronto, use **Importar**, que aceita `.mrpack` e o `.zip` do CurseForge.

## Vindo do KoshLauncher

O LuxLauncher é a continuação do KoshLauncher. Na primeira vez que abrir, ele oferece copiar seus mundos, mods e contas. A pasta antiga não é alterada.

## Compilar

Precisa do Windows 10 ou 11, do [Rust](https://rustup.rs) e das ferramentas de C++ do Visual Studio.

```powershell
cd launcher
cargo run --release
```

Para publicar uma versão, mude `version` em [`launcher/Cargo.toml`](launcher/Cargo.toml) e conte as novidades no [`CHANGELOG.md`](CHANGELOG.md). Depois do push na `main`, o GitHub testa, monta o instalador com o [Velopack](https://velopack.io) e publica.

Os testes rápidos rodam com `cargo test` e não tocam nos seus dados. Os que baixam o jogo e os loaders de verdade estão em [`src/live.rs`](launcher/src/live.rs).

O código está dividido em `src/core` (versões, contas, loaders, downloads), `src/art` (pixel art), `src/system` (Windows), `src/screens` e `ui` (telas, com o [Slint](https://slint.dev)). Para usar também o CurseForge, defina a variável de ambiente `CURSEFORGE_API_KEY` com a sua chave.

## Avisos

O LuxLauncher não é um produto oficial do Minecraft e não é aprovado nem associado à Mojang ou à Microsoft. As licenças das bibliotecas usadas estão em [`THIRD-PARTY.txt`](THIRD-PARTY.txt).

[![Feito com Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)
