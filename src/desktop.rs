use crate::{Result, lcu::Session};
use notify::{RecursiveMode, Watcher};
use std::{
    env,
    ffi::OsString,
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, Threading::*},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

fn client_process() -> Option<PathBuf> {
    // Query the image path only. No command line or process memory is needed.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        let mut ok = Process32FirstW(list, &mut entry);
        while ok != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len])
                .eq_ignore_ascii_case("LeagueClient.exe")
            {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !handle.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut size = buf.len() as u32;
                    if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) != 0 {
                        let file = PathBuf::from(OsString::from_wide(&buf[..size as usize]));
                        found = file.parent().map(Path::to_owned);
                    }
                    CloseHandle(handle);
                }
                if found.is_some() {
                    break;
                }
            }
            ok = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
        found
    }
}
fn config_paths() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.to_owned());
        if dir.parent().is_some_and(|p| p.ends_with("target")) {
            dirs.extend(dir.ancestors().skip(2).take(2).map(Path::to_path_buf));
        }
    }
    if let Ok(cwd) = env::current_dir() {
        dirs.push(cwd)
    }
    dirs.into_iter()
        .map(|d| d.join("config/clientPath.txt"))
        .collect()
}
pub fn locate() -> PathBuf {
    let configured = config_paths()
        .into_iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .map(|s| PathBuf::from(s.trim_start_matches('\u{feff}').trim().trim_matches('"')))
        .find(|p| p.is_absolute());
    if let Some(dir) = configured.as_ref().filter(|p| p.join("lockfile").is_file()) {
        return dir.clone();
    }
    client_process()
        .or(configured)
        .unwrap_or_else(|| PathBuf::from(r"C:\Riot Games\League of Legends"))
}

pub fn monitor(ui: slint::Weak<crate::AppWindow>) {
    thread::spawn(move || {
        let mut dir = locate();
        let (tx, rx) = mpsc::channel();
        // Keep the channel alive if the OS cannot create a watcher.
        let _keepalive = tx.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(e) = event
                    && e.paths.iter().any(|p| p.ends_with("lockfile"))
                {
                    let _ = tx.send(());
                }
            })
            .ok();
        let mut observed = None::<PathBuf>;
        let mut last = None;
        loop {
            if observed.as_ref() != Some(&dir)
                && let Some(w) = watcher.as_mut()
            {
                if let Some(old) = observed.take() {
                    let _ = w.unwatch(&old);
                }
                if w.watch(&dir, RecursiveMode::NonRecursive).is_ok() {
                    observed = Some(dir.clone())
                }
            }
            let state = (dir.clone(), Session::load(&dir).is_ok());
            if last.as_ref() != Some(&state) {
                let label = dir.display().to_string();
                let detected = state.1;
                if ui
                    .upgrade_in_event_loop(move |app| {
                        app.set_detected(detected);
                        app.set_directory(label.into());
                        if !detected {
                            app.invoke_clear_history()
                        }
                    })
                    .is_err()
                {
                    break;
                }
                last = Some(state);
            }
            let wait = if observed.is_some() && last.as_ref().is_some_and(|s| s.1) {
                300
            } else {
                30
            };
            if rx.recv_timeout(Duration::from_secs(wait)).is_ok() {
                thread::sleep(Duration::from_millis(150));
                while rx.try_recv().is_ok() {}
            } else if observed.is_none() || !dir.join("LeagueClient.exe").is_file() {
                dir = locate();
            }
        }
    });
}

pub fn website(index: i32) -> Result<()> {
    let url = match index {
        0 => crate::updates::PROJECT,
        1 => "https://www.youtube.com/c/mmanoah",
        2 => crate::updates::RELEASES,
        _ => return Err("Unknown link.".into()),
    };
    let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
    // ShellExecuteW receives only the fixed HTTPS URLs above.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err("Could not open the browser.".into())
    } else {
        Ok(())
    }
}
