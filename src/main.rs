#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use axum::{response::Html, routing::get, Json, Router};
use serde::Serialize;
use std::error::Error;
use std::net::SocketAddr;
use std::sync::{mpsc, Arc};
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

fn start_server() -> Result<SocketAddr, Box<dyn Error>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
        runtime.block_on(async move {
            let app = Router::new()
                .route("/", get(index))
                .route("/api/v1/status", get(status));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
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
    let address = start_server()?;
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
    use std::net::TcpStream;
    use std::time::Duration;

    #[test]
    fn status_endpoint_responds() {
        let address = start_server().expect("failed to start HTTP server");
        let mut stream = TcpStream::connect(address).expect("failed to connect to HTTP server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("failed to set read timeout");
        stream
            .write_all(
                b"GET /api/v1/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            )
            .expect("failed to write HTTP request");

        let mut response = String::new();
        stream
            .read_to_string(&mut response)
            .expect("failed to read HTTP response");
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("\"status\":\"running\""), "{response}");
    }

    #[test]
    fn tray_icon_generation_succeeds() {
        create_icon().expect("failed to create tray icon");
    }
}
