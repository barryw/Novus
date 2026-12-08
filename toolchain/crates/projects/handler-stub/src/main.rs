use amiga_core::handler::serve;
use amiga_sys::types as t;

fn main() -> Result<(), amiga_core::handler::HandlerError> {
    // serve handles startup, packet replies, and ACTION_DIE. Return DOS
    // (Res1, Res2) values for each supported action in the callback below.
    // Match request.action to support specific ACTION_* packets. Keep
    // fallback below for every action not implemented yet.
    // Request::arguments are raw BCPL/machine values; validate before use.
    serve(|_| (0, t::ERROR_ACTION_NOT_KNOWN as i32))
}
