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
            "Timed out waiting for the interface"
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
    app.set_latest_release(env!("CARGO_PKG_VERSION").into());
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
                snapshot(&app, w, h, page);
                pump(&rx, || {
                    app.get_tiles().row_data(0).unwrap().photo.size().width > 0
                });
                assert_eq!(app.get_count(), CHIBIS.len() as i32);
                assert_eq!(app.get_tiles().row_data(29).unwrap().photo.size().width, 0);
            }
            snapshot(&app, w, h, page);
            if page == CHIBI {
                // Scroll the actual UI, not a pagination or data-controller callback.
                let wheel = |delta_y| {
                    app.window()
                        .dispatch_event(platform::WindowEvent::PointerScrolled {
                            position: slint::LogicalPosition::new(470., 360.),
                            delta_x: 0.,
                            delta_y,
                        });
                    snapshot(&app, w, h, page);
                };
                wheel(-2400.);
                pump(&rx, || {
                    app.get_tiles().row_data(29).unwrap().photo.size().width > 0
                });
                assert!(app.get_gallery_y() < 0.);
                assert_eq!(app.get_tiles().row_data(0).unwrap().photo.size().width, 0);
                assert_eq!(app.get_tiles().row_data(29).unwrap().title, "#78");
                wheel(2400.);
                pump(&rx, || {
                    app.get_tiles().row_data(0).unwrap().photo.size().width > 0
                });
                assert_eq!(app.get_gallery_y(), 0.);
                assert_eq!(app.get_tiles().row_data(0).unwrap().title, "#29");
                app.invoke_navigate(0);
            }
        }
    }
    let click = |x, y| {
        platform::update_timers_and_animations();
        app.window().take_snapshot().unwrap();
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
    // Verify the actual Home actions without launching a browser or contacting League.
    let link = Rc::new(Cell::new(-1));
    let captured = link.clone();
    app.on_link(move |index| captured.set(index));
    click(713., 568.);
    assert_eq!(link.get(), 0);
    click(834., 568.);
    assert_eq!(link.get(), 2);
    click(351., 258.);
    assert_eq!(app.get_screen(), 1);
    click(92., 526.);
    assert_eq!(app.get_screen(), 8);
    app.set_body("{".into());
    app.invoke_api("POST".into());
    assert!(app.get_response().starts_with("Invalid JSON"));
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
        app.set_status_text("Test status".into());
        app.invoke_submit();
        check();
        app.invoke_navigate(CHIBI);
        click(300., 260.);
        check();
        app.set_screen(0);
        ctl.set_entries(vec![Entry::new(
            "Test".into(),
            String::new(),
            11,
            String::new(),
            String::new(),
        )]);
        app.set_screen(ICONS);
        click(300., 260.);
        check();
        if std::env::var_os("LPT_PUBLIC_CATALOGS").is_some() {
            app.invoke_navigate(BACKGROUND);
            pump(&rx, || !app.get_loading());
            let index = app
                .get_tiles()
                .iter()
                .position(|t| t.title == "Ahri")
                .unwrap();
            click(309. + 111. * index as f32, 260.);
            pump(&rx, || !app.get_loading());
            assert_eq!(app.get_detail(), "Ahri");
            assert_eq!(app.get_tiles().row_data(0).unwrap().note, "#103000");
            snapshot(&app, 940, 628, 12);
            click(300., 140.);
            assert_eq!(app.get_detail(), "");
        }
        app.set_screen(BACKGROUND);
        app.set_detail("Ahri".into());
        ctl.set_entries(vec![Entry::new(
            "Ahri".into(),
            String::new(),
            103000,
            String::new(),
            String::new(),
        )]);
        click(310., 300.);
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
        click(300., 260.);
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
    // A catalog larger than the live icon catalog. Use embedded chibis only:
    // no League connection, remote images or profile changes.
    app.invoke_navigate(CHIBI);
    let entries = (0..10_000)
        .map(|i| {
            Entry::new(
                format!("Item {i}"),
                String::new(),
                CHIBIS[i % CHIBIS.len()],
                String::new(),
                String::new(),
            )
        })
        .collect();
    ctl.set_entries(entries);
    snapshot(&app, 940, 628, 13);
    pump(&rx, || {
        app.get_tiles().row_data(0).unwrap().photo.size().width > 0
    });
    assert_eq!(app.get_count(), 10_000);
    assert!(ctl.window.get().1 <= 30);
    assert_eq!(
        app.get_tiles().row_data(9999).unwrap().photo.size().width,
        0
    );
    app.window()
        .dispatch_event(platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(470., 360.),
            delta_x: 0.,
            delta_y: -4_000_000.,
        });
    snapshot(&app, 940, 628, 14);
    pump(&rx, || {
        app.get_tiles().row_data(9999).unwrap().photo.size().width > 0
    });
    let (start, end) = ctl.window.get();
    assert_eq!(end, 10_000);
    assert!(end - start <= 30);
    assert!(
        app.get_tiles()
            .iter()
            .filter(|t| t.photo.size().width > 0)
            .count()
            <= end - start
    );
    assert_eq!(app.get_tiles().row_data(0).unwrap().photo.size().width, 0);
    let clicked = Rc::new(Cell::new(None));
    let checked = clicked.clone();
    app.on_select_item(move |i| checked.set(Some(i)));
    click(625., 502.);
    assert_eq!(clicked.get(), Some(9999)); // Absolute, not index within recycled tiles.
    app.set_query("Item 9999".into());
    app.invoke_search("Item 9999".into());
    pump(&rx, || app.get_count() == 1);
    assert_eq!(app.get_gallery_y(), 0.);
    assert_eq!(app.get_tiles().row_data(0).unwrap().title, "Item 9999");
    app.hide().unwrap();
}
