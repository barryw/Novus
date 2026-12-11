//! amigaguide.library: the reviewed methods of `amiga_sys::Amigaguide`.

use amiga_sys::amigaguide::{AmigaGuide, NewAmigaGuide};
use amiga_sys::types as t;
use amiga_sys::Amigaguide;

const FILE: &str = "RAM:novus-ndk-check.guide";
const NAME: &std::ffi::CStr = c"RAM:novus-ndk-check.guide";
const GUIDE: &str = "@database novus-ndk-check.guide\n@node MAIN \"Main\"\nThe first node.\n@endnode\n@node SECOND \"Second\"\nThe second node.\n@endnode\n";

pub fn check() -> crate::Check {
    let Ok(amigaguide) = Amigaguide::open(40) else {
        println!("skipped");
        return Ok(());
    };
    // Strings. Only documented numbers are asked for: the Autodoc promises
    // NULL for others, but version 47 does not return for number 30.
    for id in [t::HTERR_NOT_ENOUGH_MEMORY, t::HTERR_CANT_OPEN_DATABASE, t::HTERR_KEYWORD_NOT_FOUND] {
        // SAFETY: the number is one of the library's error codes.
        let text = unsafe { amigaguide.GetAmigaGuideString(id as i32) }.ok_or("no string for an HTERR_ code")?;
        // SAFETY: the library returned a NUL-terminated string it owns.
        let text = unsafe { std::ffi::CStr::from_ptr(text.as_ptr().cast()) };
        println!("ndk: amigaguide: string {id} is {text:?}");
        ensure!(!text.is_empty());
    }

    std::fs::write(FILE, GUIDE).map_err(|error| error.to_string())?;
    let result = client(&amigaguide).and_then(|()| forgotten(&amigaguide));
    let _ = std::fs::remove_file(FILE);
    result
}

/// A client that is forgotten is closed when the handle it was opened with
/// is dropped: amigaguide.library is opened no more than before.
fn forgotten(amigaguide: &Amigaguide) -> crate::Check {
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let opens = || unsafe { (*amigaguide.as_raw()).lib_OpenCnt };
    let baseline = opens();
    let other = Amigaguide::open(40).map_err(|error| error.to_string())?;
    let nag = NewAmigaGuide { name: NAME, pub_screen: None, context: &[c"MAIN"] };
    std::mem::forget(other.OpenAmigaGuideAsyncA(&nag).ok_or("OpenAmigaGuideAsyncA failed")?);
    let held = opens();
    drop(other);
    // The client's process may hold an open of its own until it has ended.
    for _ in 0..50 {
        if opens() == baseline {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!("line {}: amigaguide.library opened {} times after the handle went, {held} held, {baseline} before", line!(), opens()))
}

/// Waits up to twenty seconds for a message of one of `kinds` and returns its
/// type and results, replying to every message on the way.
fn wait(amigaguide: &Amigaguide, guide: &AmigaGuide<'_>, kinds: &[u32]) -> Option<(u32, u32, u32)> {
    for _ in 0..200 {
        while let Some(message) = amigaguide.GetAmigaGuideMsg(guide) {
            println!("ndk: amigaguide: message {} results {} {}", message.kind(), message.primary(), message.secondary());
            if kinds.contains(&message.kind()) {
                return Some((message.kind(), message.primary(), message.secondary()));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    None
}

fn client(amigaguide: &Amigaguide) -> crate::Check {
    let started = [t::ActiveToolID, t::ToolStatusID];
    let nag = NewAmigaGuide { name: NAME, pub_screen: None, context: &[c"MAIN", c"SECOND"] };
    let guide = amigaguide.OpenAmigaGuideAsyncA(&nag).ok_or("OpenAmigaGuideAsyncA failed")?;
    ensure!(amigaguide.AmigaGuideSignal(&guide) != 0);
    // Nothing is sent to a client that has not reported that it runs.
    ensure!(!amigaguide.SetAmigaGuideContextA(&guide, 1) && !amigaguide.SendAmigaGuideContextA(&guide) && !amigaguide.SendAmigaGuideCmdA(&guide, c"LINK MAIN"));
    let (kind, primary, secondary) = wait(amigaguide, &guide, &started).ok_or("the client never reported")?;
    ensure!(kind == t::ActiveToolID && primary == 0 && secondary == 0);

    // Contexts are chosen by index into the two names given.
    ensure!(amigaguide.SetAmigaGuideContextA(&guide, 1));
    ensure!(!amigaguide.SetAmigaGuideContextA(&guide, 2) && !amigaguide.SetAmigaGuideContextA(&guide, u32::MAX));
    ensure!(amigaguide.SendAmigaGuideContextA(&guide));
    let reply = wait(amigaguide, &guide, &[t::ToolCmdReplyID]).ok_or("no reply to the context command")?;
    ensure!(reply.1 == 0);
    ensure!(amigaguide.SendAmigaGuideCmdA(&guide, c"LINK MAIN"));
    let reply = wait(amigaguide, &guide, &[t::ToolCmdReplyID]).ok_or("no reply to LINK MAIN")?;
    ensure!(reply.1 == 0);
    ensure!(amigaguide.SendAmigaGuideCmdA(&guide, c"LINK NOSUCHNODE"));
    let reply = wait(amigaguide, &guide, &[t::ToolCmdReplyID]).ok_or("no reply to a bad LINK")?;
    println!("ndk: amigaguide: bad LINK results {} {}", reply.1, reply.2);
    // SAFETY: the client is open, and unlocked at once with the key it gave.
    unsafe { amigaguide.UnlockAmigaGuideBase(amigaguide.LockAmigaGuideBase(guide.as_raw().as_ptr())) };
    // A forgotten message is replied to when the client is closed; until then no other is given out.
    ensure!(amigaguide.SendAmigaGuideCmdA(&guide, c"LINK MAIN"));
    for _ in 0..200 {
        if let Some(message) = amigaguide.GetAmigaGuideMsg(&guide) {
            std::mem::forget(message);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    ensure!(amigaguide.SendAmigaGuideCmdA(&guide, c"LINK SECOND"));
    std::thread::sleep(std::time::Duration::from_millis(500));
    ensure!(amigaguide.GetAmigaGuideMsg(&guide).is_none());
    amigaguide.CloseAmigaGuide(guide);

    // Closed at once: dropping waits for the client to start, then closes it.
    let nag = NewAmigaGuide { name: NAME, pub_screen: None, context: &[] };
    for _ in 0..3 {
        let guide = amigaguide.OpenAmigaGuideAsyncA(&nag).ok_or("OpenAmigaGuideAsyncA failed")?;
        ensure!(!amigaguide.SendAmigaGuideContextA(&guide) && !amigaguide.SetAmigaGuideContextA(&guide, 0));
    }

    // A database that does not exist fails at once or reports its failure.
    let nag = NewAmigaGuide { name: c"RAM:novus-no-such.guide", pub_screen: None, context: &[] };
    match amigaguide.OpenAmigaGuideAsyncA(&nag) {
        None => println!("ndk: amigaguide: missing database refused"),
        Some(guide) => {
            let (kind, primary, secondary) = wait(amigaguide, &guide, &started).ok_or("the failing client never reported")?;
            println!("ndk: amigaguide: missing database reported {kind} {primary} {secondary}");
            ensure!(kind == t::ToolStatusID && primary != 0);
            // Nothing is sent to a client that reported a failure.
            ensure!(!amigaguide.SendAmigaGuideCmdA(&guide, c"LINK MAIN"));
        }
    }
    // A public screen that does not exist.
    let nag = NewAmigaGuide { name: NAME, pub_screen: Some(c"novus-no-such-screen"), context: &[] };
    if let Some(guide) = amigaguide.OpenAmigaGuideAsyncA(&nag) {
        let report = wait(amigaguide, &guide, &started).ok_or("the screenless client never reported")?;
        println!("ndk: amigaguide: missing screen reported {report:?}");
    }

    // Failed clients, each closed as soon as its failure is replied to. The
    // client's process deletes its port once that reply comes, and only
    // then clears the client's pointer to the port: CloseAmigaGuide in
    // between sends its shutdown into the freed port and waits for ever for
    // a reply. A race, which `memdiff munge` catches now and then as a
    // message sent to a freed port.
    for round in 0..24 {
        let nag = if round % 2 == 0 {
            NewAmigaGuide { name: c"RAM:novus-no-such.guide", pub_screen: None, context: &[] }
        } else {
            NewAmigaGuide { name: NAME, pub_screen: Some(c"novus-no-such-screen"), context: &[] }
        };
        if let Some(guide) = amigaguide.OpenAmigaGuideAsyncA(&nag) {
            wait_quietly(amigaguide, &guide, &started).ok_or("a failing client never reported")?;
        }
    }
    Ok(())
}

/// [`wait`] without printing what arrives.
fn wait_quietly(amigaguide: &Amigaguide, guide: &AmigaGuide<'_>, kinds: &[u32]) -> Option<u32> {
    for _ in 0..200 {
        while let Some(message) = amigaguide.GetAmigaGuideMsg(guide) {
            if kinds.contains(&message.kind()) {
                return Some(message.kind());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    None
}
