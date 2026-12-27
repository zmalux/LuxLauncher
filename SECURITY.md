# Segurança

O LuxLauncher é mantido por [@zmalux](https://github.com/zmalux).

## Como avisar sobre uma falha

Abra uma issue dizendo só que encontrou uma falha de segurança, sem os detalhes, para combinarmos um contato privado. Não publique em uma issue algo que possa expor contas de outras pessoas.

## O que o launcher faz para proteger você

- O login acontece na janela da própria Microsoft. O launcher nunca recebe sua senha.
- As sessões ficam em `%LOCALAPPDATA%\LuxLauncher\accounts.protected`, cifradas para o seu usuário do Windows (DPAPI).
- Os tokens são retirados dos registros do jogo antes de irem para o disco.
- Downloads só são aceitos por HTTPS, e os do Modrinth têm o hash conferido.
- Arquivos de modpacks e mundos não conseguem gravar fora da pasta da instalação.
