//@ fail: ReadArgs cannot be derived for a generic struct
use amiga::args::{ReadArgs, ToolTypes};

#[derive(ReadArgs)]
struct Options<T> { file: String, other: core::marker::PhantomData<T> }

fn main() {}
