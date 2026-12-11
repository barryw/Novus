//@ pass
use amiga::{Dos, Work, Worker};

struct Counter(Vec<u32>);
impl Work for Counter {
    fn run(&mut self, amount: u32) { self.0.push(amount); }
}

fn check(dos: &Dos) {
    let _ = Worker::start(dos, c"Counter", Counter(Vec::new()));
}
fn main() {}
