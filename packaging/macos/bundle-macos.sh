#!/bin/bash
# Monta AniGUI.app e embute o libmpv com as dependências dele (Homebrew) no bundle.
# Uso: bundle-macos.sh <binario> <versao> <saida.app>
set -euo pipefail

BIN="$1"
VERSION="$2"
APP="$3"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BREW="$(brew --prefix)"
FRAMEWORKS="$APP/Contents/Frameworks"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$FRAMEWORKS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/anigui-desktop"
chmod +x "$APP/Contents/MacOS/anigui-desktop"
sed "s/__VERSION__/$VERSION/g" "$HERE/Info.plist" > "$APP/Contents/Info.plist"

# Ícone .icns a partir do PNG do projeto.
ICONSET="$(mktemp -d)/anigui.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z $size $size "$ROOT/desktopApp/assets/anigui.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$ROOT/desktopApp/assets/anigui.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/anigui.icns"

MPV_LIB=""
for cand in "$BREW/lib/libmpv.2.dylib" "$BREW/lib/libmpv.dylib"; do
  [ -f "$cand" ] && MPV_LIB="$cand" && break
done
if [ -z "$MPV_LIB" ]; then
  echo "libmpv nao encontrado no Homebrew (brew install mpv?)" >&2
  exit 1
fi
cp "$MPV_LIB" "$FRAMEWORKS/libmpv.2.dylib"

# Resolve @rpath pelo diretório lib do Homebrew; ignora o que é do sistema.
resolve_dep() {
  case "$1" in
    /usr/lib/*|/System/*) return 1 ;;
    @rpath/*|@loader_path/*)
      base="$(basename "$1")"
      # Bottles antigos deixam o arquivo em opt/<formula>/lib, não em lib/.
      for cand in "$BREW/lib/$base" "$BREW/opt/"*/lib/"$base"; do
        [ -f "$cand" ] && echo "$cand" && return 0
      done
      return 1 ;;
    /*) [ -f "$1" ] && echo "$1" && return 0; return 1 ;;
    *) return 1 ;;
  esac
}

# Repete até nenhuma dependência nova aparecer: a árvore do ffmpeg/libass passa
# de três níveis (freetype -> libpng, harfbuzz -> glib -> libintl...).
while :; do
  before="$(ls "$FRAMEWORKS" | wc -l)"
  for file in "$FRAMEWORKS"/*.dylib; do
    otool -L "$file" | tail -n +2 | awk '{print $1}' | while read -r dep; do
      base="$(basename "$dep")"
      [ -f "$FRAMEWORKS/$base" ] && continue
      if resolved="$(resolve_dep "$dep")"; then
        cp "$resolved" "$FRAMEWORKS/$base"
        chmod u+w "$FRAMEWORKS/$base"
      else
        case "$dep" in /usr/lib/*|/System/*) continue ;; esac
        echo "aviso: dependencia nao resolvida: $dep (de $(basename "$file"))" >&2
      fi
    done
  done
  [ "$(ls "$FRAMEWORKS" | wc -l)" = "$before" ] && break
done

# Reescreve tudo para @loader_path, já que libmpv e deps ficam na mesma pasta.
for file in "$FRAMEWORKS"/*.dylib; do
  chmod u+w "$file"
  install_name_tool -id "@loader_path/$(basename "$file")" "$file" 2>/dev/null || true
  otool -L "$file" | tail -n +2 | awk '{print $1}' | while read -r dep; do
    case "$dep" in
      /usr/lib/*|/System/*) continue ;;
    esac
    install_name_tool -change "$dep" "@loader_path/$(basename "$dep")" "$file" 2>/dev/null || true
  done
done

# Confere que o bundle é autossuficiente: toda dependência fora do sistema tem
# de apontar para um arquivo que está em Frameworks. Sem isso o CI passa verde
# e o libmpv só falha no Mac de quem não tem Homebrew.
broken=0
for file in "$FRAMEWORKS"/*.dylib "$APP/Contents/MacOS/anigui-desktop"; do
  while read -r dep; do
    case "$dep" in
      /usr/lib/*|/System/*) ;;
      @loader_path/*)
        if [ ! -f "$FRAMEWORKS/${dep#@loader_path/}" ]; then
          echo "erro: $(basename "$file") depende de $dep, ausente no bundle" >&2
          broken=1
        fi ;;
      *)
        echo "erro: $(basename "$file") ainda aponta para fora do bundle: $dep" >&2
        broken=1 ;;
    esac
  done < <(otool -L "$file" | tail -n +2 | awk '{print $1}')
done
if [ "$broken" -ne 0 ]; then
  echo "bundle incompleto: o libmpv nao carregaria sem o Homebrew" >&2
  exit 1
fi

# Versão mínima do macOS exigida pelas dylibs (vem dos bottles do Homebrew).
MINOS="$(for file in "$FRAMEWORKS"/*.dylib; do
  otool -l "$file" | awk '/LC_BUILD_VERSION/{f=1} f&&/minos/{print $2; f=0}'
done | sort -t. -k1,1n -k2,2n | tail -1)"
echo "libmpv e dependencias exigem macOS ${MINOS:-?}+"

# Assinatura ad-hoc: sem ela o macOS mata o binário no Apple Silicon.
codesign --force --deep --sign - "$APP"
echo "ok: $APP"
