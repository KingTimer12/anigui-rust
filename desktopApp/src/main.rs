//! AniGUI desktop: layout legado (painéis, sidebar de árvore, favoritos, transferências e modais)
//! com a linguagem visual do Anitsu Cloud medida em DESIGN.md (verificação ao vivo 19/11/2026).

mod anitsu;
mod auth;
mod icons;
mod player;
mod settings;
mod theme;
mod vault;

use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};
use icons::Icon;
use serde_json::Value;
use theme::*;

use anitsu::{DirectoryListing, FileInfo, SearchResponse};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Grid,
    List,
}

enum Phase {
    Loading,
    LoggedOut,
    LoggingIn,
    Ready,
    Error(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Modal {
    Settings,
    About,
    FirstRun,
}

enum Msg {
    Loaded {
        session: Value,
        listing: DirectoryListing,
        path: String,
        avatar: Option<Vec<u8>>,
    },
    LoggedOut,
    Failed(String),
    Searched(Result<SearchResponse, String>),
}

#[derive(Clone)]
struct Job {
    name: String,
    done: u64,
    total: u64,
    error: Option<String>,
    waiting: bool,
    cancelled: bool,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

type Jobs = Arc<Mutex<Vec<Job>>>;
type Gate = Arc<(Mutex<usize>, Condvar)>;

struct App {
    frames_left: Option<u32>,
    screenshot_sent: bool,
    demo: bool,
    view: View,
    phase: Phase,
    session: Option<Value>,
    listing: Option<DirectoryListing>,
    path: String,
    history: Vec<String>,
    history_idx: usize,
    query: String,
    last_query: String,
    search_at: f64,
    search: Option<SearchResponse>,
    scroll: f32,
    sidebar_scroll: f32,
    transfer_scroll: f32,
    selected: BTreeSet<String>,
    favorites: Vec<String>,
    favorites_open: bool,
    modal: Option<Modal>,
    rx: Option<Receiver<Msg>>,
    jobs: Jobs,
    gate: Gate,
    avatar: Option<egui::TextureHandle>,
    settings: settings::Settings,
    settings_backup: Option<settings::Settings>,
    settings_error: Option<String>,
    player: Option<player::SharedPlayer>,
    player_title: String,
    player_error: Option<String>,
    player_hidden: bool,
    pending_play: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, frames_left: Option<u32>, view: View, demo: bool) -> Self {
        install(&cc.egui_ctx);
        let mut app = Self {
            frames_left,
            screenshot_sent: false,
            demo,
            view,
            phase: Phase::Loading,
            session: None,
            listing: None,
            path: String::new(),
            history: vec![String::new()],
            history_idx: 0,
            query: String::new(),
            last_query: String::new(),
            search_at: 0.0,
            search: None,
            scroll: 0.0,
            sidebar_scroll: 0.0,
            transfer_scroll: 0.0,
            selected: BTreeSet::new(),
            // Favoritos em memória (sem persistência ainda); no modo demo inicia com "Animes".
            favorites: if demo { vec!["Animes".to_owned()] } else { Vec::new() },
            favorites_open: true,
            modal: None,
            rx: None,
            jobs: Arc::new(Mutex::new(Vec::new())),
            gate: Arc::new((Mutex::new(0), Condvar::new())),
            avatar: None,
            settings: settings::load(),
            settings_backup: None,
            settings_error: None,
            player: None,
            player_title: String::new(),
            player_error: None,
            player_hidden: true,
            pending_play: None,
        };
        if demo {
            app.phase = Phase::Ready;
            app.listing = Some(demo_listing());
        } else {
            app.load_start(&cc.egui_ctx);
        }
        let args: Vec<String> = std::env::args().collect();
        if let Some(path) = arg_value(&args, "--play") {
            let title = path.rsplit(['/', '\\']).next().unwrap_or("Player").to_owned();
            app.open_player_url(&cc.egui_ctx, path, title, None);
        }
        if let Some(path) = arg_value(&args, "--play-remote") {
            app.pending_play = Some(path);
        }
        app
    }

    fn spawn(&mut self, ctx: &egui::Context, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn start_download(&mut self, ctx: &egui::Context, remote: String, name: String, size: i64) {
        let Some(session) = self.session.clone() else { return };
        let settings = self.settings.clone();
        let gate = self.gate.clone();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let idx = {
            let mut jobs = self.jobs.lock().unwrap();
            jobs.push(Job {
                name: name.clone(),
                done: 0,
                total: size.max(0) as u64,
                error: None,
                waiting: true,
                cancelled: false,
                cancel: cancel.clone(),
            });
            jobs.len() - 1
        };
        let jobs = self.jobs.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            acquire(&gate, settings.concurrency.max(1) as usize);
            if let Ok(mut jobs) = jobs.lock() {
                if let Some(job) = jobs.get_mut(idx) {
                    job.waiting = false;
                }
            }
            ctx.request_repaint();

            let result = (|| -> Result<(), String> {
                let (_, client) = session_client(session)?;
                let dir = std::path::PathBuf::from(&settings.download_dir);
                std::fs::create_dir_all(&dir).map_err(|e| format!("criar destino: {e}"))?;
                let dest = unique_dest(&dir, &name);
                let mut report = |done: u64, total: u64| {
                    if let Ok(mut jobs) = jobs.lock() {
                        if let Some(job) = jobs.get_mut(idx) {
                            job.done = done;
                            job.total = total;
                        }
                    }
                    ctx.request_repaint();
                };
                let mut result;
                if settings.threads > 1 {
                    let cb: &(dyn Fn(u64, u64) + Send + Sync) = &report;
                    result = client.download_parallel(&remote, &dest, settings.threads, cb, &cancel);
                    if matches!(result, Err(anitsu::Error::RangeIgnored)) {
                        clear_parallel_parts(&dest, settings.threads as usize);
                        result = client.download(&remote, &dest, &mut report, &cancel);
                    }
                } else {
                    result = client.download(&remote, &dest, &mut report, &cancel);
                }
                match result {
                    Ok(_) => Ok(()),
                    Err(anitsu::Error::Cancelled) => Err("__cancelled__".to_owned()),
                    Err(e) => Err(e.to_string()),
                }
            })();

            release(&gate);
            if let Err(e) = result {
                if let Ok(mut jobs) = jobs.lock() {
                    if let Some(job) = jobs.get_mut(idx) {
                        if e == "__cancelled__" {
                            job.cancelled = true;
                        } else {
                            job.error = Some(e);
                        }
                    }
                }
            }
            ctx.request_repaint();
        });
    }

    fn load_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::Loading;
        self.spawn(ctx, || match load_saved() {
            Ok(None) => Msg::LoggedOut,
            Ok(Some(session)) => match session_client(session) {
                Ok((session, client)) => match client.list("") {
                    Ok(listing) => {
                        let avatar = fetch_avatar(&session);
                        Msg::Loaded { session, listing, path: String::new(), avatar }
                    }
                    Err(e) => Msg::Failed(e.to_string()),
                },
                Err(e) => Msg::Failed(e.to_string()),
            },
            Err(e) => Msg::Failed(e.to_string()),
        });
    }

    fn login_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::LoggingIn;
        self.spawn(ctx, || {
            let session = match auth::login() {
                Ok(s) => s,
                Err(e) => return Msg::Failed(e.to_string()),
            };
            if let Ok(text) = serde_json::to_string(&session) {
                let _ = vault::save(&text);
            }
            match session_client(session) {
                Ok((session, client)) => match client.list("") {
                    Ok(listing) => {
                        let avatar = fetch_avatar(&session);
                        Msg::Loaded { session, listing, path: String::new(), avatar }
                    }
                    Err(e) => Msg::Failed(e.to_string()),
                },
                Err(e) => Msg::Failed(e.to_string()),
            }
        });
    }

    fn open_player(&mut self, ctx: &egui::Context, remote: String, title: String) {
        let cookie = self
            .session
            .as_ref()
            .and_then(|s| auth::cookie_from_session(s).ok());
        self.open_player_url(ctx, remote_url(&remote), title, cookie);
    }

    fn open_player_url(&mut self, ctx: &egui::Context, url: String, title: String, cookie: Option<String>) {
        match player::Player::new(ctx.clone(), url, cookie) {
            Ok(p) => {
                self.player = Some(Arc::new(Mutex::new(p)));
                self.player_title = title;
                self.player_hidden = false;
                self.player_error = None;
            }
            Err(e) => self.player_error = Some(e),
        }
    }

    fn close_modal(&mut self) {
        if let Some(backup) = self.settings_backup.take() {
            self.settings = backup;
        }
        self.settings_error = None;
        self.modal = None;
    }

    fn save_settings(&mut self) {
        let clamped = self.settings.clone().clamped();
        if let Err(e) = std::fs::create_dir_all(&clamped.download_dir) {
            self.settings_error = Some(format!("destino inválido: {e}"));
            return;
        }
        match settings::save(&clamped) {
            Ok(()) => {
                self.settings = clamped;
                self.settings_backup = None;
                self.settings_error = None;
                self.modal = None;
            }
            Err(e) => self.settings_error = Some(e),
        }
    }

    fn logout(&mut self) {
        vault::clear();
        self.session = None;
        self.listing = None;
        self.avatar = None;
        self.path.clear();
        self.history = vec![String::new()];
        self.history_idx = 0;
        self.selected.clear();
        self.search = None;
        self.query.clear();
        self.phase = Phase::LoggedOut;
        self.modal = None;
    }

    fn go(&mut self, ctx: &egui::Context, path: String) {
        self.go_internal(ctx, path, true);
    }

    fn go_internal(&mut self, ctx: &egui::Context, path: String, push_history: bool) {
        if self.demo {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        if push_history && self.history.get(self.history_idx) != Some(&path) {
            self.history.truncate(self.history_idx + 1);
            self.history.push(path.clone());
            self.history_idx = self.history.len() - 1;
        }
        self.phase = Phase::Loading;
        self.scroll = 0.0;
        self.search = None;
        self.selected.clear();
        let target = path.clone();
        self.spawn(ctx, move || match session_client(session) {
            Ok((session, client)) => match client.list(&target) {
                Ok(listing) => Msg::Loaded {
                    session,
                    listing,
                    path: target,
                    avatar: None,
                },
                Err(e) => Msg::Failed(e.to_string()),
            },
            Err(e) => Msg::Failed(e.to_string()),
        });
    }

    fn go_back(&mut self, ctx: &egui::Context) {
        if self.history_idx > 0 {
            self.history_idx -= 1;
            let target = self.history[self.history_idx].clone();
            self.go_internal(ctx, target, false);
        }
    }

    fn go_forward(&mut self, ctx: &egui::Context) {
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            let target = self.history[self.history_idx].clone();
            self.go_internal(ctx, target, false);
        }
    }

    fn go_up(&mut self, ctx: &egui::Context) {
        if self.path.is_empty() {
            return;
        }
        let parent = match self.path.rsplit_once('/') {
            Some((p, _)) => p.to_owned(),
            None => String::new(),
        };
        self.go(ctx, parent);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let current = self.path.clone();
        self.go_internal(ctx, current, false);
    }

    fn toggle_favorite(&mut self, path: &str) {
        if let Some(pos) = self.favorites.iter().position(|f| f == path) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(path.to_owned());
        }
    }

    fn is_favorite(&self, path: &str) -> bool {
        self.favorites.iter().any(|f| f == path)
    }

    fn run_search(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        self.spawn(ctx, move || match session_client(session) {
            Ok((_, client)) => Msg::Searched(client.search(&q).map_err(|e| e.to_string())),
            Err(e) => Msg::Searched(Err(e)),
        });
    }

    fn apply(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Loaded {
                session,
                listing,
                path,
                avatar,
            } => {
                self.session = Some(session);
                self.listing = Some(listing);
                self.path = path;
                self.phase = Phase::Ready;
                self.rx = None;
                self.scroll = 0.0;
                self.selected.clear();
                if let Some(bytes) = avatar {
                    if let Some(tex) = decode_avatar(ctx, &bytes) {
                        self.avatar = Some(tex);
                    }
                }
                if let Some(remote) = self.pending_play.take() {
                    let title = remote.rsplit('/').next().unwrap_or("Player").to_owned();
                    self.open_player(ctx, remote, title);
                }
            }
            Msg::LoggedOut => {
                self.session = None;
                self.listing = None;
                self.phase = Phase::LoggedOut;
                self.rx = None;
            }
            Msg::Failed(e) => {
                if e.contains("HTTP 401") {
                    vault::clear();
                    self.session = None;
                    self.listing = None;
                    self.phase = Phase::LoggedOut;
                } else {
                    self.phase = Phase::Error(e);
                }
                self.rx = None;
            }
            Msg::Searched(result) => {
                match result {
                    Ok(s) => self.search = Some(s),
                    Err(_) => self.search = None,
                }
                self.rx = None;
            }
        }
        ctx.request_repaint();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(msg) => self.apply(ctx, msg),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
            }
        }
    }

    fn counts(&self) -> (usize, usize, i64) {
        match &self.listing {
            Some(l) => {
                let folders = l.files.iter().filter(|f| f.is_directory).count();
                let bytes: i64 = l.files.iter().filter(|f| !f.is_directory).map(|f| f.size.max(0)).sum();
                (folders, l.files.len() - folders, bytes)
            }
            None => (0, 0, 0),
        }
    }

    fn show_connect_modal(&self) -> bool {
        self.listing.is_none() && !matches!(self.phase, Phase::Ready)
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let painter = ui.painter().clone();
        let full = ui.max_rect();
        painter.rect_filled(full, CornerRadius::ZERO, BACKGROUND);

        let has_overlay = self.show_connect_modal() || self.modal.is_some();

        let (browser_rect, transfer_rect) = if full.width() < 960.0 {
            let transfer_h = 200.0_f32.min((full.height() - 48.0) * 0.35).max(140.0);
            let b = Rect::from_min_max(
                pos2(full.left() + 16.0, full.top() + 16.0),
                pos2(full.right() - 16.0, (full.bottom() - 16.0 - transfer_h - 16.0).max(full.top() + 200.0)),
            );
            let t = Rect::from_min_max(
                pos2(full.left() + 16.0, b.bottom() + 16.0),
                pos2(full.right() - 16.0, full.bottom() - 16.0),
            );
            (b, t)
        } else {
            let transfer_w = if full.width() >= 1120.0 {
                TRANSFER_PANEL_WIDTH
            } else {
                280.0
            };
            let b = Rect::from_min_max(
                pos2(full.left() + 16.0, full.top() + 16.0),
                pos2(full.right() - 16.0 - transfer_w - 16.0, full.bottom() - 16.0),
            );
            let t = Rect::from_min_max(
                pos2(b.right() + 16.0, full.top() + 16.0),
                pos2(full.right() - 16.0, full.bottom() - 16.0),
            );
            (b, t)
        };

        ui.add_enabled_ui(!has_overlay, |ui| {
            self.browser_panel(ui, &painter, browser_rect);
            self.transfer_panel(ui, &painter, transfer_rect);
        });

        if self.show_connect_modal() {
            self.connect_modal(ui, &painter, full);
        } else if let Some(modal) = self.modal {
            self.other_modal(ui, &painter, full, modal);
        }
        self.player_overlay(ui, &painter, full);
    }

    fn browser_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        draw_panel(p, rect, RADIUS_CARD);

        let header_h = 60.0;
        let footer_h = 44.0;
        let header_rect = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
        let footer_rect = Rect::from_min_size(pos2(rect.left(), rect.bottom() - footer_h), vec2(rect.width(), footer_h));
        let body_rect = Rect::from_min_max(
            pos2(rect.left(), header_rect.bottom()),
            pos2(rect.right(), footer_rect.top()),
        );

        let search_anchor = self.browser_header(ui, p, header_rect);

        let show_sidebar = body_rect.width() >= 680.0;
        let explorer_rect = if show_sidebar {
            let sidebar_rect = Rect::from_min_size(body_rect.min, vec2(SIDEBAR_WIDTH, body_rect.height()));
            self.sidebar(ui, p, sidebar_rect);
            p.vline(
                sidebar_rect.right(),
                body_rect.top()..=body_rect.bottom(),
                Stroke::new(1.0, BORDER_HALF),
            );
            Rect::from_min_max(pos2(sidebar_rect.right() + 1.0, body_rect.top()), body_rect.max)
        } else {
            body_rect
        };

        self.explorer_content(ui, p, explorer_rect);
        self.explorer_footer(ui, p, footer_rect);

        // Popover de sugestões de busca por cima do conteúdo do explorador.
        if let Some(anchor) = search_anchor {
            self.search_popover(ui, p, anchor);
        }
    }

    fn browser_header(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> Option<Rect> {
        p.hline(rect.left()..=rect.right(), rect.bottom(), Stroke::new(1.0, BORDER_HALF));

        let cy = rect.center().y;
        let mut x = rect.left() + 16.0;

        // Marca Anitsu Cloud (32x32 + 18/600 dois tons).
        let logo = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        gradient_rect(p, logo, 10, PRIMARY, PRIMARY_70);
        icons::draw(p, Rect::from_center_size(logo.center(), vec2(18.0, 18.0)), Icon::Cloud, WHITE, 2.0);
        x += 32.0 + 10.0;
        x += text(p, pos2(x, cy - 10.0), "Anitsu", font(18.0, 600), WHITE);
        x += text(p, pos2(x, cy - 10.0), " Cloud", font(18.0, 600), PRIMARY);
        x += 14.0;

        p.vline(x, (cy - 12.0)..=(cy + 12.0), Stroke::new(1.0, BORDER_HALF));
        x += 12.0;

        // Controles de navegação (Voltar, Avançar, Subir, Atualizar).
        let can_back = self.history_idx > 0;
        let can_fwd = self.history_idx + 1 < self.history.len();
        let can_up = !self.path.is_empty();

        let back_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, back_r, ui.scope_id().with("nav-back"), Icon::ArrowLeft, FOREGROUND, can_back, "Voltar").clicked() {
            self.go_back(ui.ctx());
        }
        x += 36.0;

        let fwd_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, fwd_r, ui.scope_id().with("nav-fwd"), Icon::ArrowRight, FOREGROUND, can_fwd, "Avançar").clicked() {
            self.go_forward(ui.ctx());
        }
        x += 36.0;

        let up_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, up_r, ui.scope_id().with("nav-up"), Icon::ArrowUp, FOREGROUND, can_up, "Subir um nível").clicked() {
            self.go_up(ui.ctx());
        }
        x += 36.0;

        let ref_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, ref_r, ui.scope_id().with("nav-refresh"), Icon::RefreshCw, FOREGROUND, !self.demo && self.session.is_some(), "Atualizar").clicked() {
            self.refresh(ui.ctx());
        }
        x += 44.0;

        // Controles da direita: utilitários, view toggle e busca compacta.
        let mut rx = rect.right() - 16.0;

        let profile_name = self.session.as_ref().map(display_name);
        let avatar_tex = self.avatar.as_ref().map(|t| t.id());
        if let Some(name) = profile_name {
            let short = truncate(&name, 12);
            let nw = text_width_p(p, &short, font(12.0, 500)).min(96.0);
            let pill_w = 44.0 + nw;
            rx -= pill_w;
            let pill = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(pill_w, 32.0));
            let resp = ui
                .interact(pill, ui.scope_id().with("profile"), Sense::click())
                .on_hover_text("Sair da conta");
            p.rect_filled(pill, CornerRadius::same(16), SURFACE_ELEVATED);
            if resp.hovered() {
                p.rect_stroke(pill, CornerRadius::same(16), Stroke::new(1.0, BORDER), StrokeKind::Inside);
            }
            draw_focus_ring(p, pill, 16, resp.has_focus());
            let av = Rect::from_center_size(pos2(pill.left() + 16.0, cy), vec2(24.0, 24.0));
            if let Some(id) = avatar_tex {
                p.image(id, av, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), WHITE);
            } else {
                p.circle_filled(av.center(), 12.0, SECONDARY_HALF);
                let initial = short.chars().next().unwrap_or('?').to_uppercase().to_string();
                let iw = text_width_p(p, &initial, font(12.0, 600));
                text(p, pos2(av.center().x - iw / 2.0, av.center().y - 8.0), &initial, font(12.0, 600), WHITE);
            }
            text(p, pos2(pill.left() + 32.0, cy - 8.0), &short, font(12.0, 500), FOREGROUND);
            if resp.clicked() {
                self.logout();
            }
            rx -= 4.0;
        }

        rx -= 32.0;
        let help_r = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, help_r, ui.scope_id().with("btn-first-run"), Icon::Question, MUTED, true, "Primeiros passos").clicked() {
            self.modal = Some(Modal::FirstRun);
        }
        rx -= 36.0;

        let about_r = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, about_r, ui.scope_id().with("btn-about"), Icon::Info, MUTED, true, "Sobre o AniGUI").clicked() {
            self.modal = Some(Modal::About);
        }
        rx -= 36.0;

        let set_r = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, set_r, ui.scope_id().with("btn-settings"), Icon::Settings, MUTED, true, "Configurações").clicked() {
            self.settings_backup = Some(self.settings.clone());
            self.settings_error = None;
            self.modal = Some(Modal::Settings);
        }
        rx -= 12.0;

        // Toggle grade / lista (32x32 dentro de container 76x40).
        rx -= 76.0;
        let toggle_box = Rect::from_min_size(pos2(rx, cy - 20.0), vec2(76.0, 40.0));
        p.rect_filled(toggle_box, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED);
        let grid_btn = Rect::from_min_size(toggle_box.min + vec2(4.0, 4.0), vec2(32.0, 32.0));
        let list_btn = grid_btn.translate(vec2(36.0, 0.0));
        let grid_resp = ui
            .interact(grid_btn, ui.scope_id().with("view-grid"), Sense::click())
            .on_hover_text("Modo Grade");
        let list_resp = ui
            .interact(list_btn, ui.scope_id().with("view-list"), Sense::click())
            .on_hover_text("Modo Lista");
        if grid_resp.clicked() {
            self.view = View::Grid;
        }
        if list_resp.clicked() {
            self.view = View::List;
        }
        for (btn_rect, active, icon, resp) in [
            (grid_btn, self.view == View::Grid, Icon::Grid, &grid_resp),
            (list_btn, self.view == View::List, Icon::List, &list_resp),
        ] {
            if active {
                p.rect_filled(btn_rect, CornerRadius::same(RADIUS_CONTROL), PRIMARY);
            } else if resp.hovered() {
                p.rect_filled(btn_rect, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
            }
            draw_focus_ring(p, btn_rect, RADIUS_CONTROL, resp.has_focus());
            icons::draw(
                p,
                Rect::from_center_size(btn_rect.center(), vec2(16.0, 16.0)),
                icon,
                if active { WHITE } else { FOREGROUND },
                2.0,
            );
        }
        rx -= 12.0;

        // Busca compacta.
        let search_w = (rx - x - 140.0).clamp(150.0, 250.0);
        rx -= search_w;
        let search_rect = Rect::from_min_size(pos2(rx, cy - 18.0), vec2(search_w, 36.0));
        p.rect_filled(search_rect, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
        p.rect_stroke(search_rect, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);
        icons::draw(
            p,
            Rect::from_min_size(pos2(search_rect.left() + 10.0, search_rect.center().y - 8.0), vec2(16.0, 16.0)),
            Icon::Search,
            MUTED,
            2.0,
        );
        let clear_space = if self.query.is_empty() { 8.0 } else { 32.0 };
        let edit_rect = Rect::from_min_size(
            pos2(search_rect.left() + 32.0, search_rect.top() + 7.0),
            vec2((search_rect.width() - 32.0 - clear_space).max(40.0), 22.0),
        );
        let edit_resp = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Buscar pastas…")
                .frame(egui::Frame::NONE)
                .font(font(14.0, 400))
                .text_color(FOREGROUND),
        );
        if edit_resp.has_focus() {
            p.rect_stroke(search_rect, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY), StrokeKind::Inside);
        }
        if edit_resp.changed() {
            let now = ui.input(|i| i.time);
            self.search_at = now + 0.35;
            if self.query.trim().is_empty() {
                self.search = None;
                self.last_query.clear();
            }
        }
        if !self.query.is_empty() {
            let clear_r = Rect::from_min_size(pos2(search_rect.right() - 30.0, cy - 15.0), vec2(28.0, 30.0));
            let clr = ui.interact(clear_r, ui.scope_id().with("search-clear"), Sense::click()).on_hover_text("Limpar busca");
            icons::draw(
                p,
                Rect::from_center_size(clear_r.center(), vec2(14.0, 14.0)),
                Icon::X,
                if clr.hovered() { FOREGROUND } else { MUTED },
                2.0,
            );
            if clr.clicked() {
                self.query.clear();
                self.last_query.clear();
                self.search = None;
            }
        }

        // Caminho atual / Breadcrumb no espaço restante entre nav e busca.
        let crumb_max_x = search_rect.left() - 12.0;
        if crumb_max_x > x + 40.0 {
            let crumb_clip = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
                pos2(x, rect.top()),
                pos2(crumb_max_x, rect.bottom()),
            )));
            let cp = &crumb_clip;
            let root_label = "Acervo";
            let root_w = text_width_p(cp, root_label, font(14.0, 500));
            let root_hit = Rect::from_min_size(pos2(x, cy - 16.0), vec2(root_w + 12.0, 32.0));
            let root_resp = ui.interact(root_hit, ui.scope_id().with("crumb-root"), Sense::click());
            let root_color = if self.path.is_empty() {
                FOREGROUND
            } else if root_resp.hovered() {
                PRIMARY
            } else {
                MUTED
            };
            text(cp, pos2(x + 6.0, cy - 9.0), root_label, font(14.0, 500), root_color);
            draw_focus_ring(cp, root_hit, RADIUS_CONTROL, root_resp.has_focus());
            if root_resp.clicked() && !self.path.is_empty() {
                self.go(ui.ctx(), String::new());
            }
            let mut cx = root_hit.right() + 2.0;
            let mut acc = String::new();
            let mut navigate = None;
            for seg in self.path.split('/').filter(|s| !s.is_empty()) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(seg);
                if cx + 20.0 > crumb_max_x {
                    break;
                }
                let sep_w = text(cp, pos2(cx, cy - 9.0), "/", font(14.0, 400), BORDER);
                cx += sep_w + 6.0;
                let tw = text_width_p(cp, seg, font(14.0, 500));
                let hit = Rect::from_min_size(pos2(cx, cy - 16.0), vec2(tw + 8.0, 32.0));
                let resp = ui.interact(hit, ui.scope_id().with(("hdr-crumb", acc.clone())), Sense::click());
                let is_last = acc == self.path;
                let col = if is_last {
                    FOREGROUND
                } else if resp.hovered() {
                    PRIMARY
                } else {
                    MUTED
                };
                text(cp, pos2(cx + 4.0, cy - 9.0), seg, font(14.0, 500), col);
                draw_focus_ring(cp, hit, RADIUS_CONTROL, resp.has_focus());
                if resp.clicked() && !is_last {
                    navigate = Some(acc.clone());
                }
                cx += tw + 10.0;
            }
            if let Some(target) = navigate {
                self.go(ui.ctx(), target);
            }
        }

        Some(search_rect)
    }

    fn search_popover(&mut self, ui: &mut egui::Ui, p: &egui::Painter, anchor: Rect) {
        let Some(results) = &self.search else { return };
        if self.query.trim().is_empty() {
            return;
        }
        let pw = anchor.width().max(320.0);
        let px = (anchor.right() - pw).max(16.0);
        let py = anchor.bottom() + 6.0;

        if results.results.is_empty() {
            let panel = Rect::from_min_size(pos2(px, py), vec2(pw, 48.0));
            p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE);
            p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER), StrokeKind::Inside);
            text(p, pos2(panel.left() + 14.0, panel.center().y - 9.0), "Nenhum resultado encontrado.", font(13.0, 400), MUTED);
            return;
        }

        let rows = results.results.len().min(6);
        let panel = Rect::from_min_size(pos2(px, py), vec2(pw, 16.0 + rows as f32 * 44.0));
        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW);
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE);
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let mut navigate = None;
        for (i, item) in results.results.iter().take(rows).enumerate() {
            let row = Rect::from_min_size(
                pos2(panel.left() + 8.0, panel.top() + 8.0 + i as f32 * 44.0),
                vec2(panel.width() - 16.0, 40.0),
            );
            let resp = ui.interact(row, ui.scope_id().with(("sr", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF);
            }
            text(p, pos2(row.left() + 10.0, row.top() + 4.0), &truncate(&item.name, 34), font(13.0, 500), FOREGROUND);
            text(p, pos2(row.left() + 10.0, row.top() + 21.0), &truncate(&item.path, 38), font(11.0, 400), MUTED);
            let kw = text_width_p(p, &item.kind, font(11.0, 500));
            text(p, pos2(row.right() - kw - 10.0, row.top() + 12.0), &item.kind, font(11.0, 500), MUTED);
            if resp.clicked() {
                navigate = Some(item.path.clone());
            }
        }
        if let Some(target) = navigate {
            self.go(ui.ctx(), target);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let fav_header_h = 38.0;
        let fav_list_h = if self.favorites_open {
            if self.favorites.is_empty() {
                40.0
            } else {
                (self.favorites.len().min(5) as f32) * 34.0 + 8.0
            }
        } else {
            0.0
        };
        let fav_total_h = fav_header_h + fav_list_h;
        let fav_rect = Rect::from_min_size(pos2(rect.left(), rect.bottom() - fav_total_h), vec2(rect.width(), fav_total_h));
        let tree_rect = Rect::from_min_max(rect.min, pos2(rect.right(), fav_rect.top()));

        // Árvore provisória: o núcleo ainda não mantém árvore recursiva em cache,
        // então montamos os nós com os segmentos do caminho atual + pastas da listagem corrente.
        let mut nodes: Vec<(usize, String, String, bool)> = Vec::new();
        nodes.push((0, "Acervo".to_owned(), String::new(), self.path.is_empty()));

        let mut acc = String::new();
        let mut depth = 1usize;
        for seg in self.path.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let is_active = acc == self.path;
            nodes.push((depth, seg.to_owned(), acc.clone(), is_active));
            depth += 1;
        }

        if let Some(listing) = &self.listing {
            for f in listing.files.iter().filter(|f| f.is_directory) {
                nodes.push((depth, f.name.clone(), join_path(&self.path, &f.name), false));
            }
        }

        if ui.rect_contains_pointer(tree_rect) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            let max_scroll = ((nodes.len() as f32 * 34.0 + 44.0) - tree_rect.height()).max(0.0);
            self.sidebar_scroll = (self.sidebar_scroll - dy).clamp(0.0, max_scroll);
        }

        let tree_clip = p.with_clip_rect(p.clip_rect().intersect(tree_rect));
        let tp = &tree_clip;
        text(tp, pos2(tree_rect.left() + 14.0, tree_rect.top() + 12.0 - self.sidebar_scroll), "DIRETÓRIOS", font(11.0, 600), MUTED);

        let mut nav_target = None;
        let mut fav_toggle = None;

        for (i, (level, label, node_path, active)) in nodes.iter().enumerate() {
            let y = tree_rect.top() + 34.0 + i as f32 * 34.0 - self.sidebar_scroll;
            let row = Rect::from_min_size(pos2(tree_rect.left() + 8.0, y), vec2(tree_rect.width() - 16.0, 32.0));
            if !tree_rect.intersects(row) {
                continue;
            }
            let indent = (*level as f32 * 14.0).min(70.0);
            let star_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
            let item_hit = Rect::from_min_max(row.min, pos2(star_rect.left() - 2.0, row.bottom()));

            let resp = ui.interact(item_hit, ui.scope_id().with(("tree", i)), Sense::click());
            let hovered = resp.hovered();

            if *active {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN);
                p.rect_stroke(row, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY_THIRTY), StrokeKind::Inside);
            } else if hovered {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
            }
            draw_focus_ring(tp, row, RADIUS_CONTROL, resp.has_focus());

            let icon = if node_path.is_empty() { Icon::Home } else { Icon::Folder };
            let icon_color = if *active { PRIMARY } else if hovered { FOREGROUND } else { MUTED };
            let text_color = if *active { WHITE } else { FOREGROUND };

            icons::draw(
                tp,
                Rect::from_min_size(pos2(row.left() + 8.0 + indent, row.center().y - 8.0), vec2(16.0, 16.0)),
                icon,
                icon_color,
                2.0,
            );
            let max_chars = ((row.width() - indent - 64.0) / 7.2).max(8.0) as usize;
            text(
                tp,
                pos2(row.left() + 30.0 + indent, row.center().y - 8.0),
                &truncate(label, max_chars),
                font(13.0, if *active { 600 } else { 500 }),
                text_color,
            );

            if !node_path.is_empty() {
                let is_fav = self.is_favorite(node_path);
                let star_resp = ui
                    .interact(star_rect, ui.scope_id().with(("tree-fav", i)), Sense::click())
                    .on_hover_text(if is_fav { "Remover dos favoritos" } else { "Adicionar aos favoritos" });
                if is_fav || hovered || star_resp.hovered() {
                    icons::draw(
                        tp,
                        Rect::from_center_size(star_rect.center(), vec2(14.0, 14.0)),
                        Icon::Star,
                        if is_fav { WARNING } else if star_resp.hovered() { FOREGROUND } else { MUTED },
                        2.0,
                    );
                }
                if star_resp.clicked() {
                    fav_toggle = Some(node_path.clone());
                }
            }

            if resp.clicked() && !*active {
                nav_target = Some(node_path.clone());
            }
        }

        // Seção colapsável de Favoritos.
        p.hline(fav_rect.left()..=fav_rect.right(), fav_rect.top(), Stroke::new(1.0, BORDER_HALF));
        let fav_hdr = Rect::from_min_size(fav_rect.min, vec2(fav_rect.width(), fav_header_h));
        let hdr_resp = ui.interact(fav_hdr, ui.scope_id().with("fav-toggle"), Sense::click());
        if hdr_resp.hovered() {
            p.rect_filled(fav_hdr, CornerRadius::ZERO, SECONDARY_HALF);
        }
        icons::draw(
            p,
            Rect::from_min_size(pos2(fav_hdr.left() + 14.0, fav_hdr.center().y - 7.0), vec2(14.0, 14.0)),
            Icon::Star,
            WARNING,
            2.0,
        );
        text(p, pos2(fav_hdr.left() + 34.0, fav_hdr.center().y - 8.0), "Favoritos", font(13.0, 600), FOREGROUND);
        icons::draw(
            p,
            Rect::from_min_size(pos2(fav_hdr.right() - 26.0, fav_hdr.center().y - 7.0), vec2(14.0, 14.0)),
            if self.favorites_open { Icon::ChevronDown } else { Icon::ChevronRight },
            MUTED,
            2.0,
        );
        if hdr_resp.clicked() {
            self.favorites_open = !self.favorites_open;
        }

        if self.favorites_open {
            if self.favorites.is_empty() {
                text(
                    p,
                    pos2(fav_rect.left() + 14.0, fav_hdr.bottom() + 10.0),
                    "Nenhum favorito ainda",
                    font(12.0, 400),
                    MUTED,
                );
            } else {
                for (i, fav) in self.favorites.iter().take(5).enumerate() {
                    let row = Rect::from_min_size(
                        pos2(fav_rect.left() + 8.0, fav_hdr.bottom() + 4.0 + i as f32 * 34.0),
                        vec2(fav_rect.width() - 16.0, 32.0),
                    );
                    let rm_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
                    let hit = Rect::from_min_max(row.min, pos2(rm_rect.left() - 2.0, row.bottom()));
                    let resp = ui.interact(hit, ui.scope_id().with(("fav-item", i)), Sense::click());
                    let active = fav == &self.path;
                    if active {
                        p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN);
                    } else if resp.hovered() {
                        p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
                    }
                    icons::draw(
                        p,
                        Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 7.0), vec2(14.0, 14.0)),
                        Icon::Folder,
                        if active { PRIMARY } else { MUTED },
                        2.0,
                    );
                    let display = fav.rsplit('/').next().unwrap_or(fav);
                    text(
                        p,
                        pos2(row.left() + 28.0, row.center().y - 8.0),
                        &truncate(display, 20),
                        font(13.0, 500),
                        if active { WHITE } else { FOREGROUND },
                    );
                    let rm_resp = ui
                        .interact(rm_rect, ui.scope_id().with(("fav-rm", i)), Sense::click())
                        .on_hover_text("Remover favorito");
                    if resp.hovered() || rm_resp.hovered() {
                        icons::draw(
                            p,
                            Rect::from_center_size(rm_rect.center(), vec2(12.0, 12.0)),
                            Icon::X,
                            if rm_resp.hovered() { DESTRUCTIVE } else { MUTED },
                            2.0,
                        );
                    }
                    if rm_resp.clicked() {
                        fav_toggle = Some(fav.clone());
                    } else if resp.clicked() && !active {
                        nav_target = Some(fav.clone());
                    }
                }
            }
        }

        if let Some(p_fav) = fav_toggle {
            self.toggle_favorite(&p_fav);
        }
        if let Some(target) = nav_target {
            self.go(ui.ctx(), target);
        }
    }

    fn explorer_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let inner = rect.shrink(16.0);
        if inner.width() <= 40.0 || inner.height() <= 40.0 {
            return;
        }

        match &self.phase {
            Phase::Loading => {
                centered(p, inner.center().x, inner.center().y - 10.0, "Carregando…");
                return;
            }
            Phase::Error(e) => {
                let msg = format!("Falhou: {e}");
                centered(p, inner.center().x, inner.center().y - 30.0, &msg);
                let btn = Rect::from_center_size(pos2(inner.center().x, inner.center().y + 18.0), vec2(160.0, 36.0));
                if secondary_button(ui, p, btn, ui.scope_id().with("inline-retry"), "Tentar de novo", true, "Recarregar pasta").clicked() {
                    self.refresh(ui.ctx());
                }
                return;
            }
            _ => {}
        }

        if let Some(listing) = self.listing.take() {
            if listing.files.is_empty() {
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(inner.center().x, inner.center().y - 24.0), vec2(32.0, 32.0)),
                    Icon::Folder,
                    MUTED,
                    2.0,
                );
                centered(p, inner.center().x, inner.center().y + 4.0, "Esta pasta está vazia");
            } else {
                match self.view {
                    View::Grid => self.grid(ui, p, inner, &listing.files),
                    View::List => self.table(ui, p, inner, &listing.files),
                }
            }
            self.listing = Some(listing);
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, files: &[FileInfo]) {
        let cols = columns_for_width(clip.width());
        let gap = 16.0;
        let card_w = (clip.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let total_rows = (files.len() + cols - 1) / cols;
        let total_h = total_rows as f32 * (82.0 + gap);

        if ui.rect_contains_pointer(clip) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            let max_scroll = (total_h - clip.height()).max(0.0);
            self.scroll = (self.scroll - dy).clamp(0.0, max_scroll);
        }

        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let p = &clipped;
        let mut navigate = None;
        let mut download = None;
        let mut play = None;

        for (i, entry) in files.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let x = clip.left() + col as f32 * (card_w + gap);
            let mut card = Rect::from_min_size(
                pos2(x, clip.top() + 4.0 + row as f32 * (82.0 + gap) - self.scroll),
                vec2(card_w, 82.0),
            );
            if !clip.intersects(card) {
                continue;
            }
            let is_selected = self.selected.contains(&entry.name);
            let check_hit = Rect::from_min_size(pos2(card.right() - 36.0, card.top() + 10.0), vec2(32.0, 32.0));
            let check_visual = Rect::from_center_size(check_hit.center(), vec2(20.0, 20.0));

            let hovered = ui.rect_contains_pointer(card);
            if hovered {
                card = card.translate(vec2(0.0, -4.0));
            }
            let check_hit = if hovered { check_hit.translate(vec2(0.0, -4.0)) } else { check_hit };
            let check_visual = if hovered { check_visual.translate(vec2(0.0, -4.0)) } else { check_visual };

            let check_clicked = if hovered || is_selected {
                draw_checkbox(ui, p, check_hit, check_visual, ui.scope_id().with(("card-chk", i)), is_selected)
            } else {
                false
            };

            let card_hit = if hovered || is_selected {
                Rect::from_min_max(card.min, pos2(check_hit.left(), card.bottom()))
            } else {
                card
            };
            let resp = ui.interact(card_hit, ui.scope_id().with(("card", i)), Sense::click());

            if check_clicked {
                if is_selected {
                    self.selected.remove(&entry.name);
                } else {
                    self.selected.insert(entry.name.clone());
                }
            } else if resp.double_clicked() && !entry.is_directory {
                play = Some((join_path(&self.path, &entry.name), entry.name.clone()));
            } else if resp.clicked() {
                if entry.is_directory {
                    navigate = Some(join_path(&self.path, &entry.name));
                } else {
                    download = Some((join_path(&self.path, &entry.name), entry.name.clone(), entry.size));
                }
            }

            p.rect_filled(card.translate(vec2(0.0, 1.0)), CornerRadius::same(RADIUS_CARD), SHADOW);
            p.rect_filled(
                card,
                CornerRadius::same(RADIUS_CARD),
                if hovered || is_selected { SECONDARY_HALF } else { SURFACE },
            );
            p.rect_stroke(
                card,
                CornerRadius::same(RADIUS_CARD),
                Stroke::new(
                    1.0,
                    if is_selected {
                        PRIMARY
                    } else if hovered {
                        PRIMARY_THIRTY
                    } else {
                        BORDER_HALF
                    },
                ),
                StrokeKind::Inside,
            );
            draw_focus_ring(p, card, RADIUS_CARD, resp.has_focus());

            let tile = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(48.0, 48.0));
            if entry.is_directory {
                gradient_rect(p, tile, RADIUS_TILE, PRIMARY, PRIMARY_70);
            } else {
                p.rect_filled(tile, CornerRadius::same(RADIUS_TILE), SURFACE_ELEVATED);
            }
            icons::draw(
                p,
                Rect::from_center_size(tile.center(), vec2(22.0, 22.0)),
                if entry.is_directory { Icon::Folder } else { Icon::File },
                if entry.is_directory { WHITE } else { MUTED },
                2.0,
            );

            // Redesenha o checkbox por cima do fundo do card quando visível.
            if hovered || is_selected {
                paint_checkbox(p, check_visual, is_selected);
            }

            let max_title_chars = ((card.width() - 115.0) / 8.5).max(10.0) as usize;
            text(
                p,
                pos2(card.left() + 81.0, card.top() + 19.0),
                &truncate(&entry.name, max_title_chars),
                font(16.0, 600),
                if hovered { PRIMARY } else { FOREGROUND },
            );
            let meta = if entry.is_directory {
                format!("Folder • {}", format_date(&entry.modified))
            } else {
                format!("{} • {}", format_size(entry.size), format_date(&entry.modified))
            };
            text(p, pos2(card.left() + 81.0, card.top() + 43.0), &meta, font(12.0, 400), MUTED);
        }

        if let Some(path) = navigate {
            self.go(ui.ctx(), path);
        }
        if let Some((remote, name, size)) = download {
            self.start_download(ui.ctx(), remote, name, size);
        }
        if let Some((remote, name)) = play {
            self.open_player(ui.ctx(), remote, name);
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, files: &[FileInfo]) {
        let height = 44.5 + 49.0 * files.len() as f32;
        if ui.rect_contains_pointer(clip) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            let max_scroll = (height - clip.height()).max(0.0);
            self.scroll = (self.scroll - dy).clamp(0.0, max_scroll);
        }
        let outer = Rect::from_min_size(pos2(clip.left(), clip.top() - self.scroll), vec2(clip.width(), height));
        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let p = &clipped;

        p.rect_stroke(outer, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);

        let inner_left = outer.left() + 1.0;
        let inner_right = outer.right() - 1.0;
        let inner_w = inner_right - inner_left;
        let check_w = 48.0;
        let action_w = 72.0;
        let size_w = (inner_w * 0.18).clamp(90.0, 187.0);
        let date_w = (inner_w * 0.22).clamp(110.0, 237.0);
        let name_w = (inner_w - check_w - action_w - size_w - date_w).max(120.0);

        let head = Rect::from_min_size(pos2(inner_left, outer.top()), vec2(inner_w, 44.5));
        let all_selected = !files.is_empty() && files.iter().all(|f| self.selected.contains(&f.name));
        let hdr_chk_hit = Rect::from_min_size(pos2(inner_left + 8.0, head.center().y - 16.0), vec2(32.0, 32.0));
        let hdr_chk_vis = Rect::from_center_size(hdr_chk_hit.center(), vec2(20.0, 20.0));
        if draw_checkbox(ui, p, hdr_chk_hit, hdr_chk_vis, ui.scope_id().with("tbl-chk-all"), all_selected) {
            if all_selected {
                self.selected.clear();
            } else {
                for f in files {
                    self.selected.insert(f.name.clone());
                }
            }
        }
        paint_checkbox(p, hdr_chk_vis, all_selected);

        let headers = [("Nome", name_w), ("Tamanho", size_w), ("Modificado", date_w), ("Ações", action_w)];
        let mut hx = inner_left + check_w;
        for (label, cw) in headers {
            text(p, pos2(hx + 8.0, head.center().y - 9.0), label, font(14.0, 500), MUTED);
            hx += cw;
        }
        p.hline(inner_left..=inner_right, head.bottom(), Stroke::new(1.0, BORDER_THIRD));

        let mut navigate = None;
        let mut download = None;
        let mut play = None;

        for (i, entry) in files.iter().enumerate() {
            let y = head.bottom() + i as f32 * 49.0;
            let row = Rect::from_min_size(pos2(inner_left, y), vec2(inner_w, 49.0));
            if !clip.intersects(row) {
                continue;
            }
            let is_selected = self.selected.contains(&entry.name);
            let chk_hit = Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 16.0), vec2(32.0, 32.0));
            let chk_vis = Rect::from_center_size(chk_hit.center(), vec2(20.0, 20.0));
            let act_btn = Rect::from_min_size(pos2(row.right() - action_w + 16.0, row.center().y - 16.0), vec2(32.0, 32.0));
            let row_hit = Rect::from_min_max(pos2(chk_hit.right(), row.top()), pos2(act_btn.left(), row.bottom()));

            let resp = ui.interact(row_hit, ui.scope_id().with(("row", i)), Sense::click());
            let hovered = ui.rect_contains_pointer(row);
            if hovered || is_selected {
                p.rect_filled(row, CornerRadius::same(0), SECONDARY_HALF);
            }
            if i > 0 {
                p.hline(inner_left..=inner_right, y, Stroke::new(1.0, BORDER_THIRD));
            }
            draw_focus_ring(p, row, 0, resp.has_focus());

            if draw_checkbox(ui, p, chk_hit, chk_vis, ui.scope_id().with(("tbl-chk", i)), is_selected) {
                if is_selected {
                    self.selected.remove(&entry.name);
                } else {
                    self.selected.insert(entry.name.clone());
                }
            }
            paint_checkbox(p, chk_vis, is_selected);

            icons::draw(
                p,
                Rect::from_min_size(pos2(row.left() + check_w + 8.0, row.center().y - 10.0), vec2(20.0, 20.0)),
                if entry.is_directory { Icon::Folder } else { Icon::File },
                if entry.is_directory { PRIMARY } else { MUTED },
                2.0,
            );
            let max_name_chars = ((name_w - 44.0) / 8.5).max(10.0) as usize;
            text(
                p,
                pos2(row.left() + check_w + 38.0, row.center().y - 11.0),
                &truncate(&entry.name, max_name_chars),
                font(16.0, 500),
                FOREGROUND,
            );
            let size = if entry.is_directory { "—".to_owned() } else { format_size(entry.size) };
            text(p, pos2(row.left() + check_w + name_w + 8.0, row.center().y - 9.0), &size, font(14.0, 400), MUTED);
            text(
                p,
                pos2(row.left() + check_w + name_w + size_w + 8.0, row.center().y - 9.0),
                &format_date(&entry.modified),
                font(14.0, 400),
                MUTED,
            );

            let act_icon = if entry.is_directory { Icon::ChevronRight } else { Icon::Download };
            let act_tip = if entry.is_directory { "Abrir pasta" } else { "Baixar arquivo" };
            let act_resp = icon_button(ui, p, act_btn, ui.scope_id().with(("tbl-act", i)), act_icon, MUTED, true, act_tip);

            if resp.double_clicked() && !entry.is_directory {
                play = Some((join_path(&self.path, &entry.name), entry.name.clone()));
            } else if resp.clicked() || act_resp.clicked() {
                if entry.is_directory {
                    navigate = Some(join_path(&self.path, &entry.name));
                } else {
                    download = Some((join_path(&self.path, &entry.name), entry.name.clone(), entry.size));
                }
            }
        }

        if let Some(path) = navigate {
            self.go(ui.ctx(), path);
        }
        if let Some((remote, name, size)) = download {
            self.start_download(ui.ctx(), remote, name, size);
        }
        if let Some((remote, name)) = play {
            self.open_player(ui.ctx(), remote, name);
        }
    }

    fn explorer_footer(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        p.rect_filled(rect, CornerRadius { nw: 0, ne: 0, sw: RADIUS_CARD, se: RADIUS_CARD }, SECONDARY_HALF);
        p.hline(rect.left()..=rect.right(), rect.top(), Stroke::new(1.0, BORDER_HALF));

        let (folders, files, bytes) = self.counts();
        let cy = rect.center().y;
        let mut x = rect.left() + 14.0;

        x += draw_badge(p, pos2(x, cy - 15.0), &folders.to_string(), "pastas", Icon::Folder) + 8.0;
        x += draw_badge(p, pos2(x, cy - 15.0), &files.to_string(), "arquivos", Icon::File) + 12.0;
        if bytes > 0 {
            text(p, pos2(x, cy - 8.0), &format_size(bytes), font(12.0, 500), MUTED);
        }

        // Ações de seleção à direita (download em lote ainda não existe no núcleo: botão desabilitado).
        let sel_count = self.selected.len();
        let mut rx = rect.right() - 14.0;
        let dl_w = 160.0;
        rx -= dl_w;
        let dl_rect = Rect::from_min_size(pos2(rx, cy - 18.0), vec2(dl_w, 36.0));
        let dl_tip = if sel_count > 0 {
            "Download em lote em breve — clique em um arquivo para baixar"
        } else {
            "Selecione itens (download em lote em breve)"
        };
        let _ = primary_button(ui, p, dl_rect, ui.scope_id().with("bulk-dl"), "Baixar selecionados", false, dl_tip);

        if sel_count > 0 {
            rx -= 8.0;
            let clr_w = 72.0;
            rx -= clr_w;
            let clr_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(clr_w, 32.0));
            if secondary_button(ui, p, clr_rect, ui.scope_id().with("bulk-clear"), "Limpar", true, "Limpar seleção").clicked() {
                self.selected.clear();
            }
            let sel_label = format!("{sel_count} selecionado(s)");
            let sw = text_width_p(p, &sel_label, font(12.0, 500));
            text(p, pos2(rx - sw - 12.0, cy - 8.0), &sel_label, font(12.0, 500), FOREGROUND);
        }
    }

    fn player_overlay(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some(player) = self.player.clone() else { return };
        if self.player_hidden || self.show_connect_modal() {
            return;
        }
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY);
        let card = Rect::from_center_size(
            full.center(),
            vec2((full.width() - 80.0).min(1000.0), (full.height() - 80.0).min(700.0)),
        );
        draw_panel(p, card, RADIUS_CARD);

        text(p, pos2(card.left() + 20.0, card.top() + 18.0), &truncate(&self.player_title, 70), font(18.0, 600), FOREGROUND);
        let close = Rect::from_min_size(pos2(card.right() - 48.0, card.top() + 12.0), vec2(32.0, 32.0));
        if icon_button(ui, p, close, ui.scope_id().with("player-close"), Icon::X, MUTED, true, "Fechar player").clicked() {
            if let Ok(pl) = player.lock() {
                pl.stop();
            }
            self.player_hidden = true;
            return;
        }

        let avail = Rect::from_min_max(
            pos2(card.left() + 16.0, card.top() + 56.0),
            pos2(card.right() - 16.0, card.bottom() - 72.0),
        );
        let (vw, vh) = if avail.width() / avail.height() > 16.0 / 9.0 {
            (avail.height() * 16.0 / 9.0, avail.height())
        } else {
            (avail.width(), avail.width() * 9.0 / 16.0)
        };
        let video = Rect::from_center_size(avail.center(), vec2(vw.max(1.0), vh.max(1.0)));
        p.rect_filled(video, CornerRadius::same(6), Color32::BLACK);

        let cb_player = player.clone();
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            if let Ok(mut pl) = cb_player.lock() {
                pl.render(painter.gl(), info);
            }
        });
        ui.painter().add(egui::PaintCallback { rect: video, callback: Arc::new(callback) });

        let (pos, dur, paused, err) = match player.lock() {
            Ok(pl) => (pl.time_pos(), pl.duration(), pl.paused(), pl.error.clone()),
            Err(_) => (0.0, 0.0, false, Some("player travado".to_owned())),
        };
        let cy = card.bottom() - 44.0;
        let pp = Rect::from_min_size(pos2(card.left() + 16.0, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(
            ui,
            p,
            pp,
            ui.scope_id().with("player-pause"),
            if paused { Icon::Play } else { Icon::Pause },
            FOREGROUND,
            true,
            if paused { "Reproduzir" } else { "Pausar" },
        )
        .clicked()
        {
            if let Ok(pl) = player.lock() {
                pl.toggle_pause();
            }
        }
        let time = format!("{} / {}", mmss(pos), mmss(dur));
        text(p, pos2(card.left() + 60.0, cy - 9.0), &time, font(12.0, 500), MUTED);
        let slider = Rect::from_min_size(pos2(card.left() + 170.0, cy - 12.0), vec2((card.width() - 250.0).max(80.0), 24.0));
        let mut value = pos as f32;
        let resp = ui.put(
            slider,
            egui::Slider::new(&mut value, 0.0..=dur.max(1.0) as f32).show_value(false),
        );
        if resp.changed() {
            if let Ok(pl) = player.lock() {
                pl.seek(value as f64);
            }
        }
        if let Some(e) = err {
            text(p, pos2(card.left() + 170.0, card.bottom() - 28.0), &truncate(&e, 80), font(11.0, 400), DESTRUCTIVE);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
    }

    fn transfer_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        draw_panel(p, rect, RADIUS_CARD);

        let header_h = 60.0;
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
        p.hline(header.left()..=header.right(), header.bottom(), Stroke::new(1.0, BORDER_HALF));

        let cy = header.center().y;
        icons::draw(
            p,
            Rect::from_min_size(pos2(header.left() + 16.0, cy - 9.0), vec2(18.0, 18.0)),
            Icon::Download,
            PRIMARY,
            2.0,
        );
        text(p, pos2(header.left() + 42.0, cy - 10.0), "Transferências", font(18.0, 600), FOREGROUND);

        // Botões de fila desabilitados (motor atual é sequencial, sem pausa/cancelar na UI).
        let cancel_r = Rect::from_min_size(pos2(header.right() - 44.0, cy - 16.0), vec2(32.0, 32.0));
        let pause_r = Rect::from_min_size(pos2(cancel_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let _ = icon_button(
            ui,
            p,
            pause_r,
            ui.scope_id().with("queue-pause"),
            Icon::Pause,
            MUTED,
            false,
            "Pausar fila (em breve)",
        );
        let _ = icon_button(
            ui,
            p,
            cancel_r,
            ui.scope_id().with("queue-cancel"),
            Icon::X,
            MUTED,
            false,
            "Cancelar fila (em breve)",
        );

        let list_rect = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max).shrink(12.0);
        let jobs = self.jobs.lock().map(|j| j.clone()).unwrap_or_default();

        if jobs.is_empty() {
            icons::draw(
                p,
                Rect::from_center_size(pos2(list_rect.center().x, list_rect.center().y - 22.0), vec2(28.0, 28.0)),
                Icon::Download,
                MUTED,
                2.0,
            );
            centered(p, list_rect.center().x, list_rect.center().y + 4.0, "Nenhuma transferência");
            let hint = "Clique em um arquivo para baixar";
            let hw = text_width_p(p, hint, font(12.0, 400));
            text(p, pos2(list_rect.center().x - hw / 2.0, list_rect.center().y + 28.0), hint, font(12.0, 400), MUTED);
            return;
        }

        let card_h = 68.0;
        let gap = 10.0;
        let total_h = jobs.len() as f32 * (card_h + gap);
        if ui.rect_contains_pointer(list_rect) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            let max_scroll = (total_h - list_rect.height()).max(0.0);
            self.transfer_scroll = (self.transfer_scroll - dy).clamp(0.0, max_scroll);
        }

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list_rect));
        let tp = &clipped;
        for (i, job) in jobs.iter().enumerate() {
            let y = list_rect.top() + i as f32 * (card_h + gap) - self.transfer_scroll;
            let card = Rect::from_min_size(pos2(list_rect.left(), y), vec2(list_rect.width(), card_h));
            if !list_rect.intersects(card) {
                continue;
            }
            p.rect_filled(card, CornerRadius::same(RADIUS_TABLE), SECONDARY_HALF);
            p.rect_stroke(card, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);

            let max_chars = ((card.width() - 72.0) / 7.5).max(12.0) as usize;
            text(tp, pos2(card.left() + 12.0, card.top() + 10.0), &truncate(&job.name, max_chars), font(13.0, 500), FOREGROUND);

            let pct = if job.total > 0 {
                (job.done.min(job.total) as f32 / job.total as f32 * 100.0).round() as u32
            } else {
                0
            };
            let (status_label, status_color, bar_color) = if job.cancelled {
                ("Cancelado".to_owned(), MUTED, MUTED)
            } else if job.waiting {
                ("Na fila".to_owned(), MUTED, MUTED)
            } else if let Some(e) = &job.error {
                (format!("Erro: {}", truncate(e, 24)), DESTRUCTIVE, DESTRUCTIVE)
            } else if job.total > 0 && job.done >= job.total {
                ("Concluído".to_owned(), SUCCESS, SUCCESS)
            } else {
                (format!("{pct}%"), MUTED, PRIMARY)
            };

            let sw = text_width_p(tp, &status_label, font(12.0, 500));
            text(tp, pos2(card.right() - 48.0 - sw, card.top() + 11.0), &status_label, font(12.0, 500), status_color);

            let dis_btn = Rect::from_min_size(pos2(card.right() - 40.0, card.top() + 6.0), vec2(32.0, 32.0));
            let active = !job.cancelled && job.error.is_none() && !(job.total > 0 && job.done >= job.total);
            if icon_button(
                ui,
                tp,
                dis_btn,
                ui.scope_id().with(("job-cancel", i)),
                Icon::X,
                MUTED,
                active,
                "Cancelar download",
            )
            .clicked()
            {
                job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }

            let bar = Rect::from_min_size(pos2(card.left() + 12.0, card.bottom() - 16.0), vec2(card.width() - 24.0, 4.0));
            tp.rect_filled(bar, CornerRadius::same(2), BORDER);
            if job.total > 0 {
                let frac = (job.done.min(job.total) as f32 / job.total as f32).clamp(0.0, 1.0);
                if frac > 0.0 {
                    tp.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * frac, 4.0)),
                        CornerRadius::same(2),
                        bar_color,
                    );
                }
            }
        }
    }

    fn connect_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY);
        let card = Rect::from_center_size(full.center(), vec2(440.0_f32.min(full.width() - 32.0), 240.0));
        draw_panel(p, card, RADIUS_CARD);

        let tile = Rect::from_min_size(card.min + vec2(28.0, 28.0), vec2(44.0, 44.0));
        gradient_rect(p, tile, RADIUS_TILE, PRIMARY, PRIMARY_70);
        icons::draw(p, Rect::from_center_size(tile.center(), vec2(22.0, 22.0)), Icon::Cloud, WHITE, 2.0);
        let mut bx = tile.right() + 12.0;
        bx += text(p, pos2(bx, tile.top() + 6.0), "Anitsu", font(24.0, 700), WHITE);
        text(p, pos2(bx, tile.top() + 6.0), " Cloud", font(24.0, 700), PRIMARY);

        match &self.phase {
            Phase::Loading => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Conectando ao acervo", font(20.0, 600), FOREGROUND);
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "Carregando sessão salva e listagem inicial…", font(14.0, 400), MUTED);
            }
            Phase::LoggingIn => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Aguardando autorização", font(20.0, 600), FOREGROUND);
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "Conclua o login com Discord no navegador.", font(14.0, 400), MUTED);
            }
            Phase::LoggedOut => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Entre para acessar o acervo", font(20.0, 600), FOREGROUND);
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "O login abre no navegador do sistema via Discord.", font(14.0, 400), MUTED);
                let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(200.0, 36.0));
                if primary_button(ui, p, btn, ui.scope_id().with("login"), "Entrar com Discord", true, "Abrir login no navegador").clicked() {
                    self.login_start(ui.ctx());
                }
            }
            Phase::Error(e) => {
                let err = e.clone();
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Falha na conexão", font(20.0, 600), FOREGROUND);
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), &truncate(&err, 48), font(14.0, 400), DESTRUCTIVE);
                let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(160.0, 36.0));
                if primary_button(ui, p, btn, ui.scope_id().with("retry"), "Tentar de novo", true, "Reconectar").clicked() {
                    self.load_start(ui.ctx());
                }
            }
            Phase::Ready => {}
        }
    }

    fn other_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, modal: Modal) {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY);
        let w = 480.0_f32.min(full.width() - 32.0);
        let h = match modal {
            Modal::Settings => 430.0,
            Modal::About => 320.0,
            Modal::FirstRun => 300.0,
        };
        let card = Rect::from_center_size(full.center(), vec2(w, h));
        draw_panel(p, card, RADIUS_CARD);

        let close_btn = Rect::from_min_size(pos2(card.right() - 48.0, card.top() + 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, close_btn, ui.scope_id().with("modal-close-x"), Icon::X, MUTED, true, "Fechar").clicked() {
            self.close_modal();
            return;
        }

        match modal {
            Modal::Settings => {
                text(p, pos2(card.left() + 24.0, card.top() + 20.0), "Configurações", font(20.0, 600), FOREGROUND);
                let mut y = card.top() + 64.0;

                text(p, pos2(card.left() + 24.0, y), "Destino dos downloads", font(13.0, 500), FOREGROUND);
                y += 22.0;
                let dest_box = Rect::from_min_size(pos2(card.left() + 24.0, y), vec2(card.width() - 48.0, 36.0));
                p.rect_filled(dest_box, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
                p.rect_stroke(dest_box, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);
                ui.put(
                    dest_box.shrink2(vec2(10.0, 7.0)),
                    egui::TextEdit::singleline(&mut self.settings.download_dir)
                        .frame(egui::Frame::NONE)
                        .font(font(13.0, 400))
                        .text_color(FOREGROUND),
                );
                y += 52.0;

                let col_w = (card.width() - 60.0) / 2.0;
                for (i, (label, value, min)) in [
                    ("Threads por arquivo", &mut self.settings.threads, 1u32),
                    ("Downloads simultâneos", &mut self.settings.concurrency, 1u32),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = card.left() + 24.0 + i as f32 * (col_w + 12.0);
                    text(p, pos2(x, y), label, font(13.0, 500), FOREGROUND);
                    let box_r = Rect::from_min_size(pos2(x, y + 22.0), vec2(col_w, 36.0));
                    p.rect_filled(box_r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
                    p.rect_stroke(box_r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);
                    text(p, pos2(box_r.left() + 12.0, box_r.center().y - 9.0), &value.to_string(), font(14.0, 500), FOREGROUND);
                    let minus = Rect::from_min_size(pos2(box_r.right() - 64.0, box_r.top() + 4.0), vec2(28.0, 28.0));
                    let plus = Rect::from_min_size(pos2(box_r.right() - 34.0, box_r.top() + 4.0), vec2(28.0, 28.0));
                    for (rect, sym, delta) in [(minus, "-", -1i32), (plus, "+", 1)] {
                        let resp = ui.interact(rect, ui.scope_id().with(("step", i, sym)), Sense::click());
                        if resp.hovered() {
                            p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED);
                        }
                        let sw = text_width_p(p, sym, font(14.0, 600));
                        text(p, pos2(rect.center().x - sw / 2.0, rect.center().y - 9.0), sym, font(14.0, 600), FOREGROUND);
                        if resp.clicked() {
                            *value = (*value as i32 + delta).clamp(min as i32, 4) as u32;
                        }
                    }
                }
                y += 70.0;

                text(p, pos2(card.left() + 24.0, y), "Tema", font(13.0, 500), FOREGROUND);
                text(p, pos2(card.right() - 90.0, y), "em breve", font(11.0, 500), MUTED);
                let thm_box = Rect::from_min_size(pos2(card.left() + 24.0, y + 22.0), vec2(card.width() - 48.0, 36.0));
                p.rect_filled(thm_box, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF);
                p.rect_stroke(thm_box, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);
                text(p, pos2(thm_box.left() + 12.0, thm_box.center().y - 8.0), "Anitsu Cloud (Escuro)", font(13.0, 400), MUTED);
                y += 66.0;

                if let Some(err) = &self.settings_error {
                    text(p, pos2(card.left() + 24.0, y), &truncate(err, 60), font(12.0, 400), DESTRUCTIVE);
                }

                let cancel_btn = Rect::from_min_size(pos2(card.right() - 236.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if secondary_button(ui, p, cancel_btn, ui.scope_id().with("settings-cancel"), "Cancelar", true, "Descartar").clicked() {
                    self.close_modal();
                }
                let save_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if primary_button(ui, p, save_btn, ui.scope_id().with("settings-save"), "Salvar", true, "Salvar preferências").clicked() {
                    self.save_settings();
                }
            }
            Modal::About => {
                let mut bx = card.left() + 24.0;
                bx += text(p, pos2(bx, card.top() + 20.0), "Anitsu", font(20.0, 700), WHITE);
                text(p, pos2(bx, card.top() + 20.0), " Cloud • AniGUI", font(20.0, 700), PRIMARY);
                text(p, pos2(card.left() + 24.0, card.top() + 48.0), &format!("Versão v{}", env!("CARGO_PKG_VERSION")), font(13.0, 500), MUTED);

                let box_r = Rect::from_min_size(pos2(card.left() + 24.0, card.top() + 80.0), vec2(card.width() - 48.0, 148.0));
                p.rect_filled(box_r, CornerRadius::same(RADIUS_TABLE), SECONDARY_HALF);
                p.rect_stroke(box_r, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);

                let lines = [
                    ("Créditos:", FOREGROUND, 600),
                    ("• Anitsu Cloud por Skap", MUTED, 400),
                    ("• AniGUI legado: Mahakali, ViniciusXL, ZLKing, KingVegeta", MUTED, 400),
                    ("• Projeto: https://nuvem.anitsu.moe", PRIMARY, 500),
                ];
                for (i, (line_str, col, wt)) in lines.iter().enumerate() {
                    text(p, pos2(box_r.left() + 14.0, box_r.top() + 14.0 + i as f32 * 26.0), line_str, font(13.0, *wt), *col);
                }
                let made_y = box_r.top() + 120.0;
                let mut mx = box_r.left() + 14.0;
                mx += text(p, pos2(mx, made_y), "Feito com ", font(12.0, 400), MUTED);
                icons::draw(p, Rect::from_min_size(pos2(mx + 2.0, made_y + 1.0), vec2(12.0, 12.0)), Icon::Heart, PRIMARY, 1.6);
                mx += 18.0;
                mx += text(p, pos2(mx, made_y), " por ", font(12.0, 400), MUTED);
                text(p, pos2(mx, made_y), "Skap", font(12.0, 600), FOREGROUND);

                let ok_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if primary_button(ui, p, ok_btn, ui.scope_id().with("about-ok"), "Fechar", true, "Fechar").clicked() {
                    self.modal = None;
                }
            }
            Modal::FirstRun => {
                text(p, pos2(card.left() + 24.0, card.top() + 20.0), "Bem-vindo ao AniGUI", font(20.0, 600), FOREGROUND);
                text(p, pos2(card.left() + 24.0, card.top() + 48.0), "Resumo rápido de como o app funciona:", font(13.0, 400), MUTED);

                let items = [
                    ("1. Login", "Autenticação OAuth via Discord; a sessão fica protegida no cofre do sistema."),
                    ("2. Destino", "Os arquivos são salvos na pasta Downloads\\AniGUI com nome único."),
                    ("3. Downloads", "Clique em um arquivo para baixar com retomada automática (.part)."),
                ];
                let mut y = card.top() + 84.0;
                for (title_s, desc_s) in items {
                    text(p, pos2(card.left() + 24.0, y), title_s, font(14.0, 600), PRIMARY);
                    text(p, pos2(card.left() + 24.0, y + 20.0), desc_s, font(12.0, 400), FOREGROUND);
                    y += 48.0;
                }

                let ok_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if primary_button(ui, p, ok_btn, ui.scope_id().with("firstrun-ok"), "Entendi", true, "Fechar").clicked() {
                    self.modal = None;
                }
            }
        }
    }
}

fn draw_panel(p: &egui::Painter, rect: Rect, radius: u8) {
    p.rect_filled(rect.translate(vec2(0.0, 2.0)), CornerRadius::same(radius), SHADOW);
    p.rect_filled(rect, CornerRadius::same(radius), SURFACE);
    p.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);
}

fn draw_focus_ring(p: &egui::Painter, rect: Rect, radius: u8, has_focus: bool) {
    if has_focus {
        p.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(3.0, PRIMARY_HALF), StrokeKind::Outside);
    }
}

fn icon_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    color: Color32,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    if enabled && resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED);
    }
    draw_focus_ring(p, rect, RADIUS_CONTROL, enabled && resp.has_focus());
    let draw_color = if !enabled {
        Color32::from_rgba_premultiplied(color.r() / 2, color.g() / 2, color.b() / 2, 128)
    } else if resp.hovered() {
        PRIMARY
    } else {
        color
    };
    icons::draw(p, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), icon, draw_color, 2.0);
    resp
}

fn primary_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    label: &str,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    let bg = if !enabled {
        PRIMARY_HALF
    } else if resp.hovered() {
        PRIMARY_HOVER
    } else {
        PRIMARY
    };
    let fg = if enabled {
        WHITE
    } else {
        Color32::from_rgba_premultiplied(128, 128, 128, 128)
    };
    p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    draw_focus_ring(p, rect, RADIUS_CONTROL, enabled && resp.has_focus());
    let tw = text_width_p(p, label, font(14.0, 500));
    text(p, pos2(rect.center().x - tw / 2.0, rect.center().y - 9.0), label, font(14.0, 500), fg);
    resp
}

fn secondary_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    label: &str,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    let bg = if enabled && resp.hovered() {
        SURFACE_ELEVATED
    } else {
        SECONDARY_HALF
    };
    p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    p.rect_stroke(rect, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF), StrokeKind::Inside);
    draw_focus_ring(p, rect, RADIUS_CONTROL, enabled && resp.has_focus());
    let tw = text_width_p(p, label, font(14.0, 500));
    text(
        p,
        pos2(rect.center().x - tw / 2.0, rect.center().y - 9.0),
        label,
        font(14.0, 500),
        if enabled { FOREGROUND } else { MUTED },
    );
    resp
}

fn draw_badge(p: &egui::Painter, pos: Pos2, count: &str, label: &str, icon: Icon) -> f32 {
    let w = 12.0 + 12.0 + 6.0 + text_width_p(p, count, font(12.0, 600)) + 4.0 + text_width_p(p, label, font(12.0, 500)) + 12.0;
    let r = Rect::from_min_size(pos, vec2(w, 30.0));
    p.rect_filled(r, CornerRadius::same(15), SURFACE_ELEVATED);
    icons::draw(
        p,
        Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 6.0), vec2(12.0, 12.0)),
        icon,
        MUTED,
        1.6,
    );
    let tx = r.left() + 12.0 + 12.0 + 6.0;
    let cw = text(p, pos2(tx, r.center().y - 8.0), count, font(12.0, 600), FOREGROUND);
    text(p, pos2(tx + cw + 4.0, r.center().y - 8.0), label, font(12.0, 500), MUTED);
    w
}

fn draw_checkbox(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    hit: Rect,
    visual: Rect,
    id: egui::Id,
    checked: bool,
) -> bool {
    let resp = ui.interact(hit, id, Sense::click());
    draw_focus_ring(p, visual, RADIUS_CHECKBOX, resp.has_focus());
    let _ = checked;
    resp.clicked()
}

fn paint_checkbox(p: &egui::Painter, visual: Rect, checked: bool) {
    if checked {
        p.rect_filled(visual, CornerRadius::same(RADIUS_CHECKBOX), PRIMARY);
        icons::draw(p, Rect::from_center_size(visual.center(), vec2(14.0, 14.0)), Icon::Check, WHITE, 2.2);
    } else {
        p.rect_filled(visual, CornerRadius::same(RADIUS_CHECKBOX), SURFACE);
        p.rect_stroke(visual, CornerRadius::same(RADIUS_CHECKBOX), Stroke::new(2.0, BORDER), StrokeKind::Inside);
    }
}

fn load_saved() -> Result<Option<Value>, String> {
    let Some(raw) = vault::load()? else { return Ok(None) };
    let session: Value = serde_json::from_str(&raw).map_err(|e| format!("sessão salva inválida: {e}"))?;
    Ok(Some(session))
}

fn session_client(session: Value) -> Result<(Value, anitsu::Client), String> {
    let session = if auth::needs_refresh(&session, auth::now()) {
        let refreshed = auth::refresh(&session).map_err(|e| e.to_string())?;
        if let Ok(text) = serde_json::to_string(&refreshed) {
            let _ = vault::save(&text);
        }
        refreshed
    } else {
        session
    };
    let cookie = auth::cookie_from_session(&session).map_err(|e| e.to_string())?;
    let client = anitsu::Client::new(anitsu::DEFAULT_BASE, &cookie).map_err(|e| e.to_string())?;
    Ok((session, client))
}

fn demo_listing() -> DirectoryListing {
    let entry = |name: &str, date: &str| FileInfo {
        name: name.to_owned(),
        is_directory: true,
        size: 0,
        modified: date.to_owned(),
        extension: None,
    };
    DirectoryListing {
        path: String::new(),
        parent: None,
        files: vec![
            entry("[#Temp]", "2026-09-15T20:35:28"),
            entry("AniGUI (Downloader Oficial)", "2026-10-13T20:09:42"),
            entry("Animes", "2026-11-16T10:00:00"),
            entry("Desenhos", "2026-05-25T10:00:00"),
            entry("Doramas", "2026-04-28T10:00:00"),
            entry("Mangás", "2026-10-12T10:00:00"),
            entry("OSTs", "2026-07-21T10:00:00"),
        ],
    }
}

fn remote_url(path: &str) -> String {
    let mut url = url::Url::parse("https://nuvem.anitsu.moe/api/download").expect("URL fixa");
    url.query_pairs_mut().append_pair("path", path);
    url.to_string()
}

fn mmss(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn join_path(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_owned()
    } else {
        format!("{base}/{name}")
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn downloads_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    base.join("AniGUI")
}

fn acquire(gate: &Gate, max: usize) {
    let (count, cv) = &**gate;
    let mut active = count.lock().unwrap();
    while *active >= max.max(1) {
        active = cv.wait(active).unwrap();
    }
    *active += 1;
}

fn release(gate: &Gate) {
    let (count, cv) = &**gate;
    let mut active = count.lock().unwrap();
    *active = active.saturating_sub(1);
    cv.notify_one();
}

fn clear_parallel_parts(dest: &std::path::Path, ranges: usize) {
    for i in 0..ranges.max(1) {
        let mut os = dest.as_os_str().to_owned();
        os.push(format!(".part.{i}"));
        let _ = std::fs::remove_file(std::path::PathBuf::from(os));
    }
    let mut joined = dest.as_os_str().to_owned();
    joined.push(".part.final");
    let _ = std::fs::remove_file(std::path::PathBuf::from(joined));
}

fn unique_dest(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("arquivo");
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    for n in 1..1000 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    candidate
}

fn format_date(s: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let date = s.get(0..10).unwrap_or(s);
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<usize>(),
            parts[2].parse::<u32>(),
        ) {
            if (1..=12).contains(&m) {
                return format!("{} {}, {}", MONTHS[m - 1], d, y);
            }
        }
    }
    s.to_owned()
}

fn format_size(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = bytes as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < units.len() {
        v /= 1024.0;
        i += 1;
    }
    if v >= 10.0 {
        format!("{v:.0} {}", units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

fn centered(p: &egui::Painter, cx: f32, y: f32, msg: &str) {
    let w = text_width_p(p, msg, font(16.0, 400));
    text(p, pos2(cx - w / 2.0, y), msg, font(16.0, 400), MUTED);
}

fn gradient_rect(p: &egui::Painter, r: Rect, radius: u8, from: Color32, to: Color32) {
    let blend = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
    let mid = Color32::from_rgba_premultiplied(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
        255,
    );
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), from);
    mesh.colored_vertex(r.right_top(), mid);
    mesh.colored_vertex(r.right_bottom(), to);
    mesh.colored_vertex(r.left_bottom(), mid);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 3, 0);
    let shape = egui::Shape::mesh(mesh);
    let clip = p.clip_rect();
    p.with_clip_rect(clip.intersect(r)).add(shape);
    let _ = radius;
}

fn text(p: &egui::Painter, pos: Pos2, s: &str, f: FontId, color: Color32) -> f32 {
    let galley = p.layout_no_wrap(s.to_owned(), f, color);
    let w = galley.size().x;
    p.galley(pos, galley, color);
    w
}

fn text_width_p(p: &egui::Painter, s: &str, f: FontId) -> f32 {
    p.layout_no_wrap(s.to_owned(), f, Color32::WHITE).size().x
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll(ui.ctx());

        if matches!(self.phase, Phase::Ready)
            && !self.query.trim().is_empty()
            && self.query != self.last_query
            && ui.input(|i| i.time) >= self.search_at
            && self.rx.is_none()
        {
            self.last_query = self.query.clone();
            self.run_search(ui.ctx());
        }

        self.canvas(ui);

        if let Some(left) = self.frames_left.as_mut() {
            if *left == 8 && !self.screenshot_sent {
                self.screenshot_sent = true;
                if std::env::var_os("ANIGUI_SCREENSHOT").is_some() {
                    let cb = egui::ScreenshotCallback::new(|img| {
                        if let Some(path) = std::env::var_os("ANIGUI_SCREENSHOT") {
                            let mut rgba = Vec::with_capacity(img.width() * img.height() * 4);
                            for px in &img.pixels {
                                rgba.extend_from_slice(&px.to_array());
                            }
                            let (w, h) = (img.width() as u32, img.height() as u32);
                            if let Err(e) = image::save_buffer(&path, &rgba, w, h, image::ExtendedColorType::Rgba8) {
                                eprintln!("screenshot falhou: {e}");
                            }
                        }
                    });
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
                }
            }
            if *left == 0 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                *left -= 1;
                ui.ctx().request_repaint();
            }
        }
    }
}

fn columns_for_width(width: f32) -> usize {
    if width >= 1024.0 {
        3
    } else if width >= 640.0 {
        2
    } else {
        1
    }
}

fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).cloned()
}

fn value_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for key in path {
        cur = cur.get(*key)?;
    }
    cur.as_str()
}

fn display_name(session: &Value) -> String {
    for path in [
        &["user", "user_metadata", "full_name"][..],
        &["user", "user_metadata", "name"][..],
        &["user", "user_metadata", "preferred_username"][..],
        &["user", "user_metadata", "custom_claims", "global_name"][..],
        &["user", "email"][..],
    ] {
        if let Some(v) = value_at(session, path) {
            if !v.is_empty() {
                return v.to_owned();
            }
        }
    }
    "Conta".to_owned()
}

fn avatar_url(session: &Value) -> Option<String> {
    for path in [
        &["user", "user_metadata", "avatar_url"][..],
        &["user", "user_metadata", "picture"][..],
        &["user", "identities", "0", "identity_data", "avatar_url"][..],
    ] {
        if let Some(v) = value_at(session, path) {
            if v.starts_with("https://") {
                return Some(v.to_owned());
            }
        }
    }
    None
}

fn fetch_avatar(session: &Value) -> Option<Vec<u8>> {
    let url = avatar_url(session)?;
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("AniGUI/0.1")
        .build()
        .ok()?;
    let resp = http.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?.to_vec();
    (bytes.len() <= 2_000_000).then_some(bytes)
}

fn decode_avatar(ctx: &egui::Context, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut pixels = img.into_raw();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let dx = x as f32 - 31.5;
            let dy = y as f32 - 31.5;
            if dx * dx + dy * dy > 31.5 * 31.5 {
                pixels[((y * 64 + x) * 4 + 3) as usize] = 0;
            }
        }
    }
    let color = egui::ColorImage::from_rgba_unmultiplied([64, 64], &pixels);
    Some(ctx.load_texture("avatar", color, egui::TextureOptions::LINEAR))
}

fn refresh_cmd() -> eframe::Result<()> {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    match auth::refresh(&session) {
        Ok(new) => {
            if let Ok(text) = serde_json::to_string(&new) {
                let _ = vault::save(&text);
            }
            match session_client(new) {
                Ok((_, client)) => match client.list("") {
                    Ok(l) => println!("REFRESH_OK folders={} files={}", l.files.iter().filter(|f| f.is_directory).count(), l.files.iter().filter(|f| !f.is_directory).count()),
                    Err(e) => println!("REFRESH_OK_LIST_ERRO={e}"),
                },
                Err(e) => println!("REFRESH_SESSAO_ERRO={e}"),
            }
        }
        Err(e) => {
            eprintln!("FALHOU refresh: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn session_or_exit() -> (Value, anitsu::Client) {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    }
}

fn find_cmd(q: String) -> eframe::Result<()> {
    let (_, client) = session_or_exit();
    match client.search(&q) {
        Ok(s) => {
            for r in s.results {
                println!("{}\t{}\t{}", r.kind, r.name, r.path);
            }
        }
        Err(e) => {
            eprintln!("FALHOU busca: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn ls_cmd(path: String) -> eframe::Result<()> {
    let (_, client) = session_or_exit();
    match client.list(&path) {
        Ok(l) => {
            for f in l.files.iter().take(200) {
                println!(
                    "{}\t{}\t{}",
                    if f.is_directory { "D" } else { "F" },
                    f.size,
                    f.name
                );
            }
        }
        Err(e) => {
            eprintln!("FALHOU listagem: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn dl_cmd(path: String, resume: bool, stop_at: Option<u64>, ranges: u32) -> eframe::Result<()> {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let (_, client) = session_or_exit();
    let name = path.rsplit('/').next().unwrap_or("arquivo");
    let dir = std::env::temp_dir().join("anigui-dl-test");
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join(name);
    if !resume {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(format!("{}.part", dest.display()));
        for i in 0..8 {
            let _ = std::fs::remove_file(format!("{}.part.{i}", dest.display()));
        }
        let _ = std::fs::remove_file(format!("{}.part.final", dest.display()));
    }
    println!("DEST={} ranges={ranges} resume={resume}", dest.display());

    let cancel = AtomicBool::new(false);
    let done_now = AtomicU64::new(0);
    let pct_last = AtomicU64::new(0);
    let mut report = |done: u64, total: u64| {
        done_now.store(done, Ordering::Relaxed);
        if let Some(limit) = stop_at {
            if done >= limit {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        let pct = if total == 0 { 0 } else { done * 100 / total };
        if pct >= pct_last.load(Ordering::Relaxed) + 5 {
            pct_last.store(pct, Ordering::Relaxed);
            println!("{pct}% {done}/{total}");
        }
    };
    let started = std::time::Instant::now();
    let mut result: Result<u64, anitsu::Error>;
    if ranges > 1 {
        let cb: &(dyn Fn(u64, u64) + Send + Sync) = &report;
        result = client.download_parallel(&path, &dest, ranges, cb, &cancel);
        if matches!(result, Err(anitsu::Error::RangeIgnored)) {
            clear_parallel_parts(&dest, ranges as usize);
            result = client.download(&path, &dest, &mut report, &cancel);
        }
    } else {
        result = client.download(&path, &dest, &mut report, &cancel);
    }
    match result {
        Ok(bytes) => {
            let secs = started.elapsed().as_secs_f32().max(0.001);
            println!(
                "DL_OK bytes={bytes} segundos={secs:.1} MBps={:.1} arquivo={}",
                bytes as f32 / 1_048_576.0 / secs,
                dest.display()
            );
        }
        Err(anitsu::Error::Cancelled) => {
            println!("CANCELLED bytes={} arquivo={}", done_now.load(Ordering::Relaxed), dest.display());
        }
        Err(e) => {
            eprintln!("FALHOU download: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

/// Verificação ao vivo usando a sessão do cofre: listagem, subpasta e probe de download.
fn live_data() -> eframe::Result<()> {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    let (_, client) = match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    };
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!("ROOT_OK folders={folders} files={} path={:?}", l.files.len() - folders, l.path);
        }
        Err(e) => {
            eprintln!("FALHOU root: {e}");
            std::process::exit(1);
        }
    }
    match client.list("Animes") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!("SUBDIR_OK path={:?} folders={folders} files={}", l.path, l.files.len() - folders);
        }
        Err(e) => eprintln!("FALHOU subdir: {e}"),
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    match client.probe("AniGUI (Downloader Oficial)/AniGUI-v3.4.1.7z") {
        Ok(p) => println!("PROBE_OK total={} partial={}", p.total, p.partial),
        Err(e) => eprintln!("FALHOU probe: {e}"),
    }
    Ok(())
}

/// Smoke de rede sem sessão: contrato publicado e exigência de autenticação.
fn net_check() -> eframe::Result<()> {
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("AniGUI/0.1")
        .build()
        .expect("cliente");
    match http.get("https://nuvem.anitsu.moe/api/openapi.json").send() {
        Ok(r) => {
            let status = r.status().as_u16();
            let body: Value = r.json().unwrap_or(Value::Null);
            let paths = body["paths"].as_object().map(|p| p.len()).unwrap_or(0);
            println!("OPENAPI status={status} paths={paths}");
        }
        Err(e) => println!("OPENAPI erro={e}"),
    }
    match http.get("https://nuvem.anitsu.moe/api/files").send() {
        Ok(r) => println!("FILES_SEM_COOKIE status={}", r.status().as_u16()),
        Err(e) => println!("FILES_SEM_COOKIE erro={e}"),
    }
    Ok(())
}

/// Verificação ao vivo: login PKCE, listagem e busca. Não imprime tokens nem nomes do acervo.
fn live_check() -> eframe::Result<()> {
    use std::io::Write;
    let session = match auth::login_with_opener(|url| {
        println!("AUTH_URL={url}");
        let _ = std::io::stdout().flush();
        Ok(())
    }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FALHOU login: {e}");
            std::process::exit(1);
        }
    };
    if let Ok(text) = serde_json::to_string(&session) {
        match vault::save(&text) {
            Ok(()) => println!("VAULT_OK"),
            Err(e) => println!("VAULT_ERRO={e}"),
        }
    }
    let (_, client) = match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    };
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!("LIST_OK folders={folders} files={} path={:?}", l.files.len() - folders, l.path);
        }
        Err(e) => {
            eprintln!("FALHOU list: {e}");
            std::process::exit(1);
        }
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--refresh") {
        return refresh_cmd();
    }
    if let Some(q) = arg_value(&args, "--find") {
        return find_cmd(q);
    }
    if let Some(p) = arg_value(&args, "--ls") {
        return ls_cmd(p);
    }
    if let Some(p) = arg_value(&args, "--dl") {
        let resume = args.iter().any(|a| a == "--resume");
        let stop_at = arg_value(&args, "--stop-at").and_then(|v| v.parse::<u64>().ok());
        let ranges = arg_value(&args, "--ranges").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
        return dl_cmd(p, resume, stop_at, ranges);
    }
    if args.iter().any(|a| a == "--live-data") {
        return live_data();
    }
    if args.iter().any(|a| a == "--net-check") {
        return net_check();
    }
    if args.iter().any(|a| a == "--login-live") {
        return live_check();
    }
    let smoke = args.iter().any(|a| a == "--smoke");
    let demo = args.iter().any(|a| a == "--demo");
    let view = if args.iter().any(|a| a == "--list") { View::List } else { View::Grid };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1296.0, 886.0])
            .with_min_inner_size([720.0, 560.0])
            .with_title("AniGUI"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "AniGUI",
        options,
        Box::new(move |cc| {
            let frames = if demo { 12 } else { 420 };
            Ok(Box::new(App::new(cc, smoke.then_some(frames), view, demo)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_columns_follow_measured_breakpoints() {
        assert_eq!(columns_for_width(600.0), 1);
        assert_eq!(columns_for_width(639.9), 1);
        assert_eq!(columns_for_width(640.0), 2);
        assert_eq!(columns_for_width(1023.9), 2);
        assert_eq!(columns_for_width(1024.0), 3);
    }

    #[test]
    fn joins_remote_paths_without_double_slash() {
        assert_eq!(join_path("", "Animes"), "Animes");
        assert_eq!(join_path("Animes", "Naruto"), "Animes/Naruto");
    }

    #[test]
    fn formats_dates_and_sizes() {
        assert_eq!(format_date("2026-09-15T20:35:28.302036"), "Sep 15, 2026");
        assert_eq!(format_date("lixo"), "lixo");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(52_921_308), "50 MB");
        assert_eq!(format_size(1_048_576), "1.0 MB");
    }
}
