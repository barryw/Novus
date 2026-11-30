use amiga::prelude::*;

fn main() -> Result<(), AmigaError> {
    let exec = Exec::attach()?;
    let intuition = Intuition::open(&exec)?;

    let mut window = intuition
        .window("My First Rust Amiga App")
        .size(640, 256)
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
