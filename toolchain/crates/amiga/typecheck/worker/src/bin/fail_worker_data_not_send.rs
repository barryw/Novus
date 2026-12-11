//@ fail: cannot be sent between threads safely
use amiga::{Dos, Work, Worker};
use std::rc::Rc;

// The worker runs in another process; an Rc's count is not shared safely.
struct Shared(Rc<u32>);
impl Work for Shared {
    fn run(&mut self, _: u32) {}
}

fn check(dos: &Dos) {
    let _ = Worker::start(dos, c"Shared", Shared(Rc::new(0)));
}
fn main() {}
