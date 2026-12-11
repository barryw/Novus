//! asl.library: the requester guard, its typed tags and the methods that
//! read a requester. `AslRequest` waits for a user, so the file and font
//! requesters are never shown: every way the call is refused is checked, and
//! the one request the Autodoc says returns by itself is made, a screen mode
//! requester whose filters leave no mode (`ERROR_NO_MORE_ENTRIES`).

use crate::Check;
use amiga_sys::asl::{FileTag, FontTag, Refused, Request, RequestType, ScreenModeTag};
use amiga_sys::intuition::WindowTag;
use amiga_sys::types as t;
use amiga_sys::{Asl, Dos, Exec, Intuition};

pub fn check() -> Check {
    let Ok(asl) = Asl::open(37) else {
        println!("ndk: asl skipped");
        return Ok(());
    };
    println!("ndk: asl runs (asl.library {})", asl.version());
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    let dos = Dos::open(37).map_err(|error| error.to_string())?;
    let free = || exec.AvailMem(t::MEMF_ANY);

    let mut file = asl.AllocAslRequest(RequestType::File).ok_or("no file requester")?;
    ensure!(file.kind() == RequestType::File);
    let mut font = asl.AllocAslRequest(RequestType::Font).ok_or("no font requester")?;
    ensure!(font.kind() == RequestType::Font && font.as_raw() != file.as_raw());

    // Before any request nothing was chosen; the numbers are the requester's own.
    ensure!(file.fr_File().is_none() && file.fr_Drawer().is_none() && file.fr_Pattern().is_none());
    ensure!(file.fr_ArgList().next().is_none());
    ensure!(file.fr_NumArgs().is_some() && file.fr_LeftEdge().is_some() && file.fr_TopEdge().is_some());
    ensure!(file.fr_Width().is_some() && file.fr_Height().is_some());
    ensure!(font.fo_Attr().is_none());
    ensure!(font.fo_FrontPen().is_some() && font.fo_BackPen().is_some() && font.fo_DrawMode().is_some());
    ensure!(font.fo_LeftEdge().is_some() == (asl.version() >= 38) && font.fo_Height().is_some() == (asl.version() >= 38));
    // A requester has the fields of its own kind only.
    ensure!(file.fo_Attr().is_none() && file.fo_FrontPen().is_none() && file.fo_Width().is_none() && file.sm_DisplayID().is_none());
    ensure!(font.fr_File().is_none() && font.fr_NumArgs().is_none() && font.fr_LeftEdge().is_none() && font.sm_Width().is_none());
    ensure!(font.fr_ArgList().next().is_none());

    // Requests that are refused before the library is asked: no requester opens.
    ensure!(asl.AslRequest(&mut file, &[FontTag::InitialSize(8)]) == Err(Refused::WrongType));
    ensure!(asl.AslRequest(&mut file, &[] as &[ScreenModeTag<'_>]) == Err(Refused::WrongType));
    ensure!(asl.AslRequest(&mut font, &[FileTag::DoSaveMode(true)]) == Err(Refused::WrongType));
    ensure!(asl.AslRequest(&mut file, &[FileTag::DoPatterns(true); 49]) == Err(Refused::TooManyTags));
    for size in [0, 0x8000, u16::MAX] {
        ensure!(asl.AslRequest(&mut file, &[FileTag::TitleText(c"never shown"), FileTag::InitialWidth(size)]) == Err(Refused::BadValue));
        ensure!(asl.AslRequest(&mut file, &[FileTag::InitialHeight(size)]) == Err(Refused::BadValue));
        ensure!(asl.AslRequest(&mut font, &[FontTag::InitialHeight(size)]) == Err(Refused::BadValue));
    }
    ensure!(asl.AslRequest(&mut font, &[FontTag::InitialSize(0)]) == Err(Refused::BadValue));
    ensure!(asl.AslRequest(&mut font, &[FontTag::MinHeight(0)]) == Err(Refused::BadValue));
    ensure!(asl.AslRequest(&mut font, &[FontTag::MaxHeight(0)]) == Err(Refused::BadValue));
    let long = std::ffi::CString::new(vec![b'x'; 81]).map_err(|error| error.to_string())?;
    ensure!(asl.AslRequest(&mut font, &[FontTag::SampleText(&long)]) == Err(Refused::BadValue));
    ensure!(Refused::WindowNotGiven.to_string() == "the ASL requester's window was not given again");
    // A refused request leaves the requester as it was.
    ensure!(file.fr_File().is_none() && font.fo_Attr().is_none());
    asl.FreeAslRequest(font);

    // The screen mode requester came with V38.
    ensure!(asl.AllocAslRequest(RequestType::ScreenMode).is_some() == (asl.version() >= 38));
    // A requester taken out of its guard and put back is freed once.
    // SAFETY: the guard below takes the requester over at once.
    let raw = unsafe { file.into_raw() };
    // SAFETY: into_raw gave up the requester, which this guard now owns.
    drop(unsafe { Request::from_raw(&asl, raw, RequestType::File) }.ok_or("no memory to list the requester")?);

    // Dropping frees: memory does not run down.
    let before = free();
    for _ in 0..512 {
        ensure!(asl.AllocAslRequest(RequestType::File).is_some());
        ensure!(asl.AllocAslRequest(RequestType::Font).is_some());
    }
    ensure!(before.saturating_sub(free()) < 16 * 1024);
    // Requesters forgotten are freed when the handle they came from is dropped.
    let second = Asl::open(37).map_err(|error| error.to_string())?;
    super::exit::forgotten("asl requesters", second, 100, |asl| asl.AllocAslRequest(RequestType::File).map(std::mem::forget).is_some())?;

    // A real request. The Autodoc gives one case in which AslRequest returns
    // without a user: a screen mode requester with no mode to show fails
    // with ERROR_NO_MORE_ENTRIES. It is made where that was seen to hold.
    if asl.version() < 47 {
        println!("ndk: asl request skipped (seen to return by itself on asl.library 47 only)");
        return Ok(());
    }
    let intuition = Intuition::open(37).map_err(|error| error.to_string())?;
    let window = intuition
        .OpenWindowTagList(&[WindowTag::Title(c"Novus asl check"), WindowTag::Width(200), WindowTag::Height(50), WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW)])
        .ok_or("no window")?;
    // Without an IDCMP port: the requester may not share what is not there.
    let portless = intuition.OpenWindowTagList(&[WindowTag::Width(200), WindowTag::Height(50), WindowTag::Top(60)]).ok_or("no window")?;
    ensure!(window.user_port().is_some() && portless.user_port().is_none());
    // No display is this wide, tall and deep.
    let no_mode = [ScreenModeTag::MinWidth(0x7000_0000), ScreenModeTag::MinHeight(0x7000_0000), ScreenModeTag::MinDepth(200)];

    // asl.library 47.11 does not give back all its memory when a request
    // with `ASLSM_DoOverscanType` finds no mode: 32 bytes each time, and
    // nothing with any other tag used here. What it loses through the raw
    // vector, with no guard involved, is measured first, so that the guard
    // can be shown to add nothing.
    let lost_by_asl = {
        let mode = asl.AllocAslRequest(RequestType::ScreenMode).ok_or("no screen mode requester")?;
        let list = [
            t::TagItem { ti_Tag: t::ASLSM_MinWidth, ti_Data: 0x7000_0000 },
            t::TagItem { ti_Tag: t::ASLSM_MinHeight, ti_Data: 0x7000_0000 },
            t::TagItem { ti_Tag: t::ASLSM_MinDepth, ti_Data: 200 },
            t::TagItem { ti_Tag: t::ASLSM_DoOverscanType, ti_Data: 1 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: the requester is live, the list is terminated and holds numbers only.
        let request = || unsafe { amiga_sys::asl::AslRequest(asl.as_raw(), mode.as_raw().as_ptr(), list.as_ptr()) };
        for _ in 0..4 {
            ensure!(request() == 0);
        }
        let before = free();
        for _ in 0..16 {
            ensure!(request() == 0);
        }
        (i64::from(before) - i64::from(free())) / 16
    };
    println!("ndk: asl: asl.library loses {lost_by_asl} bytes in a request with DoOverscanType that finds no mode");
    ensure!((0..=64).contains(&lost_by_asl));
    const ROUNDS: i64 = 20;
    /// The requests of one round that reach the library, all with `DoOverscanType` in effect.
    const REQUESTS: i64 = 7;
    let mut before = 0;
    for round in 0..4 + ROUNDS {
        // The first rounds load what ASL keeps.
        if round == 4 {
            before = free();
        }
        let mut mode = asl.AllocAslRequest(RequestType::ScreenMode).ok_or("no screen mode requester")?;
        ensure!(mode.sm_DisplayID().is_some() && mode.sm_DisplayWidth().is_some() && mode.sm_DisplayHeight().is_some());
        ensure!(mode.sm_DisplayDepth().is_some() && mode.sm_OverscanType().is_some() && mode.sm_AutoScroll().is_some());
        ensure!(mode.sm_BitMapWidth().is_some() && mode.sm_BitMapHeight().is_some() && mode.sm_LeftEdge().is_some());
        ensure!(mode.sm_TopEdge().is_some() && mode.sm_Width().is_some() && mode.sm_Height().is_some() && mode.sm_InfoOpened().is_some());
        ensure!(mode.sm_InfoLeftEdge().is_some() && mode.sm_InfoTopEdge().is_some() && mode.sm_InfoWidth().is_some() && mode.sm_InfoHeight().is_some());
        ensure!(mode.fr_File().is_none() && mode.fr_Width().is_none() && mode.fo_Attr().is_none());
        ensure!(asl.AslRequest(&mut mode, &[FileTag::DoSaveMode(true)]) == Err(Refused::WrongType));
        ensure!(asl.AslRequest(&mut mode, &[ScreenModeTag::InitialWidth(0)]) == Err(Refused::BadValue));

        // Texts made for the call and gone after it: the requester has copies.
        let title = std::ffi::CString::new(format!("Novus screen mode {round}")).map_err(|error| error.to_string())?;
        let mut tags = vec![
            ScreenModeTag::TitleText(&title), ScreenModeTag::PositiveText(c"Use"), ScreenModeTag::NegativeText(c"Cancel"),
            ScreenModeTag::InitialLeftEdge(10), ScreenModeTag::InitialTopEdge(10), ScreenModeTag::InitialWidth(300), ScreenModeTag::InitialHeight(150),
            ScreenModeTag::InitialDisplayID(t::HIRES_KEY), ScreenModeTag::InitialDisplayWidth(640), ScreenModeTag::InitialDisplayHeight(200),
            ScreenModeTag::InitialDisplayDepth(2), ScreenModeTag::InitialOverscanType(amiga_sys::intuition::Overscan::Text),
            ScreenModeTag::InitialAutoScroll(true), ScreenModeTag::InitialInfoOpened(false), ScreenModeTag::DoWidth(true), ScreenModeTag::DoHeight(true),
            ScreenModeTag::DoDepth(true), ScreenModeTag::DoOverscanType(true), ScreenModeTag::DoAutoScroll(true),
            ScreenModeTag::PopToFront(false), ScreenModeTag::Activate(false),
        ];
        tags.extend(no_mode);
        ensure!(asl.AslRequest(&mut mode, &tags) == Ok(false));
        ensure!(dos.IoErr() == t::ERROR_NO_MORE_ENTRIES as i32);
        drop(tags);
        drop(title);
        // The filters stay in effect; the same texts are not copied again.
        ensure!(asl.AslRequest(&mut mode, &[ScreenModeTag::TitleText(c"Use"), ScreenModeTag::PositiveText(c"Use")]) == Ok(false));
        ensure!(dos.IoErr() == t::ERROR_NO_MORE_ENTRIES as i32);

        // With a parent window, asleep meanwhile, sharing its port or not.
        for parent in [&window, &portless] {
            for private in [false, true] {
                let tags = [ScreenModeTag::Window(parent), ScreenModeTag::SleepWindow(true), ScreenModeTag::PrivateIDCMP(private)];
                ensure!(asl.AslRequest(&mut mode, &tags) == Ok(false));
                ensure!(dos.IoErr() == t::ERROR_NO_MORE_ENTRIES as i32);
            }
        }
        // The requester still points to a window: it must be given again.
        ensure!(asl.AslRequest(&mut mode, &[ScreenModeTag::SleepWindow(false)]) == Err(Refused::WindowNotGiven));
        ensure!(asl.AslRequest(&mut mode, &[ScreenModeTag::Window(&window)]) == Ok(false));
        // Nothing was chosen, and the parent windows are as they were.
        ensure!(mode.sm_DisplayID().is_some());
        ensure!(window.get_msg().is_none());
    }
    // Requesters, the copies of their texts and the windows' state all went
    // back: what is missing is what the library itself lost.
    let lost = i64::from(before) - i64::from(free());
    println!("ndk: asl: {lost} bytes less after {} requests", ROUNDS * REQUESTS);
    ensure!((lost - ROUNDS * REQUESTS * lost_by_asl).abs() < 512);
    Ok(())
}
