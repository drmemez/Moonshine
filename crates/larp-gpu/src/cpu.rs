//! The process's CPU time by who owns the thread, for the frame log
//! (`framelog.rs`) and OVERHEAD.md: the title's threads (its own, and the
//! layer's threads that run title code), the layer's frame threads
//! (`host::frame_thread`), and the rest: the layer's other threads
//! (pipeline builds, writers, watchers), the card driver's and the host's.
//!
//! A thread's cycle count (`QueryThreadCycleTime`) is exact but is not a
//! time, and the process's CPU time (`GetProcessTimes`) is a time but has
//! no split by thread. So a span's time in a group is the process's CPU
//! time over the span times the group's share of the process's cycles
//! (`QueryProcessCycleTime`) over it.
//!
//! The layer's own work on a title thread, preparing what the title
//! submits, is in the title's cycles; it is also summed on its own, as
//! wall time ([`note_submit_us`]), so it can be taken back out. With
//! `LARP_SUBMIT_AHEAD` that work runs on a frame thread of the layer's
//! instead and is not summed.
//!
//! The same list of threads is what `profiler.rs` samples ([`each_busy`]).

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use windows_sys::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, FILETIME, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, WaitForSingleObject,
};

// The windows-sys bindings need the separate WindowsProgramming feature.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Title = 0,
    Layer = 1,
}

struct Thread {
    handle: HANDLE,
    group: Group,
    /// The cycle count at [`each_busy`]'s last look.
    seen: u64,
}

// SAFETY: a thread handle names a kernel object; any thread may query or close it.
unsafe impl Send for Thread {}

struct Threads {
    live: Vec<Thread>,
    /// Cycles of threads that have ended, per group.
    ended: [u64; 2],
}

impl Threads {
    /// Thread `at`'s cycle count, or `None` once it has ended: then its
    /// final count joins its group's total, its handle is closed and it
    /// leaves the list, so the next thread takes its place at `at`.
    fn read(&mut self, at: usize) -> Option<u64> {
        let Thread { handle, group, .. } = self.live[at];
        // Whether it ended is read first, so an ended thread's count is final.
        // SAFETY: a handle this module owns, not yet closed.
        let ended = unsafe { WaitForSingleObject(handle, 0) } == WAIT_OBJECT_0;
        let mut cycles = 0;
        // SAFETY: as above; the count is written before the call returns.
        unsafe { QueryThreadCycleTime(handle, &mut cycles) };
        if !ended {
            return Some(cycles);
        }
        self.ended[group as usize] += cycles;
        // SAFETY: as above; removed from the list here, so closed once.
        unsafe { CloseHandle(handle) };
        self.live.swap_remove(at);
        None
    }
}

static THREADS: Mutex<Threads> = Mutex::new(Threads {
    live: Vec::new(),
    ended: [0; 2],
});

thread_local! {
    static NOTED: Cell<Option<Group>> = const { Cell::new(None) };
}

static SUBMIT_ON_TITLE_US: AtomicU64 = AtomicU64::new(0);

/// Counts the calling thread toward `group` from now on. Only the first
/// call on a thread counts, and only while frames are logged or threads
/// sampled.
pub fn note(group: Group) {
    if NOTED.get().is_some() {
        return;
    }
    // Both are asked: the first question is what starts each of them.
    if !(crate::framelog::on() | crate::profiler::on()) {
        return;
    }
    NOTED.set(Some(group));
    let mut handle: HANDLE = std::ptr::null_mut();
    // SAFETY: makes a real handle from this thread's pseudo-handle; the
    // handle is this module's and is closed once the thread has ended.
    let made = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            GetCurrentThread(),
            GetCurrentProcess(),
            &mut handle,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if made != 0 {
        THREADS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .live
            .push(Thread {
                handle,
                group,
                seen: 0,
            });
    }
}

/// Calls `f` with each noted thread that has used cycles since the last
/// call, while the list is locked, so no handle is closed meanwhile.
pub(crate) fn each_busy(f: impl FnMut(HANDLE, Group)) {
    visit_busy(&mut THREADS.lock().unwrap_or_else(|e| e.into_inner()), f);
}

fn visit_busy(threads: &mut Threads, mut f: impl FnMut(HANDLE, Group)) {
    let mut at = 0;
    // Ended threads leave here too: the profiler may run without the frame log.
    while at < threads.live.len() {
        let Some(cycles) = threads.read(at) else {
            continue;
        };
        let thread = &mut threads.live[at];
        if cycles != thread.seen {
            thread.seen = cycles;
            f(thread.handle, thread.group);
        }
        at += 1;
    }
}

/// Notes the calling thread as `note` would, for tests, which neither log
/// frames nor sample.
#[cfg(test)]
pub(crate) fn register_for_test(group: Group) {
    let mut handle: HANDLE = std::ptr::null_mut();
    // SAFETY: as in `note`.
    let made = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            GetCurrentThread(),
            GetCurrentProcess(),
            &mut handle,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    assert_ne!(made, 0);
    THREADS.lock().unwrap().live.push(Thread {
        handle,
        group,
        seen: 0,
    });
}

/// Time the layer took preparing a submission, counted when the calling
/// thread is a title thread.
pub(crate) fn note_submit_us(us: u64) {
    if NOTED.get() == Some(Group::Title) {
        SUBMIT_ON_TITLE_US.fetch_add(us, Ordering::Relaxed);
    }
}

/// The process's totals so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sample {
    /// CPU time of every thread, user and kernel, in milliseconds.
    pub cpu_ms: f64,
    pub cycles: u64,
    /// Cycles of the threads noted in each group, ended ones included.
    pub groups: [u64; 2],
    /// [`note_submit_us`]'s sum, in milliseconds.
    pub submit_on_title_ms: f64,
}

pub(crate) fn sample() -> Sample {
    let mut groups = [0u64; 2];
    {
        let mut threads = THREADS.lock().unwrap_or_else(|e| e.into_inner());
        let mut at = 0;
        while at < threads.live.len() {
            let group = threads.live[at].group;
            if let Some(cycles) = threads.read(at) {
                groups[group as usize] += cycles;
                at += 1;
            }
        }
        for (sum, ended) in groups.iter_mut().zip(threads.ended) {
            *sum += ended;
        }
    }
    let mut cycles = 0;
    // SAFETY: the process's pseudo-handle; the count is written before the call returns.
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) };
    Sample {
        cpu_ms: process_ms(),
        cycles,
        groups,
        submit_on_title_ms: SUBMIT_ON_TITLE_US.load(Ordering::Relaxed) as f64 / 1e3,
    }
}

fn process_ms() -> f64 {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ticks(kernel) + ticks(user)) as f64 / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn spin(for_: Duration) {
        let until = Instant::now() + for_;
        while Instant::now() < until {
            std::hint::spin_loop();
        }
    }

    #[test]
    fn an_ended_threads_cycles_stay_in_its_group_and_its_handle_is_closed() {
        let before = sample();
        std::thread::spawn(|| {
            register_for_test(Group::Layer);
            spin(Duration::from_millis(60));
        })
        .join()
        .unwrap();
        let after = sample();
        let layer = after.groups[1] - before.groups[1];
        assert!(layer > 0);
        assert!(after.cycles - before.cycles >= layer);
        assert!(after.cpu_ms > before.cpu_ms);
        assert!(
            THREADS
                .lock()
                .unwrap()
                .live
                .iter()
                .all(|t| t.group != Group::Layer)
        );
        assert_eq!(sample().groups[1], after.groups[1]);
    }

    fn own_handle() -> HANDLE {
        let mut handle: HANDLE = std::ptr::null_mut();
        // SAFETY: as in `note`.
        let made = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                GetCurrentThread(),
                GetCurrentProcess(),
                &mut handle,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        };
        assert_ne!(made, 0);
        handle
    }

    #[test]
    fn the_profilers_visit_retires_an_ended_thread_and_passes_a_busy_one() {
        let ended = std::thread::spawn(|| {
            let handle = own_handle();
            spin(Duration::from_millis(20));
            handle as usize
        })
        .join()
        .unwrap() as HANDLE;
        let busy = own_handle();
        let mut threads = Threads {
            live: vec![
                Thread {
                    handle: ended,
                    group: Group::Title,
                    seen: 0,
                },
                Thread {
                    handle: busy,
                    group: Group::Layer,
                    seen: 0,
                },
            ],
            ended: [0; 2],
        };
        let mut visited = Vec::new();
        visit_busy(&mut threads, |handle, group| {
            visited.push((handle as usize, group))
        });
        assert_eq!(visited, [(busy as usize, Group::Layer)]);
        assert_eq!(threads.live.len(), 1);
        assert!(threads.ended[Group::Title as usize] > 0);
        // SAFETY: the one handle still listed, closed once here.
        unsafe { CloseHandle(busy) };
    }
}
