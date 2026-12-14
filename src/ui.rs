//! Bütün ekranlar: sol menyu, siyahılar, növbə paneli, aşağıdakı pleyer, pəncərələr (modallar).
//! Hərəkətlər çəkmə zamanı `Act` siyahısına yığılır və kadrın sonunda tətbiq olunur.

use crate::app::{App, Art, Modal, Sleep, View};
use crate::i18n::t;
use crate::icons::{self, Icon};
use crate::library::Track;
use crate::state::{Lang, Repeat};
use crate::theme::*;
use crate::youtube::Status;
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontFamily, FontId, Frame, Key, Layout, Margin, Rect,
    RichText, Sense, Stroke, TextureHandle, Ui, Vec2,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

const ROW_H: f32 = 56.0;
const Q_ROW_H: f32 = 50.0;

fn bold(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s)
        .family(FontFamily::Name(crate::fonts::BOLD.into()))
        .size(size)
}

/// Kadrın sonunda icra olunan hərəkətlər (borrow problemlərindən qaçmaq üçün).
enum Act {
    Play(Vec<String>, usize),
    Shuffle(Vec<String>),
    PlayNext(Vec<String>),
    Enqueue(Vec<String>),
    Fav(String),
    AddTo(usize, Vec<String>),
    NewPlaylist(Vec<String>),
    PlRemove(usize, usize),
    PlMove(usize, usize, bool),
    Reveal(String),
    Go(View),
    Jump(usize),
    QRemove(usize),
    QMove(usize, bool),
    QClear,
    Modal(Modal),
    Edit(String),
    /// Onlayn mahnıları kitabxanaya yüklə
    Download(Vec<String>),
    ExportM3u(usize),
    RemoveRadio(String),
}

// ------------------------------------------------------------ qruplaşdırma (keşlənir)

pub struct Album {
    pub name: String,
    pub artist: String,
    pub tracks: Vec<usize>,
}

pub struct Groups {
    pub albums: BTreeMap<String, Album>,
    pub artists: BTreeMap<String, (String, Vec<usize>)>,
    pub folders: BTreeMap<String, Vec<usize>>,
}

fn groups(app: &mut App) -> Rc<Groups> {
    if let Some(g) = &app.groups {
        return g.clone();
    }
    let mut albums: BTreeMap<String, Album> = BTreeMap::new();
    let mut artists: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
    let mut folders: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, tr) in app.tracks.iter().enumerate() {
        let a = albums.entry(tr.album_key()).or_insert_with(|| Album {
            name: tr.album.clone(),
            artist: tr.artist.clone(),
            tracks: vec![],
        });
        a.tracks.push(i);
        if tr.album.is_empty() {
            a.artist.clear();
        } else if !a.artist.eq_ignore_ascii_case(&tr.artist)
            && !a.artist.is_empty()
            && !tr.artist.is_empty()
        {
            a.artist = t("Müxtəlif ifaçılar", "Various artists").into();
        }
        artists
            .entry(tr.artist_key())
            .or_insert_with(|| (tr.artist.clone(), vec![]))
            .1
            .push(i);
        folders.entry(tr.folder().to_string()).or_default().push(i);
    }
    for a in albums.values_mut() {
        let tr = &app.tracks;
        a.tracks.sort_by(|x, y| {
            tr[*x].track_no.cmp(&tr[*y].track_no).then_with(|| {
                tr[*x]
                    .title
                    .to_lowercase()
                    .cmp(&tr[*y].title.to_lowercase())
            })
        });
    }
    for f in folders.values_mut() {
        let tr = &app.tracks;
        f.sort_by_cached_key(|i| tr[*i].rel.to_lowercase());
    }
    let g = Rc::new(Groups {
        albums,
        artists,
        folders,
    });
    app.groups = Some(g.clone());
    g
}

fn matches(tr: &Track, q: &str) -> bool {
    tr.matches(q)
}

fn unknown_artist() -> &'static str {
    t("Naməlum ifaçı", "Unknown artist")
}
fn unknown_album() -> &'static str {
    t("Naməlum albom", "Unknown album")
}

/// Bir sətirlik mətn; sığmasa sonu "…" ilə kəsilir.
fn elide(
    painter: &egui::Painter,
    pos: egui::Pos2,
    align: Align2,
    text: impl AsRef<str>,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let mut job = egui::text::LayoutJob::single_section(
        text.as_ref().to_string(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(10.0));
    let g = painter.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    painter.galley(r.min, g, color);
}

// ------------------------------------------------------------ kiçik vidcetlər

fn icon_btn(ui: &mut Ui, icon: Icon, size: f32, color: Color32, tip: &str) -> egui::Response {
    let side = size + 16.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, SURFACE3);
    }
    icons::image(icon, size, color)
        .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(size)));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

/// Lite Music düyməsi: primary = sarı fon + qara BÖYÜK hərflər, secondary = tünd boz.
fn button(ui: &mut Ui, text: &str, primary: bool) -> egui::Response {
    let label = text.to_uppercase();
    let font = FontId::new(13.0, FontFamily::Name(crate::fonts::BOLD.into()));
    let galley = ui
        .painter()
        .layout_no_wrap(label, font, if primary { ON_ACCENT } else { TEXT });
    let size = egui::vec2(galley.size().x + 36.0, 40.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = match (primary, resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, true, _) => ACCENT_DOWN,
        (true, _, _) => ACCENT,
        (false, true, _) => LINE,
        (false, _, true) => LINE,
        _ => SURFACE3,
    };
    ui.painter().rect_filled(rect, 0.0, bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, TEXT);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn section(ui: &mut Ui, text: &str) {
    ui.label(bold(text.to_uppercase(), 11.5).color(TEXT2));
}

fn cover(ui: &mut Ui, rect: Rect, tex: Option<&TextureHandle>, fallback: Icon) {
    match tex {
        Some(t) => {
            egui::Image::new(t).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, 0.0, SURFACE3);
            let s = rect.width() * 0.42;
            icons::image(fallback, s, TEXT2)
                .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(s)));
        }
    }
}

/// Düz (künc radiussuz) irəliləmə/səs çubuğu. Sürüşdürmə bitəndə yeni dəyəri qaytarır.
fn bar(ui: &mut Ui, id: &str, value: f32, width: f32, live: bool) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 18.0), Sense::click_and_drag());
    let key = ui.scope_id().with(id);
    let mut v = value;
    let dragging = resp.dragged() || resp.is_pointer_button_down_on();
    if let Some(p) = resp
        .interact_pointer_pos()
        .filter(|_| dragging || resp.clicked())
    {
        v = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(key, v));
    } else if let Some(saved) = ui.data(|d| d.get_temp::<f32>(key)) {
        v = saved;
    }
    let track = Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 4.0));
    let hot = resp.hovered() || dragging;
    ui.painter().rect_filled(track, 0.0, LINE);
    let mut fill = track;
    fill.set_right(track.left() + track.width() * v);
    ui.painter()
        .rect_filled(fill, 0.0, if hot { ACCENT } else { TEXT });
    if hot {
        let c = egui::pos2(fill.right(), track.center().y);
        ui.painter().rect_filled(
            Rect::from_center_size(c, egui::vec2(10.0, 12.0)),
            0.0,
            ACCENT,
        );
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.drag_stopped() || (resp.clicked() && !resp.dragged()) {
        ui.data_mut(|d| d.remove::<f32>(key));
        return Some(v);
    }
    if live && dragging {
        return Some(v);
    }
    None
}

// ------------------------------------------------------------ mahnı sətri

fn track_row(
    ui: &mut Ui,
    art: &mut Art,
    root: &Path,
    tr: &Track,
    current: bool,
    playing: bool,
    fav: bool,
    index: Option<usize>,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), Sense::click());
    let hovered = resp.hovered() || resp.context_menu_opened();
    if hovered {
        ui.painter().rect_filled(rect, 0.0, SURFACE2);
    }
    let mut x = rect.left() + 12.0;
    if let Some(n) = index {
        let txt = if current {
            String::new()
        } else {
            format!("{n}")
        };
        ui.painter().text(
            egui::pos2(x + 12.0, rect.center().y),
            Align2::CENTER_CENTER,
            txt,
            FontId::proportional(13.0),
            TEXT2,
        );
        if current {
            icons::image(
                if playing { icons::PLAY } else { icons::PAUSE },
                14.0,
                ACCENT,
            )
            .paint_at(
                ui,
                Rect::from_center_size(egui::pos2(x + 12.0, rect.center().y), Vec2::splat(14.0)),
            );
        }
        x += 32.0;
    }
    let crect = Rect::from_min_size(egui::pos2(x, rect.center().y - 20.0), Vec2::splat(40.0));
    let tex = art.thumb(root, tr);
    cover(
        ui,
        crect,
        tex.as_ref(),
        if crate::stream::is_radio(&tr.rel) { icons::RADIO } else { icons::NOTE },
    );
    if hovered && !current {
        ui.painter()
            .rect_filled(crect, 0.0, Color32::from_black_alpha(140));
        icons::image(icons::PLAY, 18.0, TEXT).paint_at(
            ui,
            Rect::from_center_size(crect.center(), Vec2::splat(18.0)),
        );
    }
    x = crect.right() + 14.0;
    let right_w = 150.0;
    let text_w = (rect.right() - right_w - x).max(60.0);
    let title_col = if current { ACCENT } else { TEXT };
    let painter = ui.painter_at(Rect::from_min_max(
        egui::pos2(x, rect.top()),
        egui::pos2(x + text_w, rect.bottom()),
    ));
    elide(
        &painter,
        egui::pos2(x, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        &tr.title,
        FontId::proportional(14.5),
        title_col,
        text_w,
    );
    let sub = match (tr.artist.is_empty(), tr.album.is_empty()) {
        (false, false) => format!("{} · {}", tr.artist, tr.album),
        (false, true) => tr.artist.clone(),
        (true, false) => tr.album.clone(),
        _ => unknown_artist().to_string(),
    };
    elide(
        &painter,
        egui::pos2(x, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        sub,
        FontId::proportional(12.5),
        TEXT2,
        text_w,
    );
    // sağ: sevimli + müddət
    ui.painter().text(
        egui::pos2(rect.right() - 54.0, rect.center().y),
        Align2::RIGHT_CENTER,
        if crate::stream::is_radio(&tr.rel) { t("CANLI", "LIVE").to_string() } else { fmt_time(tr.secs) },
        FontId::proportional(12.5),
        TEXT2,
    );
    if fav {
        icons::image(icons::HEART, 14.0, ACCENT).paint_at(
            ui,
            Rect::from_center_size(
                egui::pos2(rect.right() - 118.0, rect.center().y),
                Vec2::splat(14.0),
            ),
        );
    }
    if hovered {
        icons::image(icons::MORE, 18.0, TEXT2).paint_at(
            ui,
            Rect::from_center_size(
                egui::pos2(rect.right() - 26.0, rect.center().y),
                Vec2::splat(18.0),
            ),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Sağ klik və "⋮" menyusu.
fn track_menu(
    ui: &mut Ui,
    app: &App,
    rels: &[String],
    pl: Option<(usize, usize)>,
    acts: &mut Vec<Act>,
) {
    ui.set_min_width(220.0);
    let one = rels.len() == 1;
    if !rels.is_empty() && rels.iter().all(|r| crate::stream::is_radio(r)) {
        if ui.button(t("Oynat", "Play")).clicked() {
            acts.push(Act::Play(rels.to_vec(), 0));
            ui.close();
        }
        if rels.len() == 1 {
            if let Some(u) = crate::stream::radio_url(&rels[0]) {
                if ui.button(RichText::new(t("Stansiyanı sil", "Remove station")).color(DANGER)).clicked() {
                    acts.push(Act::RemoveRadio(u.to_string()));
                    ui.close();
                }
            }
        }
        return;
    }
    if !rels.is_empty() && rels.iter().all(|r| crate::stream::is_online(r)) {
        online_menu(ui, rels, acts);
        return;
    }
    if ui.button(t("Oynat", "Play")).clicked() {
        acts.push(Act::Play(rels.to_vec(), 0));
        ui.close();
    }
    if ui.button(t("Növbəti oynat", "Play next")).clicked() {
        acts.push(Act::PlayNext(rels.to_vec()));
        ui.close();
    }
    if ui.button(t("Növbəyə əlavə et", "Add to queue")).clicked() {
        acts.push(Act::Enqueue(rels.to_vec()));
        ui.close();
    }
    ui.menu_button(t("Pleylistə əlavə et", "Add to playlist"), |ui| {
        ui.set_min_width(200.0);
        if ui
            .button(format!("+ {}", t("Yeni pleylist", "New playlist")))
            .clicked()
        {
            acts.push(Act::NewPlaylist(rels.to_vec()));
            ui.close();
        }
        for (i, p) in app.s.playlists.iter().enumerate() {
            if ui.button(&p.name).clicked() {
                acts.push(Act::AddTo(i, rels.to_vec()));
                ui.close();
            }
        }
    });
    if one {
        let fav = app.is_fav(&rels[0]);
        if ui
            .button(if fav {
                t("Sevimlilərdən çıxar", "Remove from favorites")
            } else {
                t("Sevimlilərə əlavə et", "Add to favorites")
            })
            .clicked()
        {
            acts.push(Act::Fav(rels[0].clone()));
            ui.close();
        }
    }
    if let Some((p, i)) = pl {
        ui.separator();
        if i > 0 && ui.button(t("Yuxarı", "Move up")).clicked() {
            acts.push(Act::PlMove(p, i, true));
            ui.close();
        }
        if i + 1 < app.s.playlists[p].tracks.len() && ui.button(t("Aşağı", "Move down")).clicked()
        {
            acts.push(Act::PlMove(p, i, false));
            ui.close();
        }
        if ui
            .button(RichText::new(t("Pleylistdən çıxar", "Remove from playlist")).color(DANGER))
            .clicked()
        {
            acts.push(Act::PlRemove(p, i));
            ui.close();
        }
    }
    if one {
        ui.separator();
        if ui.button(t("Məlumatları redaktə et", "Edit info")).clicked() {
            acts.push(Act::Edit(rels[0].clone()));
            ui.close();
        }
        if ui.button(t("Qovluqda göstər", "Show in folder")).clicked() {
            acts.push(Act::Reveal(rels[0].clone()));
            ui.close();
        }
        if let Some(tr) = app.track(&rels[0]) {
            if !tr.album.is_empty() && ui.button(t("Alboma keç", "Go to album")).clicked() {
                acts.push(Act::Go(View::Album(tr.album_key())));
                ui.close();
            }
            if !tr.artist.is_empty() && ui.button(t("İfaçıya keç", "Go to artist")).clicked() {
                acts.push(Act::Go(View::Artist(tr.artist_key())));
                ui.close();
            }
        }
    }
}

/// Onlayn mahnı menyusu: faylı olmadığı üçün redaktə/qovluq/pleylist yoxdur.
fn online_menu(ui: &mut Ui, rels: &[String], acts: &mut Vec<Act>) {
    if ui.button(t("Oynat", "Play")).clicked() {
        acts.push(Act::Play(rels.to_vec(), 0));
        ui.close();
    }
    if ui.button(t("Növbəti oynat", "Play next")).clicked() {
        acts.push(Act::PlayNext(rels.to_vec()));
        ui.close();
    }
    if ui.button(t("Növbəyə əlavə et", "Add to queue")).clicked() {
        acts.push(Act::Enqueue(rels.to_vec()));
        ui.close();
    }
    ui.separator();
    if ui.button(t("Kitabxanaya yüklə (M4A)", "Download to library (M4A)")).clicked() {
        acts.push(Act::Download(rels.to_vec()));
        ui.close();
    }
    if rels.len() == 1 {
        if let Some(id) = crate::stream::video_id(&rels[0]) {
            if ui.button(t("YouTube-da aç", "Open on YouTube")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::stream::watch_url(id)));
                ui.close();
            }
        }
    }
}

/// Sağ klik menyusu; `open` = "⋮" basılıb (sol klik ilə də açılsın).
fn menu_popup(resp: &egui::Response, open: bool) -> egui::Popup<'_> {
    let p = egui::Popup::context_menu(resp);
    if open {
        p.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        p
    }
}

/// Virtuallaşdırılmış mahnı siyahısı (on minlərlə mahnıda da axıcı).
fn track_list(
    ui: &mut Ui,
    app: &mut App,
    idx: &[usize],
    numbered: bool,
    pl: Option<usize>,
    acts: &mut Vec<Act>,
) {
    let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
    let playing = app.is_playing();
    let current = app.current.clone();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, ROW_H, idx.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for k in range {
                let i = idx[k];
                let tr = &app.tracks[i];
                let is_cur = current.as_deref() == Some(tr.rel.as_str());
                let fav = app.s.favorites.contains(&tr.rel);
                let root = app.s.music_dir.clone();
                let resp = track_row(
                    ui,
                    &mut app.art,
                    &root,
                    &app.tracks[i],
                    is_cur,
                    playing,
                    fav,
                    numbered.then_some(k + 1),
                );
                let more = resp.hovered()
                    && ui.input(|inp| {
                        inp.pointer
                            .interact_pos()
                            .map(|p| p.x > resp.rect.right() - 48.0)
                            .unwrap_or(false)
                    });
                if resp.double_clicked() || (resp.clicked() && !more) {
                    acts.push(Act::Play(rels.clone(), k));
                }
                let pl_pos = pl.map(|p| (p, k));
                let rel = rels[k].clone();
                menu_popup(&resp, more && resp.clicked())
                    .show(|ui| track_menu(ui, app, &[rel], pl_pos, acts));
            }
        });
}

// ------------------------------------------------------------ əsas

impl eframe::App for App {
    /// Pəncərə gizli (tray) olanda da çağırılır: növbəti mahnı, taymer, media düymələri.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut acts: Vec<Act> = Vec::new();
        // Əsas pəncərə tray-dədirsə yalnız mini pleyer çəkilir
        if self.hidden {
            mini_window(&ctx, self);
            return;
        }

        keyboard(self, &ctx, &mut acts);

        egui::Panel::bottom("player")
            .exact_size(88.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(SURFACE2)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| player_bar(ui, self, &mut acts));

        egui::Panel::left("nav")
            .exact_size(228.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(0x0C, 0x0C, 0x0C))
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ui, |ui| nav(ui, self, &mut acts));

        if self.s.show_queue {
            egui::Panel::right("queue")
                .default_size(320.0)
                .resizable(true)
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(Color32::from_rgb(0x0C, 0x0C, 0x0C))
                        .inner_margin(Margin::symmetric(0, 14)),
                )
                .show(ui, |ui| queue_panel(ui, self, &mut acts));
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(SURFACE).inner_margin(Margin {
                left: 24,
                right: 16,
                top: 16,
                bottom: 0,
            }))
            .show(ui, |ui| main_view(ui, self, &mut acts));

        modals(&ctx, self, &mut acts);
        drop_zone(&ctx, self);
        toast(&ctx, self);
        mini_window(&ctx, self);

        for a in acts {
            apply(self, a);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_now();
    }
}

fn apply(app: &mut App, a: Act) {
    match a {
        Act::Play(list, i) => app.play_list(list, i),
        Act::Shuffle(list) => app.shuffle_play(list),
        Act::PlayNext(r) => app.play_next(r),
        Act::Enqueue(r) => app.enqueue(r),
        Act::Fav(r) => app.toggle_fav(&r),
        Act::AddTo(p, r) => app.add_to_playlist(p, r),
        Act::NewPlaylist(r) => {
            app.modal = Some(Modal::NewPlaylist {
                name: String::new(),
                add: r,
            })
        }
        Act::PlRemove(p, i) => {
            if let Some(pl) = app.s.playlists.get_mut(p) {
                if i < pl.tracks.len() {
                    pl.tracks.remove(i);
                }
            }
            app.mark_dirty();
        }
        Act::PlMove(p, i, up) => {
            if let Some(pl) = app.s.playlists.get_mut(p) {
                let j = if up { i.wrapping_sub(1) } else { i + 1 };
                if i < pl.tracks.len() && j < pl.tracks.len() {
                    pl.tracks.swap(i, j);
                }
            }
            app.mark_dirty();
        }
        Act::Reveal(r) => app.reveal(&r),
        Act::Go(v) => {
            app.search.clear();
            app.go(v)
        }
        Act::Jump(i) => app.jump(i),
        Act::QRemove(i) => app.queue_remove(i),
        Act::QMove(i, up) => app.queue_move(i, up),
        Act::QClear => {
            let cur = app.current.clone();
            app.s.queue = cur.into_iter().collect();
            app.s.queue_pos = 0;
            app.mark_dirty();
        }
        Act::Modal(m) => app.modal = Some(m),
        Act::Edit(r) => app.begin_edit(&r),
        Act::Download(r) => app.download_online(&r),
        Act::ExportM3u(i) => {
            let name = app.s.playlists.get(i).map(|p| p.name.clone()).unwrap_or_default();
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("M3U", &["m3u8"])
                .set_file_name(format!("{name}.m3u8"))
                .save_file()
            {
                app.export_m3u(i, &f);
            }
        }
        Act::RemoveRadio(u) => app.remove_radio(&u),
    }
}

fn keyboard(app: &mut App, ctx: &egui::Context, acts: &mut Vec<Act>) {
    // Ayarlarda qısayol yazılır — düymələr ona gedir
    if app.capture.is_some() {
        return;
    }
    let typing = ctx.egui_wants_keyboard_input();
    let (space, esc, next, prev, find, fwd, bwd) = ctx.input(|i| {
        (
            i.key_pressed(Key::Space),
            i.key_pressed(Key::Escape),
            i.modifiers.command && i.key_pressed(Key::ArrowRight),
            i.modifiers.command && i.key_pressed(Key::ArrowLeft),
            i.modifiers.command && i.key_pressed(Key::F),
            !i.modifiers.command && i.key_pressed(Key::ArrowRight),
            !i.modifiers.command && i.key_pressed(Key::ArrowLeft),
        )
    });
    if esc {
        if app.modal.is_some() {
            app.modal = None;
            ctx.request_repaint();
        } else if !app.search.is_empty() {
            app.search.clear();
        } else {
            app.go_back();
        }
    }
    if typing || app.modal.is_some() {
        return;
    }
    if space {
        app.toggle();
    }
    if next {
        app.next(false);
    }
    if prev {
        app.prev();
    }
    if fwd {
        let p = app.engine.position();
        app.engine.seek((p + 5.0).min(app.duration()));
    }
    if bwd {
        let p = app.engine.position();
        app.engine.seek((p - 5.0).max(0.0));
    }
    if find {
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
    }
    let _ = acts;
}

// ------------------------------------------------------------ sol menyu

fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    extra: Option<String>,
) -> egui::Response {
    let has_extra = extra.is_some();
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 0.0, SURFACE2);
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
            0.0,
            ACCENT,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(0x18, 0x18, 0x18));
    }
    let c = if selected { TEXT } else { TEXT2 };
    icons::image(icon, 18.0, if selected { ACCENT } else { c }).paint_at(
        ui,
        Rect::from_center_size(
            egui::pos2(rect.left() + 24.0, rect.center().y),
            Vec2::splat(18.0),
        ),
    );
    let font = if selected {
        FontId::new(14.0, FontFamily::Name(crate::fonts::BOLD.into()))
    } else {
        FontId::proportional(14.0)
    };
    let clip = ui.painter_at(Rect::from_min_max(
        rect.min,
        egui::pos2(
            rect.right() - if extra.is_some() { 36.0 } else { 4.0 },
            rect.bottom(),
        ),
    ));
    elide(
        &clip,
        egui::pos2(rect.left() + 46.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        if selected {
            TEXT
        } else {
            Color32::from_gray(200)
        },
        rect.width() - 46.0 - if has_extra { 40.0 } else { 8.0 },
    );
    if let Some(e) = extra {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            e,
            FontId::proportional(12.0),
            TEXT2,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn nav(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, ACCENT);
        icons::image(icons::NOTE, 18.0, ON_ACCENT)
            .paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(18.0)));
        ui.add_space(4.0);
        ui.label(bold("Lite Music", 19.0));
    });
    ui.add_space(18.0);

    let v = app.view.clone();
    let n = app.tracks.len();
    let g = groups(app);
    let items: [(Icon, &str, View, Option<String>); 7] = [
        (
            icons::NOTE,
            t("Mahnılar", "Songs"),
            View::Songs,
            Some(n.to_string()),
        ),
        (
            icons::ALBUM,
            t("Albomlar", "Albums"),
            View::Albums,
            Some(g.albums.len().to_string()),
        ),
        (
            icons::PERSON,
            t("İfaçılar", "Artists"),
            View::Artists,
            Some(g.artists.len().to_string()),
        ),
        (
            icons::FOLDER,
            t("Qovluqlar", "Folders"),
            View::Folders,
            Some(g.folders.len().to_string()),
        ),
        (
            icons::HEART,
            t("Sevimlilər", "Favorites"),
            View::Favorites,
            Some(app.s.favorites.len().to_string()),
        ),
        (
            icons::CHART,
            t("Ağıllı siyahılar", "Smart lists"),
            View::Smart(0),
            None,
        ),
        (
            icons::ONLINE,
            t("Onlayn", "Online"),
            View::Online,
            app.s.online.as_ref().map(|l| l.entries.len().to_string()),
        ),
    ];
    for (icon, label, view, extra) in items {
        let sel = std::mem::discriminant(&v) == std::mem::discriminant(&view)
            || matches!(
                (&v, &view),
                (View::Album(_), View::Albums)
                    | (View::Artist(_), View::Artists)
                    | (View::Folder(_), View::Folders)
                    | (View::Smart(_), View::Smart(_))
            );
        if nav_item(ui, icon, label, sel, extra).clicked() {
            acts.push(Act::Go(view));
        }
    }

    ui.add_space(18.0);
    ui.horizontal(|ui| {
        section(ui, t("Pleylistlər", "Playlists"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_btn(
                ui,
                icons::PLUS,
                14.0,
                TEXT2,
                t("Yeni pleylist", "New playlist"),
            )
            .clicked()
            {
                acts.push(Act::NewPlaylist(vec![]));
            }
            if icon_btn(ui, icons::FOLDER, 14.0, TEXT2, t("M3U pleylisti idxal et", "Import an M3U playlist"))
                .clicked()
            {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("M3U", &["m3u", "m3u8"])
                    .pick_file()
                {
                    app.import_m3u(&f);
                }
            }
        });
    });
    let foot = 3.0 * 42.0 + 12.0;
    let h = (ui.available_height() - foot).max(60.0);
    egui::ScrollArea::vertical()
        .max_height(h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if app.s.playlists.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t("Hələ pleylist yoxdur", "No playlists yet"))
                        .color(TEXT2)
                        .size(12.5),
                );
            }
            for (i, p) in app.s.playlists.iter().enumerate() {
                let sel = v == View::Playlist(i);
                let r = nav_item(
                    ui,
                    icons::PLAYLIST,
                    &p.name,
                    sel,
                    Some(p.tracks.len().to_string()),
                );
                // Mahnını pleylistin üstünə sürüşdürüb buraxmaq
                if r.clicked() {
                    acts.push(Act::Go(View::Playlist(i)));
                }
                r.context_menu(|ui| {
                    if ui.button(t("M3U kimi ixrac et", "Export as M3U")).clicked() {
                        acts.push(Act::ExportM3u(i));
                        ui.close();
                    }
                    if ui.button(t("Adını dəyiş", "Rename")).clicked() {
                        acts.push(Act::Modal(Modal::Rename {
                            idx: i,
                            name: p.name.clone(),
                        }));
                        ui.close();
                    }
                    if ui
                        .button(RichText::new(t("Pleylisti sil", "Delete playlist")).color(DANGER))
                        .clicked()
                    {
                        acts.push(Act::Modal(Modal::DeletePlaylist(i)));
                        ui.close();
                    }
                });
            }
        });

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if nav_item(ui, icons::SETTINGS, t("Ayarlar", "Settings"), false, None).clicked() {
            acts.push(Act::Modal(Modal::Settings));
        }
        if nav_item(
            ui,
            icons::ADD_FILE,
            t("Musiqi əlavə et", "Add music"),
            false,
            None,
        )
        .clicked()
        {
            pick_files(app);
        }
        let busy = app.dl.busy();
        if nav_item(
            ui,
            icons::DOWNLOAD,
            t("YouTube-dan yüklə", "From YouTube"),
            false,
            busy.then(|| "•".to_string()),
        )
        .clicked()
        {
            acts.push(Act::Modal(Modal::YouTube));
        }
    });
}

fn pick_files(app: &mut App) {
    if let Some(files) = rfd::FileDialog::new()
        .set_title(t("Musiqi əlavə et", "Add music"))
        .add_filter(t("Musiqi", "Music"), crate::library::EXTS)
        .pick_files()
    {
        app.import(files);
    }
}

// ------------------------------------------------------------ mərkəz

fn header(ui: &mut Ui, app: &mut App, title: &str, sub: &str, back: bool, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if back && icon_btn(ui, icons::BACK, 20.0, TEXT, t("Geri", "Back")).clicked() {
            app.go_back();
        }
        ui.vertical(|ui| {
            ui.add(egui::Label::new(bold(title, 26.0)).truncate());
            if !sub.is_empty() {
                ui.label(RichText::new(sub).color(TEXT2).size(13.0));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            search_box(ui, app)
        });
    });
    let _ = acts;
    ui.add_space(10.0);
}

fn search_box(ui: &mut Ui, app: &mut App) {
    // Adi, tək TextEdit: öz fonu və ikon üçün sol boşluq; ikonlar üstündən çəkilir
    let w = 280.0f32.min(ui.available_width() * 0.6);
    let r = ui.add_sized(
        [w, 36.0],
        egui::TextEdit::singleline(&mut app.search)
            .id(egui::Id::unique("search"))
            .frame(
                Frame::new()
                    .fill(SURFACE2)
                    .inner_margin(Margin { left: 36, right: 30, top: 9, bottom: 9 }),
            )
            .hint_text(t("Mahnı, ifaçı, albom axtar…", "Search songs, artists, albums…")),
    );
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, 0.0, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    }
    icons::image(icons::SEARCH, 16.0, if r.has_focus() { ACCENT } else { TEXT2 }).paint_at(
        ui,
        Rect::from_center_size(egui::pos2(r.rect.left() + 18.0, r.rect.center().y), Vec2::splat(16.0)),
    );
    if !app.search.is_empty() {
        let cr = Rect::from_center_size(egui::pos2(r.rect.right() - 16.0, r.rect.center().y), Vec2::splat(22.0));
        let resp = ui.interact(cr, ui.scope_id().with("clr"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        icons::image(icons::CLOSE, 14.0, if resp.hovered() { TEXT } else { TEXT2 })
            .paint_at(ui, Rect::from_center_size(cr.center(), Vec2::splat(14.0)));
        if resp.clicked() {
            app.search.clear();
        }
    }
}

fn play_buttons(ui: &mut Ui, rels: &[String], acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if button(ui, t("Oynat", "Play"), true).clicked() {
            acts.push(Act::Play(rels.to_vec(), 0));
        }
        if button(ui, t("Qarışıq oynat", "Shuffle play"), false).clicked() {
            acts.push(Act::Shuffle(rels.to_vec()));
        }
    });
    ui.add_space(8.0);
}

fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        icons::image(icons::NOTE, 40.0, LINE).paint_at(
            ui,
            Rect::from_center_size(
                ui.cursor().center_top() + egui::vec2(0.0, 20.0),
                Vec2::splat(40.0),
            ),
        );
        ui.add_space(52.0);
        ui.label(RichText::new(text).color(TEXT2).size(15.0));
    });
}

fn main_view(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    if app.tracks.is_empty()
        && !matches!(app.view, View::Playlist(_) | View::NowPlaying | View::Online | View::Smart(_))
    {
        return welcome(ui, app, acts);
    }
    let q = app.search.trim().to_lowercase();
    let g = groups(app);
    match app.view.clone() {
        View::Songs => {
            let idx: Vec<usize> = (0..app.tracks.len())
                .filter(|&i| matches(&app.tracks[i], &q))
                .collect();
            let sub = format!("{} {}", idx.len(), t("mahnı", "songs"));
            header(ui, app, t("Mahnılar", "Songs"), &sub, false, acts);
            let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
            play_buttons(ui, &rels, acts);
            if idx.is_empty() {
                return empty(ui, t("Heç nə tapılmadı", "Nothing found"));
            }
            track_list(ui, app, &idx, false, None, acts);
        }
        View::Favorites => {
            let idx: Vec<usize> = app
                .s
                .favorites
                .iter()
                .filter_map(|r| app.by_rel.get(r).copied())
                .filter(|&i| matches(&app.tracks[i], &q))
                .collect();
            let sub = format!("{} {}", idx.len(), t("mahnı", "songs"));
            header(ui, app, t("Sevimlilər", "Favorites"), &sub, false, acts);
            if idx.is_empty() {
                return empty(
                    ui,
                    t(
                        "Mahnının üstündə sağ klik → Sevimlilərə əlavə et",
                        "Right-click a song → Add to favorites",
                    ),
                );
            }
            let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
            play_buttons(ui, &rels, acts);
            track_list(ui, app, &idx, false, None, acts);
        }
        View::Albums => {
            let list: Vec<(&String, &crate::ui::Album)> = g
                .albums
                .iter()
                .filter(|(_, a)| {
                    q.is_empty()
                        || a.name.to_lowercase().contains(&q)
                        || a.artist.to_lowercase().contains(&q)
                })
                .collect();
            let sub = format!("{} {}", list.len(), t("albom", "albums"));
            header(ui, app, t("Albomlar", "Albums"), &sub, false, acts);
            album_grid(ui, app, &list, acts);
        }
        View::Album(key) => {
            let Some(a) = g.albums.get(&key) else {
                return app.go_back();
            };
            let idx: Vec<usize> = a
                .tracks
                .iter()
                .copied()
                .filter(|&i| matches(&app.tracks[i], &q))
                .collect();
            detail_header(
                ui,
                app,
                &idx,
                if a.name.is_empty() {
                    unknown_album()
                } else {
                    &a.name
                },
                if a.artist.is_empty() {
                    unknown_artist()
                } else {
                    &a.artist
                },
                acts,
            );
            track_list(ui, app, &idx, true, None, acts);
        }
        View::Artists => {
            let sub = format!("{} {}", g.artists.len(), t("ifaçı", "artists"));
            header(ui, app, t("İfaçılar", "Artists"), &sub, false, acts);
            let list: Vec<(&String, &(String, Vec<usize>))> = g
                .artists
                .iter()
                .filter(|(k, _)| q.is_empty() || k.contains(&q))
                .collect();
            let root = app.s.music_dir.clone();
            simple_list(ui, list.len(), |ui, k| {
                let (key, (name, tr)) = list[k];
                let albums = tr
                    .iter()
                    .filter(|&&i| !app.tracks[i].album.is_empty())
                    .map(|&i| app.tracks[i].album.to_lowercase())
                    .collect::<std::collections::HashSet<_>>()
                    .len();
                let sub = if albums > 0 {
                    format!("{} {} · {} {}", tr.len(), t("mahnı", "songs"), albums, t("albom", "albums"))
                } else {
                    format!("{} {}", tr.len(), t("mahnı", "songs"))
                };
                // İfaçının ilk şəkilli mahnısının üz qabığı
                let tex = tr
                    .iter()
                    .find(|&&i| app.tracks[i].has_art)
                    .and_then(|&i| app.art.thumb(&root, &app.tracks[i]));
                let title = if name.is_empty() { unknown_artist() } else { name };
                if group_row_tex(ui, icons::PERSON, tex.as_ref(), title, &sub).clicked() {
                    acts.push(Act::Go(View::Artist(key.clone())));
                }
            });
        }
        View::Artist(key) => {
            let Some((name, tr)) = g.artists.get(&key) else {
                return app.go_back();
            };
            let idx: Vec<usize> = tr
                .iter()
                .copied()
                .filter(|&i| matches(&app.tracks[i], &q))
                .collect();
            let sub = format!("{} {}", idx.len(), t("mahnı", "songs"));
            header(
                ui,
                app,
                if name.is_empty() {
                    unknown_artist()
                } else {
                    name
                },
                &sub,
                true,
                acts,
            );
            let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
            play_buttons(ui, &rels, acts);
            track_list(ui, app, &idx, false, None, acts);
        }
        View::Folders => {
            let sub = format!("{} {}", g.folders.len(), t("qovluq", "folders"));
            header(ui, app, t("Qovluqlar", "Folders"), &sub, false, acts);
            let list: Vec<(&String, &Vec<usize>)> = g
                .folders
                .iter()
                .filter(|(k, _)| q.is_empty() || k.to_lowercase().contains(&q))
                .collect();
            simple_list(ui, list.len(), |ui, k| {
                let (dir, tr) = list[k];
                let name = if dir.is_empty() {
                    t("Əsas qovluq", "Main folder").to_string()
                } else {
                    dir.clone()
                };
                if group_row(
                    ui,
                    icons::FOLDER,
                    &name,
                    &format!("{} {}", tr.len(), t("mahnı", "songs")),
                )
                .clicked()
                {
                    acts.push(Act::Go(View::Folder(dir.clone())));
                }
            });
        }
        View::Folder(dir) => {
            let Some(tr) = g.folders.get(&dir) else {
                return app.go_back();
            };
            let idx: Vec<usize> = tr
                .iter()
                .copied()
                .filter(|&i| matches(&app.tracks[i], &q))
                .collect();
            let title = if dir.is_empty() {
                t("Əsas qovluq", "Main folder").to_string()
            } else {
                dir.rsplit('/').next().unwrap_or(&dir).to_string()
            };
            let sub = format!(
                "{} · {} {}",
                if dir.is_empty() {
                    "/".into()
                } else {
                    dir.clone()
                },
                idx.len(),
                t("mahnı", "songs")
            );
            header(ui, app, &title, &sub, true, acts);
            let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
            play_buttons(ui, &rels, acts);
            track_list(ui, app, &idx, false, None, acts);
        }
        View::Playlist(p) => {
            let Some(pl) = app.s.playlists.get(p).cloned() else {
                app.view = View::Songs;
                return;
            };
            // Pleylistdə silinmiş fayllar sadəcə görünmür (pleylistdən silinmir)
            let idx: Vec<usize> = pl
                .tracks
                .iter()
                .filter_map(|r| app.by_rel.get(r).copied())
                .filter(|&i| matches(&app.tracks[i], &q))
                .collect();
            let secs: f64 = idx.iter().map(|&i| app.tracks[i].secs).sum();
            let sub = format!("{} {} · {}", idx.len(), t("mahnı", "songs"), fmt_time(secs));
            header(ui, app, &pl.name, &sub, false, acts);
            ui.horizontal(|ui| {
                let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
                if button(ui, t("Oynat", "Play"), true).clicked() {
                    acts.push(Act::Play(rels.clone(), 0));
                }
                if button(ui, t("Qarışıq oynat", "Shuffle play"), false).clicked() {
                    acts.push(Act::Shuffle(rels));
                }
                if button(ui, t("Adını dəyiş", "Rename"), false).clicked() {
                    acts.push(Act::Modal(Modal::Rename {
                        idx: p,
                        name: pl.name.clone(),
                    }));
                }
                if button(ui, t("M3U ixrac", "Export M3U"), false).clicked() {
                    acts.push(Act::ExportM3u(p));
                }
                if button(ui, t("Sil", "Delete"), false).clicked() {
                    acts.push(Act::Modal(Modal::DeletePlaylist(p)));
                }
            });
            ui.add_space(8.0);
            if idx.is_empty() {
                return empty(
                    ui,
                    t(
                        "Pleylist boşdur — mahnının üstündə sağ klik → Pleylistə əlavə et",
                        "Playlist is empty — right-click a song → Add to playlist",
                    ),
                );
            }
            // pleylist mövqeləri axtarışsız göstərilir ki, Yuxarı/Aşağı düz işləsin
            if q.is_empty() {
                playlist_list(ui, app, p, &pl.tracks, acts);
            } else {
                track_list(ui, app, &idx, false, None, acts);
            }
        }
        View::NowPlaying => now_playing(ui, app, acts),
        View::Online => online_view(ui, app, &q, acts),
        View::Smart(k) => smart_view(ui, app, k, &q, acts),
    }
}

// ------------------------------------------------------------ onlayn (YouTube) pleylist

fn online_tabs(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        if chip(ui, "YouTube", app.online_tab == 0).clicked() {
            app.online_tab = 0;
        }
        if chip(ui, t("Radio", "Radio"), app.online_tab == 1).clicked() {
            app.online_tab = 1;
        }
    });
    ui.add_space(8.0);
}

/// İnternet radiosu: stansiyalar siyahısı və yeni stansiya formu.
fn radio_view(ui: &mut Ui, app: &mut App, q: &str, acts: &mut Vec<Act>) {
    let all = app.radio_rels();
    let sub = format!("{} {}", all.len(), t("stansiya · canlı yayım", "stations · live"));
    header(ui, app, t("İnternet radiosu", "Internet radio"), &sub, false, acts);
    online_tabs(ui, app);
    let mut add = false;
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.radio_form.0)
                .background_color(SURFACE2)
                .hint_text(t("Ad", "Name"))
                .desired_width(170.0)
                .margin(Margin::symmetric(10, 10)),
        );
        let r = ui.add(
            egui::TextEdit::singleline(&mut app.radio_form.1)
                .background_color(SURFACE2)
                .hint_text(t("Axın linki (http…, .pls, .m3u)", "Stream link (http…, .pls, .m3u)"))
                .desired_width((ui.available_width() - 130.0).max(160.0))
                .margin(Margin::symmetric(10, 10)),
        );
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            add = true;
        }
        if button(ui, t("Əlavə et", "Add"), true).clicked() {
            add = true;
        }
    });
    if add {
        let (n, u) = app.radio_form.clone();
        if u.trim().starts_with("http") {
            app.add_radio(&n, &u);
            app.radio_form = (String::new(), String::new());
        } else {
            app.notify(t("Link http ilə başlamalıdır", "The link must start with http").into());
        }
    }
    ui.add_space(10.0);
    let rels: Vec<String> = all
        .iter()
        .filter(|r| app.track(r).map(|t| matches(t, q)).unwrap_or(false))
        .cloned()
        .collect();
    if rels.is_empty() {
        return empty(ui, t("Stansiya yoxdur — yuxarıdan əlavə et", "No stations — add one above"));
    }
    let playing = app.is_playing();
    let current = app.current.clone();
    let root = app.s.music_dir.clone();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (k, rel) in rels.iter().enumerate() {
            let Some(tr) = app.track(rel).cloned() else { continue };
            let is_cur = current.as_deref() == Some(rel.as_str());
            let resp = track_row(ui, &mut app.art, &root, &tr, is_cur, playing, false, Some(k + 1));
            let more = resp.hovered()
                && ui.input(|inp| {
                    inp.pointer
                        .interact_pos()
                        .map(|p| p.x > resp.rect.right() - 48.0)
                        .unwrap_or(false)
                });
            if resp.double_clicked() || (resp.clicked() && !more) {
                acts.push(Act::Play(vec![rel.clone()], 0));
            }
            menu_popup(&resp, more && resp.clicked())
                .show(|ui| track_menu(ui, app, std::slice::from_ref(rel), None, acts));
        }
    });
}

// ------------------------------------------------------------ ağıllı siyahılar

fn smart_view(ui: &mut Ui, app: &mut App, k: u8, q: &str, acts: &mut Vec<Act>) {
    let plays = |app: &App, i: usize| app.s.plays.get(&app.tracks[i].rel).copied().unwrap_or(0);
    let mut idx: Vec<usize> = (0..app.tracks.len())
        .filter(|&i| matches(&app.tracks[i], q))
        .collect();
    match k {
        0 => {
            idx.retain(|&i| plays(app, i) > 0);
            idx.sort_by_key(|&i| std::cmp::Reverse(plays(app, i)));
            idx.truncate(100);
        }
        1 => {
            idx.sort_by_key(|&i| std::cmp::Reverse(app.tracks[i].added));
            idx.truncate(100);
        }
        _ => idx.retain(|&i| plays(app, i) == 0),
    }
    let sub = format!("{} {}", idx.len(), t("mahnı", "songs"));
    header(ui, app, t("Ağıllı siyahılar", "Smart lists"), &sub, false, acts);
    ui.horizontal(|ui| {
        for (n, label) in [
            t("Ən çox dinlənən", "Most played"),
            t("Son əlavə olunan", "Recently added"),
            t("Heç dinlənməyən", "Never played"),
        ]
        .iter()
        .enumerate()
        {
            if chip(ui, label, k == n as u8).clicked() {
                app.view = View::Smart(n as u8);
            }
        }
    });
    ui.add_space(8.0);
    if idx.is_empty() {
        return empty(
            ui,
            if k == 0 {
                t("Hələ heç nə dinlənməyib", "Nothing played yet")
            } else {
                t("Mahnı yoxdur", "No songs")
            },
        );
    }
    let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
    play_buttons(ui, &rels, acts);
    track_list(ui, app, &idx, false, None, acts);
}

fn online_view(ui: &mut Ui, app: &mut App, q: &str, acts: &mut Vec<Act>) {
    if app.online_tab == 1 {
        return radio_view(ui, app, q, acts);
    }
    let all = app.online_rels();
    let rels: Vec<String> = all
        .iter()
        .filter(|r| app.track(r).map(|t| matches(t, q)).unwrap_or(false))
        .cloned()
        .collect();
    let title = app
        .s
        .online
        .as_ref()
        .map(|l| l.title.clone())
        .unwrap_or_else(|| t("Onlayn dinlə", "Listen online").into());
    let secs: f64 = all.iter().filter_map(|r| app.track(r)).map(|t| t.secs).sum();
    let sub = if all.is_empty() {
        t("YouTube pleylistini yükləmədən dinlə", "Listen to a YouTube playlist without downloading").to_string()
    } else {
        format!("{} {} · {} · {}", all.len(), t("mahnı", "songs"), fmt_time(secs), t("yüklənmir, birbaşa çalınır", "streamed, not downloaded"))
    };
    header(ui, app, &title, &sub, false, acts);
    online_tabs(ui, app);

    // link sahəsi
    let mut go = false;
    ui.horizontal(|ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut app.yt_url)
                .background_color(SURFACE2)
                .hint_text(t("YouTube pleylist və ya video linki…", "YouTube playlist or video link…"))
                // Dinlə + Yenilə + Sil (təsdiqdə "Əminsən? Sil") üçün yer
                .desired_width(
                    (ui.available_width() - if app.s.online.is_some() { 420.0 } else { 130.0 }).max(160.0),
                )
                .margin(Margin::symmetric(10, 10)),
        );
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            go = true;
        }
        if button(ui, t("Dinlə", "Listen"), true).clicked() {
            go = true;
        }
        if let Some(url) = app.s.online.as_ref().map(|l| l.url.clone()) {
            if button(ui, t("Yenilə", "Refresh"), false)
                .on_hover_text(t("Pleylistdəki yeni mahnıları gətir", "Fetch new songs from the playlist"))
                .clicked()
                && !app.online_loading()
            {
                app.open_online(&url, false);
            }
            let armed = app
                .online_confirm
                .map(|t| t.elapsed() < std::time::Duration::from_secs(3))
                .unwrap_or(false);
            let label = if armed { t("Əminsən? Sil", "Sure? Remove") } else { t("Sil", "Remove") };
            if button(ui, label, false)
                .on_hover_text(t(
                    "Onlayn siyahını və növbədəki onlayn mahnıları sil",
                    "Remove the online list and its songs from the queue",
                ))
                .clicked()
                && !app.online_loading()
            {
                if armed {
                    app.clear_online();
                } else {
                    app.online_confirm = Some(std::time::Instant::now());
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
                }
            }
        }
    });
    if go {
        let url = app.yt_url.trim().to_string();
        if crate::youtube::looks_like_url(&url) {
            app.open_online(&url, true);
            app.yt_url.clear();
        } else {
            app.notify(t("Bu YouTube linki deyil", "That's not a YouTube link").into());
        }
    }
    if let Some(m) = &app.online_busy {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("⏳ {m}")).color(ACCENT).size(13.0));
    }
    ui.add_space(10.0);
    if all.is_empty() {
        if !app.online_loading() {
            empty(
                ui,
                t(
                    "Linki yapışdır və “Dinlə” bas. Son dinlədiyin pleylist burada qalır.",
                    "Paste a link and press “Listen”. Your last playlist stays here.",
                ),
            );
        }
        return;
    }
    ui.horizontal(|ui| {
        if button(ui, t("Oynat", "Play"), true).clicked() {
            acts.push(Act::Play(all.clone(), 0));
        }
        if button(ui, t("Qarışıq oynat", "Shuffle play"), false).clicked() {
            acts.push(Act::Shuffle(all.clone()));
        }
        if button(ui, t("Hamısını yüklə", "Download all"), false)
            .on_hover_text(t("Kitabxanaya M4A kimi yüklə", "Save to your library as M4A"))
            .clicked()
        {
            acts.push(Act::Download(all.clone()));
        }
    });
    ui.add_space(8.0);
    let playing = app.is_playing();
    let current = app.current.clone();
    let root = app.s.music_dir.clone();
    let mut area = egui::ScrollArea::vertical().auto_shrink(false);
    if std::mem::take(&mut app.online_scroll_top) {
        area = area.vertical_scroll_offset(0.0);
    }
    area
        .show_rows(ui, ROW_H, rels.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for k in range {
                let rel = rels[k].clone();
                let Some(tr) = app.track(&rel).cloned() else { continue };
                let is_cur = current.as_deref() == Some(rel.as_str());
                let resp = track_row(ui, &mut app.art, &root, &tr, is_cur, playing, false, Some(k + 1));
                let more = resp.hovered()
                    && ui.input(|inp| {
                        inp.pointer
                            .interact_pos()
                            .map(|p| p.x > resp.rect.right() - 48.0)
                            .unwrap_or(false)
                    });
                if resp.hovered() && !is_cur {
                    app.hover_prefetch(&rel);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
                }
                if resp.double_clicked() || (resp.clicked() && !more) {
                    let start = all.iter().position(|r| *r == rel).unwrap_or(0);
                    acts.push(Act::Play(all.clone(), start));
                }
                menu_popup(&resp, more && resp.clicked())
                    .show(|ui| track_menu(ui, app, &[rel], None, acts));
            }
        });
}

fn playlist_list(ui: &mut Ui, app: &mut App, p: usize, rels_all: &[String], acts: &mut Vec<Act>) {
    let items: Vec<(usize, usize)> = rels_all
        .iter()
        .enumerate()
        .filter_map(|(pos, r)| app.by_rel.get(r).map(|&i| (pos, i)))
        .collect();
    let rels: Vec<String> = items
        .iter()
        .map(|&(_, i)| app.tracks[i].rel.clone())
        .collect();
    let playing = app.is_playing();
    let current = app.current.clone();
    let root = app.s.music_dir.clone();
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        ROW_H,
        items.len(),
        |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for k in range {
                let (pos, i) = items[k];
                let tr = &app.tracks[i];
                let is_cur = current.as_deref() == Some(tr.rel.as_str());
                let fav = app.s.favorites.contains(&tr.rel);
                let resp = track_row(
                    ui,
                    &mut app.art,
                    &root,
                    &app.tracks[i],
                    is_cur,
                    playing,
                    fav,
                    Some(k + 1),
                );
                let more = resp.hovered()
                    && ui.input(|inp| {
                        inp.pointer
                            .interact_pos()
                            .map(|pp| pp.x > resp.rect.right() - 48.0)
                            .unwrap_or(false)
                    });
                if resp.double_clicked() || (resp.clicked() && !more) {
                    acts.push(Act::Play(rels.clone(), k));
                }
                let rel = rels[k].clone();
                menu_popup(&resp, more && resp.clicked())
                    .show(|ui| track_menu(ui, app, &[rel], Some((p, pos)), acts));
            }
        },
    );
}

fn detail_header(
    ui: &mut Ui,
    app: &mut App,
    idx: &[usize],
    title: &str,
    sub: &str,
    acts: &mut Vec<Act>,
) {
    let rels: Vec<String> = idx.iter().map(|&i| app.tracks[i].rel.clone()).collect();
    let secs: f64 = idx.iter().map(|&i| app.tracks[i].secs).sum();
    ui.horizontal(|ui| {
        if icon_btn(ui, icons::BACK, 20.0, TEXT, t("Geri", "Back")).clicked() {
            app.go_back();
        }
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| search_box(ui, app));
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(168.0), Sense::hover());
        let root = app.s.music_dir.clone();
        let tex = idx
            .first()
            .and_then(|&i| app.art.thumb_m(&root, &app.tracks[i]));
        cover(ui, r, tex.as_ref(), icons::ALBUM);
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.add_space(24.0);
            section(ui, t("Albom", "Album"));
            ui.add(egui::Label::new(bold(title, 28.0)).truncate());
            ui.label(
                RichText::new(format!(
                    "{sub} · {} {} · {}",
                    idx.len(),
                    t("mahnı", "songs"),
                    fmt_time(secs)
                ))
                .color(TEXT2),
            );
            ui.add_space(10.0);
            play_buttons(ui, &rels, acts);
        });
    });
    ui.add_space(10.0);
}

fn simple_list(ui: &mut Ui, n: usize, mut row: impl FnMut(&mut Ui, usize)) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, ROW_H, n, |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for k in range {
                row(ui, k);
            }
        });
}

fn group_row(ui: &mut Ui, icon: Icon, title: &str, sub: &str) -> egui::Response {
    group_row_tex(ui, icon, None, title, sub)
}

fn group_row_tex(ui: &mut Ui, icon: Icon, tex: Option<&TextureHandle>, title: &str, sub: &str) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_H), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, SURFACE2);
    }
    let ir = Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.center().y - 20.0),
        Vec2::splat(40.0),
    );
    cover(ui, ir, tex, icon);
    let p = ui.painter_at(Rect::from_min_max(
        egui::pos2(ir.right() + 14.0, rect.top()),
        egui::pos2(rect.right() - 40.0, rect.bottom()),
    ));
    elide(
        &p,
        egui::pos2(ir.right() + 14.0, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.5),
        TEXT,
        rect.right() - 54.0 - ir.right(),
    );
    elide(
        &p,
        egui::pos2(ir.right() + 14.0, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        sub,
        FontId::proportional(12.5),
        TEXT2,
        rect.right() - 54.0 - ir.right(),
    );
    ui.painter().text(
        egui::pos2(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "›",
        FontId::proportional(20.0),
        TEXT2,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn album_grid(ui: &mut Ui, app: &mut App, list: &[(&String, &Album)], acts: &mut Vec<Act>) {
    let tile = 168.0;
    let gap = 18.0;
    let cols = (((ui.available_width() + gap) / (tile + gap)).floor() as usize).max(1);
    let rows = list.len().div_ceil(cols);
    let row_h = tile + 56.0;
    let root = app.s.music_dir.clone();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, row_h, rows, |ui, range| {
            for r in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for c in 0..cols {
                        let k = r * cols + c;
                        let Some((key, a)) = list.get(k) else { break };
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(tile, row_h - 10.0), Sense::click());
                        let cr = Rect::from_min_size(rect.min, Vec2::splat(tile));
                        let first = a.tracks.iter().copied().find(|&i| app.tracks[i].has_art).unwrap_or(a.tracks[0]);
                        let tex = app.art.thumb_m(&root, &app.tracks[first]);
                        cover(ui, cr, tex.as_ref(), icons::ALBUM);
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(cr, 0.0, Color32::from_black_alpha(90));
                            let pr = Rect::from_min_size(
                                cr.right_bottom() - egui::vec2(52.0, 52.0),
                                Vec2::splat(40.0),
                            );
                            ui.painter().rect_filled(pr, 0.0, ACCENT);
                            icons::image(icons::PLAY, 20.0, ON_ACCENT).paint_at(
                                ui,
                                Rect::from_center_size(pr.center(), Vec2::splat(20.0)),
                            );
                        }
                        let p = ui.painter_at(Rect::from_min_size(
                            egui::pos2(rect.left(), cr.bottom()),
                            egui::vec2(tile, 50.0),
                        ));
                        elide(
                            &p,
                            egui::pos2(rect.left(), cr.bottom() + 16.0),
                            Align2::LEFT_CENTER,
                            if a.name.is_empty() {
                                unknown_album()
                            } else {
                                &a.name
                            },
                            FontId::proportional(14.0),
                            TEXT,
                            tile,
                        );
                        elide(
                            &p,
                            egui::pos2(rect.left(), cr.bottom() + 35.0),
                            Align2::LEFT_CENTER,
                            if a.name.is_empty() {
                                format!("{} {}", a.tracks.len(), t("mahnı", "songs"))
                            } else if a.artist.is_empty() {
                                unknown_artist().to_string()
                            } else {
                                a.artist.clone()
                            },
                            FontId::proportional(12.5),
                            TEXT2,
                            tile,
                        );
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        let rels: Vec<String> = a
                            .tracks
                            .iter()
                            .map(|&i| app.tracks[i].rel.clone())
                            .collect();
                        let on_play = resp.hovered()
                            && ui.input(|i| {
                                i.pointer
                                    .interact_pos()
                                    .map(|p| {
                                        p.x > cr.right() - 60.0
                                            && p.y > cr.bottom() - 60.0
                                            && p.y < cr.bottom()
                                    })
                                    .unwrap_or(false)
                            });
                        if resp.clicked() {
                            if on_play {
                                acts.push(Act::Play(rels.clone(), 0));
                            } else {
                                acts.push(Act::Go(View::Album((*key).clone())));
                            }
                        }
                        resp.context_menu(|ui| track_menu(ui, app, &rels, None, acts));
                    }
                });
            }
        });
}

fn welcome(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    ui.add_space(70.0);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, ACCENT);
        icons::image(icons::NOTE, 40.0, ON_ACCENT)
            .paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(40.0)));
        ui.add_space(18.0);
        if app.scanning {
            ui.label(bold(t("Yüklənir…", "Loading…"), 22.0));
            return;
        }
        ui.label(bold(
            t("Musiqi qovluğu boşdur", "Your music folder is empty"),
            24.0,
        ));
        ui.add_space(6.0);
        ui.label(
            RichText::new(t(
                "Mahnıları bu qovluğa at — burada avtomatik görünəcək:",
                "Put songs into this folder — they show up here automatically:",
            ))
            .color(TEXT2),
        );
        ui.label(
            RichText::new(app.s.music_dir.display().to_string())
                .color(TEXT)
                .monospace(),
        );
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            let w = 3.0 * 190.0;
            ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
            if button(ui, t("Musiqi əlavə et", "Add music"), true).clicked() {
                pick_files(app);
            }
            if button(ui, t("YouTube-dan yüklə", "From YouTube"), false).clicked() {
                acts.push(Act::Modal(Modal::YouTube));
            }
            if button(ui, t("Qovluğu aç", "Open folder"), false).clicked() {
                let d = app.s.music_dir.clone();
                crate::app::reveal_path(&d.join("."));
            }
        });
        ui.add_space(14.0);
        ui.label(
            RichText::new(t(
                "…və ya faylları bu pəncərəyə sürüşdürüb burax",
                "…or drag & drop files onto this window",
            ))
            .color(TEXT2)
            .size(12.5),
        );
    });
}

fn now_playing(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if icon_btn(ui, icons::DOWN, 20.0, TEXT, t("Bağla", "Close")).clicked() {
            app.go_back();
        }
        section(ui, t("İndi oxunur", "Now playing"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(clock_now()).size(15.0).color(TEXT2).monospace());
        });
    });
    let Some(rel) = app.current.clone() else {
        return empty(ui, t("Oynatmaq üçün mahnı seç", "Pick a song to play"));
    };
    let Some(tr) = app.track(&rel).cloned() else {
        return;
    };
    let lyrics = if app.s.show_lyrics { app.lyrics_for(&rel) } else { None };
    // Sözlər varsa və yer çatırsa: solda üz qabığı, sağda sözlər
    let wide = lyrics.is_some() && ui.available_width() > 760.0;
    let avail = ui.available_size();
    let col_w = if wide { (avail.x * 0.46).min(520.0) } else { avail.x };
    let side = (avail.y - if lyrics.is_some() && !wide { 330.0 } else { 150.0 })
        .min(col_w - 40.0)
        .clamp(140.0, 460.0);
    ui.add_space(10.0);
    let info = |ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        let root = app.s.music_dir.clone();
        let big = app.art.big(&root, &rel);
        cover(ui, r, big.as_ref(), if crate::stream::is_radio(&rel) { icons::RADIO } else { icons::NOTE });
        ui.add_space(18.0);
        ui.add(egui::Label::new(bold(&tr.title, 26.0)).truncate());
        ui.label(
            RichText::new(if tr.artist.is_empty() {
                unknown_artist()
            } else {
                &tr.artist
            })
            .color(TEXT2)
            .size(16.0),
        );
        if !tr.album.is_empty() {
            let r = ui.add(
                egui::Label::new(RichText::new(&tr.album).color(TEXT2).size(13.0))
                    .sense(Sense::click()),
            );
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                acts.push(Act::Go(View::Album(tr.album_key())));
            }
        }
    };
    if wide {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(col_w, avail.y - 20.0), Layout::top_down(Align::Center), |ui| {
                info(ui, app, acts)
            });
            ui.add_space(20.0);
            ui.vertical(|ui| lyrics_panel(ui, app, lyrics.as_deref().unwrap()));
        });
    } else {
        ui.vertical_centered(|ui| info(ui, app, acts));
        if let Some(l) = &lyrics {
            ui.add_space(14.0);
            ui.vertical_centered(|ui| lyrics_panel(ui, app, l));
        }
    }
}

/// Sözlər: sinxrondursa oxunan sətir sarı və ortada; sətrə klik — həmin yerə keç.
fn lyrics_panel(ui: &mut Ui, app: &mut App, l: &crate::lyrics::Lyrics) {
    let pos = app.engine.position();
    let cur = l.current(pos);
    let key = ui.scope_id().with("lyr-last");
    let last: Option<usize> = ui.ctx().memory(|m| m.data.get_temp(key)).flatten();
    let changed = last != cur;
    if changed {
        ui.ctx().memory_mut(|m| m.data.insert_temp(key, cur));
    }
    egui::ScrollArea::vertical()
        .id_salt("lyrics")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(8.0);
            for (i, (time, line)) in l.lines.iter().enumerate() {
                let active = Some(i) == cur;
                let text = if line.is_empty() { " ".to_string() } else { line.clone() };
                let rt = if active {
                    RichText::new(text).size(19.0).color(ACCENT).strong()
                } else if l.synced {
                    RichText::new(text).size(17.0).color(TEXT2)
                } else {
                    RichText::new(text).size(16.0).color(TEXT)
                };
                let mut lbl = egui::Label::new(rt).wrap();
                if time.is_some() {
                    lbl = lbl.sense(Sense::click());
                }
                let r = ui.add(lbl);
                let rect = r.rect;
                if let Some(t) = time {
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        app.engine.seek(*t);
                    }
                }
                if active && changed {
                    ui.scroll_to_rect(rect, Some(Align::Center));
                }
                ui.add_space(6.0);
            }
            ui.add_space(40.0);
        });
}

// ------------------------------------------------------------ növbə

fn queue_panel(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        section(
            ui,
            &format!("{} · {}", t("Növbə", "Queue"), app.s.queue.len()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            if icon_btn(ui, icons::CLOSE, 14.0, TEXT2, t("Bağla", "Close")).clicked() {
                app.s.show_queue = false;
                app.mark_dirty();
            }
            if app.s.queue.len() > 1
                && icon_btn(
                    ui,
                    icons::TRASH,
                    14.0,
                    TEXT2,
                    t("Növbəni təmizlə", "Clear queue"),
                )
                .clicked()
            {
                acts.push(Act::QClear);
            }
        });
    });
    ui.add_space(6.0);
    if app.s.queue.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t("Növbə boşdur", "Queue is empty")).color(TEXT2))
        });
        return;
    }
    let root = app.s.music_dir.clone();
    let cur = app.s.queue_pos;
    let n = app.s.queue.len();
    let mut scroll_to = None;
    if ui
        .ctx()
        .memory(|m| m.data.get_temp::<usize>(egui::Id::unique("q_last")))
        != Some(cur)
    {
        ui.ctx()
            .memory_mut(|m| m.data.insert_temp(egui::Id::unique("q_last"), cur));
        scroll_to = Some(cur);
    }
    let mut sa = egui::ScrollArea::vertical().auto_shrink(false);
    if let Some(c) = scroll_to {
        sa = sa.vertical_scroll_offset((c as f32 - 2.0).max(0.0) * Q_ROW_H);
    }
    sa.show_rows(ui, Q_ROW_H, n, |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for k in range {
            let rel = app.s.queue[k].clone();
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), Q_ROW_H), Sense::click());
            let is_cur = k == cur;
            if is_cur {
                ui.painter().rect_filled(rect, 0.0, SURFACE2);
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                    0.0,
                    ACCENT,
                );
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_rgb(0x18, 0x18, 0x18));
            }
            let cr = Rect::from_min_size(
                egui::pos2(rect.left() + 14.0, rect.center().y - 17.0),
                Vec2::splat(34.0),
            );
            let tr = app.track(&rel).cloned();
            let tex = tr.as_ref().and_then(|t| app.art.thumb(&root, t));
            cover(ui, cr, tex.as_ref(), icons::NOTE);
            let dim = k < cur;
            let (title, artist) = tr
                .as_ref()
                .map(|t| (t.title.clone(), t.artist.clone()))
                .unwrap_or((rel.clone(), String::new()));
            let right = if resp.hovered() {
                rect.right() - 96.0
            } else {
                rect.right() - 10.0
            };
            let p = ui.painter_at(Rect::from_min_max(
                egui::pos2(cr.right() + 10.0, rect.top()),
                egui::pos2(right, rect.bottom()),
            ));
            elide(
                &p,
                egui::pos2(cr.right() + 10.0, rect.center().y - 8.0),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(13.5),
                if is_cur {
                    ACCENT
                } else if dim {
                    TEXT2
                } else {
                    TEXT
                },
                right - cr.right() - 10.0,
            );
            elide(
                &p,
                egui::pos2(cr.right() + 10.0, rect.center().y + 9.0),
                Align2::LEFT_CENTER,
                if artist.is_empty() {
                    unknown_artist().to_string()
                } else {
                    artist
                },
                FontId::proportional(12.0),
                TEXT2,
                right - cr.right() - 10.0,
            );
            let mut handled = false;
            if resp.hovered() {
                let btns: [(Icon, Act, bool); 3] = [
                    (icons::UP, Act::QMove(k, true), k > 0),
                    (icons::DOWN, Act::QMove(k, false), k + 1 < n),
                    (icons::CLOSE, Act::QRemove(k), true),
                ];
                let mut x = rect.right() - 80.0;
                for (ic, act, en) in btns {
                    let br = Rect::from_center_size(
                        egui::pos2(x + 12.0, rect.center().y),
                        Vec2::splat(26.0),
                    );
                    if en {
                        let r = ui.interact(
                            br,
                            ui.scope_id().with(("qb", k, x as i32)),
                            Sense::click(),
                        );
                        if r.hovered() {
                            ui.painter().rect_filled(br, 0.0, SURFACE3);
                        }
                        icons::image(ic, 14.0, if r.hovered() { TEXT } else { TEXT2 })
                            .paint_at(ui, Rect::from_center_size(br.center(), Vec2::splat(14.0)));
                        if r.clicked() {
                            acts.push(act);
                            handled = true;
                        }
                    }
                    x += 26.0;
                }
            }
            if resp.clicked() && !handled {
                let over_btns = ui.input(|i| {
                    i.pointer
                        .interact_pos()
                        .map(|p| p.x > rect.right() - 82.0)
                        .unwrap_or(false)
                });
                if !over_btns {
                    acts.push(Act::Jump(k));
                }
            }
            resp.context_menu(|ui| {
                if ui
                    .button(t("Növbədən çıxar", "Remove from queue"))
                    .clicked()
                {
                    acts.push(Act::QRemove(k));
                    ui.close();
                }
                if k > 0 && ui.button(t("Yuxarı", "Move up")).clicked() {
                    acts.push(Act::QMove(k, true));
                    ui.close();
                }
                if k + 1 < n && ui.button(t("Aşağı", "Move down")).clicked() {
                    acts.push(Act::QMove(k, false));
                    ui.close();
                }
            });
        }
    });
}

// ------------------------------------------------------------ aşağıdakı pleyer

fn player_bar(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    let full = ui.available_rect_before_wrap();
    let left_w = (full.width() * 0.28).clamp(220.0, 340.0);
    let right_w = (full.width() * 0.26).clamp(230.0, 320.0);
    let mid = Rect::from_min_max(
        egui::pos2(full.left() + left_w, full.top()),
        egui::pos2(full.right() - right_w, full.bottom()),
    );

    // --- sol: şəkil + ad
    let cur = app.current.clone().and_then(|r| app.track(&r).cloned());
    let cr = Rect::from_min_size(
        egui::pos2(full.left(), full.center().y - 30.0),
        Vec2::splat(60.0),
    );
    let root = app.s.music_dir.clone();
    let tex = cur.as_ref().and_then(|t| app.art.thumb(&root, t));
    cover(ui, cr, tex.as_ref(), icons::NOTE);
    let cover_resp = ui
        .interact(cr, ui.scope_id().with("np"), Sense::click())
        .on_hover_text(t("İndi oxunur", "Now playing"));
    if cover_resp.clicked() && cur.is_some() {
        if app.view == View::NowPlaying {
            app.go_back();
        } else {
            acts.push(Act::Go(View::NowPlaying));
        }
    }
    let tx = cr.right() + 14.0;
    let tw = left_w - 60.0 - 14.0 - 44.0;
    let p = ui.painter_at(Rect::from_min_size(
        egui::pos2(tx, full.top()),
        egui::vec2(tw, full.height()),
    ));
    match &cur {
        Some(tr) => {
            elide(
                &p,
                egui::pos2(tx, full.center().y - 10.0),
                Align2::LEFT_CENTER,
                &tr.title,
                FontId::new(15.0, FontFamily::Name(crate::fonts::BOLD.into())),
                TEXT,
                tw,
            );
            elide(
                &p,
                egui::pos2(tx, full.center().y + 11.0),
                Align2::LEFT_CENTER,
                if tr.artist.is_empty() {
                    unknown_artist()
                } else {
                    &tr.artist
                },
                FontId::proportional(13.0),
                TEXT2,
                tw,
            );
            let hr = Rect::from_center_size(
                egui::pos2(tx + tw + 22.0, full.center().y),
                Vec2::splat(32.0),
            );
            let online = crate::stream::is_online(&tr.rel) || crate::stream::is_radio(&tr.rel);
            let fav = app.is_fav(&tr.rel);
            let r = ui
                .interact(hr, ui.scope_id().with("fav"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            icons::image(
                if online { icons::ONLINE } else if fav { icons::HEART } else { icons::HEART_LINE },
                18.0,
                if fav {
                    ACCENT
                } else if r.hovered() {
                    TEXT
                } else {
                    TEXT2
                },
            )
            .paint_at(ui, Rect::from_center_size(hr.center(), Vec2::splat(18.0)));
            if r.clicked() && !online {
                acts.push(Act::Fav(tr.rel.clone()));
            }
        }
        None => {
            p.text(
                egui::pos2(tx, full.center().y),
                Align2::LEFT_CENTER,
                t("Oynatmaq üçün mahnı seç", "Pick a song to play"),
                FontId::proportional(14.0),
                TEXT2,
            );
        }
    }

    // --- orta: idarə düymələri + irəliləmə
    let mut mid_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(mid)
            .layout(Layout::top_down(Align::Center)),
    );
    let ui2 = &mut mid_ui;
    ui2.spacing_mut().item_spacing = egui::vec2(6.0, 2.0);
    ui2.horizontal(|ui| {
        let w = 5.0 * 40.0 + 4.0 * 6.0 + 12.0;
        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
        let sh = app.s.shuffle;
        if icon_btn(
            ui,
            icons::SHUFFLE,
            18.0,
            if sh { ACCENT } else { TEXT2 },
            t("Qarışıq", "Shuffle"),
        )
        .clicked()
        {
            app.toggle_shuffle();
        }
        if icon_btn(ui, icons::PREV, 20.0, TEXT, t("Əvvəlki", "Previous")).clicked() {
            app.prev();
        }
        // böyük sarı oynat düyməsi
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
        ui.painter().rect_filled(
            r,
            0.0,
            if resp.is_pointer_button_down_on() {
                ACCENT_DOWN
            } else {
                ACCENT
            },
        );
        let playing = app.is_playing();
        icons::image(
            if playing { icons::PAUSE } else { icons::PLAY },
            20.0,
            ON_ACCENT,
        )
        .paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(20.0)));
        if resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if playing {
                t("Pauza", "Pause")
            } else {
                t("Oynat", "Play")
            })
            .clicked()
        {
            app.toggle();
        }
        if icon_btn(ui, icons::NEXT, 20.0, TEXT, t("Növbəti", "Next")).clicked() {
            app.next(false);
        }
        let (ic, col, tip) = match app.s.repeat {
            Repeat::Off => (icons::REPEAT, TEXT2, t("Təkrar söndürülüb", "Repeat off")),
            Repeat::All => (icons::REPEAT, ACCENT, t("Hamısını təkrarla", "Repeat all")),
            Repeat::One => (
                icons::REPEAT_ONE,
                ACCENT,
                t("Bir mahnını təkrarla", "Repeat one"),
            ),
        };
        if icon_btn(ui, ic, 18.0, col, tip).clicked() {
            app.cycle_repeat();
        }
    });
    let dur = app.duration();
    let pos = app.engine.position().min(dur.max(0.0));
    ui2.horizontal(|ui| {
        let bw = (ui.available_width() - 110.0).max(80.0);
        ui.add_space(((ui.available_width() - bw - 100.0) / 2.0).max(0.0));
        ui.add_sized(
            [44.0, 18.0],
            egui::Label::new(
                RichText::new(if app.stream_loading() { "…".to_string() } else if is_radio_cur(app) { t("CANLI", "LIVE").to_string() } else { fmt_time(pos) })
                    .size(12.0)
                    .color(TEXT2),
            ),
        )
        .on_hover_text(if app.stream_loading() { t("Onlayn mahnı hazırlanır…", "Preparing online song…") } else { "" });
        let frac = if dur > 0.0 { (pos / dur) as f32 } else { 0.0 };
        if let Some(v) = bar(ui, "seek", frac, bw, false) {
            if dur > 0.0 {
                app.engine.seek(v as f64 * dur);
            }
        }
        ui.add_sized(
            [44.0, 18.0],
            egui::Label::new(RichText::new(fmt_time(dur)).size(12.0).color(TEXT2)),
        );
    });

    // --- sağ: taymer, EQ, növbə, səs
    let right = Rect::from_min_max(egui::pos2(full.right() - right_w, full.top()), full.max);
    let mut rui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right)
            .layout(Layout::right_to_left(Align::Center)),
    );
    let ui3 = &mut rui;
    ui3.spacing_mut().item_spacing.x = 2.0;
    let vol = if app.s.muted { 0.0 } else { app.s.volume };
    if let Some(v) = bar(ui3, "vol", vol, 90.0, true) {
        app.set_volume(v);
    }
    if icon_btn(
        ui3,
        if vol <= 0.001 {
            icons::MUTE
        } else {
            icons::VOLUME
        },
        18.0,
        TEXT2,
        t("Səs", "Volume"),
    )
    .clicked()
    {
        app.toggle_mute();
    }
    ui3.add_space(6.0);
    if icon_btn(
        ui3,
        icons::MINI,
        18.0,
        if app.mini { ACCENT } else { TEXT2 },
        t("Mini pleyer", "Mini player"),
    )
    .clicked()
    {
        let ctx = ui3.ctx().clone();
        app.toggle_mini(&ctx);
    }
    if icon_btn(
        ui3,
        icons::QUEUE,
        18.0,
        if app.s.show_queue { ACCENT } else { TEXT2 },
        t("Növbə", "Queue"),
    )
    .clicked()
    {
        app.s.show_queue = !app.s.show_queue;
        app.mark_dirty();
    }
    if icon_btn(
        ui3,
        icons::EQ,
        18.0,
        if app.s.eq_on { ACCENT } else { TEXT2 },
        t("Ekvalayzer", "Equalizer"),
    )
    .clicked()
    {
        acts.push(Act::Modal(Modal::Eq));
    }
    let timer_txt = match app.sleep {
        Some(Sleep::At(at)) => {
            let left = at.saturating_duration_since(Instant::now()).as_secs();
            format!("{}:{:02}", left / 60, left % 60)
        }
        Some(Sleep::EndOfSong) => "♪".into(),
        None => String::new(),
    };
    if !timer_txt.is_empty() {
        ui3.label(RichText::new(timer_txt).size(12.0).color(ACCENT));
    }
    if icon_btn(
        ui3,
        icons::TIMER,
        18.0,
        if app.sleep.is_some() { ACCENT } else { TEXT2 },
        t("Yuxu taymeri", "Sleep timer"),
    )
    .clicked()
    {
        acts.push(Act::Modal(Modal::Timer));
    }
}

// ------------------------------------------------------------ pəncərələr

fn modal_frame() -> Frame {
    Frame::new()
        .fill(SURFACE2)
        .inner_margin(Margin::same(22))
        .stroke(Stroke::new(1.0, LINE))
}

fn modals(ctx: &egui::Context, app: &mut App, acts: &mut Vec<Act>) {
    let Some(m) = app.modal.clone() else { return };
    let mut close = false;
    let resp = egui::Modal::new(egui::Id::unique("modal"))
        .frame(modal_frame())
        .backdrop_color(SCRIM)
        .show(ctx, |ui| match m {
            Modal::Eq => close = eq_modal(ui, app),
            Modal::Timer => close = timer_modal(ui, app),
            Modal::YouTube => close = yt_modal(ui, app),
            Modal::Settings => close = settings_modal(ui, app),
            Modal::NewPlaylist { mut name, add } => {
                ui.set_width(380.0);
                ui.label(bold(t("Yeni pleylist", "New playlist"), 20.0));
                ui.add_space(12.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text(t("Pleylistin adı", "Playlist name"))
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 9)),
                );
                // Fokus yalnız açılanda verilir — hər kadrda versək Enter işləməz
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                let enter = (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(16.0);
                let mut save = enter;
                ui.horizontal(|ui| {
                    if button(ui, t("Saxla", "Save"), true).clicked() {
                        save = true;
                    }
                    if button(ui, t("Ləğv et", "Cancel"), false).clicked() {
                        close = true;
                    }
                });
                if save {
                    if app.create_playlist(&name, add.clone()) {
                        close = true;
                        if !add.is_empty() {
                            app.notify(format!("{} → {}", t("Əlavə olundu", "Added"), name.trim()));
                        } else {
                            acts.push(Act::Go(View::Playlist(app.s.playlists.len() - 1)));
                        }
                    }
                } else if !close {
                    app.modal = Some(Modal::NewPlaylist { name, add });
                }
            }
            Modal::Rename { idx, mut name } => {
                ui.set_width(380.0);
                ui.label(bold(t("Adını dəyiş", "Rename"), 20.0));
                ui.add_space(12.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 9)),
                );
                // Fokus yalnız açılanda verilir — hər kadrda versək Enter işləməz
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                let enter = (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(16.0);
                let mut save = enter;
                ui.horizontal(|ui| {
                    if button(ui, t("Saxla", "Save"), true).clicked() {
                        save = true;
                    }
                    if button(ui, t("Ləğv et", "Cancel"), false).clicked() {
                        close = true;
                    }
                });
                if save {
                    let n = name.trim().to_string();
                    let dup = app
                        .s
                        .playlists
                        .iter()
                        .enumerate()
                        .any(|(i, p)| i != idx && p.name.eq_ignore_ascii_case(&n));
                    if n.is_empty() {
                        app.notify(t("Ad dəyişmədi", "Name not changed").into());
                    } else if dup {
                        app.notify(
                            t("Bu adla pleylist var", "A playlist with this name exists").into(),
                        );
                    } else if let Some(p) = app.s.playlists.get_mut(idx) {
                        p.name = n;
                        app.mark_dirty();
                        close = true;
                    }
                } else if !close {
                    app.modal = Some(Modal::Rename { idx, name });
                }
            }
            Modal::EditTags(e) => close = edit_modal(ui, app, e),
            Modal::DeletePlaylist(i) => {
                ui.set_width(380.0);
                let name = app
                    .s
                    .playlists
                    .get(i)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                ui.label(bold(
                    format!("“{name}” {}", t("silinsin?", "— delete?")),
                    20.0,
                ));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(t(
                        "Mahnılar silinmir, yalnız pleylist.",
                        "Songs aren't deleted, only the playlist.",
                    ))
                    .color(TEXT2),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(110.0, 40.0), Sense::click());
                    ui.painter().rect_filled(r, 0.0, DANGER);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        t("SİL", "DELETE"),
                        FontId::new(13.0, FontFamily::Name(crate::fonts::BOLD.into())),
                        TEXT,
                    );
                    if resp.clicked() {
                        if i < app.s.playlists.len() {
                            app.s.playlists.remove(i);
                            app.mark_dirty();
                        }
                        if matches!(app.view, View::Playlist(_)) {
                            app.view = View::Songs;
                        }
                        app.back.retain(|v| !matches!(v, View::Playlist(_)));
                        close = true;
                    }
                    if button(ui, t("Ləğv et", "Cancel"), false).clicked() {
                        close = true;
                    }
                });
            }
        });
    if close || resp.should_close() {
        app.modal = None;
        // Bağlanmış modalın bloklayan qatı növbəti klikdə qalmasın
        ctx.request_repaint();
    }
}

fn field(ui: &mut Ui, label: &str, v: &mut String) -> egui::Response {
    ui.label(RichText::new(label).color(TEXT2).size(12.0));
    let r = ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
    ui.add_space(8.0);
    r
}

/// Mahnı məlumatlarını redaktə: ad, ifaçı, albom, nömrə, üz qabığı.
fn edit_modal(ui: &mut Ui, app: &mut App, mut e: crate::app::TagEdit) -> bool {
    ui.set_width(520.0);
    let mut close = modal_title(ui, t("Məlumatları redaktə et", "Edit info"));
    let mut enter = false;
    ui.horizontal_top(|ui| {
        // şəkil
        ui.vertical(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(140.0), Sense::hover());
            let root = app.s.music_dir.clone();
            let tex = if e.remove_cover || e.new_cover.is_some() {
                None
            } else {
                app.track(&e.rel).cloned().and_then(|tr| app.art.thumb_m(&root, &tr))
            };
            cover(ui, r, tex.as_ref(), icons::NOTE);
            if let Some(p) = &e.new_cover {
                ui.painter().rect_filled(Rect::from_min_size(r.left_bottom() - egui::vec2(0.0, 22.0), egui::vec2(140.0, 22.0)), 0.0, Color32::from_black_alpha(180));
                elide(ui.painter(), r.left_bottom() + egui::vec2(6.0, -11.0), Align2::LEFT_CENTER, p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), FontId::proportional(11.5), ACCENT, 128.0);
            }
            ui.add_space(6.0);
            if ui.add_sized([140.0, 30.0], egui::Button::new(t("Şəkli dəyiş", "Change cover"))).clicked() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter(t("Şəkil", "Image"), &["jpg", "jpeg", "png", "webp"])
                    .pick_file()
                {
                    e.new_cover = Some(p);
                    e.remove_cover = false;
                }
            }
            if ui.add_sized([140.0, 30.0], egui::Button::new(t("Şəkli sil", "Remove cover"))).clicked() {
                e.remove_cover = true;
                e.new_cover = None;
            }
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            let r = field(ui, t("Ad", "Title"), &mut e.title);
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            field(ui, t("İfaçı", "Artist"), &mut e.artist);
            field(ui, t("Albom", "Album"), &mut e.album);
            field(ui, t("Mahnının nömrəsi", "Track number"), &mut e.track_no);
            enter = ui.input(|i| i.key_pressed(Key::Enter));
        });
    });
    ui.add_space(6.0);
    let mut save = enter;
    ui.horizontal(|ui| {
        if button(ui, t("Saxla", "Save"), true).clicked() {
            save = true;
        }
        if button(ui, t("Ləğv et", "Cancel"), false).clicked() {
            close = true;
        }
    });
    if save {
        match app.save_tags(&e) {
            Ok(()) => app.notify(t("Yadda saxlandı", "Saved").into()),
            Err(err) => app.notify(format!("{}: {err}", t("Yazılmadı", "Couldn't save"))),
        }
        close = true;
    } else if !close {
        app.modal = Some(Modal::EditTags(e));
    }
    close
}

fn modal_title(ui: &mut Ui, text: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(bold(text, 20.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_btn(ui, icons::CLOSE, 16.0, TEXT2, t("Bağla", "Close")).clicked() {
                close = true;
            }
        });
    });
    ui.add_space(10.0);
    close
}

fn chip(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::proportional(13.0),
        if on { ON_ACCENT } else { TEXT },
    );
    let (r, resp) =
        ui.allocate_exact_size(egui::vec2(galley.size().x + 24.0, 32.0), Sense::click());
    ui.painter().rect_filled(
        r,
        0.0,
        if on {
            ACCENT
        } else if resp.hovered() {
            LINE
        } else {
            SURFACE3
        },
    );
    ui.painter()
        .galley(r.center() - galley.size() / 2.0, galley, TEXT);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn eq_modal(ui: &mut Ui, app: &mut App) -> bool {
    ui.set_width(560.0);
    let close = modal_title(ui, t("Ekvalayzer", "Equalizer"));
    ui.horizontal(|ui| {
        let on = app.s.eq_on;
        if chip(
            ui,
            if on {
                t("Açıq", "On")
            } else {
                t("Söndürülüb", "Off")
            },
            on,
        )
        .clicked()
        {
            app.s.eq_on = !on;
            app.apply_eq();
        }
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        for (id, az, en, gains) in crate::eq::PRESETS {
            if chip(ui, t(az, en), app.s.eq_preset == *id && app.s.eq_on).clicked() {
                app.s.eq_gains = *gains;
                app.s.eq_preset = id.to_string();
                app.s.eq_on = true;
                app.apply_eq();
            }
        }
    });
    ui.add_space(16.0);
    ui.add_enabled_ui(app.s.eq_on, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let col_w = ui.available_width() / crate::eq::BANDS as f32;
            for (i, f) in crate::eq::FREQS.iter().enumerate() {
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 220.0),
                    Layout::top_down(Align::Center),
                    |ui| {
                        let g = app.s.eq_gains[i];
                        ui.label(
                            RichText::new(format!("{}{:.0}", if g > 0.0 { "+" } else { "" }, g))
                                .size(12.0)
                                .color(if g.abs() > 0.05 { ACCENT } else { TEXT2 }),
                        );
                        if let Some(v) =
                            vbar(ui, i, (g + crate::eq::MAX_DB) / (2.0 * crate::eq::MAX_DB))
                        {
                            let ng = ((v * 2.0 - 1.0) * crate::eq::MAX_DB * 2.0).round() / 2.0;
                            app.s.eq_gains[i] = ng;
                            app.s.eq_preset = "custom".into();
                            app.apply_eq();
                        }
                        let label = if *f >= 1000.0 {
                            format!("{}k", f / 1000.0)
                        } else {
                            format!("{f}")
                        };
                        ui.label(RichText::new(label).size(11.5).color(TEXT2));
                    },
                );
            }
        });
    });
    close
}

fn vbar(ui: &mut Ui, i: usize, value: f32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 170.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), egui::vec2(4.0, rect.height() - 10.0));
    ui.painter().rect_filled(track, 0.0, LINE);
    let mid = track.center().y;
    let y = track.bottom() - track.height() * value.clamp(0.0, 1.0);
    let fill = Rect::from_min_max(
        egui::pos2(track.left(), y.min(mid)),
        egui::pos2(track.right(), y.max(mid)),
    );
    ui.painter().rect_filled(fill, 0.0, ACCENT);
    ui.painter().rect_filled(
        Rect::from_center_size(egui::pos2(track.center().x, mid), egui::vec2(12.0, 1.0)),
        0.0,
        TEXT2,
    );
    let hot = resp.hovered() || resp.dragged();
    ui.painter().rect_filled(
        Rect::from_center_size(egui::pos2(track.center().x, y), egui::vec2(18.0, 8.0)),
        0.0,
        if hot { ACCENT } else { TEXT },
    );
    let _ = i;
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            return Some(((track.bottom() - p.y) / track.height()).clamp(0.0, 1.0));
        }
    }
    if resp.double_clicked() {
        return Some(0.5);
    }
    None
}

fn timer_modal(ui: &mut Ui, app: &mut App) -> bool {
    ui.set_width(380.0);
    let mut close = modal_title(ui, t("Yuxu taymeri", "Sleep timer"));
    match app.sleep {
        Some(Sleep::At(at)) => {
            let left = at.saturating_duration_since(Instant::now()).as_secs();
            ui.label(
                RichText::new(format!(
                    "{} {}:{:02}",
                    t("Qalıb:", "Remaining:"),
                    left / 60,
                    left % 60
                ))
                .color(ACCENT),
            );
        }
        Some(Sleep::EndOfSong) => {
            ui.label(
                RichText::new(t("Bu mahnı bitəndə dayanacaq", "Stops when this song ends"))
                    .color(ACCENT),
            );
        }
        None => {}
    }
    ui.add_space(8.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for m in [10u64, 15, 30, 45, 60, 90, 120] {
        let label = format!("{m} {}", t("dəqiqə", "minutes"));
        if option_row(ui, &label) {
            app.sleep = Some(Sleep::At(Instant::now() + Duration::from_secs(m * 60)));
            app.notify(t("Taymer quruldu", "Timer set").into());
            close = true;
        }
    }
    if option_row(ui, t("Bu mahnı bitəndə", "When this song ends")) {
        app.sleep = Some(Sleep::EndOfSong);
        app.notify(t("Taymer quruldu", "Timer set").into());
        close = true;
    }
    if app.sleep.is_some() && option_row(ui, t("Taymeri söndür", "Turn timer off")) {
        app.sleep = None;
        close = true;
    }
    close
}

fn option_row(ui: &mut Ui, text: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::click());
    ui.painter()
        .rect_filled(r, 0.0, if resp.hovered() { SURFACE3 } else { SURFACE2 });
    ui.painter().text(
        egui::pos2(r.left() + 12.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(14.0),
        TEXT,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn yt_modal(ui: &mut Ui, app: &mut App) -> bool {
    ui.set_width(600.0);
    let mut close = modal_title(ui, t("YouTube-dan yüklə", "Download from YouTube"));
    ui.label(RichText::new(t("Linki yapışdır (Ctrl+V). Musiqi orijinal keyfiyyətdə M4A kimi musiqi qovluğuna yüklənəcək.", "Paste a link (Ctrl+V). The audio is saved in original quality as M4A to your music folder.")).color(TEXT2).size(13.0));
    ui.add_space(10.0);
    let mut go = false;
    let mut listen = false;
    ui.horizontal(|ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut app.yt_url)
                .hint_text("https://www.youtube.com/watch?v=…")
                .desired_width(ui.available_width() - 210.0)
                .margin(Margin::symmetric(10, 10)),
        );
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            go = true;
        }
        if button(ui, t("Yüklə", "Download"), true).clicked() {
            go = true;
        }
        if button(ui, t("Dinlə", "Listen"), false)
            .on_hover_text(t("Yükləmədən onlayn dinlə", "Stream without downloading"))
            .clicked()
        {
            listen = true;
        }
    });
    ui.add_space(6.0);
    ui.checkbox(
        &mut app.yt_playlist,
        t(
            "Link pleylistdirsə, bütün pleylisti yüklə",
            "If the link is a playlist, download all of it",
        ),
    );
    if listen {
        let url = app.yt_url.trim().to_string();
        if crate::youtube::looks_like_url(&url) {
            app.open_online(&url, true);
            app.yt_url.clear();
            close = true;
        } else {
            app.notify(t("Bu YouTube linki deyil", "That's not a YouTube link").into());
        }
    }
    if go {
        let urls: Vec<String> = app
            .yt_url
            .split_whitespace()
            .filter(|u| crate::youtube::looks_like_url(u))
            .map(String::from)
            .collect();
        if urls.is_empty() {
            app.notify(t("Bu YouTube linki deyil", "That's not a YouTube link").into());
        } else {
            let dir = app.s.music_dir.clone();
            for u in urls {
                app.dl.add(&u, app.yt_playlist, &dir);
            }
            app.yt_url.clear();
        }
    }
    ui.add_space(14.0);
    let jobs = app.dl.jobs.lock().unwrap().clone();
    if !jobs.is_empty() {
        ui.horizontal(|ui| {
            section(ui, t("Yükləmələr", "Downloads"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if jobs
                    .iter()
                    .any(|j| matches!(j.status, Status::Done(..) | Status::Failed(_)))
                    && ui
                        .add(
                            egui::Label::new(
                                RichText::new(t("Təmizlə", "Clear")).color(TEXT2).size(12.5),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                {
                    app.dl.clear_finished();
                }
            });
        });
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                for j in &jobs {
                    Frame::new()
                        .fill(SURFACE3)
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(egui::Label::new(RichText::new(&j.title).size(13.5)).truncate());
                            let (txt, col, frac) = match &j.status {
                                Status::Waiting => {
                                    (t("Növbədə…", "Waiting…").to_string(), TEXT2, None)
                                }
                                Status::Tools(m) => (
                                    format!(
                                        "{} {m}",
                                        t(
                                            "Lazımi alətlər yüklənir (bir dəfəlik):",
                                            "Getting required tools (one time):"
                                        )
                                    ),
                                    TEXT2,
                                    None,
                                ),
                                Status::Downloading(p) => {
                                    (format!("{:.0}%", p * 100.0), TEXT2, Some(*p))
                                }
                                Status::Tagging => (
                                    t("Ad və şəkil yazılır…", "Writing title & cover…").to_string(),
                                    TEXT2,
                                    Some(1.0),
                                ),
                                Status::Done(n, e) => {
                                    let txt = match (n, e) {
                                        (0, _) => format!("✓ {}", t("Artıq kitabxanadadır", "Already in your library")),
                                        (n, 0) if *n == 1 => format!("✓ {}", t("Hazırdır", "Done")),
                                        (n, 0) => format!("✓ {} ({n})", t("Hazırdır", "Done")),
                                        (n, e) => format!("✓ {} {n} · {} {e}", t("Yeni:", "New:"), t("artıq vardı:", "already had:")),
                                    };
                                    (txt, ACCENT, None)
                                }
                                Status::Failed(e) => (format!("✗ {e}"), DANGER, None),
                            };
                            if let Some(f) = frac {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 4.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(r, 0.0, LINE);
                                let mut fr = r;
                                fr.set_right(r.left() + r.width() * f.clamp(0.0, 1.0));
                                ui.painter().rect_filled(fr, 0.0, ACCENT);
                            }
                            ui.add(
                                egui::Label::new(RichText::new(txt).size(12.0).color(col)).wrap(),
                            );
                        });
                    ui.add_space(4.0);
                }
            });
    }
    ui.add_space(6.0);
    ui.label(
        RichText::new(t(
            "Yalnız yükləmək hüququn olan məzmunu yüklə.",
            "Only download content you have the right to download.",
        ))
        .size(11.5)
        .color(TEXT2),
    );
    close
}

fn settings_modal(ui: &mut Ui, app: &mut App) -> bool {
    ui.set_width(560.0);
    let close = modal_title(ui, t("Ayarlar", "Settings"));
    let max_h = (ui.ctx().content_rect().height() - 160.0).max(240.0);
    egui::ScrollArea::vertical()
        .max_height(max_h)
        .min_scrolled_height(max_h.min(560.0))
        .auto_shrink([false, true])
        .show(ui, |ui| settings_body(ui, app));
    if close {
        // Yazma yarımçıq qalmasın
        app.capture = None;
        if let Some(h) = &mut app.hotkeys {
            h.suspend(false);
        }
    }
    close
}

fn settings_body(ui: &mut Ui, app: &mut App) {
    section(ui, t("Musiqi qovluğu", "Music folder"));
    ui.add_space(4.0);
    Frame::new()
        .fill(SURFACE3)
        .inner_margin(Margin::symmetric(10, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(app.s.music_dir.display().to_string())
                        .monospace()
                        .size(12.5),
                )
                .truncate(),
            );
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if button(ui, t("Dəyiş", "Change"), false).clicked() {
            if let Some(d) = rfd::FileDialog::new()
                .set_directory(&app.s.music_dir)
                .pick_folder()
            {
                app.set_music_dir(d);
            }
        }
        if button(ui, t("Qovluğu aç", "Open folder"), false).clicked() {
            let d = app.s.music_dir.clone();
            crate::app::reveal_path(&d.join("."));
        }
        if button(ui, t("Yenilə", "Rescan"), false).clicked() {
            app.rescan();
        }
    });
    ui.add_space(18.0);
    section(ui, t("Dil", "Language"));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if chip(ui, "Azərbaycanca", app.s.lang == Lang::Az).clicked() {
            app.s.lang = Lang::Az;
            crate::i18n::set(Lang::Az);
            app.groups = None;
            app.mark_dirty();
        }
        if chip(ui, "English", app.s.lang == Lang::En).clicked() {
            app.s.lang = Lang::En;
            crate::i18n::set(Lang::En);
            app.groups = None;
            app.mark_dirty();
        }
    });
    ui.add_space(18.0);
    if app.tray.is_some() {
        section(ui, t("Pəncərəni bağlayanda", "When closing the window"));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if chip(ui, t("Arxa planda çal (tray)", "Keep playing in tray"), app.s.close_to_tray).clicked() {
                app.s.close_to_tray = true;
                app.mark_dirty();
            }
            if chip(ui, t("Proqramdan çıx", "Quit the app"), !app.s.close_to_tray).clicked() {
                app.s.close_to_tray = false;
                app.mark_dirty();
            }
        });
        ui.add_space(18.0);
    }
    sound_settings(ui, app);
    ui.add_space(18.0);
    remote_settings(ui, app);
    ui.add_space(18.0);
    hotkey_settings(ui, app);
    ui.add_space(18.0);
    section(ui, t("Proqramın içində", "Inside the app"));
    ui.add_space(4.0);
    for (k, v) in [
        ("Space", t("Oynat / Pauza", "Play / Pause")),
        ("Ctrl + → / ←", t("Növbəti / Əvvəlki", "Next / Previous")),
        (
            "→ / ←",
            t("5 saniyə irəli / geri", "Seek 5 s forward / back"),
        ),
        ("Ctrl + F", t("Axtarış", "Search")),
        ("Esc", t("Geri / Bağla", "Back / Close")),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized(
                [120.0, 18.0],
                egui::Label::new(RichText::new(k).monospace().size(12.5)),
            );
            ui.label(RichText::new(v).color(TEXT2).size(13.0));
        });
    }
    ui.add_space(14.0);
    ui.label(
        RichText::new(format!(
            "Lite Music {} · CoreStudio",
            env!("CARGO_PKG_VERSION")
        ))
        .color(TEXT2)
        .size(12.0),
    );
}

/// Telefondan idarə: açıq/bağlı, cütləşmə kodu, ünvan.
fn remote_settings(ui: &mut Ui, app: &mut App) {
    section(ui, t("Telefondan idarə", "Phone remote"));
    ui.add_space(2.0);
    ui.label(
        RichText::new(t(
            "Eyni Wi-Fi-dakı telefonda Lite Music → kompüter ikonu. Yalnız yerli şəbəkə.",
            "On a phone on the same Wi-Fi: Lite Music → computer icon. Local network only.",
        ))
        .color(TEXT2)
        .size(12.5),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if chip(ui, t("Açıq", "On"), app.s.remote_on).clicked() && !app.s.remote_on {
            app.set_remote(true);
        }
        if chip(ui, t("Bağlı", "Off"), !app.s.remote_on).clicked() && app.s.remote_on {
            app.set_remote(false);
        }
    });
    if let Some(e) = &app.remote_err {
        ui.label(RichText::new(format!("⚠ {} ({e})", t("Server açılmadı", "Couldn't start the server"))).color(DANGER).size(12.5));
    }
    let Some(r) = &app.remote else { return };
    let port = r.port;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Cütləşmə kodu:", "Pairing code:")).size(13.5));
        let pin = &app.s.remote_pin;
        ui.label(
            RichText::new(format!("{} {}", &pin[..3.min(pin.len())], &pin[3.min(pin.len())..]))
                .font(FontId::monospace(22.0))
                .color(ACCENT),
        );
        if ui.small_button(t("Yeni kod", "New code")).clicked() {
            app.new_remote_pin();
        }
    });
    let ip = crate::remote::local_ip().map(|i| i.to_string()).unwrap_or_else(|| "?".into());
    ui.label(
        RichText::new(format!(
            "{}: {}  ·  {}: {ip}:{port}  ·  {}: {}",
            t("Ad", "Name"),
            crate::remote::host_name(),
            t("Ünvan", "Address"),
            t("Telefonlar", "Phones"),
            app.s.remote_tokens.len()
        ))
        .color(TEXT2)
        .size(12.5),
    );
    if !app.s.remote_tokens.is_empty() && ui.small_button(t("Bütün telefonları ayır", "Unpair all phones")).clicked() {
        app.forget_phones();
    }
}

/// Səs: normallaşdırma, fasiləsiz keçid, sözlər, çıxış cihazı.
fn sound_settings(ui: &mut Ui, app: &mut App) {
    section(ui, t("Səs", "Sound"));
    ui.add_space(4.0);
    let row = |ui: &mut Ui, label: &str, hint: &str, val: bool| -> Option<bool> {
        let mut out = None;
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(230.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(egui::vec2(230.0, 30.0));
                ui.label(RichText::new(label).size(13.5)).on_hover_text(hint);
            });
            if chip(ui, t("Açıq", "On"), val).clicked() {
                out = Some(true);
            }
            if chip(ui, t("Bağlı", "Off"), !val).clicked() {
                out = Some(false);
            }
        });
        out
    };
    if let Some(v) = row(
        ui,
        t("Səs normallaşdırma", "Volume normalization"),
        t("Bütün mahnılar eyni səs səviyyəsində çalınır", "All songs play at the same loudness"),
        app.s.normalize,
    ) {
        app.s.normalize = v;
        app.apply_gain();
        app.mark_dirty();
    }
    if let Some(v) = row(
        ui,
        t("Fasiləsiz keçid", "Gapless playback"),
        t("Mahnılar arasında boşluq olmur (albomlar üçün)", "No silence between songs (for albums)"),
        app.s.gapless,
    ) {
        app.s.gapless = v;
        app.mark_dirty();
    }
    if let Some(v) = row(
        ui,
        t("Sözləri göstər", "Show lyrics"),
        t("Mahnının yanındakı .lrc faylı və ya fayldakı sözlər", "From a .lrc file next to the song or embedded lyrics"),
        app.s.show_lyrics,
    ) {
        app.s.show_lyrics = v;
        app.mark_dirty();
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(230.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(egui::vec2(230.0, 30.0));
            ui.label(RichText::new(t("Səs çıxışı", "Output device")).size(13.5));
        });
        let cur = app
            .s
            .output_device
            .clone()
            .unwrap_or_else(|| t("Sistemin defoltu", "System default").to_string());
        let mut pick: Option<Option<String>> = None;
        let r = egui::ComboBox::from_id_salt("out-dev")
            .width(250.0)
            .selected_text(elide_str(&cur, 34))
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(app.s.output_device.is_none(), t("Sistemin defoltu", "System default"))
                    .clicked()
                {
                    pick = Some(None);
                }
                for d in app.devices.clone() {
                    if ui
                        .selectable_label(app.s.output_device.as_deref() == Some(d.as_str()), &d)
                        .clicked()
                    {
                        pick = Some(Some(d));
                    }
                }
            });
        // Siyahını yalnız açılanda oxu (cihaz axtarışı bahalıdır)
        if r.response.clicked() || app.devices.is_empty() {
            app.refresh_devices();
        }
        if let Some(p) = pick {
            app.set_output(p);
        }
    });
}

fn elide_str(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

/// Qlobal qısayollar: hər hərəkət üçün düymə yazmaq, silmək, defolta qaytarmaq.
fn hotkey_settings(ui: &mut Ui, app: &mut App) {
    use crate::hotkeys::{binding_for, format, step_from_egui, Action};
    section(ui, t("Qlobal qısayollar", "Global shortcuts"));
    ui.add_space(2.0);
    ui.label(
        RichText::new(t(
            "Başqa proqramdayken də işləyir. İki addımlı qısayol: məs. Ctrl+M, sonra L.",
            "Work even when another app is focused. Two-step shortcuts: e.g. Ctrl+M, then L.",
        ))
        .color(TEXT2)
        .size(12.5),
    );
    ui.add_space(6.0);
    if app.hotkeys.is_none() {
        ui.label(
            RichText::new(t(
                "Bu sistemdə qlobal qısayollar dəstəklənmir (məs. Wayland).",
                "Global shortcuts aren't supported on this system (e.g. Wayland).",
            ))
            .color(DANGER)
            .size(12.5),
        );
        return;
    }
    ui.horizontal(|ui| {
        if chip(ui, t("Açıq", "On"), app.s.hotkeys_on).clicked() {
            app.s.hotkeys_on = true;
            app.apply_hotkeys();
            app.mark_dirty();
        }
        if chip(ui, t("Söndürülüb", "Off"), !app.s.hotkeys_on).clicked() {
            app.s.hotkeys_on = false;
            app.apply_hotkeys();
            app.mark_dirty();
        }
    });
    ui.add_space(8.0);

    // Yazma rejimi: basılan düymələri tut
    if let Some((action, mut steps, last)) = app.capture.clone() {
        let mut done = false;
        let mut cancel = false;
        ui.input(|i| {
            for e in &i.events {
                if let egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } = e {
                    if *key == Key::Escape {
                        cancel = true;
                    } else if let Some(st) = step_from_egui(*key, *modifiers) {
                        steps.push(st);
                        if steps.len() >= 2 {
                            done = true;
                        }
                    }
                }
            }
        });
        // Birinci addımdan sonra ikinci gəlmədisə — tək addımlı qısayol
        let last = if steps.len() != app.capture.as_ref().map(|c| c.1.len()).unwrap_or(0) {
            Instant::now()
        } else {
            last
        };
        if !steps.is_empty() && last.elapsed() > Duration::from_millis(1300) {
            done = true;
        }
        if cancel {
            app.capture = None;
        } else if done {
            app.s.hotkeys.insert(action.id().to_string(), format(&steps));
            app.capture = None;
            app.mark_dirty();
        } else {
            app.capture = Some((action, steps, last));
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if app.capture.is_none() {
            if let Some(h) = &mut app.hotkeys {
                h.suspend(false);
            }
            app.apply_hotkeys();
        }
    }

    let capturing = app.capture.clone();
    for a in Action::ALL {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(150.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(egui::vec2(150.0, 30.0));
                ui.add(egui::Label::new(RichText::new(a.label()).size(13.5)).truncate());
            });
            let b = binding_for(&app.s.hotkeys, a);
            let (txt, col) = match &capturing {
                Some((ca, steps, _)) if *ca == a => (
                    if steps.is_empty() {
                        t("Düymələri bas… (Esc — ləğv)", "Press keys… (Esc — cancel)").to_string()
                    } else {
                        format!("{} …", format(steps))
                    },
                    ACCENT,
                ),
                _ if b.is_empty() => (t("— yoxdur —", "— none —").to_string(), TEXT2),
                _ => (format(&b), TEXT),
            };
            let (r, _) = ui.allocate_exact_size(egui::vec2(180.0, 30.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, SURFACE3);
            if matches!(&capturing, Some((ca, ..)) if *ca == a) {
                ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
            }
            elide(
                ui.painter(),
                egui::pos2(r.left() + 10.0, r.center().y),
                Align2::LEFT_CENTER,
                txt,
                FontId::monospace(12.5),
                col,
                r.width() - 16.0,
            );
            if ui.small_button(t("Dəyiş", "Change")).clicked() {
                app.capture = Some((a, Vec::new(), Instant::now()));
                if let Some(h) = &mut app.hotkeys {
                    h.suspend(true);
                }
            }
            if !b.is_empty() && ui.small_button(t("Sil", "Clear")).clicked() {
                app.s.hotkeys.insert(a.id().to_string(), String::new());
                app.apply_hotkeys();
                app.mark_dirty();
            }
            if app.s.hotkeys.contains_key(a.id())
                && ui
                    .small_button("↺")
                    .on_hover_text(format!("{}: {}", t("Defolt", "Default"), a.default_binding()))
                    .clicked()
            {
                app.s.hotkeys.remove(a.id());
                app.apply_hotkeys();
                app.mark_dirty();
            }
        });
    }
    let errors = app.hotkeys.as_ref().map(|h| h.errors.clone()).unwrap_or_default();
    for e in errors {
        ui.label(
            RichText::new(format!("⚠ {} — {e}", t("qeydə alınmadı (başqa proqram tutub?)", "couldn't register (taken by another app?)")))
                .color(DANGER)
                .size(12.0),
        );
    }
}

// ------------------------------------------------------------ mini pleyer

/// Hər proqramın üstündə, ekranın yuxarı ortasında kiçik pleyer (qlobal qısayol ilə açılır).
/// İndiki yerli saat (SS:DD). Ayrıca kitabxana olmadan: OS-dan yerli vaxt fərqi alınır.
fn clock_now() -> String {
    let secs = crate::library::now_secs() as i64 + local_offset_secs();
    let m = secs.div_euclid(60);
    format!("{:02}:{:02}", m.div_euclid(60).rem_euclid(24), m.rem_euclid(60))
}

#[cfg(windows)]
fn local_offset_secs() -> i64 {
    #[repr(C)]
    struct St { y: u16, mo: u16, dw: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(t: *mut St);
        fn GetSystemTime(t: *mut St);
    }
    let mut l = St { y: 0, mo: 0, dw: 0, d: 0, h: 0, mi: 0, s: 0, ms: 0 };
    let mut u = St { y: 0, mo: 0, dw: 0, d: 0, h: 0, mi: 0, s: 0, ms: 0 };
    // SAFETY: sadə strukturlar
    unsafe {
        GetLocalTime(&mut l);
        GetSystemTime(&mut u);
    }
    let mins = |t: &St| (t.d as i64) * 1440 + (t.h as i64) * 60 + t.mi as i64;
    let mut d = mins(&l) - mins(&u);
    // ay sərhədi
    if d > 720 { d -= 1440 * ((d + 720) / 1440); }
    if d < -720 { d += 1440 * ((-d + 720) / 1440); }
    d * 60
}

#[cfg(unix)]
fn local_offset_secs() -> i64 {
    #[repr(C)]
    struct Tm { sec: i32, min: i32, hour: i32, mday: i32, mon: i32, year: i32, wday: i32, yday: i32, isdst: i32, gmtoff: std::ffi::c_long, zone: *const std::ffi::c_char }
    unsafe extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let now = crate::library::now_secs() as i64;
    let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
    // SAFETY: localtime_r yalnız tm-ə yazır
    let ok = unsafe { !localtime_r(&now, tm.as_mut_ptr()).is_null() };
    if ok { unsafe { tm.assume_init().gmtoff as i64 } } else { 0 }
}

fn is_radio_cur(app: &App) -> bool {
    app.current.as_deref().map(crate::stream::is_radio).unwrap_or(false)
}

fn mini_window(ctx: &egui::Context, app: &mut App) {
    if !app.mini {
        return;
    }
    const W: f32 = 440.0;
    let h = if app.mini_list { 400.0 } else { 112.0 };
    let mut b = egui::ViewportBuilder::default()
        .with_title("Lite Music — mini")
        .with_inner_size([W, h])
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(true);
    if let Some(m) = ctx.input_for(egui::ViewportId::ROOT, |i| i.viewport().monitor_size) {
        b = b.with_position([((m.x - W) / 2.0).max(0.0), 14.0]);
    }
    let mut acts = Vec::new();
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("lite-music-mini"), b, |ui, _| {
        mini_ui(ui, app, &mut acts);
    });
    for a in acts {
        apply(app, a);
    }
}

fn mini_ui(ui: &mut Ui, app: &mut App, acts: &mut Vec<Act>) {
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();
    // Fon: bütün pəncərə dartılıb aparıla bilər (başlıq zolağı yoxdur)
    let bg = ui.interact(full, ui.scope_id().with("mini-drag"), Sense::click_and_drag());
    if bg.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    ui.painter().rect_filled(full, 0.0, SURFACE2);
    ui.painter().rect_stroke(full, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);

    // Açılanda fokus al; fokus başqa yerə keçəndə (kənara klik) bağlan
    // İlk ~1.2 s: Windows fokusu bəzən qısa müddətə verib geri alır (qısayolu basdığın
    // proqram). Bu vaxt fokus itsə bağlanmırıq, sadəcə yenidən istəyirik.
    let focused = ctx.input(|i| i.viewport().focused);
    let young = app.mini_opened.map(|t| t.elapsed() < Duration::from_millis(1200)).unwrap_or(false);
    if focused == Some(true) {
        app.mini_focused = true;
    } else if young {
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    if esc || (focused == Some(false) && app.mini_focused && !young) {
        app.mini = false;
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Space)) {
        app.toggle();
    }

    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink(10.0)));
    let ui = &mut inner;
    let cur = app.current.clone().and_then(|r| app.track(&r).cloned());
    let root = app.s.music_dir.clone();

    // yuxarı sətir: şəkil · ad/ifaçı · düymələr
    let top = Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), 64.0));
    let cr = Rect::from_min_size(top.min, Vec2::splat(64.0));
    let tex = cur.as_ref().and_then(|t| app.art.thumb(&root, t));
    cover(ui, cr, tex.as_ref(), icons::NOTE);
    let btn_w = 5.0 * 32.0;
    let tx = cr.right() + 10.0;
    let tw = (top.right() - btn_w - tx - 6.0).max(40.0);
    let p = ui.painter_at(Rect::from_min_size(egui::pos2(tx, top.top()), egui::vec2(tw, 64.0)));
    let (title, artist) = match &cur {
        Some(tr) => (
            tr.title.clone(),
            if tr.artist.is_empty() { unknown_artist().to_string() } else { tr.artist.clone() },
        ),
        None => (t("Mahnı seçilməyib", "Nothing playing").to_string(), String::new()),
    };
    elide(&p, egui::pos2(tx, top.top() + 20.0), Align2::LEFT_CENTER, title,
        FontId::new(14.5, FontFamily::Name(crate::fonts::BOLD.into())), TEXT, tw);
    elide(&p, egui::pos2(tx, top.top() + 42.0), Align2::LEFT_CENTER, artist,
        FontId::proportional(12.5), TEXT2, tw);

    let mut x = top.right() - btn_w;
    let cy = top.center().y;
    let mut small = |ui: &mut Ui, icon: Icon, size: f32, col: Color32, id: &str, tip: &str| -> bool {
        let r = Rect::from_center_size(egui::pos2(x + 16.0, cy), Vec2::splat(30.0));
        x += 32.0;
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip);
        if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, SURFACE3);
        }
        icons::image(icon, size, col).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(size)));
        resp.clicked()
    };
    if small(ui, icons::PREV, 18.0, TEXT, "prev", t("Əvvəlki", "Previous")) {
        app.prev();
    }
    let playing = app.is_playing();
    if small(ui, if playing { icons::PAUSE } else { icons::PLAY }, 20.0, ACCENT, "play", t("Oynat / Pauza", "Play / Pause")) {
        app.toggle();
    }
    if small(ui, icons::NEXT, 18.0, TEXT, "next", t("Növbəti", "Next")) {
        app.next(false);
    }
    let list_on = app.mini_list;
    if small(ui, icons::QUEUE, 17.0, if list_on { ACCENT } else { TEXT2 }, "list", t("Növbə", "Queue")) {
        app.mini_list = !list_on;
    }
    if small(ui, icons::CLOSE, 15.0, TEXT2, "close", t("Bağla (Esc)", "Close (Esc)")) {
        app.mini = false;
    }

    // irəliləmə zolağı
    let dur = app.duration();
    let pos = app.engine.position().min(dur.max(0.0));
    let sy = top.bottom() + 12.0;
    let tl = Rect::from_min_size(egui::pos2(top.left(), sy), egui::vec2(top.width(), 16.0));
    let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(tl).layout(Layout::left_to_right(Align::Center)));
    sui.spacing_mut().item_spacing.x = 6.0;
    sui.label(RichText::new(if app.stream_loading() { "…".into() } else if is_radio_cur(app) { t("CANLI", "LIVE").to_string() } else { fmt_time(pos) }).size(11.0).color(TEXT2));
    // sağda səs: ikon (səssiz) + zolaq
    const VOL_W: f32 = 76.0;
    let bw = (tl.width() - 90.0 - VOL_W - 34.0).max(60.0);
    let frac = if dur > 0.0 { (pos / dur) as f32 } else { 0.0 };
    if let Some(v) = bar(&mut sui, "mini-seek", frac, bw, false) {
        if dur > 0.0 {
            app.engine.seek(v as f64 * dur);
        }
    }
    sui.label(RichText::new(fmt_time(dur)).size(11.0).color(TEXT2));
    sui.add_space(4.0);
    let vol = if app.s.muted { 0.0 } else { app.s.volume };
    let (vr, vresp) = sui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    icons::image(if vol <= 0.001 { icons::MUTE } else { icons::VOLUME }, 16.0, TEXT2)
        .paint_at(&sui, Rect::from_center_size(vr.center(), Vec2::splat(16.0)));
    if vresp
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{} {}%", t("Səs", "Volume"), (vol * 100.0).round()))
        .clicked()
    {
        app.toggle_mute();
    }
    if let Some(v) = bar(&mut sui, "mini-vol", vol, VOL_W, true) {
        app.set_volume(v);
    }
    // Təkər və ↑/↓ ilə də səs (siyahı açıq olanda təkər siyahını sürüşdürür)
    let (wheel, up, down) = ctx.input(|i| {
        let wheel: f32 = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                _ => None,
            })
            .sum();
        (wheel, i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown))
    });
    let over_list = app.mini_list
        && ctx
            .pointer_hover_pos()
            .map(|p| p.y > tl.bottom() + 8.0)
            .unwrap_or(false);
    let step = if up { 0.05 } else if down { -0.05 } else if !over_list && wheel != 0.0 { wheel.signum() * 0.05 } else { 0.0 };
    if step != 0.0 {
        let base = if app.s.muted { 0.0 } else { app.s.volume };
        app.set_volume((base + step).clamp(0.0, 1.0));
    }

    // kiçik növbə siyahısı
    if app.mini_list {
        let lr = Rect::from_min_max(egui::pos2(top.left(), sy + 24.0), ui.max_rect().max);
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lr));
        let n = app.s.queue.len();
        if n == 0 {
            lui.label(RichText::new(t("Növbə boşdur", "Queue is empty")).color(TEXT2).size(12.5));
            return;
        }
        let cur_i = app.s.queue_pos;
        egui::ScrollArea::vertical()
            .id_salt("mini-queue")
            .auto_shrink(false)
            .show_rows(&mut lui, 26.0, n, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let rel = app.s.queue[i].clone();
                    let (title, artist) = app
                        .track(&rel)
                        .map(|t| (t.title.clone(), t.artist.clone()))
                        .unwrap_or_else(|| (rel.clone(), String::new()));
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 0.0, SURFACE3);
                    }
                    let is_cur = i == cur_i;
                    let txt = if artist.is_empty() { title } else { format!("{title} — {artist}") };
                    elide(ui.painter(), egui::pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER,
                        txt, FontId::proportional(12.5), if is_cur { ACCENT } else { TEXT }, r.width() - 16.0);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        acts.push(Act::Jump(i));
                    }
                }
            });
    }
}

fn drop_zone(ctx: &egui::Context, app: &mut App) {
    let (hovering, dropped) =
        ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.clone()));
    if hovering {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("drop"),
        ));
        p.rect_filled(screen, 0.0, Color32::from_black_alpha(200));
        p.rect_stroke(
            screen.shrink(18.0),
            0.0,
            Stroke::new(2.0, ACCENT),
            egui::StrokeKind::Inside,
        );
        p.text(
            screen.center(),
            Align2::CENTER_CENTER,
            t(
                "Burax — musiqi qovluğuna əlavə olunacaq",
                "Drop — files will be added to your music folder",
            ),
            FontId::new(20.0, FontFamily::Name(crate::fonts::BOLD.into())),
            ACCENT,
        );
    }
    let files: Vec<std::path::PathBuf> = dropped
        .iter()
        .map(|f| f.path().to_path_buf())
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    if !files.is_empty() {
        app.import(files);
    }
}

fn toast(ctx: &egui::Context, app: &mut App) {
    let Some((msg, at)) = app.toast.clone() else {
        return;
    };
    if at.elapsed() > Duration::from_millis(2600) {
        app.toast = None;
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(300));
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Tooltip)
        .fixed_pos(egui::pos2(screen.center().x, screen.bottom() - 110.0))
        .pivot(Align2::CENTER_BOTTOM)
        .show(ctx, |ui| {
            Frame::new()
                .fill(TEXT)
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(RichText::new(msg).color(Color32::BLACK).size(13.5));
                });
        });
}
