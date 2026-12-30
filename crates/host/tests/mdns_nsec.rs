//! The NSEC record of the vendored mDNS component (spec 125, `vendor/mdns/SOLITE.md`): a box with
//! no IPv6 address says so, so that a Mac does not wait 5 s for one before opening
//! `solite.local`. The component's `mdns.c` is compiled here, on the Mac and the CI's Linux, with
//! stubs for ESP-IDF (`mdns_nsec/`), and its packets are decoded.

#![cfg(unix)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const BOX: &str = "solite-abc123";
const ALIAS: &str = "solite";

const A: u16 = 1;
const PTR: u16 = 12;
const TXT: u16 = 16;
const AAAA: u16 = 28;
const SRV: u16 = 33;
const NSEC: u16 = 47;
const ANY: u16 = 255;

const MDNS_PORT: u16 = 5353;
const ONE_SHOT_PORT: u16 = 50_000;

/// Every ESP-IDF header `mdns.c` includes: each one is `stubs.h`.
const HEADERS: &[&str] = &[
    "esp_check.h",
    "esp_eth.h",
    "esp_event.h",
    "esp_log.h",
    "esp_netif.h",
    "esp_random.h",
    "esp_system.h",
    "esp_task.h",
    "esp_timer.h",
    "esp_wifi.h",
    "freertos/FreeRTOS.h",
    "freertos/queue.h",
    "freertos/semphr.h",
    "freertos/task.h",
];

/// Runs a command that cannot hang the suite; its output goes to two files.
fn run(mut command: Command, log: &Path, limit: Duration) -> (ExitStatus, String, String) {
    let (out, err) = (log.with_extension("out"), log.with_extension("err"));
    let mut child = command
        .stdout(File::create(&out).unwrap())
        .stderr(File::create(&err).unwrap())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {command:?}: {e}"));
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{command:?} still runs after {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    (
        status,
        fs::read_to_string(out).unwrap_or_default(),
        fs::read_to_string(err).unwrap_or_default(),
    )
}

fn compile(variant: &str, defines: &[&str]) -> PathBuf {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mdns_nsec");
    let component = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/mdns");
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mdns_nsec-{variant}"));
    let include = work.join("include");
    fs::create_dir_all(include.join("freertos")).unwrap();
    for header in HEADERS {
        fs::write(include.join(header), "#include \"stubs.h\"\n").unwrap();
    }
    let harness = work.join("harness");
    let mut cc = Command::new("cc");
    cc.args(["-std=gnu11", "-D_GNU_SOURCE", "-g", "-w"])
        .arg("-Werror=implicit-function-declaration")
        .args(["-fsanitize=address,undefined", "-fno-sanitize-recover=all"])
        // Drops what the driven paths never call, so that the stubs stay few.
        .arg("-ffunction-sections")
        .arg(if cfg!(target_os = "macos") {
            "-Wl,-dead_strip"
        } else {
            "-Wl,--gc-sections"
        })
        .args(defines)
        .arg("-I")
        .arg(&include)
        .arg("-I")
        .arg(&tests)
        .arg("-I")
        .arg(&component)
        .arg("-I")
        .arg(component.join("include"))
        .arg("-I")
        .arg(component.join("private_include"))
        .arg(tests.join("harness.c"))
        .arg("-o")
        .arg(&harness);
    let (status, _, errors) = run(cc, &work.join("cc"), Duration::from_secs(120));
    assert!(status.success(), "cc failed:\n{errors}");
    harness
}

/// The harness of the box's image, and the one of an image with IPv6 compiled out.
fn harness(ipv6_compiled: bool) -> &'static Path {
    static WITH: OnceLock<PathBuf> = OnceLock::new();
    static WITHOUT: OnceLock<PathBuf> = OnceLock::new();
    if ipv6_compiled {
        WITH.get_or_init(|| compile("ipv6", &[]))
    } else {
        WITHOUT.get_or_init(|| compile("no-ipv6", &["-DNO_IPV6"]))
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Record {
    name: String,
    kind: u16,
    class: u16,
    ttl: u32,
    data: Vec<u8>,
    /// For an NSEC: the next name, then the bitmap's bytes.
    nsec: Option<(String, Vec<u8>)>,
}

#[derive(Debug)]
struct Packet {
    answers: Vec<Record>,
    authority: Vec<Record>,
    additional: Vec<Record>,
    length: usize,
    /// Where the last counted record ends.
    read: usize,
}

impl Packet {
    fn records(&self) -> impl Iterator<Item = &Record> {
        self.answers
            .iter()
            .chain(&self.authority)
            .chain(&self.additional)
    }

    fn of_kind(&self, kind: u16) -> Vec<&Record> {
        self.records().filter(|r| r.kind == kind).collect()
    }
}

fn number(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// A name at `at`, compression pointers followed: the name and where it ends in place.
fn name(bytes: &[u8], mut at: usize) -> (String, usize) {
    let mut labels = Vec::new();
    let mut end = None;
    for _ in 0..32 {
        let length = bytes[at] as usize;
        if length == 0 {
            return (labels.join("."), end.unwrap_or(at + 1));
        }
        if length & 0xc0 == 0xc0 {
            let to = (number(bytes, at) & 0x3fff) as usize;
            assert!(to < at, "a pointer goes back");
            end.get_or_insert(at + 2);
            at = to;
        } else {
            assert!(length < 64, "a label of {length} bytes");
            labels.push(String::from_utf8(bytes[at + 1..at + 1 + length].to_vec()).unwrap());
            at += 1 + length;
        }
    }
    panic!("a name that never ends");
}

fn decode(bytes: &[u8]) -> Packet {
    let mut at = 12;
    for _ in 0..number(bytes, 4) {
        at = name(bytes, at).1 + 4;
    }
    let mut section = |count: u16| {
        (0..count)
            .map(|_| {
                let (owner, fixed) = name(bytes, at);
                let kind = number(bytes, fixed);
                let length = number(bytes, fixed + 8) as usize;
                let start = fixed + 10;
                let data = bytes[start..start + length].to_vec();
                let nsec = (kind == NSEC).then(|| {
                    let (next, bitmap) = name(bytes, start);
                    (next, bytes[bitmap..start + length].to_vec())
                });
                at = start + length;
                Record {
                    name: owner,
                    kind,
                    class: number(bytes, fixed + 2),
                    ttl: u32::from(number(bytes, fixed + 4)) << 16
                        | u32::from(number(bytes, fixed + 6)),
                    data,
                    nsec,
                }
            })
            .collect::<Vec<_>>()
    };
    let answers = section(number(bytes, 6));
    let authority = section(number(bytes, 8));
    let additional = section(number(bytes, 10));
    Packet {
        answers,
        authority,
        additional,
        length: bytes.len(),
        read: at,
    }
}

/// Every packet the component sends for `args`.
fn packets_sent_by(ipv6_compiled: bool, args: &[&str]) -> Vec<Packet> {
    let harness = harness(ipv6_compiled);
    let mut command = Command::new(harness);
    command
        .args(args)
        .env("ASAN_OPTIONS", "detect_leaks=0:abort_on_error=0");
    let log = harness.with_file_name(format!("run-{}", args.join("-")));
    let (status, output, errors) = run(command, &log, Duration::from_secs(30));
    assert!(status.success(), "{args:?}: {status}\n{errors}");
    output
        .lines()
        .filter_map(|line| line.strip_prefix("PKT "))
        .map(|hex| {
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            decode(&bytes)
        })
        .collect()
}

/// The one packet the component sends for `args`.
fn sent_by(ipv6_compiled: bool, args: &[&str]) -> Packet {
    let mut packets = packets_sent_by(ipv6_compiled, args);
    assert_eq!(packets.len(), 1, "{args:?} sends one packet: {packets:?}");
    packets.remove(0)
}

fn query(state: &str, name: &str, kind: u16, port: u16) -> Packet {
    sent_by(
        true,
        &[state, "query", name, &kind.to_string(), &port.to_string()],
    )
}

/// An NSEC a reader decodes: the name has an A record and no other.
fn assert_says_ipv4_only(record: &Record, name: &str) {
    assert_eq!(record.name, format!("{name}.local"));
    assert_eq!(record.ttl, 120, "the A record's TTL");
    let (next, bitmap) = record.nsec.clone().unwrap();
    assert_eq!(next, record.name, "the next name is the owner");
    assert_eq!(bitmap, [0, 1, 0x40], "window 0, one byte, type A (1) alone");
}

/// The answer to an address question: the A record and the NSEC, nothing else.
fn assert_address_and_nsec(packet: &Packet, name: &str, class: u16) {
    assert_eq!(packet.read, packet.length, "nothing after the last record");
    let kinds: Vec<u16> = packet.records().map(|r| r.kind).collect();
    assert_eq!(kinds, [A, NSEC], "{packet:?}");
    let address = packet.of_kind(A)[0];
    assert_eq!(address.name, format!("{name}.local"));
    assert_eq!(address.data, [192, 0, 2, 10]);
    let nsec = packet.of_kind(NSEC)[0];
    assert_eq!((address.class, nsec.class), (class, class));
    assert_says_ipv4_only(nsec, name);
}

#[test]
fn an_address_question_on_either_name_is_told_there_is_no_ipv6() {
    for ipv6_compiled in [true, false] {
        for name in [BOX, ALIAS] {
            for kind in [A, AAAA] {
                // A one-shot question (another port) is answered without the cache-flush bit.
                for (port, class) in [(MDNS_PORT, 0x8001), (ONE_SHOT_PORT, 0x0001)] {
                    let packet = sent_by(
                        ipv6_compiled,
                        &["no6", "query", name, &kind.to_string(), &port.to_string()],
                    );
                    assert_address_and_nsec(&packet, name, class);
                }
            }
        }
    }
}

/// The component answers an ANY question with the box's own addresses, whichever of its names is
/// asked (its host list, unchanged here): the NSEC follows the address it gives.
#[test]
fn an_any_question_gets_one_nsec_with_the_address() {
    for name in [BOX, ALIAS] {
        assert_address_and_nsec(&query("no6", name, ANY, MDNS_PORT), BOX, 0x8001);
    }
}

#[test]
fn browsing_the_service_gets_the_same_records_and_the_nsec_beside_the_address() {
    let packet = sent_by(true, &["no6", "browse"]);
    assert_eq!(packet.read, packet.length);
    let kinds = |records: &[Record]| records.iter().map(|r| r.kind).collect::<Vec<_>>();
    assert_eq!(kinds(&packet.answers), [PTR, SRV, TXT]);
    assert_eq!(kinds(&packet.additional), [A, NSEC]);
    assert_says_ipv4_only(&packet.additional[1], BOX);
}

#[test]
fn an_announce_carries_the_nsec_once() {
    let packet = sent_by(true, &["no6", "announce"]);
    assert_eq!(packet.read, packet.length);
    let nsec = packet.of_kind(NSEC);
    assert_eq!(nsec.len(), 1, "{packet:?}");
    assert_says_ipv4_only(nsec[0], BOX);
}

#[test]
fn a_box_with_an_ipv6_address_answers_it_without_nsec() {
    for name in [BOX, ALIAS] {
        for kind in [A, AAAA, ANY] {
            let packet = query("ip6", name, kind, MDNS_PORT);
            assert_eq!(packet.of_kind(AAAA).len(), 1, "{packet:?}");
            assert_eq!(packet.of_kind(NSEC).len(), 0, "{packet:?}");
        }
    }
    // An address the component does not serve, or one on the other interface of the same subnet,
    // is still an address: no record says there is none.
    for state in ["ip6-quiet", "dup-ip6", "dup4-ip6"] {
        let packet = query(state, BOX, AAAA, MDNS_PORT);
        assert_eq!(packet.of_kind(NSEC).len(), 0, "{state}: {packet:?}");
    }
}

/// Wi-Fi and Ethernet up together on one subnet: the component gives the address of each link.
#[test]
fn a_box_on_two_links_gives_both_addresses_and_one_nsec() {
    let packet = query("dup4", BOX, AAAA, MDNS_PORT);
    assert_eq!(packet.read, packet.length);
    assert_eq!(packet.of_kind(A).len(), 2, "{packet:?}");
    let nsec = packet.of_kind(NSEC);
    assert_eq!(nsec.len(), 1, "{packet:?}");
    assert_says_ipv4_only(nsec[0], BOX);
}

#[test]
fn a_name_with_no_ipv4_address_is_not_said_to_have_one() {
    for name in [BOX, ALIAS] {
        for packet in packets_sent_by(true, &["no4", "query", name, "28", "5353"]) {
            assert_eq!(packet.of_kind(NSEC).len(), 0, "{packet:?}");
        }
    }
}

#[test]
fn a_host_asked_for_twice_in_a_packet_gets_one_nsec() {
    let packet = sent_by(true, &["no6", "twice"]);
    assert_eq!(packet.read, packet.length);
    assert_eq!(packet.of_kind(NSEC).len(), 1, "{packet:?}");
}

#[test]
fn a_probe_and_a_goodbye_carry_no_nsec() {
    let probe = sent_by(true, &["no6", "probe"]);
    assert!(!probe.authority.is_empty(), "the proposed records");
    assert_eq!(probe.of_kind(A).len(), 1);
    assert_eq!(probe.of_kind(NSEC).len(), 0, "{probe:?}");

    let goodbye = sent_by(true, &["no6", "bye"]);
    assert_eq!(goodbye.of_kind(A).len(), 1);
    assert!(goodbye.records().all(|r| r.ttl == 0));
    assert_eq!(goodbye.of_kind(NSEC).len(), 0, "{goodbye:?}");
}

#[test]
fn a_full_packet_holds_whole_nsec_records_only() {
    let packet = sent_by(true, &["no6", "full"]);
    assert!(packet.length <= 1460, "{}", packet.length);
    let nsec = packet.of_kind(NSEC);
    assert!(!nsec.is_empty() && nsec.len() < 30, "{}", nsec.len());
    for record in nsec {
        assert_says_ipv4_only(record, record.name.trim_end_matches(".local"));
    }
}
