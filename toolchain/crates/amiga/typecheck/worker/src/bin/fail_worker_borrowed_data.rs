//@ fail: borrowed data escapes outside of function
use amiga::{Dos, Work, Worker};

// Forgetting the worker would leave it running on this borrow.
struct Borrower<'a>(&'a mut u32);
impl Work for Borrower<'_> {
    fn run(&mut self, amount: u32) { *self.0 += amount; }
}

fn check(dos: &Dos, total: &mut u32) {
    let _ = Worker::start(dos, c"Borrower", Borrower(total));
}
fn main() {}
