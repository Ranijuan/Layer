//! Estado y vistas de artistas y álbumes de la biblioteca.
use super::*;

impl Player {
    pub(super) fn ensure_song_album_scan(&self) {
        if self
            .song_album_scanning
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let songs = self.songs.clone();
        let cache = self.song_album.clone();
        let metadata = self.metadata.clone();
        let artist_cache = self.artist_cache.clone();
        let flag = self.song_album_scanning.clone();
        thread::spawn(move || {
            for path in songs {
                let key = path.to_string_lossy().to_string();
                if cache.lock().unwrap().contains_key(&key) {
                    continue;
                }
                let (mut artist, album) = metadata
                    .lock()
                    .unwrap()
                    .get(&path)
                    .cloned()
                    .unwrap_or_else(|| fallback_tags(&path));
                if album != "Sencillos" {
                    continue;
                } // ya trae álbum en sus datos
                if artist == "Artista desconocido" {
                    if let Some(found) = searched_artist(&path, &artist_cache.lock().unwrap()) {
                        artist = found;
                    }
                }
                if artist == "Artista desconocido" {
                    continue;
                }
                let first = split_artists(&artist).into_iter().next().unwrap_or(artist);
                let name = song_name(&path);
                let title = name
                    .split_once(" - ")
                    .map(|(_, t)| t.to_string())
                    .unwrap_or(name);
                let Ok(found) =
                    lookup_song_album(&strip_noise(&first), &clean_title_for_lyrics(&title))
                else {
                    thread::sleep(NETWORK_RETRY);
                    break;
                };
                let snapshot = {
                    let mut c = cache.lock().unwrap();
                    let known = found.is_some();
                    c.insert(key, found.unwrap_or(("Sencillos".to_string(), 0)));
                    known.then(|| c.clone())
                };
                if let Some(snapshot) = snapshot {
                    save_song_albums(&snapshot);
                }
                thread::sleep(Duration::from_millis(400));
            }
            flag.store(false, Ordering::Release);
        });
    }

    // artista -> álbum -> canciones (nombres juntados; "~" si el artista se buscó en internet)
    pub(super) fn artist_groups(&self, f: &str) -> Groups {
        let metadata = self.metadata.lock().unwrap().clone();
        let artist_cache = self.artist_cache.lock().unwrap().clone();
        let canonical_cache = self.canonical_artist_cache.lock().unwrap().clone();
        let song_album = self.song_album.lock().unwrap().clone();
        let mut entries: Vec<(PathBuf, String, bool, String)> = Vec::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for p in &self.songs {
            let (mut artist, mut album) =
                metadata.get(p).cloned().unwrap_or_else(|| fallback_tags(p));
            if album == "Sencillos" {
                if let Some((a, id)) = song_album.get(&p.to_string_lossy().to_string()) {
                    if *id != 0 {
                        album = a.clone();
                    }
                }
            }
            let mut searched = false;
            if artist == "Artista desconocido" {
                if let Some(found) = searched_artist(p, &artist_cache) {
                    artist = found;
                    searched = true;
                }
            }
            for raw_one in split_artists(&artist) {
                let raw_key = artist_key(&raw_one).into_iter().collect::<String>();
                let one = canonical_cache.get(&raw_key).cloned().unwrap_or(raw_one);
                *counts.entry(one.clone()).or_default() += 1;
                entries.push((p.clone(), one, searched, album.clone()));
            }
        }
        let canon = canonical_artists(counts);
        let mut cache_changed = false;
        let mut canonical_cache = self.canonical_artist_cache.lock().unwrap();
        for (raw, name) in &canon {
            let key = artist_key(raw).into_iter().collect::<String>();
            if !key.is_empty() && canonical_cache.get(&key) != Some(name) {
                canonical_cache.insert(key, name.clone());
                cache_changed = true;
            }
        }
        if cache_changed {
            save_canonical_artist_cache(&canonical_cache);
        }
        let mut groups: Groups = Default::default();
        for (p, one, searched, album) in entries {
            if !f.is_empty() && !song_name(&p).to_lowercase().contains(f) {
                continue;
            }
            let name = canon.get(&one).cloned().unwrap_or(one);
            let mark = if searched { "~" } else { "" };
            let list = groups
                .entry(format!("{mark}{name}"))
                .or_default()
                .entry(album)
                .or_default();
            if !list.contains(&p) {
                list.push(p);
            }
        }
        groups
    }

    pub(super) fn artist_index(&self) -> Groups {
        let mut out: Groups = Default::default();
        for (name, albums) in self.artist_groups("") {
            let entry = out
                .entry(name.trim_start_matches('~').to_string())
                .or_default();
            for (album, songs) in albums {
                let list = entry.entry(album).or_default();
                for p in songs {
                    if !list.contains(&p) {
                        list.push(p);
                    }
                }
            }
        }
        out
    }

    pub(super) fn album_entries(&self) -> Vec<AlbumEntry> {
        let song_album = self.song_album.lock().unwrap().clone();
        let mut out = Vec::new();
        for (artist, albums) in self.artist_index() {
            for (album, songs) in albums {
                let id = songs
                    .iter()
                    .filter_map(|p| song_album.get(&p.to_string_lossy().to_string()))
                    .map(|(_, id)| *id)
                    .find(|id| *id != 0)
                    .unwrap_or(0);
                out.push(AlbumEntry {
                    artist: artist.clone(),
                    album,
                    songs,
                    id,
                });
            }
        }
        out
    }

    pub(super) fn album_info(
        &mut self,
        ctx: &egui::Context,
        artist: &str,
        album: &str,
        id: u64,
    ) -> Option<AlbumInfo> {
        if album == "Sencillos" || artist == "Artista desconocido" {
            return None;
        }
        let k = (artist.to_string(), album.to_string());
        if let Some(i) = self.album_infos.get(&k) {
            return i.clone();
        }
        if let Some(info) = read_album_info(artist, album) {
            self.album_infos.insert(k, Some(info.clone()));
            return Some(info);
        }
        if album_info_path(artist, album)
            .with_extension("none")
            .exists()
        {
            self.album_infos.insert(k, None);
            return None;
        }
        if !self.aur.offline && self.album_pending.insert(k) {
            let _ = self
                .album_tx
                .send((artist.to_string(), album.to_string(), id, ctx.clone()));
        }
        None
    }

    // portada del álbum: la de internet; si no hay, la de la primera canción
    pub(super) fn album_art_tex(
        &mut self,
        ctx: &egui::Context,
        artist: &str,
        album: &str,
        first: Option<&PathBuf>,
    ) -> Option<egui::TextureHandle> {
        let k = (artist.to_string(), album.to_string());
        if let Some(t) = self.album_textures.get(&k) {
            return Some(t.clone());
        }
        let cp = album_cover_path(artist, album);
        if cp.exists() && !self.album_tex_missing.contains(&k) {
            match image::open(&cp).ok().map(|i| square_crop(i.into_rgba8())) {
                Some(img) => {
                    let small = image::imageops::resize(
                        &img,
                        256,
                        256,
                        image::imageops::FilterType::Triangle,
                    );
                    let size = [small.width() as usize, small.height() as usize];
                    let tex = ctx.load_texture(
                        format!("album:{}", album_key(artist, album)),
                        egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw()),
                        egui::TextureOptions::LINEAR,
                    );
                    self.album_textures.insert(k, tex.clone());
                    return Some(tex);
                }
                None => {
                    self.album_tex_missing.insert(k);
                }
            }
        }
        first.and_then(|p| self.cover(ctx, p))
    }

    pub(super) fn paint_avatar(
        &mut self,
        ui: &mut egui::Ui,
        center: egui::Pos2,
        radius: f32,
        name: &str,
    ) {
        let rect = egui::Rect::from_center_size(center, egui::vec2(radius * 2.0, radius * 2.0));
        if let Some(tex) = self.artist_banner_tex(ui.ctx(), name) {
            egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size()))
                .rounding(radius)
                .paint_at(ui, rect);
        } else {
            ui.painter()
                .circle_filled(center, radius, hue_color(name, 0.06, 0.94));
            let letter = name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                letter,
                egui::FontId::proportional(radius * 0.9),
                aur::colors().body,
            );
        }
        ui.painter().circle_stroke(
            center,
            radius,
            egui::Stroke::new(1.0_f32, aur::colors().border),
        );
    }

    // tarjeta de artista (banner + logo + nombre); true si le dieron click
    pub(super) fn album_info_line(info: Option<&AlbumInfo>, mine: usize) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(i) = info {
            if !i.year.is_empty() {
                parts.push(i.year.clone());
            }
            if !i.genre.is_empty() {
                parts.push(i.genre.clone());
            }
        }
        let tracks = match info {
            Some(i) if i.nb_tracks as usize > mine => {
                format!("{mine} canciones (de {})", i.nb_tracks)
            }
            _ => format!("{mine} canciones"),
        };
        parts.push(tracks);
        parts.join(" · ")
    }

    pub(super) fn paint_album_cover(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        artist: &str,
        album: &str,
        first: Option<&PathBuf>,
        rounding: f32,
        tint: egui::Color32,
    ) {
        if let Some(tex) = self.album_art_tex(ui.ctx(), artist, album, first) {
            egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size()))
                .rounding(rounding)
                .tint(tint)
                .paint_at(ui, rect);
        } else {
            aur::placeholder(ui.painter(), rect, album);
        }
    }

    // ---------- vista: artistas ----------
}
