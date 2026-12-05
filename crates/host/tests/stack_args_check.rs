//! `fw_check_stack_args` of `scripts/lib/firmware.sh` (D130): a function that realigns its stack
//! and reads an argument passed on the stack fails the check, in each form the compiler reads
//! one; a realignment in a form the check does not follow fails too; an image it cannot read
//! fails. Run on crafted disassemblies through a stand-in `objdump` that prints them.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const FIRMWARE_LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/lib/firmware.sh");
static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        let dir = std::env::temp_dir().join(format!(
            "solite-stack-args-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A toolchain folder whose `objdump` prints the file it is given (or fails, `broken`).
fn toolchain(dir: &Path, broken: bool) -> PathBuf {
    let bin = dir.join("esp/tools/xtensa-esp-elf/x/xtensa-esp-elf/bin");
    fs::create_dir_all(&bin).unwrap();
    let tool = bin.join("xtensa-esp32-elf-objdump");
    let body = if broken {
        "#!/bin/sh\necho 'not an ELF' >&2\nexit 1\n".to_string()
    } else {
        "#!/bin/sh\nfor a; do last=$a; done\ncat \"$last\"\n".to_string()
    };
    fs::write(&tool, body).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    dir.join("esp")
}

/// A function that realigns its stack the way the compiler does, then `tail`.
fn realigning(name: &str, frame: &str, tail: &[&str]) -> String {
    let mut text = format!(
        "40000100 <{name}>:\n40000100:\tentry\ta1, {frame}\n40000103:\tmovi.n\ta8, 63\n\
         40000105:\tmovi.n\ta9, 64\n40000107:\tand\ta8, a1, a8\n4000010a:\tsub\ta8, a9, a8\n\
         4000010d:\tadd.n\ta1, a1, a8\n"
    );
    for (i, line) in tail.iter().enumerate() {
        text.push_str(&format!("{:08x}:\t{line}\n", 0x40000110 + 3 * i));
    }
    text.push('\n');
    text
}

/// A plain function: no realignment, a load past its frame (its own caller's slot is fine).
fn plain() -> String {
    "40000000 <plain>:\n40000000:\tentry\ta1, 32\n40000003:\tl32i\ta3, a1, 32\n40000006:\tretw.n\n\n"
        .to_string()
}

/// Runs the check on `asm` (a file holding it, or `None` for a missing file). Returns its exit
/// code and what it printed.
fn check(asm: Option<&str>, broken: bool) -> (i32, String) {
    let dir = TempDir::new();
    let esp = toolchain(&dir.0, broken);
    let file = dir.0.join("image.s");
    if let Some(text) = asm {
        fs::write(&file, text).unwrap();
    }
    let out = Command::new("sh")
        .arg("-c")
        .arg(r#". "$1"; fw_check_stack_args "$2""#)
        .arg("sh")
        .arg(FIRMWARE_LIB)
        .arg(&file)
        .env("ESPRESSIF", &esp)
        .env("ROOT", &dir.0)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn a_stack_argument_read_after_a_realignment_fails_in_each_form() {
    for (form, tail) in [
        ("direct", vec!["l32i\ta3, a1, 0x260"]),
        ("narrow", vec!["l32i.n\ta3, a1, 0x264"]),
        (
            "movi then add",
            vec!["movi\ta8, 0x660", "add.n\ta8, a1, a8", "l32i.n\ta3, a8, 0"],
        ),
        ("addi", vec!["addi\ta8, a1, 0x264", "l32i.n\ta3, a8, 0"]),
    ] {
        let frame = if form == "movi then add" {
            "0x660"
        } else {
            "0x260"
        };
        let asm = plain() + &realigning("victim", frame, &tail);
        let (code, text) = check(Some(&asm), false);
        assert_eq!(code, 1, "{form}: {text}");
        assert!(text.contains("victim"), "{form}: {text}");
    }
}

#[test]
fn a_realignment_with_only_its_own_locals_passes() {
    let asm = plain()
        + &realigning(
            "fine",
            "0x660",
            &[
                "l32i\ta3, a1, 0x20",
                "movi\ta8, 0x400",
                "add.n\ta8, a1, a8",
                "l32i.n\ta3, a8, 0",
            ],
        );
    let (code, text) = check(Some(&asm), false);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn an_image_with_no_realignment_passes() {
    let (code, text) = check(Some(&plain()), false);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_realignment_in_another_form_fails() {
    let base = realigning("odd", "0x260", &["retw.n"]);
    for (form, asm) in [
        ("movsp", base.replace("add.n\ta1, a1, a8", "movsp\ta1, a8")),
        ("sub", base.replace("add.n\ta1, a1, a8", "sub\ta1, a1, a8")),
        ("no move", base.replace("add.n\ta1, a1, a8", "nop.n")),
    ] {
        let (code, text) = check(Some(&(plain() + &asm)), false);
        assert_eq!(code, 1, "{form}: {text}");
        assert!(
            text.contains("odd") && text.contains("form"),
            "{form}: {text}"
        );
    }
}

#[test]
fn an_image_the_check_cannot_read_fails() {
    let (code, text) = check(None, false);
    assert_eq!(code, 1, "missing: {text}");
    let (code, text) = check(Some(&plain()), true);
    assert_eq!(code, 1, "objdump fails: {text}");
    let (code, text) = check(Some("not a disassembly\n"), false);
    assert_eq!(code, 1, "no function: {text}");
}
