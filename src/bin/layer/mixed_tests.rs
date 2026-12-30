//! Pruebas con un HOME temporal, sin acceso al socket del usuario y con salida nula.
use super::*;
use queue::Item;
fn tick(player: &mut Player, ctx: &egui::Context, secs: u64, condition: impl Fn(&Player) -> bool) {
    let start = Instant::now();
    loop {
        player.poll_online(ctx);
        if condition(player) {
            return;
        }
        assert!(
            start.elapsed().as_secs() < secs,
            "Tiempo agotado · {} · {:?} · activo={} · cargando={} · {}",
            player.mixer.notice,
            player.mixer.queue.current,
            player.mixer.active,
            player.mixer.loading,
            player.position.lock().unwrap()
        );
        thread::sleep(Duration::from_millis(40));
    }
}
fn mpv_pid() -> u32 {
    use std::io::{BufRead, BufReader, Write};
    let mut ipc = playback::IpcStream::connect(&mpv_socket()).unwrap();
    ipc.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    ipc.write_all(b"{\"command\":[\"get_property\",\"pid\"],\"request_id\":17}\n")
        .unwrap();
    for line in BufReader::new(ipc).lines().map_while(Result::ok) {
        let res: Value = serde_json::from_str(&line).unwrap();
        if res["request_id"] == 17 {
            return res["data"].as_u64().unwrap() as u32;
        }
    }
    panic!("mpv no indicó su PID")
}
fn playing(p: &Player) -> bool {
    p.playing_flag.load(Ordering::Acquire) && *p.position.lock().unwrap() > 0.
}
#[test]
#[ignore = "Requiere HOME aislado con dos MP3, mpv, yt-dlp y red"]
fn live_mixed_queue() {
    assert!(home().starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("cache-layer")));
    assert!(music_dir().starts_with(home()) && conf_dir().starts_with(home()));
    #[cfg(unix)]
    assert!(mpv_socket().starts_with(home()));
    assert!(playback::IpcStream::connect(&mpv_socket()).is_err());
    let ctx = egui::Context::default();
    let before = list_songs();
    assert!(before.len() >= 2);
    let mut p = Player::new();
    p.aur.offline = false;
    p.shuffle = false;
    p.repeat = false;
    p.play_first(before[..2].to_vec());
    tick(&mut p, &ctx, 6, playing);
    assert_eq!(p.now_path.lock().unwrap().as_ref(), Some(&before[0]));
    let pid = mpv_pid();
    let track = SearchTrack {
        title: "Harvey (Official Audio)".into(),
        uploader: "Her's".into(),
        id: "gaA7RAy5rYg".into(),
        duration: Some(211.),
        thumbnail: String::new(),
    };
    let first = p.mixer.engine.generation;
    p.listen(track.clone());
    assert_eq!(p.mixer.engine.generation, first);
    assert_eq!(p.mixer.queue.current, Some(0));
    assert!(matches!(p.mixer.queue.tracks[1], Item::Video(_)));
    assert!(playing(&p));
    let end = *p.length.lock().unwrap();
    println!("Local · PID {pid} · canción en línea añadida sin interrumpir");
    p.audio_cmd(vec![
        "seek".into(),
        (end - 0.6).into(),
        "absolute+exact".into(),
    ]);
    tick(&mut p, &ctx, 64, |p| {
        p.mixer.queue.current == Some(1)
            && p.online.stream.as_ref().is_some_and(|s| s.ready)
            && playing(p)
    });
    assert_eq!(mpv_pid(), pid);
    assert!(p.now_path.lock().unwrap().is_none());
    let actual = *p.length.lock().unwrap();
    println!("En línea · PID {pid} · duración {actual:.2} s");
    p.audio_cmd(vec!["set_property".into(), "pause".into(), true.into()]);
    tick(&mut p, &ctx, 4, |p| !playing(p));
    p.audio_cmd(vec!["seek".into(), 25.into(), "absolute".into()]);
    tick(&mut p, &ctx, 10, |p| {
        (*p.position.lock().unwrap() - 25.).abs() < 1.5
    });
    p.fetch_lyrics(&ctx, "Harvey".into(), None);
    let (_, found) = p.lyrics_rx.recv_timeout(Duration::from_secs(48)).unwrap();
    println!("Harvey · {} · {} marcas", found.status, found.timed.len());
    assert!(!found.timed.is_empty());
    click_line(&mut p, &ctx, true);
    assert!((p.mixer.offset - 13.).abs() < 1.5);
    p.store_offset(1.5);
    click_line(&mut p, &ctx, false);
    tick(&mut p, &ctx, 6, |p| {
        (*p.position.lock().unwrap() - 13.5).abs() < 0.35
    });
    println!(
        "Alinear verso · ajuste guardado +1,5 s · salto a {:.2} s",
        *p.position.lock().unwrap()
    );
    p.audio_cmd(vec![
        "seek".into(),
        (actual - 0.8).into(),
        "absolute+exact".into(),
    ]);
    p.audio_cmd(vec!["set_property".into(), "pause".into(), false.into()]);
    tick(&mut p, &ctx, 25, |p| {
        p.mixer.queue.current == Some(2) && p.online.stream.is_none() && playing(p)
    });
    assert_eq!(mpv_pid(), pid);
    assert_eq!(p.mixer.offset, 0.);
    assert_eq!(p.now_path.lock().unwrap().as_ref(), Some(&before[1]));
    assert!(*p.position.lock().unwrap() < 3.);
    println!("Siguiente local · PID {pid} · mismo motor · sin reanudar la anterior");
    p.enqueue(Item::Video(track), true);
    p.enqueue(Item::Local(before[0].clone()), true);
    p.aur.offline = true;
    p.advance(1, false);
    assert_eq!(p.mixer.queue.current, Some(4));
    p.shuffle = true;
    p.play_first(before.clone());
    assert_eq!(p.mixer.queue.current, Some(0));
    assert_eq!(p.mixer.queue.tracks.len(), before.len());
    tick(&mut p, &ctx, 5, playing);
    assert_eq!(mpv_pid(), pid);
    assert_eq!(list_songs(), before);
    drop(p);
    assert!(playback::IpcStream::connect(&mpv_socket()).is_err());
    #[cfg(target_os = "linux")]
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
    println!("Aleatorio y modo sin conexión OK · 0 archivos añadidos · mpv cerrado");
}

fn click_line(player: &mut Player, ctx: &egui::Context, adjust: bool) {
    configure_fonts(&ctx);
    theme(&ctx);
    player.mixer.adjust = adjust;
    player.open_lyrics();
    player.aur.entered = Instant::now() - Duration::from_secs(1);
    *player.synced_lyrics.lock().unwrap() = Arc::new(vec![
        (12., "Destino".into()),
        (50., "Actual".into()),
        (110., "Siguiente".into()),
    ]);
    *player.lyrics_status.lock().unwrap() = "Sincronizada".into();
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(760., 600.),
                )),
                events,
                ..Default::default()
            },
            |ctx| player.aur_shell(ctx, None, "Her\'s - Harvey".into(), false),
        )
    };
    let _ = frame(vec![]);
    let painted = frame(vec![]);
    let point = painted
        .shapes
        .iter()
        .find_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                if text.galley.text() == "Destino" {
                    return Some(text.visual_bounding_rect().center());
                }
            }
            None
        })
        .expect("la línea de destino debe estar en pantalla");
    let _ = frame(vec![egui::Event::PointerMoved(point)]);
    for pressed in [true, false] {
        let _ = frame(vec![egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
    }
}

#[test]
fn embedded_offsets_use_milliseconds_without_negative_times() {
    let lrc = parse_synced_lyrics("[offset:+500]\n[00:00.10]A\n[00:04.25]B");
    assert_eq!(lrc[0].0, 0.);
    assert_eq!(lrc[1].0, 3.75);
}

// No usa el perfil normal ni el extractor real. Ver las instrucciones del ensayo E6.
#[test]
#[ignore = "Requiere perfil aislado, cola NCS 100 y layer-resolver-test"]
fn isolated_provider_failures() {
    let root = PathBuf::from(std::env::var_os("LAYER_QUEUE_LAB").unwrap());
    assert_eq!(root, home());
    assert!(conf_dir().starts_with(&root) && music_dir().starts_with(&root));
    #[cfg(unix)]
    assert!(mpv_socket().starts_with(&root));
    let log = root.join("calls.txt");
    assert!(!log.exists() && !queue_path().exists());
    let calls = || fs::read_to_string(&log).unwrap_or_default().lines().count();
    let ctx = egui::Context::default();
    let mut player = Player::new();
    let wait = |p: &mut Player, condition: fn(&Player) -> bool| {
        let limit = Instant::now() + Duration::from_secs(12);
        loop {
            p.poll_engine(&ctx);
            if condition(p) {
                break;
            }
            assert!(
                Instant::now() < limit,
                "Índice {:?}, {} peticiones, aviso {}",
                p.mixer.queue.current,
                calls(),
                p.mixer.notice
            );
            thread::sleep(Duration::from_millis(25));
        }
    };
    let p = &mut player;
    p.shuffle = false;
    p.repeat = false;
    p.aur.offline = false;
    let queue: Value = serde_json::from_slice(&fs::read(root.join("queue.json")).unwrap()).unwrap();
    p.mixer.queue = queue::Queue::load(&queue, &music_dir(), None);
    assert_eq!(p.mixer.queue.tracks.len(), 100);
    let original = p.mixer.queue.encode()["tracks"].clone();
    p.ensure_metadata_scan();
    wait(p, |p| !p.metadata_scanning.load(Ordering::Acquire));
    let cache = catalog::load_tags(&p.songs);
    assert!(cache.candidate("KX-28m2DXYM").is_some());
    assert!(cache.candidate("PvXoR5-Opoo").is_some());
    assert!(cache.candidate("5Wxd3wZ2kaw").is_none());
    *p.metadata.lock().unwrap() = cache;
    let mut pid = None;
    for i in [1, 2, 1, 2, 1, 2] {
        let start = Instant::now();
        p.play_index(i);
        wait(p, playing);
        let millis = start.elapsed().as_millis();
        let now = mpv_pid();
        assert_eq!(*pid.get_or_insert(now), now);
        let file = p.now_path.lock().unwrap().clone().unwrap();
        assert_eq!(
            file.file_stem().unwrap(),
            if i == 1 { "The Fall" } else { "Six Stars" }
        );
        assert!(p.online.stream.is_none());
        assert_eq!(calls(), 0);
        assert_eq!(p.mixer.queue.encode()["tracks"], original);
        println!("local index={i} first_ms={millis} pid={now} calls=0");
    }
    let saved: Value = serde_json::from_slice(&fs::read(queue_path()).unwrap()).unwrap();
    let restored = queue::Queue::load(&saved, &music_dir(), None);
    assert_eq!(restored.encode()["tracks"], original);
    assert_eq!(restored.current, Some(2));
    println!("queue=100 restored=100 order=ok current=2");
    p.aur.offline = true;
    p.play_index(1);
    wait(p, playing);
    assert_eq!(p.mixer.queue.current, Some(1));
    assert_eq!(calls(), 0);
    p.aur.offline = false;
    let make = |id: &str| {
        Item::Video(SearchTrack {
            id: id.into(),
            title: "The Fall".into(),
            uploader: "NCS".into(),
            duration: Some(154.),
            thumbnail: String::new(),
        })
    };
    let blocked = |p: &Player| !p.mixer.active && p.mixer.online_hold.is_some();
    p.mixer.queue.tracks[0] = make("limited0001");
    p.play_index(0);
    wait(p, blocked);
    assert_eq!(calls(), 1);
    assert!(p.mixer.notice.contains("limitó"), "{}", p.mixer.notice);
    assert_eq!(p.mixer.queue.current, Some(0));
    p.mixer.queue.tracks[2] = make("verify00001");
    p.advance(1, false);
    wait(p, playing);
    let end = *p.length.lock().unwrap();
    p.audio_cmd(vec![
        "seek".into(),
        (end - 0.45).into(),
        "absolute+exact".into(),
    ]);
    wait(p, blocked);
    assert_eq!(p.mixer.queue.current, Some(2));
    assert_eq!(calls(), 1);
    p.repeat = true;
    p.shuffle_queue();
    p.advance(1, false);
    assert_eq!(calls(), 1);
    p.shuffle_queue();
    p.repeat = false;
    p.play_index(2);
    assert!(blocked(p));
    p.retry_online();
    wait(p, blocked);
    assert_eq!(calls(), 2);
    assert!(
        p.mixer.notice.contains("verificación"),
        "{}",
        p.mixer.notice
    );
    println!("429 -> local -> autoplay + shuffle + next = 0 extra calls, manual retry = 1, verification paused");
    let bad = root.join("corrupt.mp3");
    fs::File::create_new(&bad).unwrap();
    fs::write(&bad, b"invalid audio").unwrap();
    p.metadata
        .lock()
        .unwrap()
        .simulate_bad_copy(&bad, "verify00001");
    p.play_index(2);
    wait(p, blocked);
    assert_eq!(calls(), 2);
    assert!(p
        .metadata
        .lock()
        .unwrap()
        .candidate("verify00001")
        .is_none());
    println!("offline copy works, corrupt copy while blocked calls=0 extra");
    p.mixer.queue.tracks[2] = make("later000001");
    p.retry_online();
    wait(p, blocked);
    assert_eq!(calls(), 3);
    assert_eq!(p.mixer.queue.current, Some(2));
    for n in 2..7 {
        p.mixer.queue.tracks[n] = make("missing0001");
    }
    p.retry_online();
    wait(p, |p| !p.mixer.active);
    assert_eq!(p.mixer.queue.current, Some(2), "{}", p.mixer.notice);
    assert_eq!(calls(), 4);
    println!("temporary restriction paused, unavailable paused at index=2");
    p.mixer.queue.tracks[2] = make("waiting0001");
    p.retry_online();
    let start = Instant::now();
    while calls() != 5 {
        assert!(start.elapsed().as_secs() < 8);
        p.poll_engine(&ctx);
        thread::sleep(Duration::from_millis(25));
    }
    if std::env::var_os("LAYER_REAL_TIMEOUT").is_some() {
        let mut slow = false;
        while p.mixer.active && start.elapsed().as_secs() < 66 {
            slow |= p.online.stream.as_ref().is_some_and(|s| s.slow());
            p.poll_engine(&ctx);
            thread::sleep(Duration::from_millis(50));
        }
        assert!(slow);
        assert!((59..=65).contains(&start.elapsed().as_secs()));
    } else {
        p.online.stream.as_mut().unwrap().started -= Duration::from_secs(61);
        p.poll_engine(&ctx);
    }
    assert!(!p.mixer.active && !p.mixer.loading);
    assert_eq!(p.mixer.queue.current, Some(2));
    assert_eq!(calls(), 5);
    assert!(p.mixer.notice.contains("minuto"));
    println!(
        "timeout elapsed_ms={} index=2 calls=5",
        start.elapsed().as_millis()
    );
    p.play_index(1);
    p.play_index(5);
    p.play_index(1);
    wait(p, playing);
    assert_eq!(p.mixer.queue.current, Some(1));
    assert_eq!(mpv_pid(), pid.unwrap());
    assert!(p.online.stream.is_none());
    println!("rapid A-B-A current=1 single mpv=true");
    let n = calls();
    p.mixer.queue.tracks[4] = make("verify00001");
    p.metadata
        .lock()
        .unwrap()
        .simulate_bad_copy(&bad, "verify00001");
    p.play_index(4);
    wait(p, blocked);
    assert_eq!(calls(), n + 1);
    assert!(p.mixer.notice.contains("verificación"));
    println!("unreadable local copy -> online fallback once -> hold");
    p.mixer.queue.tracks[4] = make("waiting0001");
    p.retry_online();
    p.toggle_playback(None);
    assert!(!p.mixer.active && !p.mixer.loading);
    assert!(p.mixer.notice.contains("cancelada"));
    assert_eq!(p.mixer.queue.current, Some(4));
    println!("manual cancel kept index=4");
}

#[test]
#[ignore = "Requiere un HOME temporal y un directorio de música vacío"]
fn unavailable_preserves_queue_and_panel() {
    assert_eq!(
        std::env::var_os("LAYER_QUEUE_LAB").map(PathBuf::from),
        Some(home())
    );
    let mut player = Player::new();
    let track = SearchTrack {
        id: "fixture0001".into(),
        title: "Prueba".into(),
        uploader: String::new(),
        duration: None,
        thumbnail: String::new(),
    };
    player.aur.offline = false;
    player.mixer.queue.tracks = vec![Item::Video(track.clone()), Item::Video(track.clone())];
    player.mixer.queue.current = Some(0);
    player.online.stream = Some(online::Stream {
        track,
        cover: None,
        ready: false,
        regular: true,
        started: Instant::now(),
    });
    player.mixer.open = false;
    player.mixer.active = true;
    let (tx, rx) = std::sync::mpsc::channel();
    player.mixer.engine.events = rx;
    let before = player.mixer.queue.encode();
    tx.send(engine::Event::Problem(
        player.mixer.engine.generation,
        engine::Failure::Unavailable,
    ))
    .unwrap();
    player.poll_audio();
    assert_eq!(player.mixer.queue.encode(), before);
    assert!(!player.mixer.active && !player.mixer.loading && !player.mixer.open);
    assert!(player.mixer.notice.contains("disponible"));
    player.mixer.active = true;
    tx.send(engine::Event::Problem(
        player.mixer.engine.generation,
        engine::Failure::Blocked("Verificación requerida"),
    ))
    .unwrap();
    player.poll_audio();
    assert_eq!(player.mixer.online_hold, Some("Verificación requerida"));
    assert_eq!(player.mixer.queue.encode(), before);
    assert!(!player.mixer.open && !player.mixer.active);
    player.mixer.active = true;
    player.mixer.loading = true;
    player.online.stream.as_mut().unwrap().started -= Duration::from_secs(61);
    player.poll_audio();
    assert!(player.mixer.notice.contains("minuto"));
    assert_eq!(player.mixer.queue.encode(), before);
    assert!(!player.mixer.open && !player.mixer.loading && !player.mixer.active);
}
