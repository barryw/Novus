#![forbid(unsafe_code)]

use amiga::prelude::*;

/// The window's settings: from a Shell as `first-app TITLE "Hello" WIDTH 320`,
/// from Workbench as the icon's tool types. The build writes the defaults
/// into the icon, where Workbench's Information window edits them.
#[derive(ReadArgs, ToolTypes)]
struct Options {
    #[arg(default = "My First Rust Amiga App")]
    title: String,
    #[arg(keyword, default = 640)]
    width: i32,
    #[arg(keyword, default = 256)]
    height: i32,
}

fn main() -> Result<(), AmigaError> {
    let options: Options = amiga::args::from_shell_or_icon().unwrap_or_else(|error| {
        eprintln!("first-app: {error}");
        std::process::exit(amiga::RETURN_FAIL);
    });
    let exec = Exec::attach()?;
    let intuition = Intuition::open(&exec)?;

    let mut window = intuition
        .window(&options.title)
        .size(options.width.clamp(100, 1024) as u16, options.height.clamp(50, 1024) as u16)
        .close_gadget(true)
        .open()?;

    // Optional drawing: open graphics.library and draw while canvas borrows
    // the window. Both owned handles close automatically when dropped.
    /*
    let graphics = Graphics::open(&exec)?;
    let mut canvas = window.canvas(&graphics);
    canvas.set_pen(2);
    canvas.line(10, 10, 200, 100);
    canvas.rect(30, 30, 120, 80);
    */

    while let Some(event) = window.wait_event()? {
        if matches!(event, Event::CloseRequested) {
            break;
        }
        // Optional: handle more input in this loop. Window stays open until
        // CloseRequested; dropping it releases Intuition resources.
    }

    Ok(())
}
