//! `--serve`: start the network, keep the devices up to date from what they send, and serve
//! Sowel's device, zone, equipment and recipe API, and its live events (`/ws`), on 127.0.0.1. The
//! radio loop runs in the calling thread and is the only writer of the files; HTTP workers answer
//! requests, with the home behind a lock that is never held during radio I/O, a file write, or the
//! wait for an order's answer. An order goes through the home's queue to the radio loop, which
//! sends it between two polls. The random source is shared and always taken after the home lock.
//!
//! The port is owned by `front.rs`, which keeps `/ws` (one thread per client, `ws.rs`) and passes
//! every other request to the `tiny_http` server of the API, on a loopback port of its own.
//!
//! Locks, in the order they may be taken: the home, then the orders' queue, then the live hub
//! (the home emits events while it is held). The random source comes after the home. A
//! WebSocket client's thread takes the home once, to check its token, then the hub only, so no
//! client can hold up the radio loop or the API.

use std::io::{self, Read};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use solite_core::NoProbe;
use solite_core::api::{
    ListCursor, MAX_BODY_BYTES, MAX_WORKERS, Reach, Reply, Request, SetupReply, Slots,
    handle_guarded, handle_setup, is_streamed_request, order_response, zone_order_response,
};
use solite_core::auth::AlwaysConfirmed;
use solite_core::backup::{ArchiveReader, MAX_ARCHIVE_BYTES};
use solite_core::devices::lock;
use solite_core::engine::{
    self, Clocks, DEFINITION_DELAY_MS, Doorbell, LoadMeter, Saver, load_line,
};
use solite_core::home::Home;
use solite_core::portal::sim::SimulatedWifi;
use solite_core::portal::{Opening, Portal};
use solite_core::radio::{Radio, RadioTransport, identity_lines, network_line};
use solite_core::recipes::ScriptClock;
use solite_core::recipes::install::{JobEnv, RecipeInstalls};
use solite_core::recipes::runners::RecipeRunners;
use solite_core::recipes::script::{ScriptRuntimes, SystemRuntimes};
use solite_core::recipes::task::{
    RecipeTask, TaskClocks, TaskInbox, serve as serve_recipes, write_wait,
};
use solite_core::supervisor::{Mode, Status};
use solite_core::update::release::Limits;
use solite_core::update::{Health as CoreHealth, MAX_UPLOAD_BYTES, Updates};
use tiny_http::{Header, Response, Server};

use crate::backup_files::{DataFiles, HostPacing};
use crate::fetch::HttpFetcher;
use crate::front::{self, Door};
use crate::random::SystemRandom;
use crate::static_files;
use crate::store::{FileStore, show_on_stderr};
use crate::update_files::{FileAdapter, start_updates};
use crate::ws::{Context, Timing};
use crate::{backup, clock};

/// The update key of this build (spec 032, R2): 64 hexadecimal characters, or absent.
const UPDATE_PUBLIC_KEY: Option<&str> = option_env!("SOLITE_UPDATE_PUBLIC_KEY");

/// The recipe key of this build (spec 042, R1.5): 64 hexadecimal characters, or absent.
const RECIPE_PUBLIC_KEY: Option<&str> = option_env!("SOLITE_RECIPE_PUBLIC_KEY");

/// The stack of the recipes' thread: QuickJS runs on it, with room to spare on the Mac.
const RECIPES_STACK_BYTES: usize = 8 * 1024 * 1024;

/// What the API's workers need for the two streamed routes: the update's state and files, and
/// the data folder of the full backup.
struct UpdateParts {
    updates: Updates,
    adapter: FileAdapter,
    data: PathBuf,
    /// The recipes' task (spec 099): the instance writes and the recipe jobs' steps go to it, and
    /// the doorbell is rung after any change.
    recipes: TaskInbox,
}

/// What the probation reads (R5): the engine's loop is running, the API server is listening.
#[derive(Default)]
struct Health {
    engine: AtomicBool,
    listening: AtomicBool,
}

impl Health {
    /// The probation's reading: the host has no PSRAM to expect, so it always says present.
    fn read(&self) -> CoreHealth {
        CoreHealth {
            engine: self.engine.load(Ordering::SeqCst),
            api: self.listening.load(Ordering::SeqCst),
            psram: true,
        }
    }
}

/// The box's name in the simulated hotspot (synthetic).
const SIM_NAME: &str = "solite-ab12cd";

/// How often the simulated Wi-Fi is stepped.
const WIFI_TICK: Duration = Duration::from_millis(100);

/// The simulated setup hotspot of `--wifi-setup` (spec 101): the portal every request is served
/// by, and its clock, which runs `speed` times faster than the wall clock.
struct Setup {
    portal: Mutex<Portal>,
    started: Instant,
    speed: u64,
}

impl Setup {
    /// The portal's monotonic time, in milliseconds.
    fn now(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .saturating_mul(self.speed)
    }
}

/// What the host answers to `POST /system/restart` (spec 043, R1.5): it cannot restart itself.
const HOST_NO_RESTART: &str = r#"{"error":"The host does not restart itself"}"#;

/// How often the probation is ticked.
const WATCH_TICK: Duration = Duration::from_secs(1);

/// How often the automatic check is asked for (ms).
const AUTO_ASK_MS: u64 = 60_000;

/// The server, so that Ctrl-C can unblock the HTTP thread.
static SERVER: OnceLock<Arc<Server>> = OnceLock::new();
/// The door's stop flag and port, so that Ctrl-C can wake its accept loop.
static DOOR: OnceLock<(Arc<AtomicBool>, u16)> = OnceLock::new();

/// Wakes the HTTP thread and the door so that they end; called by the Ctrl-C handler. Does
/// nothing before they exist (`serve` checks the stop flag once they do).
pub fn unblock() {
    if let Some(server) = SERVER.get() {
        server.unblock();
    }
    if let Some((stop, port)) = DOOR.get() {
        stop.store(true, Ordering::SeqCst);
        front::wake(*port);
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Milliseconds on a monotonic clock, from the first call: the clock of the orders' deadlines,
/// which the HTTP waiter (an `Instant`) shares. The wall clock (`now_ms`) can jump; it stays for
/// the timestamps of data.
pub fn monotonic_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Binds the port on 127.0.0.1 only: the door's listener (the port asked for), and the API's
/// `tiny_http` server on a loopback port of its own, whose address is returned. The port must
/// also be free on `[::1]`: a browser tries it first for `localhost`, so a program listening
/// there would capture the page meant for the host.
fn bind(port: u16) -> Result<(TcpListener, Arc<Server>, std::net::SocketAddr), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("serve: cannot listen on 127.0.0.1:{port}: {e}"))?;
    // Someone answering on `[::1]` is a clash, whatever address they bound (`[::1]` or the
    // wildcard `[::]` that Node uses): a bind test cannot see the wildcard, a connection can. A
    // computer without an IPv6 loopback, or nobody there, refuses the connection: no clash.
    let ipv6 = std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port));
    if std::net::TcpStream::connect_timeout(&ipv6, Duration::from_millis(300)).is_ok() {
        return Err(format!(
            "serve: cannot listen on [::1]:{port}: address already in use (another program answers there, `localhost` would reach it)"
        ));
    }
    let server = Server::http(("127.0.0.1", 0))
        .map(Arc::new)
        .map_err(|e| format!("serve: cannot start the API's server: {e}"))?;
    let backend = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| "serve: the API's server has no address".to_string())?;
    Ok((listener, server, backend))
}

/// How long the host waits for the WebSocket clients to answer their close frame when it stops.
const CLIENTS_GRACE: Duration = Duration::from_secs(3);

/// A streamed list as a `Read`: each time the buffer is empty it takes the home, writes the next
/// chunk of the list into the buffer, and lets go of the home. The home is never held while the
/// socket is written (the server drains the reader between two chunks).
struct ChunkReader<'a> {
    home: &'a Mutex<Home>,
    cursor: ListCursor,
    buffer: Vec<u8>,
    position: usize,
}

impl Read for ChunkReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.position >= self.buffer.len() {
            // An error aborts the answer: the client sees a broken stream, not a short list.
            let chunk = self.cursor.next_chunk(&lock(self.home))?;
            match chunk {
                Some(chunk) => {
                    self.buffer = chunk.into_bytes();
                    self.position = 0;
                }
                None => return Ok(0),
            }
        }
        let count = out.len().min(self.buffer.len() - self.position);
        out[..count].copy_from_slice(&self.buffer[self.position..self.position + count]);
        self.position += count;
        Ok(count)
    }
}

/// A history answer as a `Read`: the next chunk of about 2 KB is read from the ring (the home's
/// lock is not held) each time the buffer is empty.
struct HistoryReader {
    stream: solite_core::history::query::HistoryStream,
    buffer: Vec<u8>,
    position: usize,
}

impl Read for HistoryReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.position >= self.buffer.len() {
            match self.stream.next_chunk() {
                Some(chunk) => {
                    self.buffer = chunk.into_bytes();
                    self.position = 0;
                }
                None => return Ok(0),
            }
        }
        let count = out.len().min(self.buffer.len() - self.position);
        out[..count].copy_from_slice(&self.buffer[self.position..self.position + count]);
        self.position += count;
        Ok(count)
    }
}

/// Reads one request, asks the core, answers. Runs in a worker thread: a client that stalls
/// while sending its body holds this thread only.
#[allow(clippy::too_many_arguments)]
fn answer(
    mut request: tiny_http::Request,
    home: &Mutex<Home>,
    random: &Mutex<SystemRandom>,
    port: u16,
    content_type: &Header,
    ui: &Path,
    update: &UpdateParts,
    setup: Option<&Setup>,
) {
    let method = request.method().to_string();
    let path = request.url().to_string();
    let host = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.to_string());
    let request_type = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Content-Type"))
        .map(|h| h.value.to_string());
    let authorization = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .map(|h| h.value.to_string());
    // The declared length of the body (spec 039): none declared and not chunked is an empty body,
    // which the update route reads as the pull; a chunked body has no length.
    let content_length = match request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Content-Length"))
    {
        Some(h) => h.value.as_str().trim().parse::<u64>().ok(),
        None if request
            .headers()
            .iter()
            .any(|h| h.field.equiv("Transfer-Encoding")) =>
        {
            None
        }
        None => Some(0),
    };
    // The update's and the backup's bodies are files of megabytes: they are not read here, the
    // core answers the gate first and the file is then streamed (spec 032 R6, spec 035).
    let streaming = is_streamed_request(&method, &path);
    let backup_password = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("X-Backup-Password"))
        .map(|h| h.value.to_string());
    // One byte more than allowed is enough to see that the body is too long.
    let mut body = Vec::new();
    if !streaming {
        let _ = request
            .as_reader()
            .take(MAX_BODY_BYTES as u64 + 1)
            .read_to_end(&mut body);
    }
    // The core takes and lets go of the home itself (a password hash runs without it).
    let reply = {
        let mut fill = |buffer: &mut [u8]| lock(random).fill(buffer);
        let view = Request {
            method: &method,
            path: &path,
            host: host.as_deref(),
            port,
            reach: match setup {
                Some(_) => Reach::Setup { name: SIM_NAME },
                None => Reach::Loopback,
            },
            content_type: request_type.as_deref(),
            authorization: authorization.as_deref(),
            content_length,
            body: &body,
        };
        match setup {
            // The hotspot's rules, with no token and no home (spec 101).
            Some(setup) => match handle_setup(&setup.portal, &view, setup.now()) {
                SetupReply::Redirect(location) => {
                    return static_files::send_redirect(request, &location);
                }
                SetupReply::Reply(reply) => reply,
            },
            None => handle_guarded(home, &view, now_ms(), &mut fill),
        }
    };
    // A change may leave work for the recipes' task (a settle after a deletion): it is rung, and
    // sleeps at most a second without it.
    if method != "GET" {
        update.recipes.ring();
    }
    // A write of an instance goes to the recipes' task, the home's lock released; the worker
    // waits for it (5 s to be taken, then for the answer).
    let reply = match reply {
        Reply::RecipeWrite(ticket) => {
            Reply::Whole(update.recipes.submit_write(ticket, write_wait()))
        }
        other => other,
    };
    // A download holds no body to skip, but is streamed all the same.
    if streaming
        || matches!(
            reply,
            Reply::BackupExport(_)
                | Reply::VersionCheck(_)
                | Reply::RecipeJob(_)
                | Reply::CatalogueRefresh(_)
        )
    {
        return answer_streamed(
            request,
            reply,
            home,
            update,
            content_type,
            random,
            backup_password.as_deref(),
        );
    }
    // The interface's files do not need the home: its lock is already let go.
    if let Reply::Static(file) = &reply {
        return static_files::send(request, ui, file);
    }
    if let Reply::StaticError(response) = reply {
        return static_files::send_refusal(request, response.status, response.body);
    }
    // An order waits for the radio loop's answer, without the lock.
    let reply = match reply {
        Reply::Order(wait) => Reply::Whole(order_response(wait)),
        Reply::ZoneOrder(ticket) => Reply::Whole(zone_order_response(home, ticket, now_ms())),
        other => other,
    };
    // The client may have gone: nothing to do about it.
    let _ = match reply {
        // Unknown length: sent chunked, one chunk of the list at a time.
        Reply::List(cursor) => request.respond(tiny_http::Response::new(
            tiny_http::StatusCode(200),
            vec![content_type.clone()],
            ChunkReader {
                home,
                cursor,
                buffer: Vec::new(),
                position: 0,
            },
            None,
            None,
        )),
        // The history's ring is read with the home's lock let go, a chunk at a time (spec 116).
        Reply::HistoryRead(ticket) => request.respond(tiny_http::Response::new(
            tiny_http::StatusCode(200),
            vec![content_type.clone()],
            HistoryReader {
                stream: ticket.stream(),
                buffer: Vec::new(),
                position: 0,
            },
            None,
            None,
        )),
        Reply::Restart => request.respond(
            Response::from_string(HOST_NO_RESTART)
                .with_status_code(501)
                .with_header(content_type.clone()),
        ),
        Reply::Order(_)
        | Reply::ZoneOrder(_)
        | Reply::Hang(_)
        | Reply::Static(_)
        | Reply::StaticError(_)
        | Reply::Update
        | Reply::UpdatePull(_)
        | Reply::VersionCheck(_)
        | Reply::RecipeJob(_)
        | Reply::CatalogueRefresh(_)
        | Reply::RecipeWrite(_)
        | Reply::BackupExport(_)
        | Reply::BackupRestore { .. } => request.respond(Response::empty(500)),
        Reply::Whole(response) => match response.body {
            Some(text) => request.respond(
                Response::from_string(text)
                    .with_status_code(response.status)
                    .with_header(content_type.clone()),
            ),
            None => request.respond(Response::empty(response.status)),
        },
    };
}

/// The archive of an export as a chunked answer: no length, so the server sends it as it reads.
fn send_archive(request: tiny_http::Request, reader: ArchiveReader) {
    let header = |name: &str, value: &str| Header::from_bytes(name, value).ok();
    let headers: Vec<Header> = [
        header("Content-Type", "application/octet-stream"),
        header(
            "Content-Disposition",
            "attachment; filename=\"solite-backup.slb\"",
        ),
        header("Cache-Control", "no-store"),
    ]
    .into_iter()
    .flatten()
    .collect();
    // A read error ends the answer without its end: the client holds a truncated file, which its
    // MAC refuses. The client may have gone as well: nothing to do about it.
    let _ = request.respond(Response::new(
        tiny_http::StatusCode(200),
        headers,
        reader,
        None,
        None,
    ));
}

/// `POST /system/update` (the upload and the pull), `POST /system/version/check` and the two
/// backup routes, once the core has answered: a refusal of the
/// gate or of the content type, or the order to stream. The update's body is streamed from the
/// server's reader, bounded to the declared length, into `Updates::install`; the backup's, bounded
/// the same way, into `BackupTicket::restore`; an export streams the archive back, chunked. Every
/// refusal leaves body bytes unread, so the connection is closed after it (the door asks for it):
/// the file's bytes are never read as a next request.
fn answer_streamed(
    mut request: tiny_http::Request,
    reply: Reply,
    home: &Mutex<Home>,
    update: &UpdateParts,
    content_type: &Header,
    random: &Mutex<SystemRandom>,
    backup_password: Option<&str>,
) {
    let response = match reply {
        Reply::BackupExport(ticket) => {
            let mut fill = |buffer: &mut [u8]| lock(random).fill(buffer);
            match ticket.export(
                backup_password,
                Box::new(DataFiles::new(&update.data)),
                Box::new(HostPacing),
                &mut fill,
            ) {
                Ok(reader) => return send_archive(request, reader),
                Err(response) => response,
            }
        }
        Reply::BackupRestore {
            ticket,
            wifi,
            accounts,
        } => {
            let declared = request.body_length().map(|n| n as u64);
            // Without a length (chunked) the stream is bounded all the same, one byte over
            // the limit being enough to see it is too long.
            let limit = declared.unwrap_or(MAX_ARCHIVE_BYTES as u64 + 1);
            let mut source = request.as_reader().take(limit);
            let mut files = DataFiles::new(&update.data);
            let response = ticket.restore(
                wifi,
                accounts,
                declared,
                backup_password,
                &mut source,
                &mut files,
                &mut HostPacing,
            );
            if response.status == 200 {
                println!(
                    "backup: restored {} files; restart the host to load them",
                    restored_files(response.body.as_deref()),
                );
            }
            response
        }
        Reply::Update => {
            let declared = request.body_length().map(|n| n as u64);
            if declared.is_some_and(|n| n > MAX_UPLOAD_BYTES) {
                solite_core::api::Response {
                    status: 413,
                    body: Some(r#"{"error":"Update too large"}"#.to_string()),
                }
            } else {
                // Without a length (chunked), the stream is bounded all the same.
                let limit = declared.unwrap_or(MAX_UPLOAD_BYTES);
                let mut source = request.as_reader().take(limit);
                let mut adapter = update.adapter.clone();
                let response = update.updates.install(&mut source, &mut adapter);
                if response.status == 200 {
                    println!(
                        "update: {} written to slot {}; restart the host to put it on probation",
                        installed_version(response.body.as_deref()),
                        adapter.boot_slot(),
                    );
                }
                response
            }
        }
        Reply::VersionCheck(ticket) => {
            ticket.check(&mut HttpFetcher::new(), &mut HostPacing, Limits::CHECK)
        }
        // A recipe job or a catalogue refresh (spec 042): on this thread, which has a stack large
        // enough for a script; the home's lock is taken by the steps, never held across the
        // download or the write.
        Reply::RecipeJob(ticket) | Reply::CatalogueRefresh(ticket) => {
            let store = FileStore::new(&update.data);
            let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(SystemRuntimes);
            let mut fetcher = HttpFetcher::new();
            let mut pacing = HostPacing;
            let mut env = JobEnv {
                fetcher: &mut fetcher,
                pacing: &mut pacing,
                storage: &store,
                runtimes,
                clock: Arc::new(monotonic_ms),
                script_thread: &update.recipes,
                check_limits: Limits::CHECK,
                download_limits: Limits::DOWNLOAD,
            };
            ticket.run(home, &mut env)
        }
        Reply::UpdatePull(ticket) => {
            let mut adapter = update.adapter.clone();
            let response = ticket.pull(
                &update.updates,
                &mut HttpFetcher::new(),
                &mut adapter,
                &mut HostPacing,
                Limits::CHECK,
                Limits::DOWNLOAD,
            );
            if response.status == 200 {
                println!(
                    "update: {} written to slot {}; restart the host to put it on probation",
                    installed_version(response.body.as_deref()),
                    adapter.boot_slot(),
                );
            }
            response
        }
        Reply::Whole(response) | Reply::StaticError(response) => response,
        Reply::Restart => solite_core::api::Response {
            status: 501,
            body: Some(HOST_NO_RESTART.to_string()),
        },
        Reply::List(_)
        | Reply::Order(_)
        | Reply::ZoneOrder(_)
        | Reply::Hang(_)
        | Reply::RecipeWrite(_)
        | Reply::HistoryRead(_)
        | Reply::Static(_) => solite_core::api::Response {
            status: 500,
            body: Some(r#"{"error":"Internal error"}"#.to_string()),
        },
    };
    let answer = match response.body {
        Some(text) => Response::from_string(text)
            .with_status_code(response.status)
            .with_header(content_type.clone()),
        None => Response::from_string("")
            .with_status_code(response.status)
            .with_header(content_type.clone()),
    };
    // The client may have gone: nothing to do about it.
    let _ = request.respond(answer);
}

/// The `files` count of a restore's answer.
fn restored_files(body: Option<&str>) -> u64 {
    body.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value["files"].as_u64())
        .unwrap_or_default()
}

/// `x.y.z` of the answer's `Installed x.y.z, restarting`.
fn installed_version(body: Option<&str>) -> String {
    body.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value["message"].as_str().map(str::to_string))
        .and_then(|message| {
            message
                .strip_prefix("Installed ")
                .and_then(|rest| rest.split(',').next().map(str::to_string))
        })
        .unwrap_or_default()
}

/// Accepts requests and hands each to a worker thread (at most `MAX_WORKERS` at once), so that
/// a stalled client never blocks the others or the exit.
#[allow(clippy::too_many_arguments)]
fn http_loop(
    server: &Server,
    home: &Arc<Mutex<Home>>,
    random: &Arc<Mutex<SystemRandom>>,
    port: u16,
    content_type: &Header,
    ui: &Arc<PathBuf>,
    update: &Arc<UpdateParts>,
    setup: &Option<Arc<Setup>>,
) {
    let slots = Slots::new(MAX_WORKERS);
    for request in server.incoming_requests() {
        let Some(guard) = slots.try_take() else {
            let _ = request.respond(
                Response::from_string(r#"{"error":"Busy"}"#)
                    .with_status_code(503)
                    .with_header(content_type.clone()),
            );
            continue;
        };
        let (home, random, content_type, ui, update, setup) = (
            Arc::clone(home),
            Arc::clone(random),
            content_type.clone(),
            Arc::clone(ui),
            Arc::clone(update),
            setup.clone(),
        );
        // The slot is released when the worker ends, or at once when the thread cannot start
        // (the closure, and the guard with it, is dropped).
        let _ = thread::Builder::new().spawn(move || {
            answer(
                request,
                &home,
                &random,
                port,
                &content_type,
                &ui,
                &update,
                setup.as_deref(),
            );
            drop(guard);
        });
    }
}

/// Loads the script recipes of `--recipe-script` into the home, in the order given, and gives the
/// line to print for each (spec 041, R4.1): `recipes: script <id> <version> from <file> (<KB> KB
/// of source, <KB> KB in its runtime)`. The error is the reason, with the file's name.
pub fn load_scripts(
    home: &mut Home,
    runners: &mut RecipeRunners,
    files: &[PathBuf],
) -> Result<Vec<String>, String> {
    let runtimes: Arc<dyn solite_core::recipes::script::ScriptRuntimes> =
        Arc::new(solite_core::recipes::script::SystemRuntimes);
    let mut lines = Vec::new();
    for file in files {
        let name = file.display();
        let source = std::fs::read_to_string(file)
            .map_err(|e| format!("--recipe-script {name}: cannot read it: {e}"))?;
        let summary = home
            .load_script_recipe(
                runners,
                &source,
                Arc::clone(&runtimes),
                Arc::new(monotonic_ms),
            )
            .map_err(|reason| format!("--recipe-script {name}: {reason}"))?;
        lines.push(format!(
            "recipes: script {} {} from {name} ({:.1} KB of source, {:.1} KB in its runtime)",
            summary.id,
            summary.version.as_deref().unwrap_or("-"),
            summary.source_bytes as f64 / 1024.0,
            summary.runtime_bytes as f64 / 1024.0,
        ));
    }
    Ok(lines)
}

/// The same loading into a home of no use, to refuse a bad script before anything starts.
pub fn check_scripts(files: &[PathBuf]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let mut home = Home::new(0);
    let mut runners = RecipeRunners::for_engine(home.recipes());
    load_scripts(&mut home, &mut runners, files).map(|_| ())
}

/// Runs until Ctrl-C. `Ok(true)` when Ctrl-C stopped it.
#[allow(clippy::too_many_arguments)]
pub fn serve<T: RadioTransport>(
    transport: T,
    label: &str,
    port: u16,
    verbose: bool,
    data: &std::path::Path,
    ui: &Path,
    scripts: &[PathBuf],
    force_safe_mode: Option<Mode>,
    wifi_setup: Option<u32>,
    stop: &AtomicBool,
) -> Result<bool, String> {
    let store = FileStore::new(data);
    let home = Arc::new(Mutex::new(store.load_home(now_ms())?));
    let runners = {
        // The recipes' timers and the orders' deadlines run on the same monotonic clock from the
        // first moment, API calls included.
        let mut guard = lock(&home);
        guard.orders().set_clock(Arc::new(monotonic_ms));
        // The demo of the safe-mode banner (spec 092): the status of the mode asked for, as the
        // Mac test of spec 036 sets it. The core refuses the writes in that mode.
        if let Some(mode) = force_safe_mode {
            guard.set_supervision(Status {
                mode,
                boot_cause: "panic",
                last_incident: Some("panic"),
                restarts_last_hour: 3,
                restarts_last_day: 3,
            });
        }
        // At the host the person is at the keyboard: no button to press (spec 029 R6).
        guard.set_presence(AlwaysConfirmed);
        // What runs the recipes is made here, outside the home, and handed to the recipes' task
        // below (spec 099).
        let mut runners = RecipeRunners::for_engine(guard.recipes());
        guard
            .pairing_mut()
            .set_grace_ms(u64::try_from(crate::close_grace().as_millis()).unwrap_or(u64::MAX));
        // The script recipes are loaded before the instances start, so an instance of one
        // that was saved starts with the others.
        for line in load_scripts(&mut guard, &mut runners, scripts)? {
            println!("{line}");
        }
        // The installed script recipes (spec 042 R3.7): checked again and loaded after those,
        // still before any instance starts.
        let (installs, key_line) =
            RecipeInstalls::from_key_text(RECIPE_PUBLIC_KEY, Arc::new(NoProbe));
        println!("{key_line}");
        guard.set_recipe_installs(installs);
        // An installed script's source is not kept: its file is read again when needed.
        guard.set_script_files(Arc::new(solite_core::recipes::script::StorageFiles(
            FileStore::new(data),
        )));
        // The modes' impacts are read from their file when needed, never held (spec 071).
        guard.set_impact_storage(Arc::new(FileStore::new(data)));
        let runtimes: Arc<dyn ScriptRuntimes> = Arc::new(SystemRuntimes);
        for line in guard.load_installed_scripts(
            &mut runners,
            &store,
            &runtimes,
            &(Arc::new(monotonic_ms) as ScriptClock),
        ) {
            println!("{line}");
        }
        runners
    };
    // The recipes' task, on a thread of its own with a large stack: the only thing that calls a
    // recipe, no lock held while it does (spec 099). Its first unit starts the recipe instances
    // once the home is loaded: their start queues its orders, which wait for the radio, and the
    // engine's loop waits for it so that the interest is known before the first event.
    // One meter for the run, kept for the whole process (the recipes' task holds it).
    let load: &'static LoadMeter = Box::leak(Box::new(LoadMeter::new()));
    let inbox = TaskInbox::new();
    let recipes_thread = {
        let mut task = RecipeTask::new(
            runners,
            TaskClocks {
                wall: Arc::new(now_ms),
                mono: Arc::new(monotonic_ms),
            },
            Some(load),
        );
        let (home, inbox) = (Arc::clone(&home), inbox.clone());
        thread::Builder::new()
            .name("recipes".to_string())
            .stack_size(RECIPES_STACK_BYTES)
            .spawn(move || {
                serve_recipes(
                    &mut task,
                    &*home,
                    &inbox,
                    1,
                    Duration::from_millis(10),
                    &mut |_| {},
                );
            })
            .map_err(|e| format!("serve: cannot start the recipes' thread: {e}"))?
    };
    if !inbox.wait_started(Duration::from_secs(60)) {
        return Err("serve: the recipes' task did not start".to_string());
    }
    let random = Arc::new(Mutex::new(SystemRandom::open()?));
    let (listener, server, backend) = bind(port)?;
    let _ = SERVER.set(Arc::clone(&server));
    let door_stop = Arc::new(AtomicBool::new(false));
    let _ = DOOR.set((Arc::clone(&door_stop), port));
    let clients_stop = Arc::new(AtomicBool::new(false));
    let clients = Arc::new(AtomicUsize::new(0));
    let door = Door {
        listener,
        backend,
        ws: Context {
            hub: lock(&home).live(),
            home: Arc::clone(&home),
            port,
            stop: Arc::clone(&clients_stop),
            active: Arc::clone(&clients),
            timing: Timing::from_env(),
            wifi_setup: wifi_setup.is_some(),
        },
        stop: Arc::clone(&door_stop),
    };
    thread::spawn(move || front::run(&door));
    let content_type = Header::from_bytes("Content-Type", "application/json; charset=utf-8")
        .map_err(|()| "serve: cannot build the Content-Type header".to_string())?;
    // The updates of this build and the files of the slots; the start lines, then the probation
    // ticks about once a second (R5), on a thread of its own that ends with the serve.
    let adapter = FileAdapter::new(data);
    let (updates, start_lines) = start_updates(UPDATE_PUBLIC_KEY, &adapter);
    lock(&home).set_update_status(updates.status());
    for line in &start_lines {
        println!("{line}");
    }
    let update = Arc::new(UpdateParts {
        updates,
        adapter,
        data: data.to_path_buf(),
        recipes: inbox.clone(),
    });
    let health = Arc::new(Health::default());
    let watch_stop = Arc::new(AtomicBool::new(false));
    {
        let (update, health, watch_stop, home) = (
            Arc::clone(&update),
            Arc::clone(&health),
            Arc::clone(&watch_stop),
            Arc::clone(&home),
        );
        thread::spawn(move || {
            let mut adapter = update.adapter.clone();
            let mut next_auto = 0;
            while !watch_stop.load(Ordering::SeqCst) {
                let now = monotonic_ms();
                update.updates.watch(&mut adapter, now, health.read());
                // The automatic check (spec 039, R6): asked about once a minute; a check, when
                // due, runs on a thread of its own (the manifest, then the recipe catalogue) and never installs.
                if now >= next_auto {
                    next_auto = now + AUTO_ASK_MS;
                    let check = lock(&home).auto_check_ticket(now_ms(), now);
                    if let Some(check) = check {
                        let home = Arc::clone(&home);
                        thread::spawn(move || {
                            check.run(
                                &home,
                                &mut HttpFetcher::new(),
                                &mut HostPacing,
                                Limits::CHECK,
                            );
                        });
                    }
                }
                thread::sleep(WATCH_TICK);
            }
        });
    }
    // The simulated setup hotspot (spec 101): opened as a power-on with no settings, driven by a
    // thread of its own until the serve ends.
    let setup = wifi_setup.map(|speed| {
        let mut portal = Portal::new(SIM_NAME, Opening::Now, 0);
        // The demo's own address: the 302 goes to the page here, not to the box's 172.31.255.1.
        portal.set_address(format!("127.0.0.1:{port}"));
        let setup = Arc::new(Setup {
            portal: Mutex::new(portal),
            started: Instant::now(),
            speed: u64::from(speed),
        });
        let (driver, stop) = (Arc::clone(&setup), Arc::clone(&watch_stop));
        thread::spawn(move || {
            let mut wifi = SimulatedWifi::new();
            while !stop.load(Ordering::SeqCst) {
                let lines = {
                    let mut portal = lock(&driver.portal);
                    wifi.step(&mut portal, driver.now());
                    portal.take_lines()
                };
                for line in lines {
                    println!("{line}");
                }
                thread::sleep(WIFI_TICK);
            }
        });
        println!(
            "wifi-setup: simulated hotspot, every request is served by its rules (home routes answer 403)"
        );
        setup
    });
    {
        let (server, home, random, update) = (
            Arc::clone(&server),
            Arc::clone(&home),
            Arc::clone(&random),
            Arc::clone(&update),
        );
        let ui = Arc::new(ui.to_path_buf());
        thread::spawn(move || {
            http_loop(
                &server,
                &home,
                &random,
                port,
                &content_type,
                &ui,
                &update,
                &setup,
            )
        });
    }
    // The server accepts connections from here on.
    health.listening.store(true, Ordering::SeqCst);
    // Ctrl-C before the server existed: nobody unblocked it.
    if stop.load(Ordering::SeqCst) {
        unblock();
    }
    if !static_files::is_built(ui) {
        println!("{}", static_files::missing_line(ui));
    }
    // A burst of the API's changes gives one write per file (spec 025 R3).
    let ring_random = Arc::clone(&random);
    let mut saver = Saver::new(store, now_ms())
        .with_sink(show_on_stderr)
        .with_definition_delay(DEFINITION_DELAY_MS)
        .with_random(move |bytes| {
            ring_random
                .lock()
                .map_err(|_| "random source poisoned".to_string())?
                .fill(bytes)
        });
    let result = radio_loop(
        transport, label, port, verbose, data, stop, &home, &random, &mut saver, &health, &inbox,
        load,
    );
    // The recipes' task ends after the unit in progress (at most a call), before the last save of
    // the instances' state.
    inbox.stop();
    let _ = recipes_thread.join();
    watch_stop.store(true, Ordering::SeqCst);
    // The WebSocket clients are told (close 1001) as the host stops. The store is written
    // first, and the HTTP threads are never waited for: a client that stalls cannot keep the
    // host from saving and exiting; the WebSocket clients are given a moment to answer.
    clients_stop.store(true, Ordering::SeqCst);
    unblock();
    let saved = saver.tick(&home, now_ms(), true);
    let waited = Instant::now();
    while clients.load(Ordering::SeqCst) > 0 && waited.elapsed() < CLIENTS_GRACE {
        thread::sleep(Duration::from_millis(20));
    }
    result.and_then(|stopped| saved.map(|()| stopped))
}

#[allow(clippy::too_many_arguments)]
fn radio_loop<T: RadioTransport>(
    transport: T,
    label: &str,
    port: u16,
    verbose: bool,
    data: &std::path::Path,
    stop: &AtomicBool,
    home: &Mutex<Home>,
    random: &Mutex<SystemRandom>,
    saver: &mut Saver<FileStore>,
    health: &Health,
    inbox: &TaskInbox,
    load: &LoadMeter,
) -> Result<bool, String> {
    let mut fill = |buffer: &mut [u8]| lock(random).fill(buffer);
    let mut radio = Radio::new(transport, clock());
    let identity = radio.identify().map_err(|e| format!("radio: {e}"))?;
    let lines = identity_lines(label, &identity);
    // The `network:` line of the identification is left out, as with `--listen`.
    for line in &lines[..3] {
        println!("{line}");
    }
    // The network is resumed, or formed on a radio that has none; joining stays closed until the
    // API opens it, and the devices are only followed while it is open (spec 017).
    let (network, foreign) = backup::start(&mut radio, data, &mut fill)?;
    radio.set_following(false);
    println!("{}", network_line(&network, foreign));
    println!("serving: http://127.0.0.1:{port}");
    let clocks = Clocks {
        now: Arc::new(now_ms),
        monotonic: Arc::new(monotonic_ms),
    };
    health.engine.store(true, Ordering::SeqCst);
    let result = engine::run_metered(
        &mut radio,
        home,
        saver,
        &mut Doorbell(inbox.clone()),
        &clocks,
        stop,
        &mut fill,
        verbose,
        &mut |line| println!("{line}"),
        load,
    )
    .map_err(String::from);
    log::info!("{}", load_line(&load.snapshot()));
    health.engine.store(false, Ordering::SeqCst);
    result
}
