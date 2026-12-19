use super::*;
use slint::{
    ComponentHandle, Model,
    platform::{self, software_renderer::MinimalSoftwareWindow},
};
use std::{rc::Rc, sync::mpsc, time::Instant};

type Event = Box<dyn FnOnce() + Send>;
#[derive(Clone)]
struct Events(mpsc::Sender<Event>);
impl platform::EventLoopProxy for Events {
    fn quit_event_loop(&self) -> std::result::Result<(), slint::EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(
        &self,
        event: Event,
    ) -> std::result::Result<(), slint::EventLoopError> {
        self.0
            .send(event)
            .map_err(|_| slint::EventLoopError::EventLoopTerminated)
    }
}
struct Headless(Rc<MinimalSoftwareWindow>, Events);
impl platform::Platform for Headless {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn platform::EventLoopProxy>> {
        Some(Box::new(self.1.clone()))
    }
}
fn pump(rx: &mpsc::Receiver<Event>, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        if let Ok(event) = rx.recv_timeout(Duration::from_millis(25)) {
            event()
        }
        platform::update_timers_and_animations();
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "Timeout esperando a la interfaz"
        );
    }
}
fn snapshot(app: &AppWindow, w: u32, h: u32, page: i32) {
    platform::update_timers_and_animations();
    let buf = app.window().take_snapshot().unwrap();
    assert_eq!(buf.width(), w);
    if std::env::var_os("LPT_PREVIEW").is_some() {
        std::fs::create_dir_all(".checks").unwrap();
        image::save_buffer(
            format!(".checks/{w}-{page}.png"),
            buf.as_bytes(),
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
#[test]
fn render_screens() {
    let (tx, rx) = mpsc::channel();
    let win = MinimalSoftwareWindow::new(Default::default());
    platform::set_platform(Box::new(Headless(win.clone(), Events(tx)))).unwrap();
    let app = AppWindow::new().unwrap();
    let ctl = bind(&app);
    app.set_version(env!("CARGO_PKG_VERSION").into());
    app.set_original("V.2.4.9".into());
    app.set_directory(r"C:\Riot Games\League of Legends".into());
    app.show().unwrap();
    // Exercise the banner at both extremes of the resizable window.
    for (w, h) in [(1600, 900), (960, 1000)] {
        win.set_size(slint::PhysicalSize::new(w, h));
        snapshot(&app, w, h, 0);
    }
    for (w, h) in [(1090, 718), (940, 628)] {
        win.set_size(slint::PhysicalSize::new(w, h));
        for page in 0..10 {
            app.set_screen(page);
            if page == CHIBI {
                app.invoke_navigate(CHIBI);
                pump(&rx, || {
                    app.get_tiles().iter().all(|t| t.photo.size().width > 0)
                });
                assert_eq!(app.get_tiles().row_count(), 12);
                assert_eq!(app.get_pages(), 3);
            }
            snapshot(&app, w, h, page);
            if page == CHIBI {
                app.invoke_change_page(2);
                assert_eq!(app.get_tiles().row_count(), 6);
                app.invoke_change_page(-2);
                assert_eq!(app.get_tiles().row_data(0).unwrap().title, "#29");
                app.invoke_navigate(0);
            }
        }
    }
    let click = |x, y| {
        let position = slint::LogicalPosition::new(x, y);
        let button = platform::PointerEventButton::Left;
        app.window()
            .dispatch_event(platform::WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(platform::WindowEvent::PointerReleased { position, button });
        platform::update_timers_and_animations();
    };
    click(89., 104.);
    assert_eq!(app.get_screen(), 0);
    click(351., 258.);
    assert_eq!(app.get_screen(), 1);
    click(92., 526.);
    assert_eq!(app.get_screen(), 8);
    app.set_body("{".into());
    app.invoke_api("POST".into());
    assert!(app.get_response().starts_with("JSON inválido"));
    app.set_body("".into());
    if let Ok(dir) = std::env::var("LPT_FIXTURE") {
        let lock = std::fs::read_to_string(PathBuf::from(&dir).join("lockfile")).unwrap();
        assert!(lock.starts_with("Fixture:1:") && lock.ends_with(":fixture:https"));
        app.set_directory(dir.into());
        let check = || {
            pump(&rx, || !app.get_busy());
            assert!(!app.get_failure(), "{}", app.get_message());
        };
        app.invoke_navigate(1);
        app.set_status_text("Estado de prueba".into());
        app.invoke_submit();
        check();
        app.invoke_navigate(CHIBI);
        app.invoke_select_item(0);
        check();
        app.set_screen(0);
        ctl.set_entries(vec![Entry::new(
            "Prueba".into(),
            String::new(),
            11,
            String::new(),
            String::new(),
        )]);
        app.set_screen(ICONS);
        app.invoke_select_item(0);
        check();
        app.set_screen(BACKGROUND);
        app.set_detail("Ahri".into());
        ctl.set_entries(vec![Entry::new(
            "Ahri".into(),
            String::new(),
            103000,
            String::new(),
            String::new(),
        )]);
        app.invoke_select_item(0);
        check();
        app.invoke_navigate(5);
        app.invoke_save_rank("RANKED_TFT".into(), "GOLD".into(), "I".into());
        check();
        app.invoke_navigate(6);
        app.invoke_submit();
        check();
        app.invoke_navigate(HISTORY);
        app.invoke_refresh();
        pump(&rx, || !app.get_loading());
        assert_eq!(app.get_count(), 1, "{}", app.get_message());
        app.invoke_select_item(0);
        assert_eq!(app.get_rows().row_count(), 2);
        app.invoke_sort(true);
        assert_eq!(app.get_rows().row_data(0).unwrap().name, "Zeta");
        app.invoke_sort(false);
        assert_eq!(app.get_rows().row_data(0).unwrap().name, "Ahri");
        snapshot(&app, 940, 628, 11);
        app.invoke_back();
        assert_eq!(app.get_detail(), "");
        app.invoke_navigate(8);
        app.set_endpoint("/test".into());
        for method in ["GET", "PUT", "POST", "PATCH", "DELETE"] {
            app.invoke_api(method.into());
            check();
            assert!(app.get_response().contains("ok"));
        }
        app.set_endpoint("/rejected".into());
        app.invoke_api("POST".into());
        pump(&rx, || !app.get_busy());
        assert!(app.get_failure() && app.get_response().contains("Bad input"));
    }
    app.hide().unwrap();
}
