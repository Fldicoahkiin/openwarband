//! An error goes from where it arises to where a script catches it, past functions of the engine. All of
//! them have to clean up behind them, tens of thousands of times.

#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Options, Play};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicIsize, Ordering},
    time::Duration,
};
use support::{Folder, deep, log, steps};

/// Bytes that are taken and not given back, those of Lua included.
static HELD: AtomicIsize = AtomicIsize::new(0);

struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

// SAFETY: everything is passed on as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HELD.fetch_add(layout.size() as isize, Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(place, layout) }
    }
}

const MAIN: &str = "
local body = plugin.body({ bones = { { name = 'hips' } } })
local fine, broken = { 0, 0, 0, 0, 0, 0, 1, 1, 1, 1 }, { 0, 0, 0 / 0, 0, 0, 0, 1, 1, 1, 1 }
local function deep() return 1 + deep() end
local function fill() local all = {} for i = 1, 1e9 do all[i] = { i } end end
local caught = 0
local function try(f, ...) if not pcall(f, ...) then caught = caught + 1 end end
plugin.on_step(function(step)
    for _ = 1, 100 do
        try(plugin.scene.ground, 'x', 0, 0, 1)   -- refused before it gets to the engine
        try(plugin.sound, 'no.ogg')              -- refused by the engine
        try(body.pose, body, broken)
        try(function() local gone return gone.x end)
        try(error, { 'a table' })
    end
    try(deep)
    if step.number % 20 == 0 then
        try(fill)                                -- memory runs out in compiled code
        big = ('x'):rep(30000000)                -- and is there again at once
        big = nil
    end
    body:pose(fine)
    plugin.log(caught)
end)";

#[test]
fn tens_of_thousands_of_errors_leave_no_memory_and_no_lock_behind() {
    deep(|| {
        let folder = Folder::new("errors-leave-nothing");
        folder.write("clumsy/main.lua", MAIN);
        let options =
            Options { memory: 64 << 20, step_limit: Duration::from_secs(60), ..folder.options() };
        let mut play = Play::new(Host::new(options).unwrap());
        // What the engine holds besides Lua.
        let held = |play: &Play| HELD.load(Ordering::Relaxed) - play.plugins.memory() as isize;
        steps(&mut play, 40);
        let before = held(&play);
        steps(&mut play, 200);
        let more = held(&play) - before;
        let problems = play.plugins.problems();
        assert!(problems.is_empty(), "{}", problems[0]);
        assert_eq!(log(&mut play).last().unwrap(), &(240 * 501 + 12).to_string());
        assert!(more < 500_000, "{more} bytes are left of 100,000 errors");
    });
}
