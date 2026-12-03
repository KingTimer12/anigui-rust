//! Player embutido via libmpv (render API OpenGL) e um PaintCallback do egui.
//! O render context só pode ser criado com GL corrente; por isso é inicializado
//! no primeiro frame do callback.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui;
use eframe::glow;
use eframe::glow::HasContext;

type Handle = *mut c_void;
type RenderCtx = *mut c_void;

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct OpenglInit {
    get_proc_address: Option<extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct OpenglFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;
const PARAM_BLOCK_FOR_TARGET: c_int = 12;
const FORMAT_DOUBLE: c_int = 5;

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    init: unsafe extern "C" fn(Handle) -> c_int,
    set_option: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int,
    get_property: unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    render_create: unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int,
    render: unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int,
    render_set_update: unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void),
    render_free: unsafe extern "C" fn(RenderCtx),
    terminate_destroy: unsafe extern "C" fn(Handle),
    request_log_messages: unsafe extern "C" fn(Handle, *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent,
}

/// `mpv_event` de `client.h`. Só o começo é lido; o resto depende do tipo do evento.
#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    _error: c_int,
    _reply_userdata: u64,
    data: *mut c_void,
}

/// `mpv_event_log_message`.
#[repr(C)]
struct LogMessage {
    _prefix: *const c_char,
    _level: *const c_char,
    text: *const c_char,
    log_level: c_int,
}

const EVENT_LOG_MESSAGE: c_int = 2;
const EVENT_END_FILE: c_int = 7;
const LOG_LEVEL_ERROR: c_int = 20;
/// `mpv_end_file_reason`.
const END_FILE_EOF: c_int = 0;
const END_FILE_ERROR: c_int = 4;

/// Início de `mpv_event_end_file`: só estes dois campos são lidos.
#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn api() -> Result<&'static Api, String> {
    API.get_or_init(|| unsafe { load() }).as_ref().map_err(Clone::clone)
}

#[cfg(target_os = "windows")]
const LIB_NAMES: &[&str] = &["libmpv-2.dll"];
#[cfg(target_os = "macos")]
const LIB_NAMES: &[&str] = &["libmpv.2.dylib", "libmpv.dylib"];
#[cfg(all(unix, not(target_os = "macos")))]
const LIB_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

unsafe fn load() -> Result<Api, String> {
    let mut tried: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(custom) = std::env::var("ANIGUI_LIBMPV") {
        tried.push(std::path::PathBuf::from(custom));
    }
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    // Também até três pastas acima do exe: a build de debug roda em target/debug, com o libmpv
    // na raiz do desktopApp.
    let mut dirs: Vec<std::path::PathBuf> = exe_dir.iter().cloned().collect();
    if let Some(start) = &exe_dir {
        let mut up = start.as_path();
        for _ in 0..3 {
            let Some(parent) = up.parent() else { break };
            dirs.push(parent.to_path_buf());
            up = parent;
        }
    }
    for name in LIB_NAMES {
        for dir in &dirs {
            tried.push(dir.join(name));
        }
        #[cfg(target_os = "macos")]
        if let Some(dir) = &exe_dir {
            tried.push(dir.join("../Frameworks").join(name));
        }
        tried.push(std::path::Path::new("desktopApp/vendor").join(name));
        // dlopen com nome solto não procura no prefixo do Homebrew.
        #[cfg(target_os = "macos")]
        for prefix in ["/opt/homebrew/lib", "/usr/local/lib"] {
            tried.push(std::path::Path::new(prefix).join(name));
        }
    }
    let mut last = String::new();
    for cand in &tried {
        if !cand.exists() {
            continue;
        }
        match unsafe { libloading::Library::new(cand) } {
            Ok(lib) => return build_api(lib),
            Err(e) => last = format!("{}: {e}", cand.display()),
        }
    }
    // Último recurso: deixa o loader do sistema procurar (pacote do distro/brew).
    for name in LIB_NAMES {
        if let Ok(lib) = unsafe { libloading::Library::new(name) } {
            return build_api(lib);
        }
    }
    // O toast corta em 96 colunas: o aviso acionável vem antes do detalhe do dyld.
    #[cfg(target_os = "macos")]
    const MSG: &str = "libmpv não carregou (macOS 15+ tem player embutido): use MPV ou VLC externo.";
    #[cfg(not(target_os = "macos"))]
    const MSG: &str = "libmpv não encontrado: instale o pacote mpv/libmpv ou defina ANIGUI_LIBMPV.";
    // O detalhe (todos os caminhos tentados) vai para o stderr, que no debug vira anigui-debug.log.
    eprintln!("libmpv: nenhum candidato carregou; tentados: {tried:?}");
    if last.is_empty() {
        Err(MSG.to_owned())
    } else {
        eprintln!("libmpv: último erro: {last}");
        Err(format!("libmpv não carregou: {last}"))
    }
}

fn build_api(lib: libloading::Library) -> Result<Api, String> {
    let lib: &'static libloading::Library = Box::leak(Box::new(lib));
    let get = |name: &str| -> Result<*const c_void, String> {
        unsafe {
            lib.get::<*const c_void>(name.as_bytes())
                .map(|s| *s)
                .map_err(|e| format!("símbolo {name}: {e}"))
        }
    };
    macro_rules! f {
        ($name:literal, $ty:ty) => {{
            let ptr = get($name)?;
            unsafe { std::mem::transmute::<*const c_void, $ty>(ptr) }
        }};
    }
    Ok(Api {
        create: f!("mpv_create", unsafe extern "C" fn() -> Handle),
        init: f!("mpv_initialize", unsafe extern "C" fn(Handle) -> c_int),
        set_option: f!("mpv_set_option_string", unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int),
        command: f!("mpv_command", unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int),
        get_property: f!("mpv_get_property", unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int),
        get_property_string: f!("mpv_get_property_string", unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char),
        free: f!("mpv_free", unsafe extern "C" fn(*mut c_void)),
        render_create: f!("mpv_render_context_create", unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int),
        render: f!("mpv_render_context_render", unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int),
        render_set_update: f!("mpv_render_context_set_update_callback", unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void)),
        render_free: f!("mpv_render_context_free", unsafe extern "C" fn(RenderCtx)),
        terminate_destroy: f!("mpv_terminate_destroy", unsafe extern "C" fn(Handle)),
        request_log_messages: f!("mpv_request_log_messages", unsafe extern "C" fn(Handle, *const c_char) -> c_int),
        wait_event: f!("mpv_wait_event", unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent),
    })
}

struct RepaintSignal {
    ctx: egui::Context,
    dirty: AtomicBool,
}

pub struct Player {
    api: &'static Api,
    handle: Handle,
    render_ctx: RenderCtx,
    url: String,
    started: bool,
    repaint: Box<RepaintSignal>,
    target: Option<Target>,
    quad: Option<Quad>,
    pub error: Option<String>,
    /// Última mensagem de erro do mpv ainda não mostrada ao usuário (o motivo de um 00:00).
    pending_mpv_error: Option<String>,
    /// O mpv já terminou o arquivo atual (evento `end-file` com motivo EOF).
    ended: bool,
    /// Primeira linha de erro desde o último início, que é a causa de um `end-file` com falha.
    first_error: Option<String>,
    /// Código do `end-file` que falhou, virando aviso no fim do dreno de eventos.
    failed_code: Option<c_int>,
}

struct Target {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    w: i32,
    h: i32,
}

struct Quad {
    program: glow::Program,
    vao: glow::VertexArray,
    _vbo: glow::Buffer,
    tex_uniform: Option<glow::UniformLocation>,
}

unsafe impl Send for Player {}

impl Player {
    pub fn new(ctx: egui::Context, url: String, cookie: Option<String>) -> Result<Self, String> {
        let api = api()?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create falhou".to_owned());
        }
        let mut options: Vec<(&str, String)> = vec![
            ("vo", "libmpv".to_owned()),
            ("hwdec", "auto-safe".to_owned()),
            ("cache", "yes".to_owned()),
            ("keep-open", "no".to_owned()),
            ("audio-display", "no".to_owned()),
            // A URL da nuvem é `/api/download?path=arquivo.mkv`: sem extensão no caminho o mpv
            // manda para o yt-dlp, que não tem nada a ver com isso e só atrapalha.
            ("ytdl", "no".to_owned()),
        ];
        if let Some(cookie) = cookie.as_deref() {
            options.push(("http-header-fields", format!("Cookie: {cookie}")));
        }
        for (key, value) in &options {
            let k = CString::new(*key).unwrap();
            let v = CString::new(value.as_str()).unwrap();
            unsafe { (api.set_option)(handle, k.as_ptr(), v.as_ptr()) };
        }
        if unsafe { (api.init)(handle) } != 0 {
            return Err("mpv_initialize falhou".to_owned());
        }
        // Avisos/erros do mpv (ex.: "Failed to open ...: SSL certificate problem") viram toast no
        // app em vez de um player parado em 00:00 sem explicação.
        unsafe { (api.request_log_messages)(handle, c"error".as_ptr()) };
        Ok(Self {
            api,
            handle,
            render_ctx: std::ptr::null_mut(),
            url,
            started: false,
            repaint: Box::new(RepaintSignal { ctx, dirty: AtomicBool::new(true) }),
            target: None,
            quad: None,
            error: None,
            pending_mpv_error: None,
            ended: false,
            first_error: None,
            failed_code: None,
        })
    }

    /// Drena os eventos do mpv e guarda o último erro. Chamar a cada frame.
    pub fn poll_logs(&mut self) {
        loop {
            let ev = unsafe { (self.api.wait_event)(self.handle, 0.0) };
            if ev.is_null() {
                break;
            }
            let (id, data) = unsafe { ((*ev).event_id, (*ev).data) };
            if id == 0 {
                break;
            }
            if id == EVENT_LOG_MESSAGE && !data.is_null() {
                let msg = unsafe { &*(data as *const LogMessage) };
                if msg.text.is_null() {
                    continue;
                }
                let text = unsafe { std::ffi::CStr::from_ptr(msg.text) }.to_string_lossy().into_owned();
                // Em debug o console do run-debug.cmd mostra o erro inteiro (o toast corta).
                let prefix = if msg._prefix.is_null() {
                    String::new()
                } else {
                    unsafe { std::ffi::CStr::from_ptr(msg._prefix) }.to_string_lossy().into_owned()
                };
                eprintln!("mpv[{prefix}] {text}");
                // Guarda a primeira linha do erro (ex.: o motivo do TLS) sem virar aviso ainda:
                // aviso de demuxer em arquivo que toca normal não é falha de nada.
                if msg.log_level <= LOG_LEVEL_ERROR && self.first_error.is_none() {
                    self.first_error = Some(text);
                }
            } else if id == EVENT_END_FILE && !data.is_null() {
                // Sem `keep-open` o mpv descarrega o arquivo no fim: `eof-reached` some junto, então
                // o fim do episódio (e o avanço da fila) tem que sair deste evento.
                let end = unsafe { &*(data as *const EndFile) };
                if end.reason == END_FILE_EOF {
                    self.ended = true;
                } else if end.reason == END_FILE_ERROR {
                    self.failed_code = Some(end.error);
                }
            }
        }
        // O `end-file` de falha chega antes das linhas de log; o aviso sai só quando ambos passaram.
        if let Some(code) = self.failed_code.take() {
            let text = self
                .first_error
                .take()
                .unwrap_or_else(|| format!("o player parou com erro {code}"));
            let text = match text.strip_prefix("error: ") {
                Some(rest) => rest.to_owned(),
                None => text,
            };
            eprintln!("aviso: {text}");
            self.pending_mpv_error = Some(text);
        }
    }

    /// Devolve o erro do mpv uma vez só, para a UI mostrar como aviso.
    pub fn take_mpv_error(&mut self) -> Option<String> {
        self.pending_mpv_error.take()
    }

    pub fn render(&mut self, gl: &glow::Context, info: egui::PaintCallbackInfo) {
        if self.render_ctx.is_null() {
            let mut init = OpenglInit {
                get_proc_address: Some(proc_address),
                get_proc_address_ctx: gl as *const glow::Context as *mut c_void,
            };
            let mut params = [
                RenderParam { kind: PARAM_API_TYPE, data: b"opengl\0".as_ptr() as *mut c_void },
                RenderParam {
                    kind: PARAM_OPENGL_INIT,
                    data: (&mut init as *mut OpenglInit) as *mut c_void,
                },
                RenderParam { kind: 0, data: std::ptr::null_mut() },
            ];
            let mut rc: RenderCtx = std::ptr::null_mut();
            let code = unsafe { (self.api.render_create)(&mut rc, self.handle, params.as_mut_ptr()) };
            if code != 0 || rc.is_null() {
                self.error = Some(format!("render_context_create falhou ({code})"));
                return;
            }
            self.render_ctx = rc;
            unsafe {
                (self.api.render_set_update)(
                    rc,
                    Some(update_repaint),
                    (&*self.repaint as *const RepaintSignal) as *mut c_void,
                );
            }
        }

        if !self.started {
            self.started = true;
            self.command(&["loadfile", &self.url, "replace"]);
            self.mark_dirty();
        }

        let px = info.viewport_in_pixels();
        let (w, h) = (px.width_px.max(1), px.height_px.max(1));

        let mut target_recreated = false;
        if self.target.as_ref().map(|t| (t.w, t.h)) != Some((w, h)) {
            if let Some(old) = self.target.take() {
                unsafe {
                    gl.delete_framebuffer(old.fbo);
                    gl.delete_texture(old.tex);
                }
            }
            match unsafe { make_target(gl, w, h) } {
                Some(t) => {
                    self.target = Some(t);
                    target_recreated = true;
                }
                None => {
                    self.error = Some("falha ao criar FBO do player".to_owned());
                    return;
                }
            }
        }

        if self.quad.is_none() {
            match unsafe { make_quad(gl) } {
                Some(q) => self.quad = Some(q),
                None => {
                    self.error = Some("falha ao criar shader do player".to_owned());
                    return;
                }
            }
        }

        let target = self.target.as_ref().unwrap();
        let quad = self.quad.as_ref().unwrap();
        let should_render = take_frame_dirty(&self.repaint.dirty, target_recreated);

        unsafe {
            if should_render {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
                gl.viewport(0, 0, w, h);
                gl.disable(glow::SCISSOR_TEST);
                gl.disable(glow::BLEND);
                gl.color_mask(true, true, true, true);
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);

                let mut fbo = OpenglFbo {
                    fbo: target.fbo.0.get() as c_int,
                    w,
                    h,
                    internal_format: glow::RGBA8 as c_int,
                };
                let flip: c_int = 0;
                let block: c_int = 0;
                let mut params = [
                    RenderParam { kind: PARAM_OPENGL_FBO, data: (&mut fbo as *mut OpenglFbo) as *mut c_void },
                    RenderParam { kind: PARAM_FLIP_Y, data: (&flip as *const c_int) as *mut c_void },
                    RenderParam { kind: PARAM_BLOCK_FOR_TARGET, data: (&block as *const c_int) as *mut c_void },
                    RenderParam { kind: 0, data: std::ptr::null_mut() },
                ];
                (self.api.render)(self.render_ctx, params.as_mut_ptr());
            }

            let clip = info.clip_rect_in_pixels();
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(px.left_px, px.from_bottom_px, px.width_px, px.height_px);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::CULL_FACE);
            gl.color_mask(true, true, true, true);
            gl.disable(glow::BLEND);

            gl.use_program(Some(quad.program));
            gl.bind_vertex_array(Some(quad.vao));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(target.tex));
            if let Some(loc) = quad.tex_uniform {
                gl.uniform_1_i32(Some(&loc), 0);
            }
            gl.draw_arrays(glow::TRIANGLE_FAN, 0, 4);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.enable(glow::BLEND);
        }
    }

    fn mark_dirty(&self) {
        self.repaint.dirty.store(true, Ordering::Release);
    }

    fn command(&self, args: &[&str]) {
        let mut owned: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap()).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter_mut().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.handle, ptrs.as_mut_ptr()) };
    }

    fn get_double(&self, name: &str) -> Option<f64> {
        let key = CString::new(name).ok()?;
        let mut value = 0f64;
        let code = unsafe {
            (self.api.get_property)(
                self.handle,
                key.as_ptr(),
                FORMAT_DOUBLE,
                (&mut value as *mut f64) as *mut c_void,
            )
        };
        (code == 0).then_some(value)
    }

    fn get_flag(&self, name: &str) -> Option<bool> {
        let key = CString::new(name).ok()?;
        let mut value: c_int = 0;
        let code = unsafe {
            (self.api.get_property)(
                self.handle,
                key.as_ptr(),
                3,
                (&mut value as *mut c_int) as *mut c_void,
            )
        };
        (code == 0).then_some(value != 0)
    }

    pub fn time_pos(&self) -> f64 {
        self.get_double("time-pos").unwrap_or(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.get_double("duration").unwrap_or(0.0)
    }

    /// Segundos já em cache à frente da posição atual (o trecho claro da barra de progresso).
    pub fn cache_ahead(&self) -> f64 {
        self.get_double("demuxer-cache-time").unwrap_or(0.0).max(0.0)
    }

    pub fn volume(&self) -> f64 {
        self.get_double("volume").unwrap_or(100.0)
    }

    pub fn set_volume(&self, value: f64) {
        let value = value.clamp(0.0, 150.0);
        self.command(&["set", "volume", &format!("{value:.0}")]);
    }

    pub fn muted(&self) -> bool {
        self.get_flag("mute").unwrap_or(false)
    }


    pub fn toggle_mute(&self) {
        self.command(&["set", "mute", if self.muted() { "no" } else { "yes" }]);
    }

    pub fn paused(&self) -> bool {
        self.get_flag("pause").unwrap_or(false)
    }

    /// Verdadeiro quando o mpv chegou ao fim do arquivo atual.
    pub fn eof(&self) -> bool {
        // `ended` sobrevive ao descarregamento do arquivo; a propriedade é só reforço.
        self.ended || self.get_flag("eof-reached").unwrap_or(false)
    }

    pub fn set_pause(&self, paused: bool) {
        self.command(&["set", "pause", if paused { "yes" } else { "no" }]);
        self.mark_dirty();
    }

    pub fn toggle_pause(&self) {
        self.set_pause(!self.paused());
    }

    /// Pula `seconds` (positivo ou negativo) chegando no ponto **exato**: sem a flag `exact` o
    /// mpv para no keyframe mais próximo e o salto varia com o GOP do arquivo (dava 8–12 s).
    pub fn skip(&self, seconds: f64) {
        self.command(&["seek", &format!("{seconds:.0}"), "relative+exact"]);
        self.mark_dirty();
    }

    pub fn set_speed(&self, speed: f64) {
        self.command(&["set", "speed", &format!("{speed}")]);
    }

    pub fn speed(&self) -> f64 {
        self.get_double("speed").unwrap_or(1.0)
    }

    pub fn seek(&self, seconds: f64) {
        let v = format!("{seconds:.3}");
        self.command(&["seek", &v, "absolute"]);
        self.mark_dirty();
    }

    /// Busca precisa (decodifica até o ponto); usada ao soltar a linha do tempo.
    pub fn seek_exact(&self, seconds: f64) {
        let v = format!("{seconds:.3}");
        self.command(&["seek", &v, "absolute+exact"]);
        self.mark_dirty();
    }

    /// Posição vertical das legendas em % da altura do vídeo (100 = base, o padrão do mpv).
    /// Serve para subir a legenda enquanto a barra do player cobre a base do vídeo.
    pub fn set_sub_pos(&self, percent: f64) {
        self.command(&["set", "sub-pos", &format!("{percent:.1}")]);
        self.mark_dirty();
    }

    /// Capítulos do arquivo (título e início). Vazio quando o container não traz capítulos —
    /// abertura e encerramento vêm daqui.
    pub fn chapters(&self) -> Vec<Chapter> {
        let Some(raw) = self.get_json("chapter-list") else { return Vec::new() };
        let Some(list) = raw.as_array() else { return Vec::new() };
        list.iter()
            .filter_map(|c| {
                Some(Chapter {
                    title: c["title"].as_str().unwrap_or("").to_owned(),
                    start: c["time"].as_f64()?,
                })
            })
            .collect()
    }

    /// Faixas de áudio e legenda disponíveis, na ordem que o mpv reporta.
    pub fn tracks(&self) -> Vec<Track> {
        let Some(raw) = self.get_json("track-list") else { return Vec::new() };
        let Some(list) = raw.as_array() else { return Vec::new() };
        list.iter()
            .filter_map(|t| {
                let kind = t["type"].as_str()?;
                if kind != "audio" && kind != "sub" {
                    return None;
                }
                Some(Track {
                    id: t["id"].as_i64()?,
                    kind: kind.to_owned(),
                    lang: t["lang"].as_str().unwrap_or("").to_owned(),
                    title: t["title"].as_str().unwrap_or("").to_owned(),
                    selected: t["selected"].as_bool().unwrap_or(false),
                })
            })
            .collect()
    }

    pub fn set_track(&self, kind: &str, id: i64) {
        let prop = if kind == "audio" { "aid" } else { "sid" };
        let value = id.to_string();
        self.command(&["set", prop, &value]);
        self.mark_dirty();
    }

    pub fn disable_track(&self, kind: &str) {
        let prop = if kind == "audio" { "aid" } else { "sid" };
        self.command(&["set", prop, "no"]);
        self.mark_dirty();
    }

    fn get_json(&self, name: &str) -> Option<serde_json::Value> {
        let key = CString::new(name).ok()?;
        let ptr = unsafe { (self.api.get_property_string)(self.handle, key.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
        unsafe { (self.api.free)(ptr as *mut c_void) };
        serde_json::from_str(&text).ok()
    }

    pub fn stop(&self) {
        self.command(&["stop"]);
        self.mark_dirty();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Sem isto cada troca de episódio deixava um mpv vivo (threads + render context).
        unsafe {
            if !self.render_ctx.is_null() {
                (self.api.render_free)(self.render_ctx);
                self.render_ctx = std::ptr::null_mut();
            }
            if !self.handle.is_null() {
                (self.api.terminate_destroy)(self.handle);
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
}

#[derive(Clone, PartialEq)]
pub struct Track {
    pub id: i64,
    /// `audio` ou `sub`.
    pub kind: String,
    pub lang: String,
    pub title: String,
    pub selected: bool,
}

impl Track {
    pub fn label(&self) -> String {
        let mut label = if !self.title.is_empty() {
            self.title.clone()
        } else if !self.lang.is_empty() {
            self.lang.to_uppercase()
        } else if self.kind == "audio" {
            "Áudio".to_owned()
        } else {
            "Legenda".to_owned()
        };
        if !self.lang.is_empty() && label != self.lang.to_uppercase() {
            label.push_str(&format!(" ({})", self.lang.to_uppercase()));
        }
        label
    }
}

unsafe fn make_target(gl: &glow::Context, w: i32, h: i32) -> Option<Target> {
    unsafe {
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w,
            h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.bind_texture(glow::TEXTURE_2D, None);

        let fbo = gl.create_framebuffer().ok()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if !ok {
            gl.delete_framebuffer(fbo);
            gl.delete_texture(tex);
            return None;
        }
        Some(Target { fbo, tex, w, h })
    }
}

// Força alfa 1.0 ao blitar para o framebuffer RGBA8 da janela: o libmpv pode deixar alpha 0
// no FBO (bordas, limpeza ou interop DXGI/WGL), o que deixa o vídeo transparente no DWM.
const QUAD_FS: &str = "#version 330 core\nin vec2 v_uv; uniform sampler2D tex; out vec4 color; void main(){ color=vec4(texture(tex, v_uv).rgb, 1.0); }";

fn take_frame_dirty(dirty: &AtomicBool, target_recreated: bool) -> bool {
    dirty.swap(false, Ordering::AcqRel) || target_recreated
}

unsafe fn make_quad(gl: &glow::Context) -> Option<Quad> {
    unsafe {
        let vs = gl.create_shader(glow::VERTEX_SHADER).ok()?;
        gl.shader_source(
            vs,
            "#version 330 core\nlayout(location=0) in vec2 a_pos; layout(location=1) in vec2 a_uv; out vec2 v_uv; void main(){ v_uv=a_uv; gl_Position=vec4(a_pos,0.0,1.0); }",
        );
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            return None;
        }
        let fs = gl.create_shader(glow::FRAGMENT_SHADER).ok()?;
        gl.shader_source(fs, QUAD_FS);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            return None;
        }
        let program = gl.create_program().ok()?;
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return None;
        }
        gl.delete_shader(vs);
        gl.delete_shader(fs);

        let verts: [f32; 16] = [
            -1.0, -1.0, 0.0, 1.0, //
            1.0, -1.0, 1.0, 1.0, //
            1.0, 1.0, 1.0, 0.0, //
            -1.0, 1.0, 0.0, 0.0, //
        ];
        let vbo = gl.create_buffer().ok()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            std::slice::from_raw_parts(verts.as_ptr() as *const u8, std::mem::size_of_val(&verts)),
            glow::STATIC_DRAW,
        );
        let vao = gl.create_vertex_array().ok()?;
        gl.bind_vertex_array(Some(vao));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
        gl.bind_vertex_array(None);

        let tex_uniform = gl.get_uniform_location(program, "tex");
        Some(Quad { program, vao, _vbo: vbo, tex_uniform })
    }
}

extern "C" fn proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    let name = match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(n) => n,
        Err(_) => return std::ptr::null_mut(),
    };
    resolve_gl(name)
}

#[cfg(target_os = "windows")]
fn resolve_gl(name: &str) -> *mut c_void {
    use std::sync::OnceLock;
    static OPENGL32: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let lib = OPENGL32.get_or_init(|| unsafe { libloading::Library::new("opengl32.dll").ok() });

    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn wglGetProcAddress(name: *const u8) -> *mut c_void;
    }

    let cname = format!("{name}\0");
    let p = unsafe { wglGetProcAddress(cname.as_ptr()) };
    let bogus = [1usize, 2, 3, usize::MAX];
    if !p.is_null() && !bogus.contains(&(p as usize)) {
        return p;
    }
    if let Some(lib) = lib {
        if let Ok(sym) = unsafe { lib.get::<*mut c_void>(name.as_bytes()) } {
            return *sym;
        }
    }
    std::ptr::null_mut()
}

/// Linux: GLX (X11) ou EGL (Wayland), do mesmo libGL/libEGL que o egui já usa.
#[cfg(all(unix, not(target_os = "macos")))]
fn resolve_gl(name: &str) -> *mut c_void {
    use std::sync::OnceLock;
    type Getter = unsafe extern "C" fn(*const u8) -> *mut c_void;
    static GETTER: OnceLock<Option<Getter>> = OnceLock::new();
    let Some(getter) = *GETTER.get_or_init(|| unsafe {
        for lib in ["libGL.so.1", "libEGL.so.1"] {
            let Ok(lib) = libloading::Library::new(lib) else { continue };
            let lib: &'static libloading::Library = Box::leak(Box::new(lib));
            for sym in ["glXGetProcAddressARB", "eglGetProcAddress"] {
                if let Ok(f) = lib.get::<Getter>(sym.as_bytes()) {
                    return Some(*f);
                }
            }
        }
        None
    }) else {
        return std::ptr::null_mut();
    };
    let cname = format!("{name}\0");
    unsafe { getter(cname.as_ptr()) }
}

/// macOS: não há glXGetProcAddress/wglGetProcAddress; as funções GL são
/// símbolos exportados do OpenGL.framework (o mesmo que o glutin do eframe carrega).
#[cfg(target_os = "macos")]
fn resolve_gl(name: &str) -> *mut c_void {
    use std::sync::OnceLock;
    static OPENGL: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let lib = OPENGL.get_or_init(|| unsafe {
        libloading::Library::new("/System/Library/Frameworks/OpenGL.framework/OpenGL").ok()
    });
    let Some(lib) = lib else { return std::ptr::null_mut() };
    match unsafe { lib.get::<*mut c_void>(name.as_bytes()) } {
        Ok(sym) => *sym,
        Err(_) => std::ptr::null_mut(),
    }
}

extern "C" fn update_repaint(ctx: *mut c_void) {
    if !ctx.is_null() {
        let sig = unsafe { &*(ctx as *const RepaintSignal) };
        sig.dirty.store(true, Ordering::Release);
        sig.ctx.request_repaint();
    }
}

/// Açúcar para a UI: mantém o player compartilhado com o PaintCallback.
pub type SharedPlayer = Arc<Mutex<Player>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_fragment_shader_forces_opaque_alpha() {
        assert!(QUAD_FS.contains("vec4(texture(tex, v_uv).rgb, 1.0)"));
    }

    #[test]
    fn take_frame_dirty_throttles_idle_ui_repaints() {
        let dirty = AtomicBool::new(true);
        assert!(take_frame_dirty(&dirty, false));
        assert!(!take_frame_dirty(&dirty, false), "repaint de cursor/foco sem quadro novo reutiliza o FBO");
        assert!(take_frame_dirty(&dirty, true), "resize do FBO sempre exige render novo");
        dirty.store(true, Ordering::Release);
        assert!(take_frame_dirty(&dirty, true));
        assert!(!dirty.load(Ordering::Acquire), "flag deve ter sido consumida mesmo no resize");
    }
}
