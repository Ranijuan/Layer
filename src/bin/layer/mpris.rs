//! Los atajos y el escritorio envían órdenes a la cola de Layer, no al único
//! archivo que mpv tiene cargado. No se toma el nombre de otro proceso mpv.
use super::*;
use std::io::{Read, Write};
use std::os::{
    linux::net::SocketAddrExt,
    unix::{
        fs::MetadataExt,
        net::{SocketAddr, UnixListener, UnixStream},
    },
};
use zbus::blocking::{connection::Builder, Connection};
use zbus::zvariant::{ObjectPath, Value as Variant};

// playerctl -p mpv también reconoce la instancia mpv.layer.
const NAME: &str = "org.mpris.MediaPlayer2.mpv.layer";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

// Si no hay D-Bus, el lanzador aún puede recuperar y cerrar la sesión.
// El canal abstracto desaparece con el proceso y se identifica por su candado.
fn local_address() -> std::io::Result<SocketAddr> {
    let lock = fs::metadata(layer_lock_path())?;
    SocketAddr::from_abstract_name(format!("layer-{}-{}", lock.dev(), lock.ino()))
}

pub(crate) fn request(method: &str) -> zbus::Result<()> {
    let local = local_address()
        .and_then(|addr| UnixStream::connect_addr(&addr))
        .ok()
        .filter(|channel| {
            rustix::net::sockopt::socket_peercred(channel)
                .is_ok_and(|cred| cred.uid == rustix::process::geteuid())
        });
    if let Some(mut channel) = local {
        channel.write_all(if method == "Quit" { b"Q" } else { b"R" })?;
    } else {
        Connection::session()?.call_method(Some(NAME), PATH, Some(ROOT), method, &())?;
    }
    Ok(())
}

pub(super) enum Action {
    Next,
    Previous,
    Toggle,
    Play,
    Pause,
    Stop,
    Volume(f32),
    Raise,
    Quit,
}

type Properties = HashMap<&'static str, Variant<'static>>;

struct State {
    window: Option<egui::Context>,
    status: &'static str,
    title: String,
    generation: u64,
    duration: i64,
    position: i64,
    next: bool,
    previous: bool,
    volume: f32,
    pending_volume: Option<f32>,
}

impl State {
    fn read(player: &Player) -> Self {
        let queue = &player.mixer.queue;
        let playing = player.playing_flag.load(Ordering::Acquire);
        let status = if !player.mixer.active {
            "Stopped"
        } else if playing {
            "Playing"
        } else {
            "Paused"
        };
        let title = if let Some(stream) = &player.online.stream {
            online::track_name(&stream.track)
        } else {
            player.now.lock().unwrap().clone()
        };
        let duration = *player.length.lock().unwrap();
        Self {
            window: None,
            status,
            title,
            generation: player.mixer.engine.generation,
            duration: (duration * 1e6) as i64,
            position: (player.estimated_pos(playing) * 1e6) as i64,
            next: queue.next_index() < queue.tracks.len(),
            previous: queue.current.is_some_and(|i| i > 0),
            volume: player.volume,
            pending_volume: None,
        }
    }

    fn metadata(&self) -> Properties {
        let mut props = Properties::new();
        if !self.title.is_empty() {
            let path = format!("/org/mpris/MediaPlayer2/Track/{}", self.generation);
            props.insert("mpris:trackid", ObjectPath::try_from(path).unwrap().into());
            props.insert("mpris:length", self.duration.into());
            if let Some((artist, title)) = self.title.split_once(" - ") {
                props.insert("xesam:artist", vec![artist.to_owned()].into());
                props.insert("xesam:title", title.to_owned().into());
            } else {
                props.insert("xesam:title", self.title.clone().into());
            }
        }
        props
    }
}

#[derive(Clone)]
struct Remote {
    tx: mpsc::Sender<Action>,
    state: Arc<Mutex<State>>,
}
impl Remote {
    fn listen_local(self) -> std::io::Result<()> {
        let listener = UnixListener::bind_addr(&local_address()?)?;
        thread::Builder::new()
            .name("layer-local".into())
            .spawn(move || {
                for mut stream in listener.incoming().map_while(Result::ok) {
                    if !rustix::net::sockopt::socket_peercred(&stream)
                        .is_ok_and(|cred| cred.uid == rustix::process::geteuid())
                        || stream
                            .set_read_timeout(Some(Duration::from_millis(200)))
                            .is_err()
                    {
                        continue;
                    }
                    let mut command = [0];
                    if stream.read_exact(&mut command).is_ok() {
                        match command[0] {
                            b'R' => self.send(Action::Raise),
                            b'Q' => self.send(Action::Quit),
                            _ => (),
                        }
                    }
                }
            })?;
        Ok(())
    }

    fn send(&self, action: Action) {
        let _ = self.tx.send(action);
        let ctx = self.state.lock().unwrap().window.clone();
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    }
}

struct Root(Remote);
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        self.0.send(Action::Raise);
    }
    fn quit(&self) {
        self.0.send(Action::Quit);
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Layer"
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "layer"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec![]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![]
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Remote {
    fn next(&self) {
        self.send(Action::Next);
    }
    fn previous(&self) {
        self.send(Action::Previous);
    }
    fn play_pause(&self) {
        self.send(Action::Toggle);
    }
    fn play(&self) {
        self.send(Action::Play);
    }
    fn pause(&self) {
        self.send(Action::Pause);
    }
    fn stop(&self) {
        self.send(Action::Stop);
    }
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        self.state.lock().unwrap().status
    }
    #[zbus(property)]
    fn metadata(&self) -> Properties {
        self.state.lock().unwrap().metadata()
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.state.lock().unwrap().position
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        let state = self.state.lock().unwrap();
        state.pending_volume.unwrap_or(state.volume) as f64
    }
    #[zbus(property)]
    fn set_volume(&mut self, value: f64) -> zbus::fdo::Result<()> {
        if !value.is_finite() {
            return Err(zbus::fdo::Error::InvalidArgs("Volumen inválido".into()));
        }
        let volume = value.clamp(0., 1.) as f32;
        // Una repetición del teclado puede leer el nivel antes del próximo frame.
        self.state.lock().unwrap().pending_volume = Some(volume);
        self.send(Action::Volume(volume));
        Ok(())
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.state.lock().unwrap().next
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.state.lock().unwrap().previous
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
}

pub(super) struct Controls {
    bus: Option<Connection>,
    state: Arc<Mutex<State>>,
    pub(super) receiver: mpsc::Receiver<Action>,
}
impl Controls {
    pub(super) fn start(player: &Player) -> zbus::Result<Self> {
        let (tx, receiver) = mpsc::channel();
        let state = Arc::new(Mutex::new(State::read(player)));
        let remote = Remote {
            tx,
            state: state.clone(),
        };
        let connect = || {
            Builder::session()?
                .serve_at(PATH, Root(remote.clone()))?
                .serve_at(PATH, remote.clone())?
                .name(NAME)?
                .build()
        };
        let bus = match connect() {
            Ok(connection) => Some(connection),
            Err(error) => {
                log_line(&format!("Sin teclas multimedia por D-Bus: {error}"));
                None
            }
        };
        // El lanzador debe seguir funcionando si se reinicia el bus de sesión.
        if let Err(error) = remote.listen_local() {
            if bus.is_none() {
                return Err(error.into());
            }
            log_line(&format!("Sin canal local de Layer: {error}"));
        }
        Ok(Self {
            bus,
            state,
            receiver,
        })
    }

    pub(super) fn set_window(&self, window: Option<egui::Context>) {
        self.state.lock().unwrap().window = window;
    }

    pub(super) fn publish(&self, player: &Player) {
        let Some(bus) = &self.bus else { return };
        let mut new = State::read(player);
        let mut old = self.state.lock().unwrap();
        let mut changed = Properties::new();
        if old.status != new.status {
            changed.insert("PlaybackStatus", new.status.into());
        }
        if old.title != new.title
            || old.generation != new.generation
            || old.duration != new.duration
        {
            changed.insert("Metadata", new.metadata().into());
        }
        if old.next != new.next {
            changed.insert("CanGoNext", new.next.into());
        }
        if old.previous != new.previous {
            changed.insert("CanGoPrevious", new.previous.into());
        }
        if old.pending_volume.is_none() && old.volume != new.volume {
            changed.insert("Volume", (new.volume as f64).into());
        }
        new.pending_volume = old.pending_volume.filter(|v| *v != new.volume);
        new.window = old.window.take();
        *old = new;
        drop(old);
        if !changed.is_empty() {
            let _ = bus.emit_signal(
                None::<&str>,
                PATH,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                &(PLAYER, changed, Vec::<&str>::new()),
            );
        }
    }
}
