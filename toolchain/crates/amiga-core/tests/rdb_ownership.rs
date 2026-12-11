//! A model owns its filesystem images: no safe edit can lose one. Counted
//! with this test binary's allocator, so it is the only test in the file.
use amiga_core::rdb::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);

// SAFETY: forwards to the system allocator, counting the bytes it holds.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as isize, Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::SeqCst);
        unsafe { System.dealloc(p, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live() -> isize { LIVE.load(Ordering::SeqCst) }

struct Ram(Vec<Block>);
impl Disk for &mut Ram {
    fn read(&mut self, b: u32, buf: &mut Block) -> bool {
        match self.0.get(b as usize) { Some(s) => { *buf = *s; false } None => true }
    }
    fn write(&mut self, b: u32, buf: &Block) -> bool {
        match self.0.get_mut(b as usize) { Some(s) => { *s = *buf; false } None => true }
    }
}

const IMAGE: usize = 64 * 1024;

#[test]
fn no_safe_edit_loses_an_image() {
    let mut disk = Ram(vec![Block::ZERO; 1024]);
    let mut empty = Ram(vec![Block::ZERO; 16]);
    {
        let mut m = Box::new(Model::zeroed());
        m.init(100, 16, 63);
        let mut image = vec![7u8; IMAGE];
        image[..4].copy_from_slice(&[0, 0, 3, 0xF3]);
        assert_eq!(m.add_filesystem_image(&image, b"PFS", 0x5046_5303, 0), 0);
        assert_eq!(m.serialize(&mut &mut disk), OK);
    }
    // Each edit, and whether it frees the image at once; every image is
    // freed by the time its session is dropped.
    let edits: [(&str, bool, fn(&mut Model, &mut Ram)); 8] = [
        ("init", true, |m, _| m.init(100, 16, 63)),
        ("parse of a disk with no RDB", true, |m, d| { m.parse(&mut &mut *d); }),
        ("num_fs = 0", false, |m, _| m.num_fs = 0),
        ("header replaced", true, |m, _| m.fs[0] = FileSys::zeroed()),
        ("header taken and dropped", true, |m, _| drop(std::mem::replace(&mut m.fs[0], FileSys::zeroed()))),
        ("remove_filesystem", true, |m, _| assert_eq!(m.remove_filesystem(0), OK)),
        ("image replaced", true, |m, _| m.fs[0].set_seg(b"\0\0\x03\xf3").unwrap()),
        ("nothing", false, |_, _| {}),
    ];
    for (what, frees_now, edit) in edits {
        let before = live();
        let mut session = RdbSession::read(&mut disk).unwrap();
        let held = live();
        edit(session.model_mut(), &mut empty);
        let edited = live();
        drop(session);
        let after = live();
        // A few bytes of slack: the test harness may allocate meanwhile.
        let freed = |now: isize| now < held - IMAGE as isize + 1024;
        assert!(held - before >= IMAGE as isize && freed(edited) == frees_now && after - before < 1024,
            "{what}: {before} bytes live before, {held} once read, {edited} after the edit, {after} once dropped");
    }
}
