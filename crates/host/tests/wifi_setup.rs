//! `--wifi-setup` (spec 101, R7): the host serving every request in the setup hotspot's reach
//! with a simulated Wi-Fi. The client is a hand-written HTTP request on a `TcpStream`; every
//! read has a timeout, and the host is killed when the test ends.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const GARAGE: &str = "../../scenarios/garage.json";
static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn host() -> Command {
    Command::new(env!("CARGO_BIN_EXE_solite-host"))
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A folder with a small built interface (`index.html`, `wifi.html`, one asset), removed on drop.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let dir = std::env::temp_dir().join(format!(
            "solite-wifi-setup-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ui/assets")).unwrap();
        std::fs::write(dir.join("ui/index.html"), "<title>Solite</title>").unwrap();
        std::fs::write(dir.join("ui/wifi.html"), "<title>Solite Wi-Fi</title>").unwrap();
        std::fs::write(dir.join("ui/assets/wifi-abc.js"), "console.log(1)").unwrap();
        Folder(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Serving {
    child: Child,
    port: u16,
    _lines: Receiver<String>,
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts `--serve` with `extra` flags; waits for the `serving:` line (20 s at most).
fn serve(folder: &Folder, extra: &[&str]) -> Serving {
    for _ in 0..5 {
        let port = free_port();
        let mut child = host()
            .args([
                "--sim",
                GARAGE,
                "--serve",
                &port.to_string(),
                "--speed",
                "10",
            ])
            .args(["--ui"])
            .arg(folder.0.join("ui"))
            .arg("--data")
            .arg(folder.0.join("data"))
            .args(extra)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the host program starts");
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        loop {
            match lines.recv_timeout(Duration::from_secs(20)) {
                Ok(line) if line.starts_with("serving:") => {
                    return Serving {
                        child,
                        port,
                        _lines: lines,
                    };
                }
                Ok(_) => {}
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
    }
    panic!("the host did not start in five tries");
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Serving {
    fn request(&self, method: &str, path: &str, host: &str, body: &str, token: &str) -> Answer {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let auth = if token.is_empty() {
            String::new()
        } else {
            format!("Authorization: Bearer {token}\r\n")
        };
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").expect("an HTTP answer");
        Answer {
            status: head.split(' ').nth(1).unwrap().parse().unwrap(),
            head: head.to_string(),
            body: body.to_string(),
        }
    }

    fn get(&self, path: &str) -> Answer {
        self.request("GET", path, &format!("127.0.0.1:{}", self.port), "", "")
    }

    fn json(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
        let answer = self.request(
            method,
            path,
            &format!("127.0.0.1:{}", self.port),
            &body.to_string(),
            "",
        );
        (
            answer.status,
            serde_json::from_str(&answer.body).unwrap_or(Value::Null),
        )
    }

    /// Polls the status until `state` is not `joining` (30 s at most).
    fn wait_joined(&self) -> Value {
        let start = Instant::now();
        loop {
            let (status, body) = self.json("GET", "/api/v1/system/wifi", &Value::Null);
            assert_eq!(status, 200, "{body}");
            if body["state"] != "joining" {
                return body;
            }
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "the join never ended"
            );
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn location(head: &str) -> Option<String> {
    head.lines()
        .find_map(|l| {
            l.strip_prefix("Location: ")
                .or(l.strip_prefix("location: "))
        })
        .map(str::to_string)
}

#[test]
fn wifi_setup_without_serve_is_refused() {
    let output = host()
        .args(["--sim", GARAGE, "--listen", "--wifi-setup"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("--wifi-setup needs --serve")
    );
}

#[test]
fn the_setup_reach_serves_the_page_the_three_routes_and_refuses_the_home() {
    let folder = Folder::new();
    let serving = serve(&folder, &["--wifi-setup"]);
    let own = format!("127.0.0.1:{}", serving.port);

    // The root redirects to the page; a foreign host's probe too.
    let root = serving.get("/");
    assert_eq!(root.status, 302);
    assert_eq!(
        location(&root.head).as_deref(),
        Some(format!("http://{own}/wifi.html").as_str())
    );
    let probe = serving.request("GET", "/hotspot-detect.html", "captive.apple.com", "", "");
    assert_eq!(probe.status, 302);
    assert_eq!(
        location(&probe.head).as_deref(),
        Some(format!("http://{own}/wifi.html").as_str())
    );

    // The page and an asset are the files of the folder.
    let page = serving.get("/wifi.html");
    assert_eq!(
        (page.status, page.body.as_str()),
        (200, "<title>Solite Wi-Fi</title>")
    );
    assert!(
        page.head
            .to_ascii_lowercase()
            .contains("cache-control: no-cache")
    );
    assert_eq!(serving.get("/assets/wifi-abc.js").status, 200);

    // The home is refused, with or without a token.
    for token in ["", "not-a-token"] {
        let zones = serving.request("GET", "/api/v1/zones", &own, "", token);
        assert_eq!(zones.status, 403, "{}", zones.body);
        assert!(zones.body.contains("Wi-Fi setup only"));
    }

    // The status, the list (the four synthetic networks, strongest first).
    let (status, state) = serving.json("GET", "/api/v1/system/wifi", &Value::Null);
    assert_eq!((status, state["state"].as_str()), (200, Some("open")));
    let start = Instant::now();
    let names = loop {
        let (_, list) = serving.json("GET", "/api/v1/system/wifi/networks", &Value::Null);
        let names: Vec<String> = list["networks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["ssid"].as_str().unwrap().to_string())
            .collect();
        if names.len() == 4 {
            break names;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no scan result");
        thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(names, ["Home-Test", "Neighbour", "Cafe-Open", "Far-Away"]);

    // A wrong password first, then the right one.
    let (status, body) = serving.json(
        "POST",
        "/api/v1/system/wifi",
        &json!({"ssid": "Home-Test", "password": "not-the-password"}),
    );
    assert_eq!((status, body["state"].as_str()), (202, Some("joining")));
    let failed = serving.wait_joined();
    assert_eq!(
        (failed["state"].as_str(), failed["error"].as_str()),
        (Some("failed"), Some("wrongPassword"))
    );
    let (status, _) = serving.json(
        "POST",
        "/api/v1/system/wifi",
        &json!({"ssid": "Home-Test", "password": "solite-test"}),
    );
    assert_eq!(status, 202);
    let joined = serving.wait_joined();
    assert_eq!(joined["state"], "joined");
    assert_eq!(joined["address"], "127.0.0.1");
    assert_eq!(joined["name"], "solite-ab12cd");
    // And no more joins.
    let (status, _) = serving.json(
        "POST",
        "/api/v1/system/wifi",
        &json!({"ssid": "Home-Test", "password": "solite-test"}),
    );
    assert_eq!(status, 409);
}

#[test]
fn ws_is_closed_with_4003_in_the_setup_reach() {
    let folder = Folder::new();
    let serving = serve(&folder, &["--wifi-setup"]);
    let mut stream = TcpStream::connect(("127.0.0.1", serving.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        serving.port
    )
    .unwrap();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 512];
    let end = loop {
        let count = stream.read(&mut chunk).expect("a read within 10 s");
        assert!(count > 0, "closed before the close frame");
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            // The frame follows the head: 0x88 (close), a length, then the code.
            if bytes.len() >= at + 4 + 4 {
                break at + 4;
            }
        }
    };
    assert!(String::from_utf8_lossy(&bytes[..end]).starts_with("HTTP/1.1 101"));
    assert_eq!(bytes[end], 0x88, "a close frame");
    assert_eq!(u16::from_be_bytes([bytes[end + 2], bytes[end + 3]]), 4003);
}

#[test]
fn without_the_flag_the_three_routes_are_404_behind_a_session() {
    let folder = Folder::new();
    let serving = serve(&folder, &[]);
    let (status, body) = serving.json(
        "POST",
        "/api/v1/auth/setup",
        &json!({"username": "admin", "password": "test-password-1234", "displayName": "Admin"}),
    );
    assert_eq!(status, 201, "{body}");
    let token = body["accessToken"].as_str().unwrap();
    let own = format!("127.0.0.1:{}", serving.port);
    for (method, path) in solite_core::portal::ROUTES {
        let answer = serving.request(method, path, &own, "{}", token);
        assert_eq!(answer.status, 404, "{method} {path}: {}", answer.body);
    }
    assert_eq!(
        serving
            .request("GET", "/api/v1/zones", &own, "", token)
            .status,
        200
    );
}
