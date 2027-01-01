use axum::{response::Html, routing::get, Json, Router};
use serde::Serialize;
use std::error::Error;
use std::net::SocketAddr;
use std::sync::mpsc;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use winit::event_loop::{ControlFlow, EventLoop};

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

fn create_tray_icon() -> Result<TrayIcon, Box<dyn Error>> {
    let icon = Icon::from_rgba([70, 110, 220, 255].repeat(16 * 16), 16, 16)?;
    let tray_icon = TrayIconBuilder::new()
        .with_tooltip("LMU Race Highlight Automation")
        .with_icon(icon)
        .build()?;
    Ok(tray_icon)
}

#[allow(deprecated)]
fn main() -> Result<(), Box<dyn Error>> {
    let address = start_server()?;
    println!("LMU Highlights is available at http://{address}");

    let event_loop = EventLoop::new()?;
    let _tray_icon = create_tray_icon()?;
    let _ = event_loop.run(|_event, event_loop| {
        event_loop.set_control_flow(ControlFlow::Wait);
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
}
