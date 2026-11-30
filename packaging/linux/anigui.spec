Name: anigui
Version: %{version}
Release: 1
Summary: Cliente desktop do acervo Anitsu Cloud
License: MIT
URL: https://github.com/SouBryan/anigui-rust
BuildArch: %{?anigui_arch}%{!?anigui_arch:x86_64}
AutoReqProv: no
%define debug_package %{nil}

%description
Cliente nativo em Rust para o acervo Anitsu Cloud: navegacao por pastas,
catalogo com capas, downloads com retomada, playlists e player embutido (libmpv).

%install
mkdir -p %{buildroot}
cp -a %{stage}/usr %{buildroot}/

%files
/usr/lib/anigui
/usr/bin/anigui
/usr/share/applications/anigui.desktop
/usr/share/icons/hicolor/256x256/apps/anigui.png
