//! The reader's window: feeds and folders on the left, the articles of the
//! chosen view in the middle, the open article on the right.

use crate::{Dialog, Img, News, View};
use egui::{Align, Align2, Color32, FontId, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Vec2};
use fluxos_egui::theme::palette;
use fluxos_egui::{i18n, locale, sys, t, tf, time};
use fluxos_richtext::content::{Chapter, Kind};
use fluxos_richtext::layout::{lay_out_long, Item, Page, Settings, Theme};

/// The open article laid out for a width (and the pictures ready then).
pub(crate) struct Laid {
    key: (u32, String),
    width: u32,
    dark: bool,
    pictures: usize,
    page: Page,
    height: f32,
}

const ROW_H: f32 = 48.0;

/// "14:05", "tegnap 14:05", "2026.12.11. 14:05".
pub fn when(ms: f64) -> String {
    if ms <= 0.0 {
        return String::new();
    }
    let off = sys::tz_offset_min() as f64 * 60_000.0;
    let at = time::from_unix_ms(ms + off);
    let today = time::from_unix_ms(sys::now_ms() + off).date;
    let hm = format!("{:02}:{:02}", at.hour, at.minute);
    if at.date == today {
        hm
    } else if at.date == today.add_days(-1) {
        format!("{} {hm}", t("tegnap"))
    } else {
        format!("{} {hm}", locale::date_compact(i18n::lang(), at.date))
    }
}

fn star(painter: &egui::Painter, c: Pos2, r: f32, filled: bool, color: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 5.0) - std::f32::consts::FRAC_PI_2;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            c + Vec2::new(a.cos() * rr, a.sin() * rr)
        })
        .collect();
    if filled {
        // A filled star as triangles from the middle (the outline is not convex).
        for i in 0..10 {
            painter.add(egui::Shape::convex_polygon(vec![c, pts[i], pts[(i + 1) % 10]], color, Stroke::NONE));
        }
    } else {
        painter.add(egui::Shape::closed_line(pts, Stroke::new(1.2, color)));
    }
}

/// A row in the left panel: a label, a count on the right, an optional mark.
fn nav_row(ui: &mut egui::Ui, selected: bool, label: &str, count: usize, indent: f32, mark: Option<Color32>) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 4.0, palette::ACCENT_DIM);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, palette::PANEL_2);
    }
    let strong = count > 0;
    let font = FontId::proportional(13.5);
    let mut right = rect.max.x - 8.0;
    if count > 0 {
        let g = p.layout_no_wrap(count.to_string(), FontId::proportional(12.0), palette::MUTED);
        right -= g.size().x;
        p.galley(Pos2::new(right, rect.center().y - g.size().y / 2.0), g, palette::MUTED);
        right -= 8.0;
    }
    if let Some(c) = mark {
        p.circle_filled(Pos2::new(right - 4.0, rect.center().y), 3.5, c);
        right -= 14.0;
    }
    let x = rect.min.x + 8.0 + indent;
    let job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, if strong { palette::FG } else { palette::MUTED });
    let mut job = job;
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(20.0));
    let g = ui.painter().layout_job(job);
    ui.painter().galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, palette::FG);
    resp
}

impl News {
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("news-top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            if self.network_problem {
                ui.label(RichText::new(t("Néhány hírforrás nem engedi, hogy a FluxOS közvetlenül olvassa. Ilyenkor egy továbbító segít: a Beállítások › Internet oldalon adhatod meg.")).color(palette::WARN).size(12.5));
            }
            ui.add_space(4.0);
        });
        egui::Panel::left("news-feeds").default_size(220.0).size_range(160.0..=360.0).resizable(true).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.feed_list(ui));
        });
        egui::Panel::left("news-list").default_size(330.0).size_range(240.0..=560.0).resizable(true).show(ui, |ui| self.article_list(ui));
        egui::CentralPanel::default().show(ui, |ui| self.article_view(ui));
        self.dialogs(ui.ctx());
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(t("Hozzáadás…")).clicked() {
                self.dialog = Some(Dialog::Add { url: String::new(), folder: String::new(), error: String::new() });
            }
            let label = if self.refreshing() { tf("Frissítés… {0}/{1}", &[&self.progress.0, &self.progress.1]) } else { t("Frissítés").to_string() };
            if ui.add_enabled(!self.refreshing(), egui::Button::new(label)).on_hover_text(t("Minden hírforrás újraolvasása (magától is, félóránként)")).clicked() {
                self.refresh_all();
            }
            ui.separator();
            ui.checkbox(&mut self.unread_only, t("Csak az olvasatlanok"));
            if ui.button(t("Mind olvasott")).on_hover_text(t("A listában látható cikkek olvasottnak jelölése")).clicked() {
                self.mark_view_read();
            }
            ui.separator();
            ui.menu_button(t("OPML"), |ui| {
                if ui.button(t("Importálás…")).clicked() {
                    self.start_import();
                    ui.close();
                }
                if ui.button(t("Exportálás…")).clicked() {
                    self.start_export();
                    ui.close();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.status.is_empty() {
                    ui.label(RichText::new(&self.status).color(palette::MUTED).size(12.5));
                }
            });
        });
    }

    fn feed_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        let all = self.total_unread();
        if nav_row(ui, self.view == View::All, t("Minden hír"), all, 0.0, None).clicked() {
            self.view = View::All;
        }
        let starred = self.store.articles.iter().filter(|a| a.starred).count();
        if nav_row(ui, self.view == View::Starred, t("Csillagozott"), starred, 0.0, None).clicked() {
            self.view = View::Starred;
        }
        ui.add_space(6.0);
        let mut groups: Vec<(String, Vec<u32>)> = vec![(String::new(), vec![])];
        for f in self.store.folders() {
            groups.push((f, vec![]));
        }
        let mut feeds: Vec<(String, u32, String)> = self.store.feeds.iter().map(|f| (f.title.to_lowercase(), f.id, f.folder.clone())).collect();
        feeds.sort();
        for (_, id, folder) in feeds {
            if let Some(g) = groups.iter_mut().find(|g| g.0 == folder) {
                g.1.push(id);
            }
        }
        for (folder, ids) in groups {
            let indent = if folder.is_empty() { 0.0 } else { 12.0 };
            if !folder.is_empty() {
                ui.add_space(4.0);
                let n: usize = ids.iter().map(|&i| self.store.unread(i)).sum();
                let sel = self.view == View::Folder(folder.clone());
                if nav_row(ui, sel, &folder, n, 0.0, None).clicked() {
                    self.view = View::Folder(folder.clone());
                }
            }
            for id in ids {
                let Some(f) = self.store.feed(id) else { continue };
                let title = f.title.clone();
                let images = f.images;
                let mark = if self.is_refreshing(id) {
                    Some(palette::ACCENT)
                } else if self.errors.contains_key(&id) {
                    Some(palette::WARN)
                } else {
                    None
                };
                let mut resp = nav_row(ui, self.view == View::Feed(id), &title, self.store.unread(id), indent, mark);
                if let Some(e) = self.errors.get(&id) {
                    resp = resp.on_hover_text(tf("Nem sikerült olvasni: {0}", &[e]));
                } else if let Some(f) = self.store.feed(id) {
                    resp = resp.on_hover_text(if f.feed_url.is_empty() { f.url.clone() } else { f.feed_url.clone() });
                }
                if resp.clicked() {
                    self.view = View::Feed(id);
                }
                resp.context_menu(|ui| {
                    if ui.button(t("Frissítés")).clicked() {
                        self.refresh(id);
                        ui.close();
                    }
                    let mut on = images;
                    if ui.checkbox(&mut on, t("Képek megjelenítése")).changed() {
                        self.set_images(id, on);
                        ui.close();
                    }
                    if ui.button(t("Átnevezés…")).clicked() {
                        self.dialog = Some(Dialog::Rename { id, text: title.clone() });
                        ui.close();
                    }
                    if ui.button(t("Mappa…")).clicked() {
                        let folder = self.store.feed(id).map(|f| f.folder.clone()).unwrap_or_default();
                        self.dialog = Some(Dialog::Folder { id, text: folder });
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(t("Törlés…")).clicked() {
                        self.dialog = Some(Dialog::Delete { id });
                        ui.close();
                    }
                });
            }
        }
        if self.store.feeds.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(t("Még nincs hírforrás.")).color(palette::MUTED));
        }
    }

    fn article_list(&mut self, ui: &mut egui::Ui) {
        let rows = self.visible();
        if rows.is_empty() {
            ui.add_space(12.0);
            let text = if self.refreshing() {
                t("Hírek letöltése…")
            } else if self.view == View::Starred {
                t("Még nincs csillagozott cikk.")
            } else if self.unread_only {
                t("Nincs olvasatlan cikk.")
            } else {
                t("Nincs cikk.")
            };
            ui.vertical_centered(|ui| ui.label(RichText::new(text).color(palette::MUTED)));
            return;
        }
        let mut clicked = None;
        let mut star_click = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_H, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &i in &rows[range] {
                let a = &self.store.articles[i];
                let feed_title = self.store.feed(a.feed).map(|f| f.title.as_str()).unwrap_or("");
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::click());
                let sel = self.selected.as_ref().is_some_and(|(f, k)| *f == a.feed && *k == a.key);
                let p = ui.painter();
                if sel {
                    p.rect_filled(rect.shrink2(Vec2::new(2.0, 1.0)), 4.0, palette::ACCENT_DIM);
                } else if resp.hovered() {
                    p.rect_filled(rect.shrink2(Vec2::new(2.0, 1.0)), 4.0, palette::PANEL_2);
                }
                if !a.read {
                    p.circle_filled(Pos2::new(rect.min.x + 9.0, rect.min.y + 15.0), 3.5, palette::ACCENT);
                }
                let star_rect = Rect::from_center_size(Pos2::new(rect.max.x - 14.0, rect.min.y + 15.0), Vec2::splat(18.0));
                let x = rect.min.x + 20.0;
                let title_w = star_rect.min.x - x - 4.0;
                let color = if a.read { palette::MUTED } else { palette::FG };
                let mut job = egui::text::LayoutJob::simple_singleline(a.title.clone(), FontId::proportional(14.0), color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(title_w.max(20.0));
                let g = p.layout_job(job);
                p.galley(Pos2::new(x, rect.min.y + 6.0), g, color);
                let meta = format!("{feed_title}  ·  {}", when(a.time()));
                let mut job = egui::text::LayoutJob::simple_singleline(meta, FontId::proportional(12.0), palette::MUTED);
                job.wrap = egui::text::TextWrapping::truncate_at_width((rect.max.x - x - 8.0).max(20.0));
                let g = p.layout_job(job);
                p.galley(Pos2::new(x, rect.min.y + 27.0), g, palette::MUTED);
                let over_star = resp.hover_pos().is_some_and(|h| star_rect.contains(h));
                if a.starred || over_star {
                    star(p, star_rect.center(), 6.5, a.starred, if a.starred { palette::WARN } else { palette::MUTED });
                }
                p.line_segment([Pos2::new(rect.min.x + 8.0, rect.max.y - 0.5), Pos2::new(rect.max.x - 8.0, rect.max.y - 0.5)], Stroke::new(0.5, palette::BORDER));
                if resp.clicked() {
                    if resp.interact_pointer_pos().is_some_and(|h| star_rect.contains(h)) {
                        star_click = Some((a.feed, a.key.clone()));
                    } else {
                        clicked = Some((a.feed, a.key.clone()));
                    }
                }
            }
        });
        if let Some((f, k)) = star_click {
            self.store.toggle_star(f, &k);
        }
        if clicked.is_some() {
            self.select(clicked);
        }
    }

    fn article_view(&mut self, ui: &mut egui::Ui) {
        let Some((feed, key)) = self.selected.clone() else {
            ui.centered_and_justified(|ui| {
                let text = if self.store.feeds.is_empty() { t("Még nincs hírforrás. Adj hozzá egyet a „Hozzáadás…” gombbal.") } else { t("Válassz egy cikket a listából.") };
                ui.label(RichText::new(text).color(palette::MUTED));
            });
            return;
        };
        let Some(a) = self.article(feed, &key).cloned() else {
            self.select(None);
            return;
        };
        let feed_title = self.store.feed(feed).map(|f| f.title.clone()).unwrap_or_default();
        let images_on = self.store.feed(feed).is_some_and(|f| f.images);
        let dark = ui.visuals().dark_mode;
        let settings = Settings { size: 17.0, serif: true, spacing: 1.5, theme: if dark { Theme::Dark } else { Theme::Light } };
        let colors = settings.theme.colors();
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, colors.paper);
        let text_w = (full.width() - 48.0).clamp(200.0, 720.0);
        let loading = self.images.values().filter(|i| matches!(i, Img::Loading(_))).count();
        // Decoded pictures become textures (here, where the context is).
        let ctx = ui.ctx().clone();
        for (url, img) in self.images.iter_mut() {
            if let Img::Decoded(p) = img {
                let tex = ctx.load_texture(format!("news:{url}"), egui::ColorImage::from_rgba_unmultiplied([p.w, p.h], &p.rgba), egui::TextureOptions::LINEAR);
                *img = Img::Shown(tex, [p.w, p.h]);
            }
        }
        let ready: Vec<String> = self.images.iter().filter(|(_, i)| matches!(i, Img::Shown(..))).map(|(u, _)| u.clone()).collect();
        let lay_key = (feed, key.clone());
        let stale = self.layout.as_ref().is_none_or(|l| l.key != lay_key || l.width != text_w as u32 || l.dark != dark || l.pictures != ready.len());
        if stale {
            if let Some(o) = &self.open {
                // Pictures not (yet) here are left out rather than shown as their alt text.
                let ch = Chapter { blocks: o.chapter.blocks.iter().filter(|b| !matches!(&b.kind, Kind::Image { path, .. } if !ready.contains(path))).cloned().collect(), anchors: Default::default() };
                let images = &self.images;
                let mut size = |p: &str| match images.get(p) {
                    Some(Img::Shown(_, [w, h])) => Some((*w as f32, *h as f32)),
                    _ => None,
                };
                let (page, height) = lay_out_long(&ctx, &ch, &settings, text_w, &mut size);
                self.layout = Some(Laid { key: lay_key, width: text_w as u32, dark, pictures: ready.len(), page, height });
            }
        }
        let mut open_link: Option<String> = None;
        let mut toggle_star = false;
        let mut set_images: Option<bool> = None;
        let mut mark_unread = false;
        egui::ScrollArea::vertical().id_salt(("article", feed, &key)).auto_shrink([false, false]).show(ui, |ui| {
            let left = ui.max_rect().center().x - text_w / 2.0;
            ui.add_space(20.0);
            let header = Rect::from_min_size(Pos2::new(left, ui.cursor().min.y), Vec2::new(text_w, 0.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(header.with_max_y(header.min.y + 10_000.0)), |ui| {
                ui.set_width(text_w);
                ui.label(RichText::new(&a.title).size(24.0).strong().color(colors.ink));
                ui.add_space(4.0);
                let mut meta = vec![feed_title.clone()];
                if !a.author.is_empty() {
                    meta.push(a.author.clone());
                }
                meta.push(when(a.time()));
                ui.label(RichText::new(meta.join("  ·  ")).size(13.0).color(colors.muted));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if !a.link.is_empty() && ui.button(t("Eredeti cikk ↗")).on_hover_text(t("Megnyitás új böngészőlapon")).clicked() {
                        open_link = Some(a.link.clone());
                    }
                    if ui.button(if a.starred { t("Csillag levétele") } else { t("Csillagozás") }).clicked() {
                        toggle_star = true;
                    }
                    if ui.button(t("Olvasatlannak jelölés")).clicked() {
                        mark_unread = true;
                    }
                    let mut on = images_on;
                    if ui.checkbox(&mut on, t("Képek ennél a hírforrásnál")).on_hover_text(t("A képek is letöltődnek; a webhely így látja, hogy a cikket megnyitottad.")).changed() {
                        set_images = Some(on);
                    }
                    if loading > 0 {
                        ui.label(RichText::new(t("Képek betöltése…")).size(12.5).color(colors.muted));
                    }
                });
                ui.add_space(10.0);
                ui.painter().hline(left..=left + text_w, ui.cursor().min.y, Stroke::new(0.6, colors.muted));
                ui.add_space(14.0);
            });
            let Some(l) = &self.layout else { return };
            let (body, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), l.height + 40.0), Sense::click());
            let origin = Pos2::new(left, body.min.y);
            let painter = ui.painter().with_clip_rect(ui.clip_rect());
            let click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten();
            let hover = resp.hover_pos();
            let mut over_link = false;
            for it in &l.page.items {
                match it {
                    Item::Text { galley, x, y, g0, links, .. } => {
                        let at = origin + Vec2::new(*x, *y - *g0);
                        painter.galley(at, galley.clone(), colors.ink);
                        for (pt, is_click) in [(hover, false), (click, true)] {
                            let Some(pt) = pt else { continue };
                            let local = pt - at;
                            if links.is_empty() || local.y < 0.0 || local.y > galley.size().y {
                                continue;
                            }
                            let c = galley.cursor_from_pos(local);
                            if (galley.pos_from_cursor(c).center().x - local.x).abs() > 30.0 {
                                continue;
                            }
                            let ci = c.index.0;
                            if let Some((_, ((url, _), _))) = links.iter().find(|(r, _)| r.contains(&ci) || (ci > 0 && r.contains(&(ci - 1)))) {
                                if is_click {
                                    open_link = Some(url.clone());
                                } else {
                                    over_link = true;
                                }
                            }
                        }
                    }
                    Item::Image { path, rect, .. } => {
                        if let Some(Img::Shown(tex, _)) = self.images.get(path) {
                            painter.image(tex.id(), rect.translate(origin.to_vec2()), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                    }
                    Item::Rule { y, x0, x1 } => {
                        painter.line_segment([origin + Vec2::new(*x0, *y), origin + Vec2::new(*x1, *y)], Stroke::new(1.0, colors.muted));
                    }
                    Item::Row { cells, rect, header } => {
                        let rr = rect.translate(origin.to_vec2());
                        if *header {
                            painter.rect_filled(rr, 0.0, colors.muted.gamma_multiply(0.18));
                        }
                        for (g, cr) in cells {
                            let cr = cr.translate(origin.to_vec2());
                            painter.rect_stroke(cr, 0.0, Stroke::new(0.6, colors.muted), StrokeKind::Inside);
                            painter.galley(cr.min + Vec2::splat(4.0), g.clone(), colors.ink);
                        }
                    }
                }
            }
            if over_link {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if l.page.items.is_empty() {
                ui.label(RichText::new(t("A hírforrás ehhez a cikkhez nem adott szöveget: nyisd meg az eredetit.")).color(colors.muted));
            }
        });
        if let Some(u) = open_link {
            if fluxos_egui::net::open_in_browser(&u).is_err() {
                self.status = t("A cikk címe nem nyitható meg.").into();
            }
        }
        if toggle_star {
            self.store.toggle_star(feed, &key);
        }
        if mark_unread {
            self.store.set_read(feed, &key, false);
        }
        if let Some(on) = set_images {
            self.set_images(feed, on);
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let title = match &d {
            Dialog::Add { .. } => t("Hírforrás hozzáadása"),
            Dialog::Rename { .. } => t("Átnevezés"),
            Dialog::Folder { .. } => t("Mappa"),
            Dialog::Delete { .. } => t("Törlés"),
        };
        let folders = self.store.folders();
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).default_width(420.0).show(ctx, |ui| {
            ui.set_width(420.0);
            match &mut d {
                Dialog::Add { url, folder, error } => {
                    ui.label(t("A hírcsatorna vagy a webhely címe (a webhely hírcsatornáját az app megkeresi):"));
                    let r = ui.add(TextEdit::singleline(url).hint_text("https://telex.hu/").desired_width(f32::INFINITY));
                    if url.is_empty() && !r.has_focus() {
                        r.request_focus();
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(t("Mappa (nem kötelező):"));
                        ui.add(TextEdit::singleline(folder).desired_width(180.0));
                        if !folders.is_empty() {
                            egui::ComboBox::from_id_salt("news-folder").selected_text("").width(28.0).show_ui(ui, |ui| {
                                for f in &folders {
                                    if ui.selectable_label(false, f).clicked() {
                                        *folder = f.clone();
                                    }
                                }
                            });
                        }
                    });
                    if !error.is_empty() {
                        ui.label(RichText::new(error.as_str()).color(palette::DANGER));
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Az első letöltés előtt a FluxOS megkérdezi, engedélyezed-e ezt a webhelyet.")).size(12.5).color(palette::MUTED));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(t("Hozzáadás")).clicked() || (enter && !url.trim().is_empty()) {
                            match self.add(url, folder) {
                                Ok(id) => {
                                    self.view = View::Feed(id);
                                    keep = false;
                                }
                                Err(e) => *error = e.to_string(),
                            }
                        }
                        if ui.button(t("Mégse")).clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Rename { id, text } | Dialog::Folder { id, text } => {
                    let r = ui.add(TextEdit::singleline(text).desired_width(f32::INFINITY));
                    r.request_focus();
                    ui.add_space(6.0);
                    let is_rename = title == t("Átnevezés");
                    ui.horizontal(|ui| {
                        if ui.button(t("Rendben")).clicked() || enter {
                            let v = text.trim().to_string();
                            if let Some(f) = self.store.feed_mut(*id) {
                                if is_rename {
                                    if !v.is_empty() {
                                        f.title = v;
                                        f.named = true;
                                    }
                                } else {
                                    f.folder = v;
                                }
                            }
                            keep = false;
                        }
                        if ui.button(t("Mégse")).clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Delete { id } => {
                    let name = self.store.feed(*id).map(|f| f.title.clone()).unwrap_or_default();
                    ui.label(tf("Törlöd ezt a hírforrást: „{0}”? A cikkei is törlődnek, a csillagozottak is.", &[&name]));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(t("Törlés")).color(palette::DANGER)).clicked() {
                            let id = *id;
                            self.remove(id);
                            keep = false;
                        }
                        if ui.button(t("Mégse")).clicked() {
                            keep = false;
                        }
                    });
                }
            }
        });
        if keep {
            self.dialog = Some(d);
        }
    }
}
