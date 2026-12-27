<p align="center"><img src="docs/icon.png" width="120" alt="Ícone do LuxLauncher: um cubo roxo com uma estrela de luz"></p>
<h1 align="center">LuxLauncher</h1>
<p align="center">Um launcher de Minecraft para Windows, roxo e feito em pixel art.</p>

![Página Jogar do LuxLauncher, com um jardim noturno em pixel art e o botão Jogar](docs/jogar.png)

## O que ele faz

- **Todas as versões do Minecraft Java**, da primeira de 2009 à snapshot mais nova, com o Java certo baixado sozinho.
- **Fabric, Forge, NeoForge, Quilt e OptiFine** instalados com um clique, já mostrando quais existem para cada versão.
- **Login com a Microsoft** na janela oficial, com várias contas e troca rápida. Também dá para jogar offline com um nick.
- **Mods, modpacks, texturas e shaders do Modrinth**, com os mods de que cada um precisa. Aceita arquivos `.mrpack`.
- **Instalações separadas**: cada uma tem os próprios mundos, mods e opções, com backup dos mundos em ZIP.
- **Discord**: mostra a versão, o loader e há quanto tempo você está jogando.
- **Skins** com prévia, na conta Microsoft ou só no seu PC.
- **Minecraft em Rust**, pelo [Horizon](https://github.com/horizon-rust/horizon).

| Explorar | Nova instalação |
| --- | --- |
| ![Busca de mods no Modrinth](docs/explorar.png) | ![Escolha de versão e loader](docs/nova-instalacao.png) |

## Minecraft em Rust

O Horizon é um projeto independente que reescreveu o **Minecraft 26.3** em Rust, sem Java. O LuxLauncher encontra o Horizon no seu PC, ou baixa do GitHub oficial, e abre o jogo por ele.

- Só a versão 26.3 existe em Rust. As outras continuam rodando em Java.
- Mods de Java não funcionam nele.
- O Horizon tem o próprio login e pede uma conta que tenha o Minecraft: Java Edition.

## Discord

O Discord só mostra a atividade de aplicativos registrados:

1. Crie um aplicativo chamado `LuxLauncher` em [discord.com/developers/applications](https://discord.com/developers/applications).
2. Copie o **Application ID**. Ele é público; o token e o client secret não são necessários.
3. Cole em **Ajustes → Discord**, ou em `DiscordApplicationId`, no arquivo [`AppInfo.cs`](LuxLauncher/Core/AppInfo.cs), para valer para todo mundo que usar a sua versão.

## Vindo do KoshLauncher

O LuxLauncher é a continuação do KoshLauncher. Na primeira vez que abrir, ele oferece copiar seus mundos, mods e contas. A pasta antiga não é alterada.

## Compilar

Precisa do Windows 10 ou 11 e do [SDK do .NET 10](https://dotnet.microsoft.com/download/dotnet/10.0).

```powershell
dotnet run --project LuxLauncher
```

Para gerar um único `.exe`, que não pede o .NET instalado:

```powershell
dotnet publish LuxLauncher -c Release -p:PublishProfile=SingleFile -o publish
```

Os testes rodam sem tocar nos seus dados e salvam uma imagem de cada página:

```powershell
dotnet run --project tests/LuxLauncher.Tests
```

O código está dividido em `Core` (versões, contas, loaders, downloads), `Pages` (telas) e `UI` (pixel art). Para usar também o CurseForge, defina a variável de ambiente `CURSEFORGE_API_KEY` com a sua chave.

## Avisos

O LuxLauncher não é um produto oficial do Minecraft e não é aprovado nem associado à Mojang ou à Microsoft. As licenças das bibliotecas usadas estão em [`THIRD-PARTY`](THIRD-PARTY).
