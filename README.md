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
- **Skins** com prévia, na conta Microsoft ou só no seu PC.
- **Minecraft 26.4.1 e 26.3 em Rust**, com o jogo do [Horizon](https://github.com/horizon-rust/horizon).

| Explorar | Nova instalação |
| --- | --- |
| ![Busca de mods no Modrinth](docs/explorar.png) | ![Escolha de versão e loader](docs/nova-instalacao.png) |

## Minecraft em Rust

O [Horizon](https://github.com/horizon-rust/horizon) é um projeto independente que reescreveu o Minecraft em Rust. O LuxLauncher baixa o jogo do GitHub oficial deles, confere o arquivo, prepara tudo com o seu Minecraft e abre com a sua conta, sem precisar do launcher deles.

- Existem a **26.4.1**, que acompanha as novidades do Horizon, e a **26.3**. As outras versões rodam em Java.
- É preciso entrar com uma conta Microsoft que tenha o Minecraft: Java Edition. Essa é a regra do Horizon para todo launcher.
- O jogo roda sem Java. O Java só é usado uma vez, para preparar os arquivos, e cada versão ocupa cerca de 1 GB.
- Mods de Java não funcionam nele.
- O Horizon apaga os pacotes antigos depois de uma semana. Por isso há [cópias sem alterações](https://github.com/zmalux/LuxLauncher/releases) dos dois pacotes testados, com a licença e o código-fonte deles, que o launcher só usa se o original sair do ar.

## Criar um modpack

1. Em **Instalações**, clique em **Criar modpack** e escolha a versão do Minecraft e o loader.
2. Clique em **Adicionar conteúdo** para buscar no Modrinth, ou solte arquivos `.jar` e `.zip` na página.
3. Clique em **Exportar modpack** e marque o que vai junto. Mundos e opções pessoais só entram se você marcar.

O que existe no Modrinth vai como link, e o resto vai dentro do arquivo. Para abrir um modpack pronto, use **Importar**, que aceita `.mrpack` e o `.zip` do CurseForge.

## Vindo do KoshLauncher

O LuxLauncher é a continuação do KoshLauncher. Na primeira vez que abrir, ele oferece copiar seus mundos, mods e contas. A pasta antiga não é alterada.

## Compilar

Precisa do Windows 10 ou 11 e do [SDK do .NET 10](https://dotnet.microsoft.com/download/dotnet/10.0).

```powershell
dotnet run --project LuxLauncher
```

Para publicar uma versão, mude `<Version>` em [`LuxLauncher.csproj`](LuxLauncher/LuxLauncher.csproj) e conte as novidades no [`CHANGELOG.md`](CHANGELOG.md). Depois do push na `main`, o GitHub testa, monta o instalador com o [Velopack](https://velopack.io) e publica.

Os testes rodam sem tocar nos seus dados e salvam uma imagem de cada página:

```powershell
dotnet run --project tests/LuxLauncher.Tests
```

O código está dividido em `Core` (versões, contas, loaders, downloads), `Pages` (telas) e `UI` (pixel art). Para usar também o CurseForge, defina a variável de ambiente `CURSEFORGE_API_KEY` com a sua chave.

## Avisos

O LuxLauncher não é um produto oficial do Minecraft e não é aprovado nem associado à Mojang ou à Microsoft. As licenças das bibliotecas usadas estão em [`THIRD-PARTY`](THIRD-PARTY).
