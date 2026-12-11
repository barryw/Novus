//! `rexxsyslib.library`: the reviewed methods of `amiga_sys::Rexxsyslib`.

use crate::Check;
use amiga_sys::rexxsyslib::{Arrived, Command, Port, PortError, RexxMsg};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Rexxsyslib};

pub fn check() -> Check {
    let Ok(rexx) = amiga_sys::Rexxsyslib::open(37) else {
        println!("skipped");
        return Ok(());
    };

    // Argument strings keep their length and any NUL bytes.
    let command = rexx.CreateArgstring(b"say 'hello'").ok_or("CreateArgstring failed")?;
    ensure!(rexx.LengthArgstring(&command) == 11 && command.as_bytes() == b"say 'hello'");
    let binary = rexx.CreateArgstring(&[1, 0, 2, 0]).ok_or("CreateArgstring failed")?;
    ensure!(rexx.LengthArgstring(&binary) == 4 && binary.as_bytes() == [1, 0, 2, 0]);
    ensure!(binary.as_raw() != command.as_raw());
    rexx.DeleteArgstring(binary);
    let empty = rexx.CreateArgstring(b"").ok_or("CreateArgstring failed for no bytes")?;
    ensure!(rexx.LengthArgstring(&empty) == 0 && empty.as_bytes().is_empty());
    drop(empty);

    // The longest an argstring holds, and one byte more.
    let most: Vec<u8> = (0..65535u32).map(|index| index as u8).collect();
    let longest = rexx.CreateArgstring(&most).ok_or("CreateArgstring failed for 65535 bytes")?;
    ensure!(rexx.LengthArgstring(&longest) == 65535 && longest.as_bytes() == most);
    drop(longest);
    ensure!(rexx.CreateArgstring(&vec![b'x'; 65536]).is_none());
    ensure!(command.as_bytes() == b"say 'hello'");

    // Taken out of its guard, a string is released by the raw vector.
    // SAFETY: from_raw below takes the string back.
    let kept = unsafe { rexx.CreateArgstring(b"kept").ok_or("CreateArgstring failed")?.into_raw() };
    // SAFETY: into_raw gave the string up; it is wrapped again and released once.
    let kept = unsafe { amiga_sys::rexxsyslib::Argstring::from_raw(&rexx, kept) }.ok_or("no memory to take the string back")?;
    ensure!(kept.as_bytes() == b"kept");
    drop(kept);

    // Dropping releases: making many strings does not use memory up.
    // SAFETY: AvailMem only reads the free lists.
    let free = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) };
    let before = free();
    for _ in 0..2000 {
        ensure!(rexx.CreateArgstring(&most[..256]).is_some());
    }
    ensure!(free() + 16 * 1024 > before);

    // The base lock is released when dropped: it can be taken again.
    // SAFETY: not held already, held for no call at all, released here.
    let lock = unsafe { rexx.LockRexxBase() }.ok_or("no memory for the base lock")?;
    rexx.UnlockRexxBase(lock);
    // SAFETY: as above.
    drop(unsafe { rexx.LockRexxBase() });
    ensure!(rexx.CreateArgstring(b"after the lock").is_some());
    rexx.DeleteArgstring(command);

    let exec = Exec::open(37).map_err(crate::text)?;
    let dos = Dos::open(37).map_err(crate::text)?;
    round(&rexx, &exec)?;
    let before = free();
    for _ in 0..20 {
        round(&rexx, &exec)?;
    }
    let after = free();
    println!("ndk: rexxsyslib: version {}, free memory {before} before twenty rounds, {after} after", rexx.version());
    ensure!(after + 4096 > before);
    forgotten(&rexx, &exec)?;
    interpreter(&rexx, &exec, &dos)
}

/// What is forgotten is given back: a command is replied before its port
/// goes, and strings, messages and the base lock go with the handle they
/// came from.
fn forgotten(rexx: &Rexxsyslib, exec: &Exec) -> Check {
    const NAME: &core::ffi::CStr = c"STDCHECK.3";
    let host = port(rexx, exec, Some(NAME))?;
    let client = port(rexx, exec, None)?;
    let mut message = rexx.CreateRexxMsg(&client, None, None).ok_or("CreateRexxMsg failed")?;
    message.set_action(t::RXCOMM);
    ensure!(message.set_arg(0, rexx.CreateArgstring(b"forgotten")));
    ensure!(client.PutMsg(NAME, message).is_ok());
    std::mem::forget(command(&host)?);
    drop(host);
    let message = reply(&client)?;
    if (message.result1(), message.result2()) != (t::RC_FATAL as i32, 0) {
        return Err(format!("line {}: the forgotten command was replied with {} and {}", line!(), message.result1(), message.result2()));
    }
    drop(message);
    drop(client);

    let free = || exec.AvailMem(t::MEMF_ANY);
    let other = Rexxsyslib::open(37).map_err(crate::text)?;
    let before = free();
    let replies = port(&other, exec, None)?;
    for _ in 0..32 {
        std::mem::forget(other.CreateArgstring(&[b'f'; 256]).ok_or("CreateArgstring failed")?);
        let mut message = other.CreateRexxMsg(&replies, None, None).ok_or("CreateRexxMsg failed")?;
        ensure!(message.set_arg(0, other.CreateArgstring(&[b'm'; 256])));
        std::mem::forget(message);
    }
    drop(replies);
    // SAFETY: not held already, and held for no call: the handle's drop releases it.
    std::mem::forget(unsafe { other.LockRexxBase() }.ok_or("no memory for the base lock")?);
    let held = free();
    drop(other);
    let after = free();
    // 64 strings of 256 bytes and 32 messages; about 40 bytes a listing.
    if held + 16_384 > before || after + 2048 < before {
        return Err(format!("line {}: free {before} before, {held} held, {after} after the handle went", line!()));
    }
    // The base lock was released: another task takes it at once.
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok(rexx) = Rexxsyslib::open(37) else { return };
        // SAFETY: this thread does not hold it, and holds it for no call.
        drop(unsafe { rexx.LockRexxBase() });
        let _ = done.send(());
    });
    ensure!(finished.recv_timeout(std::time::Duration::from_secs(5)).is_ok());
    Ok(())
}

fn port<'a>(rexx: &'a Rexxsyslib, exec: &'a Exec, name: Option<&core::ffi::CStr>) -> Result<Port<'a>, String> {
    Port::new(rexx, exec.CreateMsgPort().ok_or("no message port")?, name).map_err(crate::text)
}

/// The command waiting at a port.
fn command<'p>(port: &'p Port<'_>) -> Result<Command<'p>, String> {
    match port.GetMsg() {
        Some(Arrived::Command(command)) => Ok(command),
        Some(Arrived::Reply(_)) => Err("a reply where a command was expected".into()),
        None => Err("no command at the port".into()),
    }
}

/// The message that came back to a port.
fn reply<'a>(port: &Port<'a>) -> Result<RexxMsg<'a>, String> {
    match port.GetMsg() {
        Some(Arrived::Reply(message)) => Ok(message),
        Some(Arrived::Command(_)) => Err("a command where a reply was expected".into()),
        None => Err("no reply at the port".into()),
    }
}

/// A host and a client in one task: every message is sent, received,
/// replied and taken back, and each way of ending one is gone through.
fn round(rexx: &Rexxsyslib, exec: &Exec) -> Check {
    const NAME: &core::ffi::CStr = c"STDCHECK.1";
    let host = port(rexx, exec, Some(NAME))?;
    ensure!(exec.FindPort(NAME) == Some(host.as_raw()) && host.signal_mask() != 0);
    // The name is taken.
    ensure!(matches!(Port::new(rexx, exec.CreateMsgPort().ok_or("no message port")?, Some(NAME)), Err(PortError::Exists)));
    let client = port(rexx, exec, None)?;
    ensure!(host.GetMsg().is_none() && client.GetMsg().is_none());

    // A new message has nothing in it and goes nowhere like that.
    let mut message = rexx.CreateRexxMsg(&client, None, None).ok_or("CreateRexxMsg failed")?;
    ensure!(message.action() == 0 && (0..17).all(|slot| message.arg(slot).is_none()) && message.result().is_none());
    let Err(mut message) = client.PutMsg(NAME, message) else { return Err("a message without a command was sent".into()) };
    // Only what comes back may be asked for.
    message.set_action(t::RXCLOSE | t::RXFF_RESULT | t::RXFF_NONRET);
    ensure!(message.action() == t::RXCOMM | t::RXFF_RESULT);
    ensure!(message.set_arg(0, rexx.CreateArgstring(b"hello\0there")) && !message.set_arg(16, rexx.CreateArgstring(b"nowhere")));
    ensure!(message.arg(0) == Some(b"hello\0there"));
    let Err(message) = client.PutMsg(c"STDCHECK.NOBODY", message) else { return Err("a message was sent to no port".into()) };

    // A command with a result string.
    ensure!(client.PutMsg(NAME, message).is_ok());
    let received = command(&host)?;
    ensure!(received.action() == t::RXCOMM | t::RXFF_RESULT);
    ensure!(received.arg(0) == Some(b"hello\0there") && received.arg(1).is_none() && received.arg(16).is_none());
    // Sent directly, not by an ARexx program: a command, but IsRexxMsg is false.
    ensure!(!rexx.IsRexxMsg(&received));
    ensure!(received.reply(0, 99, Some(b"answer")));
    ensure!(host.GetMsg().is_none());
    let mut message = reply(&client)?;
    ensure!(message.result1() == 0 && message.result2() != 0 && message.arg(0) == Some(b"hello\0there"));
    ensure!(message.result().as_ref().map(|result| result.as_bytes()) == Some(&b"answer"[..]));
    ensure!(message.result().is_none() && message.result2() == 0);

    // An error: the secondary code comes back and no string is made.
    ensure!(rexx.FillRexxMsg(&mut message, &[c"one", c"two", c"three"]));
    ensure!(message.arg(0) == Some(b"one") && message.arg(2) == Some(b"three") && message.arg(3).is_none());
    rexx.ClearRexxMsg(&mut message, 1);
    ensure!(message.arg(0).is_none() && message.arg(1) == Some(b"two"));
    ensure!(!rexx.FillRexxMsg(&mut message, &[]) && !rexx.FillRexxMsg(&mut message, &[c"x"; 17]) && message.arg(1) == Some(b"two"));
    ensure!(rexx.FillRexxMsg(&mut message, &[c"fail"]) && message.arg(1) == Some(b"two"));
    ensure!(client.PutMsg(NAME, message).is_ok());
    ensure!(command(&host)?.reply(t::RC_ERROR as i32, 42, Some(b"unwanted")));
    let mut message = reply(&client)?;
    ensure!(message.result1() == t::RC_ERROR as i32 && message.result2() == 42 && message.result().is_none() && message.result2() == 42);

    // No result string where none was asked for, or none is given.
    message.set_action(t::RXCOMM);
    ensure!(message.result1() == 0 && message.result2() == 0);
    ensure!(client.PutMsg(NAME, message).is_ok());
    let received = command(&host)?;
    ensure!(received.action() == t::RXCOMM && received.reply(0, 7, Some(b"unwanted")));
    let mut message = reply(&client)?;
    ensure!(message.result1() == 0 && message.result2() == 0 && message.result().is_none());
    message.set_action(t::RXCOMM | t::RXFF_RESULT);
    ensure!(client.PutMsg(NAME, message).is_ok());
    ensure!(command(&host)?.reply(0, 7, None));
    let mut message = reply(&client)?;
    ensure!(message.result1() == 0 && message.result2() == 0 && message.result().is_none());
    // A result too long for an argument string is an error at both ends.
    ensure!(client.PutMsg(NAME, message).is_ok());
    ensure!(!command(&host)?.reply(0, 0, Some(&[b'x'; 65536])));
    let message = reply(&client)?;
    ensure!(message.result1() == t::RC_FATAL as i32 && message.result2() == t::ERR10_003 as i32);

    // A command that is dropped is replied all the same.
    ensure!(client.PutMsg(NAME, message).is_ok());
    drop(command(&host)?);
    let mut message = reply(&client)?;
    ensure!(message.result1() == t::RC_FATAL as i32 && message.result2() == 0);

    // A function call has its name and as many arguments as it says.
    message.set_action(t::RXFUNC | 2);
    ensure!(rexx.FillRexxMsg(&mut message, &[c"max", c"1", c"2", c"3"]));
    ensure!(client.PutMsg(NAME, message).is_ok());
    let received = command(&host)?;
    ensure!(received.action() == t::RXFUNC | 2 && received.arg(0) == Some(b"max") && received.arg(2) == Some(b"2") && received.arg(3).is_none());
    ensure!(received.reply(0, 0, Some(b"2")));

    // A message that is no RexxMsg is replied untouched and not shown.
    let other = exec.CreateMsgPort().ok_or("no message port")?;
    let mut plain = t::Message { mn_ReplyPort: other.as_raw().as_ptr(), mn_Length: size_of::<t::Message>() as u16, ..unsafe { core::mem::zeroed() } };
    // SAFETY: the message is valid, stays in this frame until it is back at
    // its reply port, and the host's port is valid.
    unsafe { amiga_sys::exec::PutMsg(amiga_sys::exec_base(), host.as_raw().as_ptr(), &mut plain) };
    ensure!(host.GetMsg().is_none());
    ensure!(exec.GetMsg(&other) == core::ptr::NonNull::new(&raw mut plain));
    drop(other);

    // Left at the ports: a result nobody took, a reply nobody fetched, a
    // command nobody answered. Dropping the ports settles all three.
    let mut message = reply(&client)?;
    message.set_action(t::RXCOMM | t::RXFF_RESULT);
    ensure!(client.PutMsg(NAME, message).is_ok());
    ensure!(command(&host)?.reply(0, 0, Some(b"left in the message")));
    let message = reply(&client)?;
    ensure!(message.result2() != 0);
    rexx.DeleteRexxMsg(message);
    let mut second = rexx.CreateRexxMsg(&client, None, None).ok_or("CreateRexxMsg failed")?;
    second.set_action(t::RXCOMM | t::RXFF_RESULT);
    second.set_arg(0, rexx.CreateArgstring(b"left at the client"));
    ensure!(client.PutMsg(NAME, second).is_ok());
    ensure!(command(&host)?.reply(0, 0, Some(b"left at the client")));
    let mut third = rexx.CreateRexxMsg(&client, None, None).ok_or("CreateRexxMsg failed")?;
    third.set_action(t::RXCOMM);
    third.set_arg(0, rexx.CreateArgstring(b"left at the host"));
    ensure!(client.PutMsg(NAME, third).is_ok());
    drop(host);
    ensure!(exec.FindPort(NAME).is_none());
    ensure!(reply(&client)?.result().is_some());
    Ok(())
}

/// With ARexx itself, if it can be started: a string program, whose default
/// host is this one, sends it two commands and returns what it was told.
fn interpreter(rexx: &Rexxsyslib, exec: &Exec, dos: &Dos) -> Check {
    const NAME: &core::ffi::CStr = c"STDCHECK.2";
    let started = exec.FindPort(c"REXX").is_none();
    if started {
        // SAFETY: the command line is NUL-terminated and the program gets
        // no file handles of ours.
        unsafe { dos.Execute(c"C:RexxMast >NIL:", t::BPTR::NULL, t::BPTR::NULL) };
        for _ in 0..50 {
            if exec.FindPort(c"REXX").is_some() {
                break;
            }
            dos.Delay(5);
        }
    }
    if exec.FindPort(c"REXX").is_none() {
        println!("ndk: rexxsyslib: no REXX port and no C:RexxMast: interpreter not checked");
        return Ok(());
    }
    let host = port(rexx, exec, Some(NAME))?;
    let mut message = rexx.CreateRexxMsg(&host, None, Some(NAME)).ok_or("CreateRexxMsg failed")?;
    message.set_action(t::RXCOMM | t::RXFF_STRING | t::RXFF_RESULT);
    message.set_arg(0, rexx.CreateArgstring(b"options results; 'ping me'; first = result; 'fail'; return first rc"));
    ensure!(host.PutMsg(c"REXX", message).is_ok());
    let (mut commands, mut outcome) = (0, None);
    for _ in 0..500 {
        match host.GetMsg() {
            Some(Arrived::Command(command)) => {
                // From an ARexx program: IsRexxMsg is true, and results are wanted.
                ensure!(rexx.IsRexxMsg(&command) && command.action() == t::RXCOMM | t::RXFF_RESULT);
                commands += 1;
                match command.arg(0) {
                    Some(b"ping me") => ensure!(command.reply(0, 0, Some(b"pong"))),
                    Some(b"fail") => ensure!(command.reply(t::RC_WARN as i32, 0, None)),
                    _ => return Err("an unexpected command".into()),
                }
            }
            Some(Arrived::Reply(mut message)) => {
                outcome = Some((message.result1(), message.result().map(|result| result.as_bytes().to_vec())));
                break;
            }
            None => dos.Delay(2),
        }
    }
    println!("ndk: rexxsyslib: ARexx sent {commands} commands and returned {outcome:?}");
    ensure!(commands == 2 && outcome == Some((0, Some(b"pong 5".to_vec()))));
    drop(host);

    if started {
        // Ask the ARexx this check started to end: RXCLOSE, which the safe
        // message does not offer.
        let client = exec.CreateMsgPort().ok_or("no message port")?;
        // SAFETY: the message is created for this port, sent to a port
        // found under Forbid, waited for and deleted once it is back.
        unsafe {
            let message = amiga_sys::rexxsyslib::CreateRexxMsg(rexx.as_raw(), client.as_raw().as_ptr(), core::ptr::null(), core::ptr::null());
            ensure!(!message.is_null());
            (*message).rm_Action = t::RXCLOSE as i32;
            let forbidden = exec.Forbid();
            let target = exec.FindPort(c"REXX");
            if let Some(target) = target {
                amiga_sys::exec::PutMsg(exec.as_raw(), target.as_ptr(), message.cast());
            }
            exec.Permit(forbidden);
            if target.is_some() {
                exec.WaitPort(&client);
                ensure!(exec.GetMsg(&client).is_some());
            }
            amiga_sys::rexxsyslib::DeleteRexxMsg(rexx.as_raw(), message);
        }
        for _ in 0..50 {
            if exec.FindPort(c"REXX").is_none() {
                break;
            }
            dos.Delay(5);
        }
        ensure!(exec.FindPort(c"REXX").is_none());
    }
    Ok(())
}
