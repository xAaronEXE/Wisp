#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod app;
mod clips;
mod drop;
mod guard;
mod icons;
mod input;
mod install;
mod jobs;
mod layout;
mod overlay;
mod pick;
mod render;
mod search;
mod state;
mod surface;
mod take;
mod ui;
mod uia;
mod update;
mod views;
mod win;

use smooth_platform::{taskbar, util};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "wisp [option]
  (nothing)          start, or open the settings of the running copy
  --try              start beside the Windows taskbar: nothing is hidden, no keys are taken
  --quit             end the running copy
  --restore          bring the Windows taskbar back
  --install          copy to your programs, with a shortcut
  --uninstall        remove that copy
  --import-from DIR  copy non-sensitive preferences from an older Wisp profile
  --standalone       check whether standalone shell mode is supported here
  --capabilities     show the operating-mode capability table
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version" | "--import-from" | "--standalone" | "--capabilities") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    smooth_core::i18n::set_polish(util::system_look().polish);
    match first {
        "" | "--try" => run(first == "--try"),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        taskbar::PLACE => taskbar::place(&args[1..]),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => taskbar::restore(),
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall()),
        "--wisp-statusline" => install::claude_line(),
        "--import-from" => {
            let src = std::path::PathBuf::from(arg(1));
            if first != "--import-from" || arg(1).is_empty() {
                eprintln!("missing folder\n{HELP}");
                std::process::exit(2);
            }
            match smooth_core::profile::import_from_dirs(std::path::Path::new(&src), &util::data_dir()) {
                Ok(fields) => println!("Imported {} fields into {}:\n{}", fields.len(), util::data_dir().display(), fields.join(", ")),
                Err(e) => {
                    eprintln!("Import failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        "--capabilities" => {
            let edition = util::edition_id();
            println!(
                "{} {} on Windows edition {} (standalone supported: {})",
                smooth_core::APP,
                env!("CARGO_PKG_VERSION"),
                if edition.is_empty() { "unknown" } else { &edition },
                smooth_core::mode::edition_supports_standalone(&edition)
            );
            println!(
                "preview: supported; compatible: supported; standalone: {}",
                smooth_core::mode::standalone_block_reason(&edition).unwrap_or("experimental and not enabled for sign-in in this build")
            );
            println!("Windows keeps the lock screen, Ctrl+Alt+Delete, UAC, credential prompts, servicing, drivers, DWM and policy.");
        }
        "--standalone" => {
            let edition = util::edition_id();
            match smooth_core::mode::standalone_block_reason(&edition) {
                Some(why) => {
                    eprintln!("Standalone mode refused: {why} (edition: {}).", if edition.is_empty() { "unknown" } else { &edition });
                    std::process::exit(3);
                }
                None => {
                    eprintln!("Standalone mode is not enabled in this build. It needs a supported sign-in test, recovery validation and explicit opt-in. Nothing was changed.");
                    std::process::exit(3);
                }
            }
        }
        "--version" => println!("{} {}", smooth_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

/// Written before anything is hidden. Preview deliberately writes no recovery record.
fn begin_record(trial: bool) {
    if trial {
        return;
    }
    let dir = util::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let prev = smooth_core::recovery::load(&dir).ok();
    let r = smooth_core::recovery::begin(prev.as_ref(), env!("CARGO_PKG_VERSION"), &util::user_name(), util::session_id(), std::process::id(), "compatible", util::now());
    let _ = smooth_core::recovery::save(&dir, &r);
}

fn end_record(trial: bool) {
    if trial {
        return;
    }
    let dir = util::data_dir();
    if let Ok(mut r) = smooth_core::recovery::load(&dir) {
        if r.product == smooth_core::APP && r.pid == std::process::id() {
            r.ready = true;
            let _ = smooth_core::recovery::save(&dir, &r);
        }
    }
}

fn run(trial: bool) {
    let since = Instant::now();
    while !guard::alone() {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("WISP_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let how = app::Run { trial, hands_off: var("WISP_TEST").is_some(), screens };
    begin_record(trial);
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
        guard::start();
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    match std::panic::catch_unwind(|| app::start(how)) {
        Ok(Ok(())) => end_record(trial),
        Ok(Err(e)) => {
            taskbar::give_back(PATIENCE);
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            taskbar::give_back(PATIENCE);
            std::process::exit(guard::PANIC as i32);
        }
    }
}
