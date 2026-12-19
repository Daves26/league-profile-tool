#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod desktop;
mod images;
mod lcu;
mod updates;
#[cfg(test)]
mod preview;
mod skin_rows;
slint::include_modules!();

use catalog::Entry;
use images::{CHIBIS, Images};
use lcu::{Call, Local, Owned, Purchase};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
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
    scroll_y: f32,
    query: String,
}
impl Gallery {
    fn filter(&mut self, q: &str) {
        self.scroll_y = 0.;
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
    fn item(&self, index: usize) -> Option<&Entry> {
        self.filtered.get(index).and_then(|i| self.entries.get(*i))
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
    window: Cell<(usize, usize)>,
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
            ui.set_response("Loading…".into());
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
                            &format!("HTTP {code} · Client response"),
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
        self.gallery.borrow_mut().scroll_y = self.ui().get_gallery_y();
        self.images.cancel();
        self.window.set((0, 0));
        let ui = self.ui();
        ui.set_loading(false);
        ui.set_tiles(ModelRc::default());
        ui.set_count(0);
        ui.set_gallery_y(0.);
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
        self.history_portraits();
    }
    fn history_portraits(self: &Rc<Self>) {
        // Inventory and dates remain usable without an Internet connection.
        let epoch = self.pending.get();
        let ctl = self.clone();
        background(catalog::version, move |result| {
            if ctl.pending.get() != epoch || ctl.ui.upgrade().is_none() {
                return;
            }
            if let Ok(v) = result {
                for entry in &mut ctl.gallery.borrow_mut().entries {
                    entry.url = Entry::portrait(&entry.alias, &v)
                }
                ctl.gallery.borrow_mut().scroll_y = ctl.ui().get_gallery_y();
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
    fn draw(&self) {
        self.images.cancel();
        self.window.set((0, 0));
        let ui = self.ui();
        let g = self.gallery.borrow();
        let tiles: Vec<_> = g
            .filtered
            .iter()
            .map(|&i| {
                let e = &g.entries[i];
                Tile {
                    title: e.name.as_str().into(),
                    note: e.note.as_str().into(),
                    ..Default::default()
                }
            })
            .collect();
        ui.set_count(tiles.len() as i32);
        ui.set_tiles(model(tiles));
        ui.set_gallery_y(g.scroll_y);
        ui.set_empty_text(
            if g.entries.is_empty() {
                "This collection is empty."
            } else {
                "No matches. Try another name or ID."
            }
            .into(),
        );
        // A same-sized result set may not change the scroll view's geometry.
        ui.set_gallery_revision(ui.get_gallery_revision().wrapping_add(1));
    }
    fn load_window(&self, visible_first: i32, visible_end: i32, columns: i32) {
        let ui = self.ui();
        let g = self.gallery.borrow();
        let count = g.filtered.len();
        let visible_first = (visible_first.max(0) as usize).min(count);
        let visible_end = (visible_end.max(0) as usize).clamp(visible_first, count);
        let columns = columns.max(0) as usize;
        let first = visible_first.saturating_sub(columns);
        let end = (visible_end + columns).min(count);
        let (old_first, old_end) = self.window.replace((first, end));
        if (first, end) == (old_first, old_end) {
            return;
        }
        let tiles = ui.get_tiles();
        // Only visible rows and a one-row buffer retain decoded thumbnails.
        for i in old_first..old_end {
            if !(first..end).contains(&i)
                && let Some(mut t) = tiles.row_data(i)
            {
                t.photo = Default::default();
                t.failed = false;
                tiles.set_row_data(i, t);
            }
        }
        let screen = ui.get_screen();
        let jobs = (first..end)
            .filter(|i| !(old_first..old_end).contains(i))
            .filter_map(|i| {
                let e = g.item(i)?;
                Some((
                    i,
                    if screen == ICONS {
                        catalog::icon_url(e.id)
                    } else {
                        e.url.clone()
                    },
                    (screen == CHIBI).then_some(e.id),
                ))
            });
        self.images
            .schedule(first..end, visible_first..visible_end, jobs);
    }
    fn choose(self: &Rc<Self>, index: i32) {
        let ui = self.ui();
        if ui.get_loading() || self.typing.running() {
            return;
        }
        let item = self.gallery.borrow().item(index as usize).cloned();
        let Some(e) = item else { return };
        match ui.get_screen() {
            CHIBI => self.call(Call::chibi(e.id), "Profile icon updated.", false),
            ICONS => self.call(Call::icon(e.id), "Chat icon updated.", false),
            BACKGROUND if ui.get_detail().is_empty() => self.fetch(Some(e)),
            BACKGROUND => self.call(Call::background(e.id), "Profile background updated.", false),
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
        ui.set_sort_name(format!("Name{}", if date { "" } else { arrow }).into());
        ui.set_sort_date(format!("Purchase date{}", if date { arrow } else { "" }).into());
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
            self.draw();
            if needs_portraits {
                self.history_portraits()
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
        window: Cell::new((0, 0)),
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
    handler!(
        on_load_window,
        c,
        (first, end, cols),
        c.load_window(first, end, cols)
    );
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
                "Status updated.",
                false,
            ),
            6 => c.call(
                Call::practice(&ui.get_lobby()),
                "Practice lobby created.",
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
            "Chat rank updated.",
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
    background(updates::check, move |result| {
        if let Some(ui) = weak.upgrade() {
            let (label, newer) = match result {
                Ok(Some(release)) => (release.version, release.newer),
                Ok(None) => ("No public release".into(), false),
                Err(_) => ("Unavailable".into(), false),
            };
            ui.set_latest_release(label.into());
            ui.set_update_available(newer);
        }
    });
    slint::run_event_loop()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entry_search_and_absolute_indices() {
        let mut g = Gallery::default();
        for id in 0..31 {
            g.entries.push(Entry::new(
                format!("Icon {id}"),
                String::new(),
                id,
                String::new(),
                String::new(),
            ));
        }
        g.filter("ICON");
        assert_eq!(g.filtered.len(), 31);
        assert_eq!(g.item(30).unwrap().id, 30);
        assert!(g.item(31).is_none());
        g.scroll_y = -450.;
        g.filter("#3");
        assert_eq!(g.scroll_y, 0.);
        assert_eq!(g.item(0).unwrap().id, 3);
        g.filter("xxxx");
        assert!(g.item(0).is_none());
    }
}
