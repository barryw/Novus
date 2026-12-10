//! opencount FILE: the open count of every library and device in exec's
//! lists, the accessors of every font in memory, and the names of public
//! ports, semaphores and tasks. Writes them to FILE when it does not exist;
//! otherwise compares with FILE, prints each line that changed and returns
//! 5 if any did.
//!
//! A program that never closes a library, device or font loses memory only
//! the first time: later runs find it still loaded, so free memory measured
//! run after run cannot see the leak. Its open count can. Keep FILE on a
//! volume already in use: the first write to an unused one starts its
//! handler, which opens libraries of its own.

use amiga_sys::types as t;
use amiga_sys::{Exec, Graphics};
use std::ffi::CStr;

const NAME: usize = 40;

/// One entry, copied under Forbid without allocating.
#[derive(Clone, Copy)]
struct Entry {
    kind: &'static str,
    name: [u8; NAME],
    a: u32,
    b: u32,
}

/// Copies every node of `list` into `out`, up to its capacity. Nothing
/// here allocates or waits.
///
/// # Safety
/// `list` is an exec list that does not change meanwhile: task switching
/// is forbidden.
unsafe fn walk(list: *const t::List, kind: &'static str, out: &mut Vec<Entry>, count: impl Fn(*const t::Node) -> (u32, u32)) {
    unsafe {
        let mut node = (*list).lh_Head as *const t::Node;
        while !(*node).ln_Succ.is_null() && out.len() < out.capacity() {
            let mut name = [0u8; NAME];
            if !(*node).ln_Name.is_null() {
                let bytes = CStr::from_ptr((*node).ln_Name).to_bytes();
                let n = bytes.len().min(NAME - 1);
                name[..n].copy_from_slice(&bytes[..n]);
            }
            let (a, b) = count(node);
            out.push(Entry { kind, name, a, b });
            node = (*node).ln_Succ;
        }
    }
}

fn snapshot() -> Vec<String> {
    let exec = Exec::open(37).expect("exec");
    let graphics = Graphics::open(37).expect("graphics");
    let mut entries: Vec<Entry> = Vec::with_capacity(1024);
    let base = exec.as_raw() as *const t::ExecBase;
    let gfx = graphics.as_raw() as *const t::GfxBase;
    let forbidden = exec.Forbid();
    // SAFETY: task switching is forbidden, so exec's and graphics' lists do
    // not change while they are walked; only reads are made, into room
    // reserved before.
    unsafe {
        let opens = |node: *const t::Node| ((*(node as *const t::Library)).lib_OpenCnt as u32, 0);
        let none = |_: *const t::Node| (0u32, 0u32);
        walk(&raw const (*base).LibList, "library", &mut entries, opens);
        walk(&raw const (*base).DeviceList, "device", &mut entries, opens);
        walk(&raw const (*base).PortList, "port", &mut entries, none);
        walk(&raw const (*base).SemaphoreList, "semaphore", &mut entries, none);
        walk(&raw const (*base).TaskReady, "task", &mut entries, none);
        walk(&raw const (*base).TaskWait, "task", &mut entries, none);
        walk(&raw const (*gfx).TextFonts, "font", &mut entries, |node| {
            let font = node as *const t::TextFont;
            ((*font).tf_YSize as u32, (*font).tf_Accessors as u32)
        });
    }
    exec.Permit(forbidden);
    if entries.len() == entries.capacity() {
        eprintln!("opencount: more than {} entries", entries.capacity());
        std::process::exit(20);
    }
    let mut lines: Vec<String> = entries
        .iter()
        .map(|entry| {
            let end = entry.name.iter().position(|&b| b == 0).unwrap_or(NAME);
            let name = String::from_utf8_lossy(&entry.name[..end]);
            match entry.kind {
                "library" | "device" => format!("{} {} opens {}", entry.kind, name, entry.a),
                "font" => format!("font {} {} accessors {}", name, entry.a, entry.b),
                kind => format!("{kind} {name}"),
            }
        })
        .collect();
    lines.sort();
    lines
}

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: opencount FILE");
        std::process::exit(20);
    };
    let now = snapshot();
    match std::fs::read_to_string(&path) {
        Err(_) => {
            std::fs::write(&path, now.join("\n") + "\n").expect("write");
            println!("opencount: {} entries written", now.len());
        }
        Ok(before) => {
            // Names repeat, so lines are counted, not just looked for.
            let mut counts = std::collections::BTreeMap::<String, i32>::new();
            for line in before.lines() {
                *counts.entry(line.to_string()).or_default() -= 1;
            }
            for line in &now {
                *counts.entry(line.clone()).or_default() += 1;
            }
            let mut changes = 0;
            for (line, count) in counts.iter().filter(|(_, count)| **count != 0) {
                println!("{} {line} ({count:+})", if *count > 0 { "+" } else { "-" });
                changes += 1;
            }
            if changes == 0 {
                println!("opencount: same, {} entries", now.len());
            } else {
                println!("opencount: {changes} changed");
                std::process::exit(5);
            }
        }
    }
}
