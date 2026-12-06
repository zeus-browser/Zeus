use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::{ERROR_NO_MORE_FILES, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessHandleCount, GetProcessIoCounters, GetProcessTimes, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

const MAX_CHILD_ROWS: usize = 32;

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn process_times(process: HANDLE) -> Option<(FILETIME, FILETIME, FILETIME)> {
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: Callers keep the process handle live. The outputs are independent.
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }
        .ok()
        .map(|()| (created, kernel, user))
}

pub fn zeus_native_process_started_epoch_ms() -> Option<u64> {
    const UNIX_EPOCH_FILETIME: u64 = 116_444_736_000_000_000;
    // SAFETY: The current process pseudo-handle needs no close.
    let (created, _, _) = process_times(unsafe { GetCurrentProcess() })?;
    ticks(created)
        .checked_sub(UNIX_EPOCH_FILETIME)
        .map(|ticks| ticks / 10_000)
}

pub fn zeus_native_process_uptime_ms() -> Option<u64> {
    // SAFETY: The current process pseudo-handle needs no close.
    let (created, _, _) = process_times(unsafe { GetCurrentProcess() })?;
    // SAFETY: This reads the system clock into a FILETIME returned by value.
    ticks(unsafe { GetSystemTimeAsFileTime() })
        .checked_sub(ticks(created))
        .map(|elapsed| elapsed / 10_000)
}

fn memory_counters(process: HANDLE) -> Option<PROCESS_MEMORY_COUNTERS_EX> {
    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: The handle is live. The extended struct has the base struct's
    // C layout prefix, and cb specifies the full buffer.
    unsafe { K32GetProcessMemoryInfo(process, std::ptr::from_mut(&mut memory).cast(), memory.cb) }
        .as_bool()
        .then_some(memory)
}

fn handle_count(process: HANDLE) -> Option<u32> {
    let mut count = 0;
    // SAFETY: The handle is live and count is a writable output.
    unsafe { GetProcessHandleCount(process, &mut count) }.ok()?;
    Some(count)
}

fn process_snapshot() -> Option<Vec<PROCESSENTRY32W>> {
    // SAFETY: The snapshot is process-only. A successful handle transfers ownership.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    // SAFETY: This is the only owner of the returned handle.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
    let handle = HANDLE(snapshot.as_raw_handle());
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: The snapshot remains open and the output struct carries its size.
    unsafe { Process32FirstW(handle, &mut entry) }.ok()?;
    let mut entries = Vec::new();
    loop {
        entries.push(entry);
        // SAFETY: Same handle and output buffer as above.
        if let Err(error) = unsafe { Process32NextW(handle, &mut entry) } {
            return (error.code() == ERROR_NO_MORE_FILES.to_hresult()).then_some(entries);
        }
    }
}

fn descendants(entries: &[PROCESSENTRY32W], root: u32) -> Vec<&PROCESSENTRY32W> {
    let mut by_parent = BTreeMap::<_, Vec<_>>::new();
    for entry in entries.iter().filter(|entry| entry.th32ProcessID != root) {
        by_parent
            .entry(entry.th32ParentProcessID)
            .or_default()
            .push(entry);
    }
    let mut result = by_parent.remove(&root).unwrap_or_default();
    let mut index = 0;
    while let Some(entry) = result.get(index) {
        result.extend(by_parent.remove(&entry.th32ProcessID).into_iter().flatten());
        index += 1;
    }
    result
}

fn open_child(pid: u32) -> Option<OwnedHandle> {
    // SAFETY: The requested rights permit only limited queries on a
    // non-inheritable process handle.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: This is the only owner of the returned handle.
    Some(unsafe { OwnedHandle::from_raw_handle(process.0) })
}

fn child_metrics(
    entries: &[PROCESSENTRY32W],
    root: u32,
    root_created: u64,
    snapshot_finished: u64,
) -> (Value, Value) {
    let mut rows = Vec::new();
    let mut total_count = 0;
    let mut accessible_count = 0;
    let (mut working_set, mut private_bytes, mut threads) = (Some(0), Some(0), Some(0));
    let mut lineage = BTreeMap::from([(root, root_created)]);
    for entry in descendants(entries, root) {
        let Some(&parent_created) = lineage.get(&entry.th32ParentProcessID) else {
            continue;
        };
        let process = open_child(entry.th32ProcessID);
        let handle = process.as_ref().map(|owned| HANDLE(owned.as_raw_handle()));
        let times = handle.and_then(process_times);
        // Reject stale ancestry when a recorded child predates its current
        // parent. Suppress counters when a PID was reused after the snapshot.
        let created = times.map(|(created, _, _)| ticks(created));
        if created.is_some_and(|created| created < parent_created) {
            continue;
        }
        let created = created.filter(|&created| created <= snapshot_finished);
        let handle = handle.filter(|_| created.is_some());
        lineage.insert(entry.th32ProcessID, created.unwrap_or(parent_created));
        let memory = handle.and_then(memory_counters);
        let thread_count = handle.map(|_| entry.cntThreads);
        total_count += 1;
        accessible_count += usize::from(handle.is_some());
        working_set = add_counter(working_set, memory.map(|m| m.WorkingSetSize as u64));
        private_bytes = add_counter(private_bytes, memory.map(|m| m.PrivateUsage as u64));
        threads = add_counter(threads, thread_count.map(u64::from));
        if rows.len() < MAX_CHILD_ROWS {
            let name = entry
                .szExeFile
                .split(|&unit| unit == 0)
                .next()
                .unwrap_or_default();
            rows.push(json!({
                "pid": entry.th32ProcessID,
                "parent_pid": entry.th32ParentProcessID,
                "exe_name": String::from_utf16_lossy(name),
                "thread_count": thread_count,
                "working_set_bytes": memory.map(|m| m.WorkingSetSize),
                "private_bytes": memory.map(|m| m.PrivateUsage),
                "cpu_user_ms": handle.zip(times).map(|(_, (_, _, user))| ticks(user) / 10_000),
                "cpu_kernel_ms": handle.zip(times).map(|(_, (_, kernel, _))| ticks(kernel) / 10_000),
                "handle_count": handle.and_then(handle_count),
                "accessible": handle.is_some(),
            }));
        }
    }
    (
        json!(rows),
        json!({
            "total_count": total_count,
            "accessible_count": accessible_count,
            "total_working_set_bytes": working_set,
            "total_private_bytes": private_bytes,
            "total_threads": threads,
        }),
    )
}

fn add_counter(total: Option<u64>, value: Option<u64>) -> Option<u64> {
    total?.checked_add(value?)
}

pub fn zeus_native_process_metrics() -> Value {
    // SAFETY: The current process pseudo-handle needs no close.
    let process = unsafe { GetCurrentProcess() };
    let pid = std::process::id();
    let memory = memory_counters(process);
    let cpu = process_times(process);
    let handles = handle_count(process);
    let mut io = Default::default();
    // SAFETY: The pseudo-handle is valid and io is a writable IO_COUNTERS.
    let io = unsafe { GetProcessIoCounters(process, &mut io) }
        .ok()
        .map(|()| io);
    let snapshot = process_snapshot();
    // SAFETY: Reads the system clock into a FILETIME returned by value.
    let snapshot_finished = ticks(unsafe { GetSystemTimeAsFileTime() });
    let main_threads = snapshot.as_ref().and_then(|entries| {
        entries
            .iter()
            .find(|entry| entry.th32ProcessID == pid)
            .map(|entry| entry.cntThreads)
    });
    let (children, summary) = snapshot
        .as_ref()
        .zip(cpu)
        .map_or((Value::Null, Value::Null), |(entries, (created, _, _))| {
            child_metrics(entries, pid, ticks(created), snapshot_finished)
        });
    let available = memory.is_some()
        || cpu.is_some()
        || handles.is_some()
        || main_threads.is_some()
        || io.is_some();
    json!({
        "pid": pid,
        "working_set_bytes": memory.map(|m| m.WorkingSetSize),
        "private_bytes": memory.map(|m| m.PrivateUsage),
        "pagefile_bytes": memory.map(|m| m.PagefileUsage),
        "cpu_user_ms": cpu.map(|(_, _, user)| ticks(user) / 10_000),
        "cpu_kernel_ms": cpu.map(|(_, kernel, _)| ticks(kernel) / 10_000),
        "handle_count": handles,
        "thread_count": main_threads,
        "io_read_bytes": io.map(|io| io.ReadTransferCount),
        "io_write_bytes": io.map(|io| io.WriteTransferCount),
        "child_processes": children,
        "child_process_summary": summary,
        "available": available,
        "status": if available { "available" } else { "unsupported" },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeus_developer_process_tree_selects_descendants_and_excludes_unrelated_processes() {
        let entries =
            [(3, 2), (4, 90), (2, 1), (1, 3), (5, 1)].map(|(pid, parent)| PROCESSENTRY32W {
                th32ProcessID: pid,
                th32ParentProcessID: parent,
                ..Default::default()
            });
        let pids: Vec<_> = descendants(&entries, 1)
            .into_iter()
            .map(|entry| entry.th32ProcessID)
            .collect();
        assert_eq!(pids, [2, 5, 3]);
    }

    #[test]
    fn zeus_developer_process_metrics_preserve_nulls_when_a_child_cannot_be_opened() {
        let root = std::process::id();
        // OpenProcess refuses PID zero. The synthetic snapshot exercises the
        // same read path as a sandboxed or exited child, without creating one.
        let unavailable = PROCESSENTRY32W {
            th32ProcessID: 0,
            th32ParentProcessID: root,
            cntThreads: 9,
            ..Default::default()
        };
        let (rows, summary) = child_metrics(&[unavailable], root, 0, u64::MAX);
        assert_eq!(rows[0]["accessible"], false);
        for key in [
            "working_set_bytes",
            "private_bytes",
            "thread_count",
            "cpu_user_ms",
            "cpu_kernel_ms",
            "handle_count",
        ] {
            assert!(rows[0][key].is_null(), "{key}");
        }
        assert_eq!(
            summary,
            json!({
                "total_count":1,"accessible_count":0,"total_working_set_bytes":null,
                "total_private_bytes":null,"total_threads":null
            })
        );
        let (rows, summary) = child_metrics(&[], root, 0, u64::MAX);
        assert_eq!(rows, json!([]));
        assert_eq!(summary["total_threads"], 0);
    }
}
