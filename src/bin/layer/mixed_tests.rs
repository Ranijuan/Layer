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
    let mut ipc = std::os::unix::net::UnixStream::connect(mpv_socket()).unwrap();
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
    assert!(mpv_socket().starts_with(home()) && music_dir().starts_with(home()));
    assert!(!std::os::unix::net::UnixStream::connect(mpv_socket()).is_ok());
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
