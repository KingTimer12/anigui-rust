# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/); o projeto usa
versionamento semântico a partir da 0.3.0. O texto publicado de cada release fica em
[Releases](https://github.com/SouBryan/anigui-rust/releases).

## [0.6.5] — 2026-12-03

### Corrigido

- **Player embutido transparente/piscando em monitores de alta taxa de atualização e múltiplos
  monitores**: `QUAD_FS` passa a forçar `alpha = 1.0` ao blitar o FBO do `libmpv` para a tela,
  `App::clear_color` mantém o backbuffer opaco desde o `glClear` (em vez de `alpha 180/255`), e
  `RepaintSignal` só limpa e chama `mpv_render_context_render` quando há quadro novo do `mpv` (ou
  resize/comando), reutilizando a textura pronta nos repaints de cursor/foco sem martelar o
  `libmpv` a 360 Hz e restaurando o estado OpenGL após o render.

## [0.6.4] — 2026-12-03

### Alterado

- **URLs base em `desktopApp/client.config.json` e migração para `twicestans.moe`**: nuvem
  (`https://nuvem.twicestans.moe`), autenticação Supabase (`https://auth.twicestans.moe`) e
  `siteUrl` (`https://twicestans.moe`, reservado para uso futuro) passam a ser lidos em tempo de
  compilação pelo módulo `config`, substituindo as URLs fixas de `anitsu.moe` que não resolvem
  mais (#9 por @KingTimer12, com validação e limpeza das URLs no carregamento).
- **Pipeline de release (`release.yml`)**: o passo `Notas da release` agora passa
  `--repo "$GITHUB_REPOSITORY"` para o `gh release edit`, evitando erro de repositório ausente no
  job de publicação sem `checkout`.

## [0.6.3] — 2026-12-02

### Corrigido

- **Retomada paralela após trocar `threads` não corrompe mais o arquivo**: `download_parallel`
  grava `<destino>.part.meta` (`path`, `total`, `chunks`); ao retomar com outra contagem de
  threads, reaproveita `.part.0` se `path` e `total` baterem (truncando se encolheu), descarta
  `.part.1+` cujo intervalo mudou e remove sobras `.part.*`. Trocar para download sequencial (ou
  cair em `RangeIgnored`) também aproveita `.part.0` compatível e limpa os parciais paralelos.
- **Downloads simultâneos com o mesmo nome não se sobrescrevem mais**: `unique_dest_with` reserva
  o destino consultando disco, jobs ativos na fila (case-insensitive no Windows) e parciais
  órfãos (`.part`, `.part.0..7`, `.part.meta`, `.part.final`). Duplicatas exatas do mesmo
  `remote` já ativo na fila são ignoradas, e o mesmo controle de colisão cobre download de pasta
  (`queue_plan`) e recarga do `queue.json`.
- **Limpar concluídos (✓) não desloca mais progresso nem conclusão entre jobs**: cada `Job` recebeu
  um `id` monotônico usado por `pump_queue`, `start_job` e pelos botões individuais do painel.
- **Leitor `.cbz` não mistura capítulos homônimos de pastas diferentes**: o arquivo em `leitor/`
  agora leva um prefixo SHA-256 do caminho remoto (`reader_cache_file`), limitado para caber no
  `MAX_PATH` do Windows.
- **Respostas atrasadas do leitor `.cbz` não sobrescrevem outro capítulo**: `Reader` e
  `ReaderMsg` (`Opened`, `Page`, `Failed`) carregam o `id` da sessão do leitor; mensagens antigas
  são descartadas em `poll_reader`, e fechar ou trocar de capítulo cancela o download em curso.
- **Busca local e filtro A–Z reconhecem acentos latinos**: `catalog::normalize` e
  `catalog::initial_letter` dobram acentos/macrons latinos (`Pokémon` → `pokemon`, `Tōkyō` →
  `tokyo`) preservando kanas japoneses (`が` ≠ `か`).
- **Texto dos campos single-line alinhado ao centro vertical**: `TextEdit::singleline` na busca
  ("Buscar pastas…" e texto digitado), renomear playlist e caminhos em Configurações passam a usar
  `Align2::LEFT_CENTER` em vez do `LEFT_TOP` padrão do `egui 0.37`.

## [0.6.2] — 2026-11-30

### Adicionado

- **Volume pelas setas**: ↑/↓ mudam o volume do player — toque muda 5%, segurando 1 s passa a
  mudar 10% a cada 0,25 s. Um balão mostra a porcentagem por 1,6 s acima do ícone/painel.
- **Volume salvo por tipo**: `settings.volume_video` e `settings.volume_audio` (padrão 70) são
  aplicados ao abrir cada arquivo, então o ajuste de um episódio vale para os seguintes.
- **Linux arm64 no pipeline principal**: a matriz do job `linux` passou a ser `x64` + `arm64`
  (`ubuntu-22.04-arm`), então todo release sai com os 18 pacotes. O workflow manual
  `release-linux-arm64` (usado na 0.6.1) foi removido.

### Corrigido

- **O controle de volume não fecha mais no meio do caminho**: fica aberto com o mouse no ícone
  ou no próprio controle (antes só o ícone contava, e o slider sumia ao subir o mouse).
## [0.6.1] — 2026-11-30

### Adicionado

- **Pacotes de Linux arm64**: `.AppImage`, `.deb`, `.rpm` e `.tar.gz`, gerados no runner
  `ubuntu-22.04-arm` do GitHub Actions (build nativo, mesma glibc 2.35 da x64).

### Notas

- O código é o mesmo da 0.6.0: os 14 pacotes daquela release seguem **byte por byte iguais** e o
  número dentro do app continua 0.6.0. Esta release existe para acrescentar os quatro pacotes de
  `arm64`.
- O `BuildArch` do `.spec` do RPM virou `%{?anigui_arch}%{!?anigui_arch:x86_64}`, para o mesmo
  arquivo gerar `aarch64` quando o workflow passa `--define "anigui_arch aarch64"`.

## [0.6.0] — 2026-11-29

### Adicionado

- **Pular abertura e encerramento.** O player lê os capítulos do arquivo (`chapter-list` do mpv) e,
  quando um deles é a abertura ou o encerramento — aceitando os nomes que as fontes usam (`OP 1`,
  `Opening`, `Abertura`, `ED`, `Ending`, `Encerramento`, `Créditos`, kanas etc., de 15 s a 7 min) —,
  mostra a pílula **Pular abertura** / **Pular encerramento** acima da barra, à direita. Ela aparece
  só enquanto o vídeo está dentro do capítulo e some junto com a interface (volta se o mouse voltar,
  enquanto o capítulo durar). Pular o encerramento leva ao fim do arquivo, então a fila já avança.
  Depende de o arquivo ter capítulos.

### Corrigido

- **+10 s / −10 s imprecisos.** O mpv pulava para o keyframe mais próximo, então o salto variava de
  8 a 12 s conforme o GOP do arquivo. Agora usa busca exata: pausado em 1,250 s, o salto de 10 s
  para em 11,250 s. Arrastar a linha do tempo continua respondendo na hora (keyframe) e a posição
  exata é aplicada ao soltar; clicar busca direto no ponto exato.

### Alterado

- **Cores do player na paleta do app** (`DESIGN.md`): o trilho, o volume e o destaque dos menus usam
  o vermelho `#C41E3A` do resto da interface, não mais o laranja do player de referência; trilho de
  fundo `#27272A`, cache `#71717A` e menu `#121215` com borda.
- **Legendas sobem enquanto a barra está visível** e voltam ao normal quando ela some, para não
  ficarem atrás dos controles. Calibrado na tela (`sub-pos` em % da altura, 7 px de folga em janela
  e 11 px em tela cheia).
- **Player com o desenho do player da Crunchyroll.** A barra deixou de ser um painel embaixo do vídeo
  e virou overlay por cima dele, com degradê preto em 116 px: transporte em ícones (`play/pause`,
  próximo, volume, −10 s, +10 s) à esquerda, `fechar`, engrenagem e tela cheia à direita, tempos em
  14 px peso 700 nas pontas e trilho de 4 px (acento da paleta no tocado, cinza claro em cache, cinza
  escuro no resto) com balão de tempo no hover. As medidas são as do player de referência (1889×816)
  e estão num teste.
- **Menu da engrenagem** no formato do player de referência: cartão escuro de 320 px colado acima da
  barra, linhas de 50 px com valor à direita; Áudio, Legendas/CC e Velocidade abrem a lista de opções
  no mesmo cartão. **Episódio anterior** virou uma linha do menu (o player de referência não tem esse
  botão e o recurso não podia sumir). Volume passou a ser um controle vertical no hover do ícone.
- **Tela cheia esconde barra e cursor** depois de 3 s com o mouse parado e traz de volta no primeiro
  movimento — como nos streamings. A janela mantém a barra sempre visível e o card do player no
  mesmo tamanho de antes.

## [0.5.7] — 2026-11-28

### Corrigido

- **Voltar e Avançar funcionam com playlist, catálogo e busca.** O histórico guardava só o caminho da
  pasta, então dentro de uma playlist o **Avançar** consumia um passo do histórico e recarregava uma
  pasta por trás da tela (parecia que nada acontecia, e depois o **Voltar** caía em outro lugar). Com
  o catálogo como tela inicial, o **Voltar** de uma pasta ia para o Acervo em vez do catálogo. Agora
  o histórico guarda a tela (`Spot::{Folder, Playlist, Catalog, Search}`): voltar de uma playlist sai
  dela e avançar volta para dentro, o catálogo entra como tela inicial, e a busca volta com a mesma
  consulta. Tela que deixou de existir (playlist excluída) é pulada.

### Interno

- **Storage do GitHub Actions de volta ao zero.** O repositório é privado e artifact entra no
  **storage compartilhado** cobrado (o plano Free dá 500 MB): cada build de release deixava ~400 MB
  por 90 dias, e dez builds acumulados passaram de 3,6 GB — era isso que tinha zerado a cota. O
  pipeline deixou de usar `upload-artifact`: cada job anexa os próprios pacotes a um **rascunho** da
  release e o job `release` só publica, então o build não consome storage de artifacts. (Cache tem
  cota própria de 10 GB por repositório, então não era o vilão.)

## [0.5.6] — 2026-11-26

### Adicionado

- **Leitor de mangá `.cbz`**: clicar num capítulo `.cbz` do acervo abre o leitor embutido — página
  ajustada à janela, ← / → (ou clique na metade esquerda/direita) viram a página e Esc fecha. Só
  `.cbz`; PDF/EPUB não abrem por enquanto.
- **"Baixar a pasta" leva áudio e mangá**: a árvore enfileirada agora inclui `.mp3`/`.flac`/… e
  `.cbz` além dos vídeos, então baixar uma OST ou um mangá deixou de vir vazio. Legendas e imagens
  soltas continuam de fora.
- **"Baixar selecionados" funciona**: o botão do rodapé enfileira os itens marcados no checkbox (era
  desabilitado).
- **Playlists aceitam áudio**: "Adicionar episódios" e "Adicionar pasta" usam `is_media` (vídeo e
  áudio).
- **Login: "Copiar link" na tela de espera.** Se o navegador não abrir, o link de autorização fica
  visível para copiar e colar — o app segue esperando o callback, então o login conclui igual.

### Corrigido

- **O player não tocava mais nada remoto.** O `libmpv-2.dll` empacotado não traz CA store no Windows,
  então qualquer HTTPS falhava com `SSL peer certificate or SSH remote key was not OK` — não era a
  nuvem. O player embutido agora passa pelo proxy HTTP local que já existia para MPV/VLC externo: o
  mpv fala HTTP em `127.0.0.1` e quem valida o TLS é o reqwest.
- **Episódio terminava em `00:00` preto e a fila não andava.** Com `keep-open=no` o mpv descarrega o
  arquivo no fim e a propriedade `eof-reached` some junto (medido: `None` no instante do fim), então
  o app nunca via o fim. Agora o fim vem do evento `end-file` (motivo EOF) e a playlist anda sozinha,
  inclusive em áudio.
- **Login não abria o navegador e ficava em "Aguardando autorização".** O crate `webbrowser` executa
  a linha de comando da associação do protocolo `http` (não a do URL) e pode devolver sucesso sem
  abrir nada; `cmd /c start` corta o URL no `&`. Agora abre por `rundll32 url.dll,FileProtocolHandler`,
  que entrega o link inteiro.
- **"refresh recusado" prendia o app no erro.** Token recusado pelo servidor agora apaga a sessão
  salva (`vault`), descarta a sessão em memória e volta para o login com o motivo na tela, em vez de
  oferecer só "Tentar de novo" para sempre.
- **Aviso de erro falso no player** (`element 0x… not found`): era log de nível error do demuxer de
  MKV num arquivo que tocava normal, e qualquer linha assim virava toast. O aviso agora só sai quando
  o `end-file` diz que falhou, e mostra a causa (ex.: o motivo do TLS).
- **"libmpv não encontrado" quando o app era aberto de outra pasta.** A procura do libmpv olhava a
  pasta do exe e o **diretório atual**; um exe em `target/release` só achava o `libmpv-2.dll` quando
  o app era iniciado da raiz do repositório. Agora ele procura também até três pastas acima do exe,
  então `target/debug` e `target/release` acham o `desktopApp/libmpv-2.dll` de qualquer lugar. Para
  um exe copiado para fora do projeto, mantenha o `libmpv-2.dll` ao lado dele ou defina
  `ANIGUI_LIBMPV`.
- **O player agora diz por que não abriu.** Erros do mpv (TLS, HTTP, codec) viram aviso no rodapé e
  linha no `stderr` em vez de um player parado em `00:00` sem explicação.
- **`ytdl` desligado no player embutido**: a URL da nuvem é `/api/download?path=…` (sem extensão no
  caminho) e o mpv entregava o link ao yt-dlp, que falhava e enchia o log de erro.
- **A busca agora consulta o acervo.** O campo do cabeçalho usa a API do Anitsu e mostra o nome da
  pasta com o tipo (`anime`, `manga`, `dorama`, `ost`…). Antes quem respondia era a busca local do
  catálogo (nomes do Jikan), que errava a consulta: `attack on titan` não achava nada e `re:zero`
  listava "Radiant". Os que casam com a consulta vêm primeiro e o resto fica em "Outros resultados
  (por aproximação)"; se o servidor falhar ou voltar vazio, o catálogo local cobre a consulta.
- **O X de remover episódio não some mais ao clicar** (o id do botão colidia com o da playlist na
  barra lateral, e o hover era perdido junto).
- **Voltar dentro de uma playlist sai dela** em vez de andar pelas pastas atrás.
- **Clicar no overlay do player não atravessa mais para a interface** (o clique caía no acervo
  escondido atrás).
- **O campo de busca não perde mais o clique para o breadcrumb**: a área de clique do cabeçalho é
  recortada pelo clip, como manda a regra de recorte (§8 da documentação interna).
- **`.cbz` não cai mais no player**: antes o mpv abria o zip como se fosse vídeo.
- **Vazamento de mpv por episódio**: `Player` agora implementa `Drop` e libera o render context e o
  handle do mpv.
- **Fim do episódio com o player fechado não troca de episódio** por trás da interface.
- **Popover de busca**: mostra "Buscando…" enquanto a resposta não chega, em vez de "Nenhum
  resultado" e sem exibir a lista da consulta anterior.

### Interno

- Dependência `zip` (só `deflate`) e `image` com `webp`, para o leitor de mangá.
- `--cbz <caminho na nuvem>` abre o leitor direto; `ANIGUI_SHOT_STATE=search` +
  `ANIGUI_SHOT_QUERY` capturam a tela de busca.
- `auth::login` virou `login_begin` + `login_wait`, para a URL de autorização existir na UI enquanto
  o callback é aguardado (botão "Copiar link").
- Testes de 52 para 58: extensões de mídia/download, separação dos resultados da busca, leitura de
  cbz (ordem natural das páginas e filtro de não-imagem), token recusado pedindo login e sessão
  salva sem `refresh_token`.

### Documentação

- Documentação de desenvolvimento (arquitetura, módulos, fluxos, persistência, CI,
  testes, limitações e convenções).
- `CHANGELOG.md`: histórico de versões que antes só existia nas notas do GitHub.
- `THIRD-PARTY.md`: corrige o build do libmpv em uso (2026-11-22, x64 e ARM64, com SHA-256 de cada
  arquivo) e documenta o libmpv/dependências embutidos nos pacotes de macOS e Linux.
- Capturas do README seguem as da 0.5.5: a aparência não mudou nesta versão (só o cartão de login,
  que ganhou o botão "Copiar link", e ele não aparece nas capturas).

### Interno

- `ANIGUI_SHOT_STATE`/`ANIGUI_SHOT_AT`/`ANIGUI_SHOT_FRAMES`: forçam o estado inicial e o momento da
  captura no modo `--smoke`, para regerar as imagens do README de forma reproduzível.

## [0.5.5] — 2026-11-24

### Corrigido

- **macOS: o player embutido funciona.** As funções OpenGL passaram a ser resolvidas no
  `OpenGL.framework` (o render API do libmpv só precisa de `get_proc_address`, não de
  `CGLContextObj`). Antes o `resolve_gl` devolvia nulo e nada era desenhado.
- **O `.app` do macOS agora é autossuficiente.** O script de bundle fazia só duas passadas atrás das
  dependências e deixava 6 dylibs de fora (`libintl`, `libpng16`, `libglib`, `libgraphite2`,
  `libbrotlidec`, `libmpg123`), então o libmpv só carregava em Mac com Homebrew instalado. O bundle
  passou de 42 para 50 dylibs nas duas arquiteturas.

### Adicionado

- Validação no build do macOS: se faltar uma dylib ou sobrar caminho para fora do `.app`, o job
  falha em vez de sair verde. O script também imprime o `minos` exigido pelas dylibs.
- Aviso acionável quando o player embutido não carrega ("macOS 15+ tem player embutido: use MPV ou
  VLC externo").

### Alterado

- Documentado que o player embutido dos pacotes macOS exige **macOS 15+** (README e notas da
  release); do 11 ao 14 o app abre normalmente com player externo.
- Busca de dylibs `@rpath` também em `opt/<formula>/lib` do Homebrew, e validação cobre o executável
  além das dylibs.

Contribuição de [@KingTimer12](https://github.com/KingTimer12) (PR [#1](https://github.com/SouBryan/anigui-rust/pull/1)).

## [0.5.4] — 2026-11-23

### Adicionado

- Clique simples no episódio abre o player; **duplo clique** baixa.
- Duplo clique numa pasta baixa a pasta inteira (subpastas preservadas, ordem natural dos episódios),
  pedindo confirmação.
- Menu de botão direito no episódio ("Baixar episódio", "Reproduzir no player") e na pasta ("Baixar a
  pasta", "Baixar somente pastas", "Abrir pasta").
- A fila baixa de cima para baixo; o ✓ no cabeçalho limpa os concluídos; o player passa sozinho para o
  próximo episódio.
- Excluir playlist pelo **X** que aparece no hover (com confirmação).

### Corrigido

- Clique na barra A–Z do catálogo não era capturado pelos cards sobrepostos.
- Windows: o app não abre mais uma janela de terminal junto.

## [0.5.3] — 2026-11-22

### Adicionado

- Instaladores Windows (Inno Setup e MSI/WiX) e build oficial de Windows ARM64.

### Corrigido

- Correções do pipeline de release: WiX e runners do macOS, `libxkbcommon-x11` no smoke e no `.deb`.

## [0.5.2] — 2026-11-21

### Segurança

- Nome de arquivo do download passa por sanitização: sem `..`/caminho absoluto e sem caracteres
  proibidos no Windows.

## [0.5.1] — 2026-11-21

### Adicionado

- Playlists: renomear pelo lápis e escolher capa (anime da playlist ou PNG/JPG do computador).

### Corrigido

- Capas não esticam mais fora de proporção.

## [0.5.0] — 2026-11-21

### Adicionado

- Playlists: vários animes numa mesma fila, "Adicionar pasta" e "Adicionar episódios", tocar em ordem
  ou aleatória, anterior/próximo no player.
- README novo com tutorial de build e capturas; documentação interna passou a ficar fora do
  repositório.

## [0.4.0] — 2026-11-19

### Adicionado

- Ícone nativo do app, player com tela cheia e controles completos, cabeçalho limpo e rolagem.

## [0.3.0] — 2026-11-19

### Adicionado

- Tema claro/escuro, menu de perfil, catálogo local (capas, ano, episódios, nota), players externos
  (MPV/VLC) com proxy local, pausa real dos downloads.
- Documentação do player embutido.

### Corrigido

- Timeout de streaming para downloads e proxy durarem arquivos grandes.

## [0.2.0-alpha.1] — 2026-11-19

### Adicionado

- Player embutido com libmpv, tela de configurações e downloads paralelos por faixa.

## [0.1.0-alpha.1] — 2026-11-19

### Adicionado

- Primeira versão: login pelo Discord (OAuth PKCE), navegação do acervo e downloads com retomada.
