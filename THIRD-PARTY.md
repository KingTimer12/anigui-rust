# Third-party notices

Este arquivo acompanha os pacotes: ele vai dentro do `.zip` portátil do Windows, do `.tar.gz` do
Linux e do repositório. Ele descreve o que é redistribuído e sob qual licença.

## libmpv — Windows (LGPL)

O player embutido do Windows usa **libmpv** de um build **LGPL**:

- Origem: https://github.com/zhongfly/mpv-winbuild
- Release usado: `2026-11-22-c2a42f414f`
- x64: `mpv-dev-lgpl-x86_64-20261122-git-c2a42f414f.7z`
  - SHA-256: `47540E48AF9918F044688CB178D9E89D348F4C11868AD67BCED3BC074ABFF8A9`
- ARM64: `mpv-dev-lgpl-aarch64-20261122-git-c2a42f414f.7z`
  - SHA-256: `F57735BB1FE2E2F770803FD1C09015638D787765C3863967A2212039F9ED8ECB`
- Licença do libmpv: LGPL-2.1-or-later (build `-Dgpl=false`)

As versões e hashes acima são os pinos do pipeline (`.github/workflows/release.yml`), que confere o
SHA-256 do arquivo baixado antes de empacotar. O `libmpv-2.dll` é distribuído junto do executável,
sem modificações.

## libmpv — macOS (Homebrew, GPL)

O `.app` do macOS leva o libmpv do **Homebrew** (formula `mpv`, 0.42.0) junto com toda a árvore de
dependências em `Contents/Frameworks` (ffmpeg, libass, libplacebo, harfbuzz, freetype, fontconfig,
glib, rubberband, zimg, entre outras — 50 dylibs no arm64 e 48 no x64):

- Origem: https://github.com/Homebrew/homebrew-core (formula `mpv`) e https://mpv.io
- Licença da formula: `GPL-2.0-or-later AND LGPL-2.1-or-later` (o build do Homebrew habilita GPL)
- Cada dependência mantém a própria licença (ffmpeg, libass, harfbuzz, freetype, glib etc.)
- Binários inalterados; fontes em https://github.com/mpv-player/mpv, https://ffmpeg.org e nos
  respectivos projetos

O player embutido desses pacotes exige **macOS 15 ou mais novo**, porque os bottles do Homebrew são
compilados com `minos 15.0`. No macOS 11–14 o app abre normalmente, mas use MPV ou VLC externo.

## libmpv — Linux

- **AppImage** e **`.tar.gz`** levam o `libmpv.so` e as dependências do pacote `libmpv1`/`libmpv2` da
  distro de build (Ubuntu 22.04), com as licenças do próprio pacote da distro.
- **`.deb`** e **`.rpm`** não embutem a biblioteca: declaram dependência do libmpv da distro
  (`libmpv2 | libmpv1`), que é atualizado junto com o sistema.

## Inter

Fonte Inter, pesos 400/500/600/700, sob SIL Open Font License 1.1. Licença em
`desktopApp/assets/fonts/OFL.txt`.

## Lucide

Ícones Lucide (ISC). Os paths usados estão em `desktopApp/src/icons.rs`.

## Marcas

Anitsu, Anitsu Cloud e o acervo pertencem aos seus autores. Este projeto não é oficial e não
redistribui conteúdo do acervo.
