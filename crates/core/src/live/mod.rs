//! Live events (spec 013): Sowel's WebSocket `/ws`, without a socket. The core decides what a
//! client receives: its topics, the events waiting for it with Sowel's dedup, the bounds, the
//! text of a batch. The host owns the sockets: its thread for a client takes the batch every
//! 200 ms (`begin_batch`, `pop`) and writes it. Events are built by the home where the change
//! happens, through `LiveHub::emit`, which builds nothing when no connected client listens to
//! the topic, and serialises each event once for all the clients that get it.
//!
//! Lock order, for the whole program: home, then orders' queue, then this hub. The hub never
//! calls out while it is locked, so a client's thread, which takes the hub only, cannot hold up
//! the home.

mod events;
pub mod session;
mod topics;

pub use events::EngineEvent;
pub use topics::{Topic, TopicSet, is_ping, parse_subscribe, topic_of_type};

use crate::devices::Id;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Page clients connected at once; one more is refused (the host answers 503, the box closes
/// 1013). The Sowel the box is attached to has a seat of its own beside them (`SOWEL_SEATS`).
pub const MAX_CLIENTS: usize = 4;
/// The seat kept for the client that comes with Sowel's token (spec 110's review, D129): four
/// pages open on the box never keep Sowel out. One: a second socket with the token replaces the
/// first (`CLOSE_REPLACED`), it does not sit beside it. Sowel clients alive at once, the replaced
/// one included until its thread drops it: `SOWEL_SEATS + 1`; a third is refused as a fifth page
/// is (a token in a reconnect loop, or stolen, cannot grow the hub or the host's threads).
pub const SOWEL_SEATS: usize = 1;
/// Events waiting for one client, at most (after dedup).
pub const MAX_QUEUED_EVENTS: usize = 256;
/// The bytes one page client's waiting events take, at most: their JSON, their dedup key, and
/// `ENTRY_OVERHEAD` for each entry. One past it, the client is closed with 1013.
pub const MAX_QUEUED_BYTES: usize = 8 * 1024;
/// The same bound for Sowel's client, which listens to six topics and must not be closed by a
/// burst the pages never see whole (D129): 32 KB holds three `equipment.updated` of an equipment
/// at its bounds (8 + 8 bindings and 8 KB of optional fields, about 10 KB each, the largest
/// event), or about eight pairings in one 200 ms tick (a `device.discovered` of about 600 bytes,
/// eight `device.data.updated` of about 250, the equipment's and the zone's events, about 4 KB).
/// On the box the queue's texts over 512 bytes and its slots are in PSRAM (the allocator's rule).
pub const MAX_SOWEL_QUEUED_BYTES: usize = 32 * 1024;
/// What a queue entry costs besides its text: its slot (two shared pointers, 32 bytes) and the
/// headers of the two shared allocations, rounded up.
pub const ENTRY_OVERHEAD: usize = 64;
/// The close code of a client whose queue overflowed ("try again later").
pub const CLOSE_TRY_AGAIN_LATER: u16 = 1013;
/// The close code of the older Sowel socket when a newer one with the token takes the seat
/// ("going away"): Sowel opens a new socket only once it has given the old one up, so the code
/// reaches a socket it no longer follows.
pub const CLOSE_REPLACED: u16 = 1001;
// Worst case of these bounds, for each page client (the host's `ws.rs` sets the buffers): its
// queue, 8 KB; the event its thread is writing, 8 KB at most (it left the queue, which can fill
// again while a blocked write waits; the frames share its text, nothing is copied); the
// library's write buffer, 1 KB to flush plus one 1 KB fragment and its header, so 5 KB of
// capacity at worst; its read buffer, 2 KB to 4 KB at worst. That is about 25 KB, and 4 clients
// make about 100 KB; Sowel's seat adds its 32 KB queue and a 10 KB event in flight, about 50 KB
// (the texts a page's queue and Sowel's share are counted once in memory, twice in the bounds).
// A batch is never built: the host takes the events one at a time (`pop`). The kernel's send
// buffer (16 KB each) is not on this heap.

/// The hub every part of the home shares.
pub type LiveHandle = Arc<LiveHub>;

/// A client's number: never reused.
pub type ClientId = u64;

/// An event serialised once, with its dedup key, shared by the queues it is in.
struct Queued {
    key: Option<Arc<str>>,
    json: Arc<str>,
}

impl Queued {
    fn cost(&self) -> usize {
        self.json.len() + self.key.as_ref().map_or(0, |k| k.len()) + ENTRY_OVERHEAD
    }
}

struct Client {
    id: ClientId,
    topics: TopicSet,
    /// At most `MAX_QUEUED_EVENTS` entries and `bound` bytes.
    queue: VecDeque<Queued>,
    bytes: usize,
    /// `MAX_QUEUED_BYTES` for a page, `MAX_SOWEL_QUEUED_BYTES` for Sowel's client.
    bound: usize,
    /// The first entries of the queue belong to the batch being sent: they are not deduped any
    /// more (the host has begun to write them).
    batch_left: usize,
    /// Set when the client must be closed with this code.
    close: Option<u16>,
    /// Opened with the token of the Sowel the box is attached to (spec 064): a detach closes it.
    via_sowel: bool,
    /// Opened with the access token of this account (spec 077): the end of the account's
    /// sessions (role or `enabled` changed, deleted, password changed) closes it.
    account: Option<Id>,
}

struct Hub {
    /// At most `MAX_CLIENTS` pages and `SOWEL_SEATS + 1` Sowel clients (the replaced one until
    /// its thread drops it).
    clients: Vec<Client>,
    next_id: ClientId,
    /// Events built since the start (a test counts them: with no listener it stays 0). Kept
    /// under the lock: the ESP32's Xtensa core has no 64-bit atomics.
    built: u64,
}

/// The clients' queues.
pub struct LiveHub {
    inner: Mutex<Hub>,
}

impl std::fmt::Debug for LiveHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveHub")
            .field("clients", &self.client_count())
            .finish()
    }
}

impl Default for LiveHub {
    fn default() -> Self {
        LiveHub::new()
    }
}

impl LiveHub {
    pub fn new() -> Self {
        LiveHub {
            inner: Mutex::new(Hub {
                clients: Vec::with_capacity(MAX_CLIENTS + SOWEL_SEATS),
                next_id: 1,
                built: 0,
            }),
        }
    }

    /// A new hub to share.
    pub fn handle() -> LiveHandle {
        Arc::new(LiveHub::new())
    }

    fn hub(&self) -> MutexGuard<'_, Hub> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---- Clients ----

    /// Adds a page client, listening to `system` only; `None` when `MAX_CLIENTS` pages are
    /// connected (Sowel's seat is not a page's).
    pub fn connect(&self) -> Option<ClientId> {
        let mut hub = self.hub();
        if hub.clients.iter().filter(|c| !c.via_sowel).count() >= MAX_CLIENTS {
            return None;
        }
        Some(hub.add(false))
    }

    /// Adds the client opened with the token of the Sowel the box is attached to (spec 064,
    /// D91; its seat, D129). A Sowel client already seated is to be closed with
    /// `CLOSE_REPLACED` at its next turn, its queue dropped: the newer socket is the one Sowel
    /// follows. `None` only while a replaced client has not been dropped yet and another is
    /// seated (`SOWEL_SEATS + 1` alive): the caller refuses as for a fifth page. The caller has
    /// checked the token.
    pub fn connect_sowel(&self) -> Option<ClientId> {
        let mut hub = self.hub();
        if hub.clients.iter().filter(|c| c.via_sowel).count() > SOWEL_SEATS {
            return None;
        }
        for client in hub.clients.iter_mut().filter(|c| c.via_sowel) {
            client.drop_queue_and_close(CLOSE_REPLACED);
        }
        Some(hub.add(true))
    }

    /// True when the hub holds a client opened with Sowel's token (spec 103, R2). A client told
    /// to close but not yet dropped still counts, for at most one turn of its thread. The caller
    /// also checks that the box is attached.
    pub fn sowel_connected(&self) -> bool {
        self.hub().clients.iter().any(|c| c.via_sowel)
    }

    /// Removes a client and frees its queue; its slot is free again.
    pub fn disconnect(&self, id: ClientId) {
        self.hub().clients.retain(|c| c.id != id);
    }

    pub fn client_count(&self) -> usize {
        self.hub().clients.len()
    }

    /// Applies a client's text message: a `subscribe` replaces its topics, a `ping` queues one
    /// `pong` (Sowel's; it leaves with the next batch, and one waits however many were sent). True
    /// for a `subscribe` applied; anything else is ignored.
    pub fn subscribe(&self, id: ClientId, text: &str) -> bool {
        let Some(topics) = parse_subscribe(text) else {
            if is_ping(text)
                && let Some(client) = self.hub().clients.iter_mut().find(|c| c.id == id)
            {
                client.push(Some("pong".into()), r#"{"type":"pong"}"#.into());
            }
            return false;
        };
        let mut hub = self.hub();
        match hub.clients.iter_mut().find(|c| c.id == id) {
            Some(client) => {
                client.topics = topics;
                true
            }
            None => false,
        }
    }

    /// The client's topics.
    pub fn topics(&self, id: ClientId) -> Option<TopicSet> {
        self.hub()
            .clients
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.topics)
    }

    // ---- Events ----

    /// True when a connected client (one not being closed) listens to the topic.
    pub fn wants(&self, topic: Topic) -> bool {
        self.hub()
            .clients
            .iter()
            .any(|c| c.close.is_none() && c.topics.contains(topic))
    }

    /// Events built so far.
    pub fn events_built(&self) -> u64 {
        self.hub().built
    }

    /// Builds the event and queues it for the clients that listen to its topic, only if there is
    /// one: with no listener `build` is not called.
    pub fn emit(&self, topic: Topic, build: impl FnOnce() -> EngineEvent) {
        let mut hub = self.hub();
        if !hub
            .clients
            .iter()
            .any(|c| c.close.is_none() && c.topics.contains(topic))
        {
            return;
        }
        hub.built += 1;
        let event = build();
        let topic = event.topic();
        let json: Arc<str> = match serde_json::to_string(&event) {
            Ok(text) => text.into(),
            Err(e) => {
                log::error!("live: cannot serialise {}: {e}", event.type_name());
                return;
            }
        };
        let key: Option<Arc<str>> = event.dedup_key().map(Into::into);
        drop(event);
        for client in &mut hub.clients {
            if client.close.is_some() || !client.topics.contains(topic) {
                continue;
            }
            client.push(key.clone(), Arc::clone(&json));
        }
    }

    // ---- What the host's thread does for a client ----

    /// Notes that the client was opened with this account's access token (spec 077).
    pub fn mark_account(&self, id: ClientId, account: Id) {
        if let Some(client) = self.hub().clients.iter_mut().find(|c| c.id == id) {
            client.account = Some(account);
        }
    }

    /// The end of an account's sessions: every client opened with one of its tokens is to be
    /// closed at its next turn, as at a detach (Sowel's `onSessionsRevoked`).
    pub fn close_account(&self, account: &Id) {
        for client in self
            .hub()
            .clients
            .iter_mut()
            .filter(|c| c.account.as_ref() == Some(account))
        {
            client.drop_queue_and_close(session::CLOSE_UNAUTHENTICATED);
        }
    }

    /// A detach: every client opened with Sowel's token is to be closed at its next turn, with
    /// `CLOSE_UNAUTHENTICATED`, its queue dropped (nothing more is sent to it).
    pub fn close_via_sowel(&self) {
        for client in self.hub().clients.iter_mut().filter(|c| c.via_sowel) {
            client.drop_queue_and_close(session::CLOSE_UNAUTHENTICATED);
        }
    }

    /// The close code the client must be closed with, if its queue overflowed or Sowel's token
    /// was revoked.
    pub fn close_request(&self, id: ClientId) -> Option<u16> {
        self.hub()
            .clients
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| c.close)
    }

    /// Starts a batch: the events waiting now, which `pop` gives one by one; their number.
    /// Events that arrive meanwhile wait for the next batch, and do not dedup the ones being sent.
    pub fn begin_batch(&self, id: ClientId) -> usize {
        let mut hub = self.hub();
        match hub.clients.iter_mut().find(|c| c.id == id) {
            Some(client) => {
                client.batch_left = client.queue.len();
                client.batch_left
            }
            None => 0,
        }
    }

    /// The next event of the batch begun, its JSON; `None` at the end.
    pub fn pop(&self, id: ClientId) -> Option<Arc<str>> {
        let mut hub = self.hub();
        let client = hub.clients.iter_mut().find(|c| c.id == id)?;
        if client.batch_left == 0 {
            return None;
        }
        let queued = client.queue.pop_front()?;
        client.batch_left -= 1;
        client.bytes = client.bytes.saturating_sub(queued.cost());
        Some(queued.json)
    }

    /// The whole batch as one JSON array text, `None` when no event waits. The host does not
    /// use it (it writes the events one by one); it is the batch's definition, for tests.
    pub fn take_batch(&self, id: ClientId) -> Option<String> {
        let count = self.begin_batch(id);
        if count == 0 {
            return None;
        }
        let mut text = String::from("[");
        for n in 0..count {
            let json = self.pop(id)?;
            if n > 0 {
                text.push(',');
            }
            text.push_str(&json);
        }
        text.push(']');
        Some(text)
    }

    /// Events and bytes waiting for the client (tests, the memory ceiling).
    pub fn queued(&self, id: ClientId) -> (usize, usize) {
        self.hub()
            .clients
            .iter()
            .find(|c| c.id == id)
            .map_or((0, 0), |c| (c.queue.len(), c.bytes))
    }
}

impl Hub {
    /// Adds a client, listening to `system` only, with the bound of its kind; its number.
    fn add(&mut self, via_sowel: bool) -> ClientId {
        let id = self.next_id;
        self.next_id += 1;
        self.clients.push(Client {
            id,
            topics: TopicSet::system_only(),
            queue: VecDeque::new(),
            bytes: 0,
            bound: if via_sowel {
                MAX_SOWEL_QUEUED_BYTES
            } else {
                MAX_QUEUED_BYTES
            },
            batch_left: 0,
            close: None,
            via_sowel,
            account: None,
        });
        id
    }
}

impl Client {
    /// Marks the client to be closed with this code at its next turn, its queue freed (nothing
    /// more is sent to it).
    fn drop_queue_and_close(&mut self, code: u16) {
        self.queue = VecDeque::new();
        self.bytes = 0;
        self.batch_left = 0;
        self.close = Some(code);
    }

    /// Queues an event; an event with a dedup key replaces the one with the same key that is
    /// still waiting (it moves to the last position). Past the bounds the client is marked to be
    /// closed and its queue freed.
    fn push(&mut self, key: Option<Arc<str>>, json: Arc<str>) {
        if let Some(key) = &key {
            let batch = self.batch_left;
            let same = self
                .queue
                .iter()
                .skip(batch)
                .position(|q| q.key.as_deref() == Some(&**key));
            if let Some(at) = same
                && let Some(old) = self.queue.remove(batch + at)
            {
                self.bytes = self.bytes.saturating_sub(old.cost());
            }
        }
        let queued = Queued { key, json };
        let cost = queued.cost();
        if self.queue.len() >= MAX_QUEUED_EVENTS || self.bytes + cost > self.bound {
            log::warn!("live: client {} is too slow, closing it", self.id);
            self.drop_queue_and_close(CLOSE_TRY_AGAIN_LATER);
            return;
        }
        self.bytes += cost;
        self.queue.push_back(queued);
    }
}
