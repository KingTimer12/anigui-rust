# AniGUI Rust

Cliente desktop do acervo **Anitsu Cloud**, em Rust. A organização de telas segue o AniGUI legado.

Projeto independente e não oficial, sem vínculo com o Anitsu ou o Discord.

![Acervo em grade](docs/acervo.png)

## O que tem

- **Acervo**: navegação por pastas, grade ou lista, favoritos e contador de pastas/arquivos.
- **Playlists**: junte episódios de animes diferentes numa mesma fila e assista intercalado, sem cansar de uma série só. Na tela de pastas, "Adicionar pasta" manda todos os vídeos da pasta atual; com arquivos selecionados, "Adicionar à playlist" manda só eles; a playlist toca em ordem ou aleatória, com botão de anterior/próximo no player. Dá para renomear pelo lápis e trocar a capa: um anime da própria playlist (capa do catálogo) ou um PNG/JPG do computador, copiado para `%LOCALAPPDATA%\AniGUI\covers`. O **X** que aparece na playlist ao passar o mouse exclui a lista (nada baixado é apagado).
- **Catálogo**: capas, ano, episódios e nota, com filtro A–Z e cards que abrem direto a pasta certa.
- **Busca local**: tolera acento e pontuação, então `re:zero` acha `Re-Zero kara Hajimeru Isekai Seikatsu`.
- **Downloads**: clique simples no episódio toca no player; **duplo clique** baixa o episódio. Duplo clique numa pasta baixa a pasta inteira (subpastas preservadas, pede confirmação), e o botão direito tem "Baixar a pasta", "Baixar somente pastas", "Abrir pasta" e, no episódio, "Baixar episódio" e "Reproduzir no player". A fila roda de cima para baixo, com pausa e retomada por arquivo, downloads simultâneos e continuação depois de fechar o app; o ✓ no cabeçalho limpa os concluídos.
- **Player**: embutido (libmpv) com áudio, legendas, velocidade e tela cheia; ou MPV/VLC externos. Ao terminar, passa sozinho para o próximo episódio da pasta ou da playlist.
- **Configurações**: pasta de destino, threads por arquivo, downloads simultâneos, tema escuro/claro, player e caminhos.

![Catálogo](docs/catalogo.png)

![Playlist](docs/playlist.png)

## Baixar

Na [release mais recente](https://github.com/SouBryan/anigui-rust/releases/latest):

| Sistema | Arquivo | O que é |
| --- | --- | --- |
| Windows 10/11 x64 | `AniGUI-rust-windows-x64-setup.exe` | instalador (menu iniciar, atalho, desinstalador) |
| Windows 10/11 x64 | `AniGUI-rust-windows-x64.msi` | instalador para quem distribui por GPO/Intune |
| Windows 10/11 x64 | `AniGUI-rust-windows-x64.zip` | portátil, extrair e rodar |
| Windows 11 ARM64 | `AniGUI-rust-windows-arm64-setup.exe` | instalador ARM64; também tem `.zip` e `.msi` com o mesmo sufixo |
| Linux | `AniGUI-rust-linux-x64.AppImage` | um arquivo só, roda em qualquer distro |
| Debian/Ubuntu/Mint | `AniGUI-rust-linux-x64.deb` | instalado em `/usr/bin`, usa o libmpv da distro |
| Fedora/openSUSE | `AniGUI-rust-linux-x64.rpm` | idem, pacote RPM |
| Linux | `AniGUI-rust-linux-x64.tar.gz` | portátil com libmpv junto |
| Linux arm64 | `AniGUI-rust-linux-arm64.AppImage` | os mesmos quatro pacotes acima, para `arm64` (Raspberry Pi 4/5, servidores ARM, etc.) |
| macOS Intel | `AniGUI-rust-macos-x64.dmg` | arrastar para Applications |
| macOS Apple Silicon | `AniGUI-rust-macos-arm64.dmg` | arrastar para Applications |

Windows, AppImage, tar.gz e macOS já vão com o libmpv embutido. Os pacotes `.deb`/`.rpm` dependem do libmpv da própria distro (é o jeito certo de atualizar junto com o sistema).

No macOS o app não é assinado: se o Gatekeeper reclamar, use **botão direito > Abrir**, ou rode `xattr -dr com.apple.quarantine /Applications/AniGUI.app`. O player embutido dos pacotes macOS exige **macOS 15 ou mais novo** (o libmpv vem dos bottles do Homebrew, compilados para essa versão); no macOS 11 a 14 o app abre normalmente, mas use **mpv** ou **VLC** externo nas configurações.

## Requisitos

- Windows 10/11 x64, macOS 11+ (Intel ou Apple Silicon; player embutido só no 15+) ou Linux x64/arm64 (X11 ou Wayland).
- [Rust](https://rustup.rs) estável. No Windows, toolchain MSVC com Build Tools do Visual Studio ("Desenvolvimento para desktop com C++"); no Linux, `libxkbcommon-dev libwayland-dev libx11-dev libxi-dev libxcursor-dev libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev`; no macOS, Xcode Command Line Tools.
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

O player precisa do libmpv: no Windows o `libmpv-2.dll` (build LGPL) na mesma pasta do executável, no Linux `libmpv.so.2`/`.1`, no macOS `libmpv.2.dylib` (em desenvolvimento basta `brew install mpv`). Os pacotes da [release](https://github.com/SouBryan/anigui-rust/releases/latest) já trazem a biblioteca (ou dependem do pacote da distro); quem compila do código baixa o dll no [mpv-winbuild](https://github.com/zhongfly/mpv-winbuild) e copia para `desktopApp\target\release\`. O caminho também pode ser forçado pela variável `ANIGUI_LIBMPV`.

Sem a biblioteca o app abre, mas só os players externos funcionam.

### Primeiro uso

Clique em **Entrar com Discord** e autorize a conta que você já usa no Anitsu. A sessão fica guardada cifrada, com a chave no cofre do sistema (Credential Manager no Windows, Keychain no macOS, Secret Service no Linux); para sair, use **Logout** no menu do perfil.

![Player](docs/player.png)

## Controles do player

| Tecla | Ação |
| --- | --- |
| Espaço | pausa e retoma |
| ← / → | volta ou avança 10 s |
| ↑ / ↓ | volume: toque muda 5%, segurando muda 10% a cada 0,25 s (mostra a % no balão) |
| F | tela cheia |
| M | mudo |
| Esc | sai da tela cheia |

Na barra: play/pause, próximo, volume (clique muda, o hover abre o controle vertical; o balão mostra a porcentagem), −10 s/+10 s, tempo, menu (áudio, legendas e velocidade) e tela cheia. O volume é salvo por tipo — vídeo e áudio guardam o próprio valor, ambos começando em 70% — então o ajuste de um episódio vale para os próximos. Em tela cheia a barra e o cursor somem depois de 3 s com o mouse parado. Quando o arquivo tem capítulos de abertura ou encerramento, aparece **Pular abertura**/**Pular encerramento** acima da barra — só enquanto o vídeo está dentro do capítulo.

Onde ficam seus dados: `%LOCALAPPDATA%\AniGUI` no Windows, `~/Library/Application Support/AniGUI` no macOS e `~/.local/share/AniGUI` no Linux (preferências, fila de downloads, playlists e cache do catálogo).

## Documentação para desenvolvimento

A documentação de arquitetura, módulos, fluxos, persistência, CI e convenções fica com o mantenedor, fora do repositório. Histórico de versões: [CHANGELOG.md](CHANGELOG.md).

## Licenças e créditos

Fontes, ícones e libmpv estão listados em [THIRD-PARTY.md](THIRD-PARTY.md). Os créditos do app ficam no menu do perfil, em **Sobre**.

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não redistribui conteúdo.

Mais capturas: [lista](docs/lista.png), [configurações](docs/configuracoes.png), [sobre](docs/sobre.png).
