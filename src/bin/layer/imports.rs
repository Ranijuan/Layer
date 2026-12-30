//! Revisión de listas. Las pistas sin fuente se vinculan con confirmación.
use super::*;
use playlist_import::{Draft, Entry, List};
use queue::Item;
use serde_json::json;
enum ResultSet {
    Lists(Vec<List>),
    Drafts(Vec<Draft>),
}
#[derive(Default)]
pub struct Imports {
    pub open: bool,
    pub pending: Option<usize>,
    query: String,
    rx: Option<mpsc::Receiver<Result<ResultSet, String>>>,
    lists: Vec<List>,
    drafts: Vec<Draft>,
    selected: usize,
    preview: Vec<(String, Option<Item>)>,
    message: String,
    saved: Option<serde_json::Map<String, Value>>,
}
fn filename() -> PathBuf {
    conf_dir().join("layer-importadas.json")
}
fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
impl Imports {
    fn request(&mut self, input: String, search: bool, ctx: egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.message.clear();
        self.pending = None;
        thread::spawn(move || {
            let result = if search {
                playlist_import::lookup(&input).map(ResultSet::Lists)
            } else {
                playlist_import::import(&input).map(ResultSet::Drafts)
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn select(&mut self, i: usize, songs: &[PathBuf]) {
        self.selected = i;
        self.preview.clear();
        self.pending = None;
        let Some(draft) = self.drafts.get(i) else {
            return;
        };
        let mut files = HashMap::new();
        for p in songs {
            let key = normalize(&song_name(p));
            files
                .entry(key)
                .and_modify(|p| *p = None)
                .or_insert(Some(p.clone()));
        }
        for row in &draft.tracks {
            let (label, video) = match row {
                Entry::Video(t) => (online::track_name(t), Some(Item::Video(t.clone()))),
                Entry::Song { artist, title } => (format!("{artist} - {title}"), None),
            };
            let item = files
                .get(&normalize(&label))
                .cloned()
                .flatten()
                .map(Item::Local)
                .or(video);
            self.preview.push((label, item));
        }
    }
    fn save(&mut self) {
        let Some(draft) = self.drafts.get(self.selected) else {
            return;
        };
        let rows = self
            .preview
            .iter()
            .map(|(label, item)| json!({"label":label,"source":item.as_ref().map(Item::encode)}))
            .collect::<Vec<_>>();
        let library = self.saved.get_or_insert_with(Default::default);
        let mut name = draft.title.clone();
        let mut n = 2;
        while library.contains_key(&name) {
            name = format!("{} ({n})", draft.title);
            n += 1;
        }
        library.insert(name.clone(), json!({"rows":rows,"warning":draft.warning}));
        self.message = match atomic_write(&filename(), &json!(library).to_string()) {
            Ok(()) => format!("Guardada en Mis listas · {name}"),
            Err(_) => {
                library.remove(&name);
                "No se pudo guardar la lista.".into()
            }
        };
    }
    fn restore(&mut self, name: &str) {
        let Some(data) = self.saved.as_ref().and_then(|s| s.get(name)) else {
            return;
        };
        self.preview = data["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                Some((
                    row["label"].as_str()?.to_owned(),
                    Item::parse(&row["source"], &music_dir()),
                ))
            })
            .collect();
        self.drafts = vec![Draft {
            title: name.to_owned(),
            warning: data["warning"].as_str().unwrap_or("").into(),
            tracks: vec![],
        }];
        self.selected = 0;
        self.lists.clear();
        self.pending = None;
        self.message.clear();
    }
    pub fn choose(&mut self, track: &SearchTrack) {
        if let Some(i) = self.pending.take() {
            if let Some(row) = self.preview.get_mut(i) {
                row.1 = Some(Item::Video(track.clone()));
            }
            self.open = true;
        }
    }
    pub fn hint(&self) -> Option<&str> {
        self.preview.get(self.pending?).map(|r| r.0.as_str())
    }
}
impl Player {
    pub fn import_window(&mut self, ctx: &egui::Context) {
        let im = &mut self.mixer.imports;
        if !im.open {
            return;
        }
        if im.saved.is_none() {
            im.saved = Some(
                fs::read(filename())
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default(),
            );
        }
        if let Some(rx) = &im.rx {
            if let Ok(result) = rx.try_recv() {
                im.rx = None;
                match result {
                    Ok(ResultSet::Lists(lists)) => {
                        im.lists = lists;
                        im.drafts.clear();
                        im.preview.clear();
                    }
                    Ok(ResultSet::Drafts(drafts)) => {
                        im.drafts = drafts;
                        im.lists.clear();
                        im.select(0, &self.songs);
                    }
                    Err(e) => im.message = e,
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        let mut open = true;
        let mut search = None;
        let mut items = Vec::new();
        let mut play = false;
        egui::Window::new("Importar lista").open(&mut open).collapsible(false).default_width(612.)
            .max_width((ctx.screen_rect().width()-54.).min(800.)).anchor(egui::Align2::CENTER_CENTER,egui::Vec2::ZERO)
            .show(ctx,|ui|{
            ui.spacing_mut().button_padding=egui::vec2(9.,6.);
            ui.label("Busca una lista en YouTube o pega un enlace público de YouTube Music o Spotify.");
            ui.label(egui::RichText::new("También puedes pegar la ruta de Playlist1.json de Spotify. Solo se importan datos.").small().color(aur::colors().body));
            ui.horizontal(|ui|{
                let field=ui.add(egui::TextEdit::singleline(&mut im.query).hint_text("Nombre, enlace o ruta del archivo").desired_width((ui.available_width()-210.).max(180.)));
                let q=im.query.trim();
                let file=q.starts_with('/') || q.starts_with("~/");
                let link=q.starts_with("https://")||q.starts_with("http://");
                let go=ui.add_enabled(im.rx.is_none()&&!q.is_empty(),egui::Button::new(if file||link{"Leer lista"}else{"Buscar"})).clicked()
                    || (field.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter)));
                if go && im.rx.is_none()&&!q.is_empty(){
                    if self.aur.offline&&!file{im.message="Desactiva el modo sin conexión para buscar.".into();}
                    else{
                        let input=if let Some(s)=q.strip_prefix("~/"){home().join(s).to_string_lossy().into_owned()}else{q.to_owned()};
                        im.request(input,!file&&!link,ctx.clone());
                    }
                }
                ui.menu_button("Mis listas",|ui|{
                    let names=im.saved.as_ref().unwrap().keys().cloned().collect::<Vec<_>>();
                    if names.is_empty(){ui.label("Aquí aparecerán tus listas importadas.");}
                    for name in names{
                        if ui.button(&name).clicked(){im.restore(&name);ui.close_menu();}
                    }
                });
            });
            if im.rx.is_some(){ui.spinner();return;}
            if !im.message.is_empty(){ui.add(egui::Label::new(&im.message).truncate());}
            let height=(ctx.screen_rect().height()-355.).clamp(115.,420.);
            if !im.lists.is_empty(){
                let mut link=None;
                egui::ScrollArea::vertical().max_height(height).id_salt("listas-publicas").show(ui,|ui|{
                    for list in &im.lists{
                        ui.horizontal(|ui|{
                            if ui.button("Revisar").clicked(){link=Some(list.url.clone());}
                            ui.add(egui::Label::new(format!("{}   {}",list.title,list.count)).truncate());
                        });
                    }
                });
                if let Some(input)=link{im.request(input,false,ctx.clone());}
            }
            if im.drafts.is_empty(){return;}
            if im.drafts.len()>1{
                let mut index=im.selected;
                egui::ComboBox::from_id_salt("lista-exportada").width(340.).show_index(ui,&mut index,im.drafts.len(),|i|im.drafts[i].title.clone());
                if index!=im.selected{im.select(index,&self.songs);}
            }else{
                ui.add(egui::Label::new(egui::RichText::new(&im.drafts[im.selected].title).font(aur::semibold(19.))).truncate());
            }
            let warning=&im.drafts[im.selected].warning;
            if !warning.is_empty(){ui.label(egui::RichText::new(warning).small().color(aur::colors().body));}
            let ready=im.preview.iter().filter(|r|r.1.is_some()).count();
            ui.label(format!("{ready} de {} listas para reproducir · Elige la versión de las que faltan.",im.preview.len()));
            egui::ScrollArea::vertical().id_salt(("preview",im.selected)).max_height(height).show_rows(ui,30.,im.preview.len(),|ui,range|{
                for i in range{
                    let (label,item)=&im.preview[i];
                    ui.horizontal(|ui|{
                        ui.label(format!("{}",i+1));
                        if let Some(source)=item {ui.label(egui::RichText::new(if matches!(source,Item::Local(_)){"Local"}else{"YouTube"}).color(aur::colors().accent_text()));}
                        else if ui.add_enabled(!self.aur.offline,egui::Button::new("Buscar")).clicked(){
                            im.pending=Some(i);search=Some(label.clone());
                        }
                        ui.add(egui::Label::new(label).truncate()).on_hover_text(label);
                    });
                }
            });
            ui.horizontal(|ui|{
                if ui.button("Guardar lista").clicked(){im.save();}
                if ready>0{
                    play=ui.button("Reproducir ahora").clicked();
                    if accent_button(ui,"Añadir a la cola").clicked() || play {
                        items=im.preview.iter().filter_map(|r|r.1.clone()).collect();
                    }
                }
            });
        });
        im.open &= open;
        if let Some(q) = search {
            im.open = false;
            self.filter = q;
            self.online_search(ctx);
        } else if !items.is_empty() {
            im.open = false;
            if play {
                self.start_collection(items, None);
            } else {
                for item in items {
                    self.mixer.queue.enqueue(item, true);
                }
                self.mixer.save();
                self.mixer.open = true;
            }
        }
    }
}
