//! Read the installed Codex account over its private stdio protocol. No session logs, prompt or token access.
use crate::jobs::{Link, Msg};
use serde_json::{json, Value};
use smooth_core::usage::{self, Plan};
use smooth_platform::util;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

fn executable() -> Option<PathBuf> {
    let packages = PackageManager::new().ok()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from("OpenAI.Codex_2p2nqsd0c76g0")).ok()?;
    packages.into_iter().find_map(|p| {
        let root = p.InstalledLocation().ok()?.Path().ok()?;
        let exe = PathBuf::from(root.to_os_string()).join(r"app\resources\codex.exe");
        exe.is_file().then_some(exe)
    })
}
struct Reader {
    child: Child,
    lines: Receiver<String>,
    next: u64,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Reader {
    fn open() -> Option<Self> {
        let mut child = Command::new(executable()?)
            .args(["app-server", "--listen", "stdio://"])
            .current_dir(util::data_dir())
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        let (tx, lines) = channel();
        util::thread("codex replies", move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut r = Self { child, lines, next: 1 };
        r.request("initialize", json!({"clientInfo":{"name":"wisp_usage","title":"Wisp","version":env!("CARGO_PKG_VERSION")}}))?;
        writeln!(r.child.stdin.as_mut()?, "{}", json!({"method":"initialized"})).ok()?;
        Some(r)
    }
    fn request(&mut self, method: &str, params: Value) -> Option<Value> {
        let id = self.next;
        self.next += 1;
        writeln!(self.child.stdin.as_mut()?, "{}", json!({"id":id,"method":method,"params":params})).ok()?;
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let line = self.lines.recv_timeout(until.checked_duration_since(Instant::now())?).ok()?;
            let mut msg: Value = serde_json::from_str(&line).ok()?;
            if msg.get("id").and_then(Value::as_u64) == Some(id) {
                return Some(msg.get_mut("result")?.take());
            }
        }
    }
    fn read(&mut self) -> Option<Plan> {
        let response = self.request("account/rateLimits/read", json!({}))?;
        usage::codex(&response.to_string(), util::now())
    }
}
pub fn start(link: Link) -> Sender<bool> {
    let (tx, rx) = channel::<bool>();
    util::thread("codex quota", move || {
        let mut reader: Option<Reader> = None;
        let mut last: Option<Instant> = None;
        while let Ok(mut enabled) = rx.recv() {
            while let Ok(next) = rx.try_recv() {
                enabled = next
            }
            if !enabled {
                reader = None;
                last = None;
                continue;
            }
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
                continue;
            }
            if reader.is_none() {
                reader = Reader::open()
            }
            let plan = reader.as_mut().and_then(Reader::read);
            if plan.is_none() {
                reader = None
            }
            last = Some(Instant::now());
            link.send(Msg::Codex(plan));
        }
    });
    tx
}
#[test]
#[ignore = "requires a signed-in Codex desktop account"]
fn check_installed_reader() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut reader = Reader::open().expect("installed Codex");
    for _ in 0..2 {
        let plan = reader.read().expect("quota");
        assert!(!plan.windows.is_empty());
        println!("Codex windows: {:?}", plan.windows);
    }
}
