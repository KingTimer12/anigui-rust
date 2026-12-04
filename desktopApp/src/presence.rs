//! Discord Rich Presence: thread própria, sem travar a UI. Discord fechado = tenta de novo depois.

use discordipc::activity::{Activity, ActivityType, Assets, Timestamps};
use discordipc::packet::Packet;
use discordipc::Client;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Key do asset em Rich Presence > Art Assets no Developer Portal.
const LARGE_IMAGE: &str = "anigui_512x512";

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Idle,
    /// `start` = unix seg. em que o vídeo "começou" (agora - posição); None se pausado.
    Watching { title: String, start: Option<i64>, audio: bool },
    Reading { title: String, page: usize, pages: usize },
}

pub struct Presence {
    tx: Sender<State>,
    last: Option<State>,
}

impl Presence {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("discord-rpc".into()).spawn(move || run(rx));
        Self { tx, last: None }
    }

    /// Chamado todo frame; só envia quando muda (start tolera 3 s de deriva).
    pub fn update(&mut self, state: State) {
        if let Some(last) = &self.last {
            let same = match (last, &state) {
                (
                    State::Watching { title: a, start: Some(sa), audio: x },
                    State::Watching { title: b, start: Some(sb), audio: y },
                ) => a == b && x == y && (sa - sb).abs() <= 3,
                _ => last == &state,
            };
            if same {
                return;
            }
        }
        self.last = Some(state.clone());
        let _ = self.tx.send(state);
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn clip(s: &str) -> String {
    // Discord exige 2..=128 caracteres.
    let mut out: String = s.chars().take(120).collect();
    if out.chars().count() < 2 {
        out.push_str("  ");
    }
    out
}

fn activity(state: &State, idle_since: i64) -> Activity {
    let assets = Assets::new().large_image(LARGE_IMAGE, Some("AniGui"));
    match state {
        State::Idle => Activity::new()
            .details("Navegando no catálogo")
            .timestamps(Timestamps::new().start(idle_since))
            .assets(assets),
        State::Watching { title, start, audio } => {
            let mut a = Activity::new()
                .kind(if *audio { ActivityType::Listening } else { ActivityType::Watching })
                .details(clip(title))
                .state(match (start, audio) {
                    (None, _) => "Pausado",
                    (_, true) => "Ouvindo",
                    _ => "Assistindo",
                })
                .assets(assets);
            if let Some(s) = start {
                a = a.timestamps(Timestamps::new().start(*s));
            }
            a
        }
        State::Reading { title, page, pages } => {
            let state = if *pages > 0 { format!("Página {} de {}", page + 1, pages) } else { "Abrindo...".into() };
            Activity::new().details(clip(title)).state(state).assets(assets)
        }
    }
}

fn run(rx: Receiver<State>) {
    // Sem ID no client.config.json: presence desligado (só esvazia a fila).
    let id = crate::config::discord_client_id().to_string();
    if id.is_empty() {
        while rx.recv().is_ok() {}
        return;
    }
    let mut client: Option<Client<discordipc::InnerClient>> = None;
    let mut pending: Option<State> = Some(State::Idle);
    let mut idle_since = now();
    let mut last_sent: Option<State> = None;
    let mut retry_at = Instant::now();
    loop {
        // Junta rajadas: fica só com o último estado (limite do Discord: 5 updates / 20 s).
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(s) => pending = Some(s),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Ok(s) = rx.try_recv() {
            pending = Some(s);
        }
        let Some(state) = pending.clone() else { continue };
        if client.is_none() {
            if Instant::now() < retry_at {
                continue;
            }
            let c = Client::new_simple(id.clone());
            match c.connect_and_wait().map(|p| p.filter()) {
                Ok(Ok(_)) => client = Some(c),
                _ => {
                    retry_at = Instant::now() + Duration::from_secs(20);
                    continue;
                }
            }
        }
        let c = client.as_ref().unwrap();
        if state == State::Idle && last_sent.as_ref().is_some_and(|l| *l != State::Idle) {
            idle_since = now();
        }
        let packet = Packet::new_activity(Some(&activity(&state, idle_since)), None);
        match c.send_and_wait(packet) {
            Ok(_) => {
                pending = None;
                last_sent = Some(state);
                std::thread::sleep(Duration::from_secs(4));
            }
            Err(_) => {
                let _ = c.disconnect();
                client = None;
                retry_at = Instant::now() + Duration::from_secs(5);
            }
        }
    }
    if let Some(c) = client {
        let _ = c.disconnect();
    }
}
