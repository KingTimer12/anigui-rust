# AniGUI Rust

Cliente desktop do acervo **Anitsu Cloud**, em Rust. A organização de telas segue o AniGUI legado.

Projeto independente e não oficial, sem vínculo com o Anitsu ou o Discord.

![Acervo em grade](docs/acervo.png)

## O que tem

- **Acervo**: navegação por pastas, grade ou lista, favoritos e contador de pastas/arquivos.
- **Playlists**: junte episódios de animes diferentes numa mesma fila e assista intercalado, sem cansar de uma série só. Na tela de pastas, "Adicionar pasta" manda todos os vídeos da pasta atual; com arquivos selecionados, "Adicionar à playlist" manda só eles; a playlist toca em ordem ou aleatória, com botão de anterior/próximo no player. Dá para renomear pelo lápis e trocar a capa: um anime da própria playlist (capa do catálogo) ou um PNG/JPG do computador, copiado para `%LOCALAPPDATA%\AniGUI\covers`.
- **Catálogo**: capas, ano, episódios e nota, com filtro A–Z e cards que abrem direto a pasta certa.
- **Busca local**: tolera acento e pontuação, então `re:zero` acha `Re-Zero kara Hajimeru Isekai Seikatsu`.
- **Downloads**: pausa e retomada por arquivo, downloads simultâneos e fila que continua depois de fechar o app.
- **Player**: embutido (libmpv) com áudio, legendas, velocidade e tela cheia; ou MPV/VLC externos.
- **Configurações**: pasta de destino, threads por arquivo, downloads simultâneos, tema escuro/claro, player e caminhos.

![Catálogo](docs/catalogo.png)

![Playlist](docs/playlist.png)

## Requisitos

- Windows 10 ou 11, 64 bits.
- [Rust](https://rustup.rs) estável, toolchain MSVC.
- Build Tools do Visual Studio com "Desenvolvimento para desktop com C++".
- Uma conta no Anitsu.

## Como compilar

```powershell
git clone https://github.com/SouBryan/anigui-rust
cd anigui-rust
cargo build --release --manifest-path desktopApp/Cargo.toml
```

O executável sai em `desktopApp\target\release\anigui-desktop.exe`. Para rodar direto pelo Cargo:

```powershell
cargo run --manifest-path desktopApp/Cargo.toml
```

### Player embutido

O player precisa do `libmpv-2.dll` (build LGPL) na mesma pasta do executável. O zip da [release](https://github.com/SouBryan/anigui-rust/releases/latest) já traz os dois juntos; quem compila do código baixa o dll no [mpv-winbuild](https://github.com/zhongfly/mpv-winbuild) e copia para `desktopApp\target\release\`.

Sem o dll o app abre, mas só os players externos funcionam.

### Primeiro uso

Clique em **Entrar com Discord** e autorize a conta que você já usa no Anitsu. A sessão fica guardada no Credential Manager do Windows, cifrada; para sair, use **Logout** no menu do perfil.

![Player](docs/player.png)

## Controles do player

| Tecla | Ação |
| --- | --- |
| Espaço | pausa e retoma |
| ← / → | volta ou avança 10 s |
| F | tela cheia |
| M | mudo |
| Esc | sai da tela cheia |

Onde ficam seus dados: `%LOCALAPPDATA%\AniGUI` (preferências, fila de downloads, playlists e cache do catálogo).

## Licenças e créditos

Fontes, ícones e libmpv estão listados em [THIRD-PARTY.md](THIRD-PARTY.md). Os créditos do app ficam no menu do perfil, em **Sobre**.

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não redistribui conteúdo.

Mais capturas: [lista](docs/lista.png), [configurações](docs/configuracoes.png), [sobre](docs/sobre.png).
