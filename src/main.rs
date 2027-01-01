#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod lmu;
mod replays;

use axum::{
    extract::State,
    response::Html,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::backtrace::Backtrace;
use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use tokio::sync::RwLock;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};
use winit::{
    event::Event,
    event_loop::{ControlFlow, EventLoop},
};

const GITHUB_URL: &str = "https://github.com/M3dinar/lmu-highlights";

enum UserEvent {
    Menu(MenuEvent),
}

struct TrayMenu {
    _tray_icon: TrayIcon,
    open_id: MenuId,
    github_id: MenuId,
    quit_id: MenuId,
}

const PANIC_LOG_FILE: &str = "lmu-highlights-panic.log";

fn panic_log_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.join(PANIC_LOG_FILE)))
        .unwrap_or_else(|| PathBuf::from(PANIC_LOG_FILE))
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    if let Some(message) = payload.downcast_ref::<&str>() {
        message
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.as_str()
    } else {
        "non-string panic payload"
    }
}

fn write_panic_log(
    path: &Path,
    message: &str,
    location: &str,
    backtrace: &Backtrace,
) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "\n--- panic ---")?;
    writeln!(file, "message: {message}")?;
    writeln!(file, "location: {location}")?;
    writeln!(file, "backtrace:\n{backtrace}")?;
    Ok(())
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        default_hook(panic_info);

        let location = panic_info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "unknown".to_string());
        let backtrace = Backtrace::force_capture();
        let _ = write_panic_log(
            &panic_log_path(),
            panic_message(panic_info.payload()),
            &location,
            &backtrace,
        );
    }));
}

const DEFAULT_PORT: u16 = 43970;

fn default_port() -> u16 {
    DEFAULT_PORT
}

#[derive(Debug, Deserialize)]
struct Config {
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default)]
    lmu: lmu::LmuConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            lmu: lmu::LmuConfig::default(),
        }
    }
}

fn find_config_path() -> Option<PathBuf> {
    let executable_config = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.join("config.toml")));
    let local_config = PathBuf::from("config.toml");

    [executable_config, Some(local_config)]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
}

fn load_config() -> Result<Config, Box<dyn Error>> {
    let Some(path) = find_config_path() else {
        return Ok(Config::default());
    };

    let content = std::fs::read_to_string(&path)?;
    let config: Config = toml::from_str(&content).map_err(|error| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("failed to parse {}: {error}", path.display()),
        )
    })?;
    Ok(config)
}

#[derive(Serialize)]
struct StatusResponse {
    status: &'static str,
    version: &'static str,
}

async fn status() -> Json<StatusResponse> {
    Json(StatusResponse {
        status: "running",
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../static/index.html"))
}

async fn lmu_status_handler(State(status): State<lmu::SharedLmuStatus>) -> Json<lmu::LmuStatus> {
    Json(status.read().await.clone())
}

fn start_server(
    port: u16,
    lmu_config: Option<lmu::LmuConfig>,
) -> Result<SocketAddr, Box<dyn Error>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
        runtime.block_on(async move {
            let lmu_status = Arc::new(RwLock::new(lmu::LmuStatus::default()));
            let replay_state = replays::ReplayState::new(lmu_config.clone());
            let _polling_task =
                lmu_config.map(|config| lmu::spawn_polling(config, Arc::clone(&lmu_status)));
            let replay_routes = Router::new()
                .route("/api/v1/replays", get(replays::list_replays))
                .route("/api/v1/replays/status", get(replays::replay_status))
                .route("/api/v1/replays/{id}/load", post(replays::load_replay))
                .with_state(replay_state);
            let app = Router::new()
                .route("/", get(index))
                .route("/api/v1/status", get(status))
                .route("/api/v1/lmu/status", get(lmu_status_handler))
                .with_state(lmu_status)
                .merge(replay_routes);
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
                .await
                .expect("failed to bind HTTP server");
            let address = listener.local_addr().expect("failed to read HTTP address");
            if sender.send(address).is_err() {
                return;
            }
            axum::serve(listener, app)
                .await
                .expect("HTTP server failed");
        });
    });
    Ok(receiver.recv()?)
}

fn create_icon() -> Result<Icon, Box<dyn Error>> {
    const SIZE: u32 = 32;
    let size = SIZE as usize;
    let mut pixels = vec![0; size * size * 4];

    for y in 0..size {
        for x in 0..size {
            let index = (y * size + x) * 4;
            let flag_pole = x == 7 && (6..27).contains(&y);
            let flag = (8..25).contains(&x) && (6..19).contains(&y);
            let checker = flag && (x / 4 + y / 4) % 2 == 0;
            let color = if checker {
                [255, 255, 255, 255]
            } else if flag {
                [20, 20, 20, 255]
            } else if flag_pole {
                [255, 255, 255, 255]
            } else {
                [70, 110, 220, 255]
            };
            pixels[index..index + 4].copy_from_slice(&color);
        }
    }

    Ok(Icon::from_rgba(pixels, SIZE, SIZE)?)
}

fn create_tray_icon() -> Result<TrayMenu, Box<dyn Error>> {
    let menu = Menu::new();
    let open_item = MenuItem::new("Open", true, None);
    let github_item = MenuItem::new("GitHub", true, None);
    let quit_item = MenuItem::new("Quit", true, None);
    menu.append(&open_item)?;
    menu.append(&github_item)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit_item)?;

    let open_id = open_item.id().clone();
    let github_id = github_item.id().clone();
    let quit_id = quit_item.id().clone();
    let tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("LMU Race Highlight Automation")
        .with_icon(create_icon()?)
        .build()?;

    Ok(TrayMenu {
        _tray_icon: tray_icon,
        open_id,
        github_id,
        quit_id,
    })
}

#[allow(deprecated)]
fn main() -> Result<(), Box<dyn Error>> {
    install_panic_hook();
    let config = load_config()?;
    let address = start_server(config.port, Some(config.lmu))?;
    println!("LMU Highlights is available at http://{address}");
    let url = format!("http://{address}");

    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));

    let mut tray_menu = None;
    let _ = event_loop.run(move |event, event_loop| {
        event_loop.set_control_flow(ControlFlow::Wait);

        if matches!(&event, Event::Resumed) && tray_menu.is_none() {
            tray_menu = Some(create_tray_icon().expect("failed to create tray icon"));
        }

        if let Event::UserEvent(UserEvent::Menu(event)) = event {
            if let Some(menu) = &tray_menu {
                if event.id == menu.quit_id {
                    event_loop.exit();
                } else if event.id == menu.open_id {
                    if let Err(error) = webbrowser::open(&url) {
                        eprintln!("failed to open web page: {error}");
                    }
                } else if event.id == menu.github_id {
                    if let Err(error) = webbrowser::open(GITHUB_URL) {
                        eprintln!("failed to open GitHub: {error}");
                    }
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    fn http_get(address: SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect(address).expect("failed to connect to HTTP server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("failed to set read timeout");
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        stream
            .write_all(request.as_bytes())
            .expect("failed to write HTTP request");

        let mut response = String::new();
        stream
            .read_to_string(&mut response)
            .expect("failed to read HTTP response");
        response
    }

    #[test]
    fn status_endpoint_responds() {
        let address = start_server(0, None).expect("failed to start HTTP server");
        let response = http_get(address, "/api/v1/status");
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("\"status\":\"running\""), "{response}");
    }

    #[test]
    fn lmu_status_endpoint_responds() {
        let address = start_server(0, None).expect("failed to start HTTP server");
        let response = http_get(address, "/api/v1/lmu/status");
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("\"status\":\"red\""), "{response}");
        assert!(response.contains("\"navigationState\":null"), "{response}");
    }

    #[test]
    fn tray_icon_generation_succeeds() {
        create_icon().expect("failed to create tray icon");
    }

    #[test]
    fn panic_log_contains_message_location_and_backtrace() {
        let path = std::env::temp_dir().join(format!(
            "lmu-highlights-panic-test-{}.log",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let backtrace = Backtrace::force_capture();
        write_panic_log(&path, "test panic", "src/main.rs:1:1", &backtrace)
            .expect("failed to write panic log");

        let contents = std::fs::read_to_string(&path).expect("failed to read panic log");
        let _ = std::fs::remove_file(&path);
        assert!(contents.contains("message: test panic"), "{contents}");
        assert!(contents.contains("location: src/main.rs:1:1"), "{contents}");
        assert!(contents.contains("backtrace:"), "{contents}");
    }

    #[test]
    fn config_defaults() {
        let config: Config = toml::from_str("").expect("failed to parse empty config");
        assert_eq!(config.port, DEFAULT_PORT);
        assert_eq!(config.lmu.host, "127.0.0.1");
        assert_eq!(config.lmu.port, 6397);
    }

    #[test]
    fn config_reads_custom_values() {
        let config: Config =
            toml::from_str("port = 43971\n[lmu]\nhost = \"192.168.1.150\"\nport = 6398")
                .expect("failed to parse config");
        assert_eq!(config.port, 43971);
        assert_eq!(config.lmu.host, "192.168.1.150");
        assert_eq!(config.lmu.port, 6398);
    }
}
