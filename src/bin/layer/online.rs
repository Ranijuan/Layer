//! Datos de búsqueda y de la pista actual. El audio siempre pertenece al mismo motor.
use super::*;

pub(super) struct Online {
    pub stream: Option<Stream>,
    pub search: Downloader,
    pub query: String,
    pub notice: String,
    pub saves: offline_save::Saves,
    pub regular_only: VecDeque<String>,
    pub lyrics: VecDeque<(String, i32, lyrics::Found)>,
    image_request: Option<(String, mpsc::Receiver<Option<egui::ColorImage>>)>,
}

impl Online {
    #[cfg(target_os = "linux")]
    pub(super) fn clear_textures(&mut self) {
        self.search.clear_textures();
        self.image_request = None;
        if let Some(stream) = &mut self.stream {
            stream.cover = None;
        }
    }

    pub fn new() -> Self {
        Self {
            stream: None,
            search: Downloader::new(),
            query: String::new(),
            notice: String::new(),
            saves: Default::default(),
            regular_only: VecDeque::new(),
            lyrics: VecDeque::new(),
            image_request: None,
        }
    }
}
pub(super) struct Stream {
    pub track: SearchTrack,
    pub cover: Option<egui::TextureHandle>,
    pub ready: bool,
    pub regular: bool,
    pub started: Instant,
}

impl Stream {
    pub fn slow(&self) -> bool {
        !self.ready && self.started.elapsed() >= Duration::from_secs(8)
    }
}

/// Se ordenan los mismos resultados sin hacer más consultas. Los empates
/// conservan el orden de YouTube, incluso en canales pequeños.
pub(super) fn rank_music(tracks: &mut [SearchTrack], query: &str) {
    let words = |s: &str| {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let query = words(query);
    let long_form = [
        "album",
        "álbum",
        "hora",
        "hour",
        "mix",
        "concert",
        "concierto",
        "live",
    ]
    .iter()
    .any(|word| query.split_whitespace().any(|token| token == *word));
    tracks.sort_by_cached_key(|track| {
        let title = words(&track.title);
        let channel = words(&track.uploader);
        let artist = channel
            .trim_end_matches(" topic")
            .trim_end_matches("vevo")
            .trim();
        let exact = title == query
            || format!("{artist} {title}") == query
            || format!("{title} {artist}") == query;
        let music_channel = artist != channel;
        let contains = |s: &str, w: &str| s.split_whitespace().any(|t| t == w);
        let missing = query
            .split_whitespace()
            .filter(|w| !contains(&title, w) && !contains(artist, w))
            .count();
        let variant = [
            "cover",
            "remix",
            "instrumental",
            "karaoke",
            "slowed",
            "reverb",
            "sped",
            "letra",
            "lyrics",
            "sub",
            "traducida",
            "live",
        ]
        .iter()
        .any(|tag| contains(&title, tag) && !contains(&query, tag));
        let official = music_channel
            || title.contains("official audio")
            || title.contains("official video")
            || title.contains("official music video")
            || title.contains("video oficial");
        let long = !long_form && track.duration.is_some_and(|seconds| seconds > 1200.);
        let film = ["full movie", "película completa", "movie trailer"]
            .iter()
            .any(|tag| title.contains(tag) && !query.contains(tag));
        (film, missing, !exact, long, variant, !official)
    });
}

pub(super) fn track_name(track: &SearchTrack) -> String {
    let channel = track.uploader.trim_end_matches(" - Topic").trim();
    if track.title.contains(" - ") || channel.is_empty() {
        track.title.clone()
    } else {
        format!("{channel} - {}", track.title)
    }
}

pub(super) fn watch_url(track: &SearchTrack) -> Option<String> {
    let url = format!("https://www.youtube.com/watch?v={}", track.id);
    video_source::youtube_url(&url).filter(|s| s == &url)
}

impl Player {
    pub(super) fn online_search(&mut self, ctx: &egui::Context) {
        if self.aur.offline {
            return;
        }
        self.view = View::EnLinea;
        let query = self.filter.trim().to_owned();
        if query.is_empty() {
            return;
        }
        if !self.aur.searched_online {
            self.aur.searched_online = true;
            self.aur.save();
        }
        self.online.notice.clear();
        self.online.query = query.clone();
        self.online.search.start_search(query, ctx);
    }

    pub(super) fn listen(&mut self, track: SearchTrack) {
        if self.aur.offline || watch_url(&track).is_none() {
            return;
        }
        self.play_now(queue::Item::Video(track));
    }

    pub(super) fn poll_saved_track(&mut self) {
        if let Some(saved) = self.online.saves.poll() {
            self.online.notice = match saved {
                Ok((path, url, media)) => {
                    use offline_save::SavedMedia;
                    let video = media == SavedMedia::AudioAndVideo;
                    let key = path_key(&path);
                    self.aur.video_urls.insert(key.clone(), url);
                    if video {
                        self.aur.audio_only.remove(&key);
                        self.aur.video_tracks.insert(key);
                    } else if !self.aur.video_tracks.contains(&key) {
                        self.aur.audio_only.insert(key);
                    }
                    self.aur.save();
                    self.songs = list_songs();
                    match media {
                        SavedMedia::AudioAndVideo=>"Audio y video guardados para escuchar sin conexión.",
                        SavedMedia::Audio=>"Audio guardado en tu biblioteca.",
                        SavedMedia::VideoFailed=>"Audio guardado. Falló el video, puedes reintentar sin bajar el audio otra vez.",
                    }.into()
                }
                Err(e) => e,
            };
        }
    }

    pub(super) fn poll_online(&mut self, ctx: &egui::Context) {
        self.poll_saved_track();
        if self.aur.offline {
            if !self.online.query.is_empty() {
                self.online.query.clear();
                self.online.search.cancel_search();
            }
            if self.view == View::EnLinea {
                self.view = View::Musica;
            }
        }
        if let Some(s) = &mut self.online.stream {
            if s.cover.is_none() {
                s.cover = self.online.search.thumb(&s.track.id);
            }
            // Una canción importada no tiene por qué haber pasado por el buscador.
            if s.cover.is_none()
                && !self.aur.offline
                && self.mixer.online_hold.is_none()
                && (self.mixer.active || matches!(self.view, View::Letras | View::Reproductor))
            {
                if let Some((_, rx)) = self
                    .online
                    .image_request
                    .as_ref()
                    .filter(|(id, _)| id == &s.track.id)
                {
                    if let Ok(Some(image)) = rx.try_recv() {
                        s.cover = Some(ctx.load_texture(
                            "queue-cover",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                } else {
                    let (tx, rx) = mpsc::channel();
                    let url = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", s.track.id);
                    self.online.image_request = Some((s.track.id.clone(), rx));
                    let ctx = ctx.clone();
                    thread::spawn(move || {
                        let _ = tx.send(downloads::thumbnail(&url));
                        ctx.request_repaint();
                    });
                }
            }
        } else {
            self.online.image_request = None;
        }
        self.poll_engine(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> SearchTrack {
        SearchTrack {
            title: "Carefree".into(),
            id: "sMcWOaJFuw0".into(),
            uploader: "Kevin MacLeod - Topic".into(),
            duration: None,
            thumbnail: String::new(),
        }
    }
    #[test]
    fn exact_song_beats_movies_and_loops_without_dropping_results() {
        let mut movie = sample();
        movie.title = "Carefree full movie".into();
        let mut hour = sample();
        hour.title = "Carefree 1 hour".into();
        hour.duration = Some(3600.);
        let mut tracks = [movie, hour, sample()];
        rank_music(&mut tracks, "carefree");
        assert_eq!(tracks[0].title, "Carefree");
        assert_eq!(tracks[2].title, "Carefree full movie");
        rank_music(&mut tracks, "Carefree 1 hour");
        assert_eq!(tracks[0].title, "Carefree 1 hour");
    }

    #[test]
    fn artist_and_requested_version_outrank_an_unrelated_exact_title() {
        let mut other = sample();
        other.uploader = "Other artist - Topic".into();
        let mut cover = sample();
        cover.title = "Carefree - Kevin MacLeod (Cover)".into();
        let mut tracks = [other, cover, sample()];
        rank_music(&mut tracks, "Kevin MacLeod Carefree");
        assert_eq!(tracks[0].uploader, "Kevin MacLeod - Topic");
        assert_eq!(tracks[0].title, "Carefree");
        rank_music(&mut tracks, "Carefree cover");
        assert!(tracks[0].title.ends_with("(Cover)"));
    }
    #[test]
    fn only_valid_youtube_video_ids_can_play() {
        let mut t = sample();
        assert!(watch_url(&t).is_some());
        t.id.push_str("&list=test");
        assert!(watch_url(&t).is_none());
    }
}
