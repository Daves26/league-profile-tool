#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod desktop;
mod images;
mod lcu;
#[cfg(test)]
mod preview;
slint::include_modules!();

use catalog::Entry;
use images::{CHIBIS, Images};
use lcu::{Call, Local, Owned, Purchase};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, String>;
const CHIBI: i32 = 2;
const ICONS: i32 = 3;
const BACKGROUND: i32 = 4;
const HISTORY: i32 = 7;

fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
    done: impl FnOnce(Result<T>) + 'static,
) {
    let (tx, rx) = futures_channel::oneshot::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    let _task = slint::spawn_local(async move {
        if let Ok(result) = rx.await {
            done(result)
        }
    })
    .expect("Slint event loop");
}
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

#[derive(Default)]
struct Gallery {
    entries: Vec<Entry>,
    filtered: Vec<usize>,
    page: usize,
    query: String,
}
impl Gallery {
    fn filter(&mut self, q: &str) {
        self.page = 0;
        self.query = q.into();
        let term = q.trim().trim_start_matches('#').to_lowercase();
        self.filtered = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.search.contains(&term))
            .map(|(i, _)| i)
            .collect();
        if let Ok(id) = term.parse::<i32>()
            && let Some(pos) = self.filtered.iter().position(|i| self.entries[*i].id == id)
        {
            self.filtered.swap(0, pos);
        }
    }
    fn visible(&self, limit: usize) -> impl Iterator<Item = &Entry> {
        self.filtered
            .iter()
            .skip(self.page * limit)
            .take(limit)
            .map(|i| &self.entries[*i])
    }
}

struct Controller {
    ui: slint::Weak<AppWindow>,
    gallery: RefCell<Gallery>,
    previous: RefCell<Option<Gallery>>,
    history: RefCell<Vec<Owned>>,
    dates: RefCell<Vec<Purchase>>,
    order: Cell<(bool, bool)>,
    pending: Cell<u64>,
    images: Images,
    notice: Timer,
    typing: Timer,
}
impl Controller {
    fn ui(&self) -> AppWindow {
        self.ui.unwrap()
    }
    fn notify(&self, error: bool, text: &str) {
        let ui = self.ui();
        ui.set_failure(error);
        ui.set_message(text.chars().take(220).collect::<String>().into());
        let weak = self.ui.clone();
        self.notice.start(
            TimerMode::SingleShot,
            Duration::from_secs(if error { 7 } else { 3 }),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_message("".into());
                }
            },
        );
    }
    fn call(self: &Rc<Self>, request: Call, success: &'static str, custom: bool) {
        let ui = self.ui();
        if ui.get_busy() {
            return;
        }
        ui.set_busy(true);
        ui.set_message("".into());
        if custom {
            ui.set_response("Consultando…".into());
        }
        let ctl = self.clone();
        let path = PathBuf::from(ui.get_directory().as_str());
        background(
            move || {
                let local = Local::open(&path)?;
                if custom {
                    local.formatted(request)
                } else {
                    local.execute(request).map(|_| (200, String::new()))
                }
            },
            move |result| {
                let Some(ui) = ctl.ui.upgrade() else { return };
                ui.set_busy(false);
                match result {
                    Ok((code, response)) if custom => {
                        ui.set_response(response.into());
                        ctl.notify(
                            !(200..300).contains(&code),
                            &format!("HTTP {code} · Respuesta del cliente"),
                        );
                    }
                    Ok(_) => ctl.notify(false, success),
                    Err(e) => {
                        if custom {
                            ui.set_response(e.clone().into());
                        }
                        ctl.notify(true, &e)
                    }
                }
            },
        );
    }
    fn cancel(&self) {
        self.pending.set(self.pending.get() + 1);
        self.typing.stop();
        self.images.cancel();
        let ui = self.ui();
        ui.set_loading(false);
        ui.set_tiles(ModelRc::default());
        ui.set_count(0);
    }
    fn navigate(self: &Rc<Self>, screen: i32) {
        self.cancel();
        let ui = self.ui();
        ui.set_message("".into());
        ui.set_screen(screen);
        ui.set_detail("".into());
        ui.set_query("".into());
        ui.set_rows(ModelRc::default());
        self.dates.borrow_mut().clear();
        self.previous.take();
        self.gallery.take();
        match screen {
            CHIBI => {
                let entries = CHIBIS
                    .iter()
                    .map(|id| {
                        Entry::new(
                            format!("#{id}"),
                            String::new(),
                            *id,
                            String::new(),
                            String::new(),
                        )
                    })
                    .collect();
                self.set_entries(entries);
            }
            ICONS | BACKGROUND => self.fetch(None),
            HISTORY if ui.get_has_history() => self.show_history(),
            _ => {}
        }
    }
    fn fetch(self: &Rc<Self>, champ: Option<Entry>) {
        self.cancel();
        let ui = self.ui();
        let epoch = self.pending.get();
        let screen = ui.get_screen();
        ui.set_loading(true);
        let ctl = self.clone();
        if screen == HISTORY {
            let path = PathBuf::from(ui.get_directory().as_str());
            background(
                move || Local::open(&path)?.history(),
                move |result| {
                    if ctl.pending.get() != epoch {
                        return;
                    }
                    let Some(ui) = ctl.ui.upgrade() else { return };
                    ui.set_loading(false);
                    match result {
                        Ok(owned) => {
                            ui.set_has_history(true);
                            *ctl.history.borrow_mut() = owned;
                            ctl.show_history()
                        }
                        Err(e) => {
                            if ui.get_has_history() {
                                ctl.show_history()
                            }
                            ctl.notify(true, &e)
                        }
                    }
                },
            );
            return;
        }
        let alias = champ.map(|c| {
            *self.previous.borrow_mut() = Some(self.gallery.take());
            ui.set_detail(c.name.into());
            ui.set_query("".into());
            c.alias
        });
        background(
            move || match alias {
                Some(alias) => catalog::skins(&alias),
                None if screen == ICONS => catalog::icons(),
                _ => catalog::champions(),
            },
            move |result| {
                if ctl.pending.get() != epoch {
                    return;
                }
                let Some(ui) = ctl.ui.upgrade() else { return };
                ui.set_loading(false);
                match result {
                    Ok(items) => ctl.set_entries(items),
                    Err(error) => {
                        ctl.gallery.take();
                        ui.set_empty_text(error.into());
                    }
                }
            },
        );
    }
    fn show_history(self: &Rc<Self>) {
        let epoch = self.pending.get();
        let entries = self
            .history
            .borrow()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                Entry::new(
                    c.champion.name.clone(),
                    c.champion
                        .date()
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .into(),
                    i as i32,
                    c.alias.clone(),
                    String::new(),
                )
            })
            .collect();
        self.set_entries(entries);
        // Inventory and dates remain usable without an Internet connection.
        let ctl = self.clone();
        background(catalog::version, move |result| {
            if ctl.pending.get() != epoch || ctl.ui.upgrade().is_none() {
                return;
            }
            if let Ok(v) = result {
                for entry in &mut ctl.gallery.borrow_mut().entries {
                    entry.url = Entry::portrait(&entry.alias, &v)
                }
                ctl.draw()
            }
        });
    }
    fn set_entries(&self, items: Vec<Entry>) {
        let mut gallery = Gallery {
            entries: items,
            ..Default::default()
        };
        gallery.filter(&self.ui().get_query());
        self.gallery.replace(gallery);
        self.draw();
    }
    fn limit(&self) -> usize {
        if self.ui().get_screen() == BACKGROUND && self.previous.borrow().is_some() {
            5
        } else {
            12
        }
    }
    fn draw(&self) {
        self.images.cancel();
        let ui = self.ui();
        let g = self.gallery.borrow();
        let limit = self.limit();
        let count = g.filtered.len();
        let local = ui.get_screen() == CHIBI;
        let tiles = g
            .visible(limit)
            .enumerate()
            .map(|(index, e)| {
                if ui.get_screen() == ICONS {
                    self.images.enqueue(index, &catalog::icon_url(e.id), None);
                } else {
                    self.images.enqueue(index, &e.url, local.then_some(e.id));
                }
                Tile {
                    title: e.name.as_str().into(),
                    note: e.note.as_str().into(),
                    ..Default::default()
                }
            })
            .collect();
        ui.set_tiles(model(tiles));
        ui.set_empty_text(
            if g.entries.is_empty() {
                "La colección está vacía."
            } else {
                "No hay coincidencias. Prueba con otro nombre o ID."
            }
            .into(),
        );
        ui.set_page(g.page as i32);
        ui.set_pages(count.div_ceil(limit) as i32);
        ui.set_count(count as i32);
    }
    fn turn(&self, delta: i32) {
        let limit = self.limit();
        {
            let mut g = self.gallery.borrow_mut();
            let last = g.filtered.len().div_ceil(limit).saturating_sub(1);
            g.page = g.page.saturating_add_signed(delta as isize).min(last);
        }
        self.draw();
    }
    fn choose(self: &Rc<Self>, index: i32) {
        let ui = self.ui();
        if ui.get_loading() || self.typing.running() {
            return;
        }
        let item = self
            .gallery
            .borrow()
            .visible(self.limit())
            .nth(index as usize)
            .cloned();
        let Some(e) = item else { return };
        match ui.get_screen() {
            CHIBI => self.call(Call::chibi(e.id), "Icono de perfil actualizado.", false),
            ICONS => self.call(Call::icon(e.id), "Icono de chat actualizado.", false),
            BACKGROUND if ui.get_detail().is_empty() => self.fetch(Some(e)),
            BACKGROUND => self.call(
                Call::background(e.id),
                "Fondo de perfil actualizado.",
                false,
            ),
            HISTORY => {
                let history = self.history.borrow();
                let Some(champ) = history.get(e.id as usize) else {
                    return;
                };
                self.cancel();
                *self.previous.borrow_mut() = Some(self.gallery.take());
                ui.set_detail(champ.champion.name.as_str().into());
                let mut dates = vec![champ.champion.clone()];
                dates.extend(champ.skins.iter().cloned());
                self.dates.replace(dates);
                self.order.set((false, false));
                self.sort(true);
            }
            _ => {}
        }
    }
    fn sort(&self, date: bool) {
        let (previous, up) = self.order.get();
        let ascending = previous != date || !up;
        self.order.set((date, ascending));
        let mut dates = self.dates.borrow_mut();
        if date {
            dates.sort_by_key(|p| p.time)
        } else {
            dates.sort_by_cached_key(|p| p.name.to_lowercase())
        }
        if !ascending {
            dates.reverse();
        }
        let arrow = if ascending { " ↑" } else { " ↓" };
        let ui = self.ui();
        ui.set_sort_name(format!("Nombre{}", if date { "" } else { arrow }).into());
        ui.set_sort_date(format!("Fecha de compra{}", if date { arrow } else { "" }).into());
        ui.set_rows(model(
            dates
                .iter()
                .map(|p| Row {
                    name: p.name.as_str().into(),
                    date: p.date().into(),
                })
                .collect(),
        ));
    }
    fn back(self: &Rc<Self>) {
        self.cancel();
        let ui = self.ui();
        if let Some(g) = self.previous.take() {
            ui.set_detail("".into());
            ui.set_query(g.query.as_str().into());
            let needs_portraits =
                ui.get_screen() == HISTORY && g.entries.first().is_some_and(|e| e.url.is_empty());
            self.gallery.replace(g);
            if needs_portraits {
                self.show_history()
            } else {
                self.draw()
            }
        }
    }
}

fn bind(ui: &AppWindow) -> Rc<Controller> {
    let ctl = Rc::new(Controller {
        ui: ui.as_weak(),
        gallery: RefCell::default(),
        previous: RefCell::default(),
        dates: RefCell::default(),
        history: RefCell::default(),
        order: Cell::new((true, true)),
        pending: Cell::new(0),
        notice: Timer::default(),
        typing: Timer::default(),
        images: Images::start(ui.as_weak()),
    });
    macro_rules! handler {
        ($callback:ident,$ctrl:ident,($($arg:ident),*),$body:expr) => {{
            let $ctrl=ctl.clone();
            ui.$callback(move|$($arg),*|$body);
        }};
    }
    handler!(on_navigate, c, (page), c.navigate(page));
    handler!(on_dismiss, c, (), c.ui().set_message("".into()));
    handler!(
        on_link,
        c,
        (id),
        if let Err(e) = desktop::website(id) {
            c.notify(true, &e)
        }
    );
    handler!(on_refresh, c, (), c.fetch(None));
    handler!(on_back, c, (), c.back());
    handler!(on_change_page, c, (step), c.turn(step));
    handler!(on_sort, c, (date), c.sort(date));
    handler!(on_select_item, c, (index), c.choose(index));
    handler!(on_clear_history, c, (), {
        let ui = c.ui();
        c.history.take();
        ui.set_has_history(false);
        if ui.get_screen() == HISTORY {
            c.navigate(HISTORY)
        }
    });
    handler!(on_search, c, (text), {
        let weak = Rc::downgrade(&c);
        c.typing.start(
            TimerMode::SingleShot,
            Duration::from_millis(115),
            move || {
                let Some(c) = weak.upgrade() else { return };
                if !c.ui().get_loading() {
                    c.gallery.borrow_mut().filter(&text);
                    c.draw()
                }
            },
        );
    });
    handler!(on_submit, c, (), {
        let ui = c.ui();
        match ui.get_screen() {
            1 => c.call(
                Call::status(&ui.get_status_text()),
                "Estado actualizado.",
                false,
            ),
            6 => c.call(
                Call::practice(&ui.get_lobby()),
                "Sala de práctica creada.",
                false,
            ),
            _ => {}
        }
    });
    handler!(
        on_save_rank,
        c,
        (queue, tier, division),
        c.call(
            Call::rank(&queue, &tier, &division),
            "Rango de chat actualizado.",
            false
        )
    );
    handler!(on_api, c, (method), {
        let ui = c.ui();
        match Call::custom(&method, &ui.get_endpoint(), &ui.get_body()) {
            Ok(req) => c.call(req, "", true),
            Err(e) => ui.set_response(e.into()),
        }
    });
    ctl
}

fn main() -> std::result::Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    bind(&ui);
    let weak = ui.as_weak();
    ui.show()?;
    desktop::monitor(weak.clone());
    background(catalog::upstream, move |v| {
        if let Some(ui) = weak.upgrade() {
            ui.set_original(v.unwrap_or_else(|_| "Sin conexión".into()).into())
        }
    });
    slint::run_event_loop()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entry_search_and_paging() {
        let mut g = Gallery::default();
        for id in 0..31 {
            g.entries.push(Entry::new(
                format!("Icono {id}"),
                String::new(),
                id,
                String::new(),
                String::new(),
            ));
        }
        g.filter("ICONO");
        g.page = 2;
        assert_eq!(g.visible(12).count(), 7);
        g.filter("#3");
        assert_eq!(g.page, 0);
        assert_eq!(g.visible(12).next().unwrap().id, 3);
        g.filter("xxxx");
        assert_eq!(g.visible(12).count(), 0);
    }
}
