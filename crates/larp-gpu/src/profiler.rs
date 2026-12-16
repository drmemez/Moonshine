//! `LARP_PROFILE=<file>`: where the CPU time of the threads `cpu.rs` notes
//! goes, by code address: the title's threads and the layer's frame
//! threads. For OVERHEAD.md and for profiling the translation (P3) with a
//! release build; `scripts/profile-report.py` turns the addresses into
//! modules and functions.
//!
//! About every 2 ms, give or take half a millisecond so the visits do not
//! fall in step with the frames, a sampler thread visits each noted thread
//! that has used cycles since its last visit: it stops the thread, reads
//! where it is and lets it go (`SuspendThread`; `GetThreadContext`, which
//! waits until the thread has really stopped; `ResumeThread`). Nothing is
//! allocated and no lock is taken while a thread is stopped, so a thread
//! stopped while it holds the heap's lock cannot hold up the sampler. A
//! sample counts under its thread and whether the game was in play
//! (`frame::in_play`).
//!
//! Each stop costs the thread a few microseconds, so a profiling run's frame
//! times are not a benchmark's.
//!
//! Every 10 seconds the counts so far, the sampled threads and the loaded
//! modules replace the file: written beside it, then renamed over it, so a
//! crash leaves the last whole copy. Sampling ends after 15 minutes, with a
//! last write: the counts only grow, and a profile needs minutes, not hours.
//! Its lines, numbers in hex where noted:
//!
//! - `larp-profile,1`, `period_us,<n>`, `visits,<n>`, `elapsed_ms,<n>`;
//! - `module,<base hex>,<size hex>,<link time hex>,<path>`;
//! - `thread,<id>,<title|layer>,<name>`;
//! - `sample,<thread id>,<1 in play, 0 not, - unknown>,<address hex>,<count>`.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HANDLE, HLOCAL, HMODULE, LocalFree};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext, ReadProcessMemory,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::ProcessStatus::{
    K32EnumProcessModules, K32GetModuleInformation, MODULEINFO,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetThreadDescription, GetThreadId, ResumeThread, SuspendThread,
};

use crate::cpu::Group;

const PERIOD: Duration = Duration::from_millis(2);
const WRITE_EVERY: Duration = Duration::from_secs(10);
const LONGEST: Duration = Duration::from_secs(15 * 60);

static ON: OnceLock<bool> = OnceLock::new();
/// Set when the sampler ends, so threads stop being noted for it.
static ENDED: AtomicBool = AtomicBool::new(false);

/// Whether the noted threads are being sampled. The first call starts the
/// sampler when `LARP_PROFILE` names a file it can write.
pub(crate) fn on() -> bool {
    !ENDED.load(Ordering::Relaxed) && started()
}

fn started() -> bool {
    *ON.get_or_init(|| {
        let Some(path) = std::env::var_os("LARP_PROFILE").filter(|p| !p.is_empty()) else {
            return false;
        };
        let path = PathBuf::from(path);
        if let Err(e) = std::fs::File::create(&path) {
            tracing::warn!(path = %path.display(), "profile: cannot create the file: {e}");
            return false;
        }
        let shown = path.display().to_string();
        let spawned = std::thread::Builder::new()
            .name("larp-profile".into())
            .spawn(move || {
                run(&path);
                ENDED.store(true, Ordering::Relaxed);
            });
        match spawned {
            Ok(_) => {
                tracing::info!(path = %shown, "profile: sampling the title's threads and the layer's frame threads");
                true
            }
            Err(e) => {
                tracing::warn!("profile: no sampler thread: {e}");
                false
            }
        }
    })
}

#[repr(C, align(16))]
struct Context(CONTEXT);

/// Where `thread` is, read while it is stopped.
fn where_is(thread: HANDLE, context: &mut Context) -> Option<usize> {
    context.0.ContextFlags = CONTEXT_CONTROL_AMD64;
    // SAFETY: `thread` is a noted thread's handle, opened with full access
    // and kept open while the list is locked. Between the stop and the go
    // only `GetThreadContext` runs: no allocation and no lock.
    unsafe {
        if SuspendThread(thread) == u32::MAX {
            return None;
        }
        let read = GetThreadContext(thread, &mut context.0);
        ResumeThread(thread);
        (read != 0).then_some(context.0.Rip as usize)
    }
}

/// A small xorshift, for the visits' jitter.
struct Jitter(u64);

impl Jitter {
    fn next_us(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

/// Counts by thread, play state (0 not, 1 in play, 2 unknown) and address.
type Counts = HashMap<(u32, u8, usize), u32>;

fn run(path: &Path) {
    let start = Instant::now();
    let mut counts = Counts::new();
    let mut threads: HashMap<u32, (Group, String)> = HashMap::new();
    let mut taken: Vec<(u32, usize)> = Vec::with_capacity(256);
    let mut context = Context(CONTEXT::default());
    let mut jitter = Jitter(0x9E37_79B9_7F4A_7C15);
    let mut visits = 0u64;
    let mut wrote = Instant::now();
    loop {
        let half = PERIOD.as_micros() as u64 / 2;
        std::thread::sleep(Duration::from_micros(half + jitter.next_us(2 * half)));
        visits += 1;
        let play = match crate::frame::in_play() {
            Some(false) => 0,
            Some(true) => 1,
            None => 2,
        };
        taken.clear();
        crate::cpu::each_busy(|thread, group| {
            let Some(at) = where_is(thread, &mut context) else {
                return;
            };
            // SAFETY: as in `where_is`; the thread runs again by now.
            let id = unsafe { GetThreadId(thread) };
            threads
                .entry(id)
                .or_insert_with(|| (group, description(thread)));
            taken.push((id, at));
        });
        for &(id, at) in &taken {
            *counts.entry((id, play, at)).or_default() += 1;
        }
        let done = start.elapsed() >= LONGEST;
        if done || wrote.elapsed() >= WRITE_EVERY {
            if let Err(e) = write(path, &counts, &threads, visits, start.elapsed()) {
                tracing::warn!(path = %path.display(), "profile: writing failed, sampling stopped: {e}");
                return;
            }
            wrote = Instant::now();
        }
        if done {
            tracing::info!(path = %path.display(), "profile: done after 15 minutes");
            return;
        }
    }
}

/// The name the thread was given, if any.
fn description(thread: HANDLE) -> String {
    let mut text = std::ptr::null_mut();
    // SAFETY: a thread handle with full access; the string Windows makes is
    // read up to its terminator and freed below.
    unsafe {
        if GetThreadDescription(thread, &mut text) < 0 || text.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text as HLOCAL);
        name.replace(['\r', '\n'], " ")
    }
}

/// The loaded modules: base, size, link time and path.
fn modules() -> Vec<(usize, usize, u32, String)> {
    // SAFETY: this process's pseudo-handle.
    let process = unsafe { GetCurrentProcess() };
    let mut handles: Vec<HMODULE> = vec![std::ptr::null_mut(); 512];
    loop {
        let mut needed = 0u32;
        let bytes = (handles.len() * size_of::<HMODULE>()) as u32;
        // SAFETY: the buffer holds `bytes` bytes; Windows writes at most that.
        let listed =
            unsafe { K32EnumProcessModules(process, handles.as_mut_ptr(), bytes, &mut needed) };
        if listed == 0 {
            return Vec::new();
        }
        let count = needed as usize / size_of::<HMODULE>();
        if count <= handles.len() {
            handles.truncate(count);
            break;
        }
        handles.resize(count, std::ptr::null_mut());
    }
    handles
        .into_iter()
        .filter_map(|module| {
            // SAFETY: all-zero is a valid MODULEINFO, filled in by the call; a
            // module unloaded since it was listed fails the call.
            let mut info: MODULEINFO = unsafe { std::mem::zeroed() };
            let size = size_of::<MODULEINFO>() as u32;
            if unsafe { K32GetModuleInformation(process, module, &mut info, size) } == 0 {
                return None;
            }
            let mut name = [0u16; 1024];
            let room = name.len() as u32;
            // SAFETY: the buffer's length in characters is passed with it.
            let len = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), room) } as usize;
            let base = info.lpBaseOfDll as usize;
            Some((
                base,
                info.SizeOfImage as usize,
                link_time(base).unwrap_or(0),
                String::from_utf16_lossy(&name[..len.min(name.len())]),
            ))
        })
        .collect()
}

fn read<T: Copy + Default>(at: usize) -> Option<T> {
    let mut value = T::default();
    let mut done = 0;
    // SAFETY: reads this process's memory through the kernel, which fails
    // rather than faults if the module went away; `value` has room for it.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            at as *const _,
            (&raw mut value).cast(),
            size_of::<T>(),
            &mut done,
        )
    };
    (ok != 0 && done == size_of::<T>()).then_some(value)
}

/// The image's link time from its PE header, which tells two builds of one
/// module apart.
fn link_time(base: usize) -> Option<u32> {
    let headers = base + read::<u32>(base + 0x3c)? as usize;
    // "PE\0\0", the machine and the section count, then the link time.
    read::<u32>(headers + 8)
}

fn write(
    path: &Path,
    counts: &Counts,
    threads: &HashMap<u32, (Group, String)>,
    visits: u64,
    elapsed: Duration,
) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let mut out = std::io::BufWriter::with_capacity(1 << 16, std::fs::File::create(&part)?);
    writeln!(out, "larp-profile,1")?;
    writeln!(out, "period_us,{}", PERIOD.as_micros())?;
    writeln!(out, "visits,{visits}")?;
    writeln!(out, "elapsed_ms,{}", elapsed.as_millis())?;
    for (base, size, time, module) in modules() {
        writeln!(out, "module,{base:x},{size:x},{time:x},{module}")?;
    }
    for (id, (group, name)) in threads {
        let group = match group {
            Group::Title => "title",
            Group::Layer => "layer",
        };
        writeln!(out, "thread,{id},{group},{name}")?;
    }
    for (&(id, play, at), count) in counts {
        let play = ["0", "1", "-"][play as usize];
        writeln!(out, "sample,{id},{play},{at:x},{count}")?;
    }
    out.flush()?;
    drop(out);
    std::fs::rename(&part, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Spins in its own body: a counted loop in assembly, as debug builds
    /// make calls of the atomics and arithmetic a Rust loop would use.
    #[inline(never)]
    fn busy(stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: counts a register down; touches no memory or stack.
            unsafe {
                std::arch::asm!("2:", "dec {n}", "jnz 2b", n = inout(reg) 100_000u64 => _, options(nomem, nostack));
            }
        }
    }

    /// Samples a busy title thread (cpu.rs's test counts the layer's) for
    /// `for_`, giving each sample's address.
    fn sample_busy(for_: Duration, mut each: impl FnMut(u32, usize)) {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn({
            let stop = stop.clone();
            move || {
                crate::cpu::register_for_test(Group::Title);
                // SAFETY: takes nothing and cannot fail.
                tx.send(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() })
                    .unwrap();
                busy(&stop);
            }
        });
        let id = rx.recv().unwrap();
        let mut context = Context(CONTEXT::default());
        let until = Instant::now() + for_;
        while Instant::now() < until {
            crate::cpu::each_busy(|thread, _| {
                // SAFETY: a noted thread's handle, open while the list is locked.
                if unsafe { GetThreadId(thread) } == id
                    && let Some(at) = where_is(thread, &mut context)
                {
                    each(id, at);
                }
            });
            std::thread::sleep(Duration::from_millis(1));
        }
        stop.store(true, Ordering::Relaxed);
        worker.join().unwrap();
    }

    #[test]
    fn a_busy_thread_is_caught_in_its_own_function() {
        let start = busy as fn(&AtomicBool) as usize;
        let (mut inside, mut total) = (0, 0);
        sample_busy(Duration::from_millis(400), |_, at| {
            total += 1;
            inside += usize::from((start..start + 512).contains(&at));
        });
        assert!(total >= 50, "{total} samples");
        assert!(inside * 10 >= total * 9, "{inside} of {total} inside");
    }

    /// A real profile of a busy thread, for checking
    /// `scripts/profile-report.py`: set `LARP_PROFILE_CHECK` to a file and run
    /// this test with `--ignored`.
    #[test]
    #[ignore]
    fn profile_for_the_report() {
        let path = PathBuf::from(std::env::var_os("LARP_PROFILE_CHECK").expect("a file to write"));
        let mut counts = Counts::new();
        let mut thread = 0;
        sample_busy(Duration::from_secs(2), |id, at| {
            thread = id;
            *counts.entry((id, 1, at)).or_default() += 1;
        });
        let threads = HashMap::from([(thread, (Group::Title, "busy".to_owned()))]);
        write(&path, &counts, &threads, 1000, Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn the_file_names_modules_threads_and_samples() {
        let dir = std::env::temp_dir().join(format!("larp-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profile.csv");
        let me = std::env::current_exe().unwrap();
        let exe = me.file_name().unwrap().to_string_lossy().into_owned();
        let at = a_busy_thread_is_caught_in_its_own_function as fn() as usize;
        let counts = Counts::from([((7, 1, at), 3), ((7, 2, at + 1), 1)]);
        let threads = HashMap::from([(7, (Group::Title, "render".to_owned()))]);
        write(&path, &counts, &threads, 4, Duration::from_millis(1234)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[..4],
            [
                "larp-profile,1",
                "period_us,2000",
                "visits,4",
                "elapsed_ms,1234"
            ]
        );
        let mine = lines
            .iter()
            .filter(|l| l.starts_with("module,") && l.ends_with(&exe))
            .map(|l| l.split(',').collect::<Vec<_>>())
            .next()
            .expect("this test's executable among the modules");
        let base = usize::from_str_radix(mine[1], 16).unwrap();
        let size = usize::from_str_radix(mine[2], 16).unwrap();
        assert!((base..base + size).contains(&at));
        assert_ne!(mine[3], "0", "link time");
        assert!(lines.contains(&"thread,7,title,render"));
        assert!(lines.contains(&format!("sample,7,1,{at:x},3").as_str()));
        assert!(lines.contains(&format!("sample,7,-,{:x},1", at + 1).as_str()));
    }
}
