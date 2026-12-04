use serde_json::{json, Value};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessHandleCount, GetProcessTimes,
};

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn process_times() -> Option<(FILETIME, FILETIME, FILETIME)> {
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: The pseudo-handle needs no close. Each output points to its own FILETIME.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .ok()
    .map(|()| (created, kernel, user))
}

pub fn zeus_native_process_started_epoch_ms() -> Option<u64> {
    const UNIX_EPOCH_FILETIME: u64 = 116_444_736_000_000_000;
    let (created, _, _) = process_times()?;
    ticks(created)
        .checked_sub(UNIX_EPOCH_FILETIME)
        .map(|ticks| ticks / 10_000)
}

pub fn zeus_native_process_uptime_ms() -> Option<u64> {
    let (created, _, _) = process_times()?;
    // SAFETY: This reads the system clock into a FILETIME returned by value.
    ticks(unsafe { GetSystemTimeAsFileTime() })
        .checked_sub(ticks(created))
        .map(|elapsed| elapsed / 10_000)
}

pub fn zeus_native_process_metrics() -> Value {
    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    let mut handles = 0;
    // SAFETY: The pseudo-handle is valid for these synchronous queries. The extended
    // struct has the base struct's C layout prefix and cb specifies the full buffer.
    let (memory_ok, handle_count) = unsafe {
        let process = GetCurrentProcess();
        (
            K32GetProcessMemoryInfo(process, std::ptr::from_mut(&mut memory).cast(), memory.cb)
                .as_bool(),
            GetProcessHandleCount(process, &mut handles)
                .ok()
                .map(|()| handles),
        )
    };
    let cpu = process_times();
    let available = memory_ok || cpu.is_some() || handle_count.is_some();
    json!({
        "pid": std::process::id(),
        "working_set_bytes": memory_ok.then_some(memory.WorkingSetSize),
        "private_bytes": memory_ok.then_some(memory.PrivateUsage),
        "pagefile_bytes": memory_ok.then_some(memory.PagefileUsage),
        "cpu_user_ms": cpu.map(|(_, _, user)| ticks(user) / 10_000),
        "cpu_kernel_ms": cpu.map(|(_, kernel, _)| ticks(kernel) / 10_000),
        "handle_count": handle_count,
        "available": available,
        "status": if available { "available" } else { "unsupported" },
    })
}
