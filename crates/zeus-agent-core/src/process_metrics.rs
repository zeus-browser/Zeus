use serde_json::Value;
use zeus_core::TelemetrySource;

pub struct WindowsProcessTreeSource {
    pub root_pid: u32,
}

impl WindowsProcessTreeSource {
    pub fn new(root_pid: u32) -> Self {
        Self { root_pid }
    }
}

impl TelemetrySource for WindowsProcessTreeSource {
    fn name(&self) -> &'static str {
        "windows_process_tree"
    }

    fn sample(&self) -> Result<Value, String> {
        #[cfg(windows)]
        { native::sample(self.root_pid) }
        #[cfg(not(windows))]
        { Err("Windows process metrics unavailable".into()) }
    }
}

#[cfg(windows)]
mod native {
    use serde_json::{Value, json};
    use std::{
        collections::{HashMap, HashSet},
        ffi::c_void,
    };
    use windows::Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES, FILETIME, HANDLE},
        System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
    };

    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *const u16,
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process_handle: HANDLE,
            process_information_class: u32,
            process_information: *mut c_void,
            process_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }

    struct OwnedHandle(HANDLE);

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            // SAFETY: only successful, uniquely owned snapshot/process handles enter this wrapper.
            unsafe { let _ = CloseHandle(self.0); }
        }
    }

    fn millis(t: FILETIME) -> u64 {
        ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) / 10_000
    }

    fn read_cmdline(process: HANDLE) -> Option<String> {
        // ProcessCommandLineInformation = 60 (Windows 8.1+): returns UNICODE_STRING + UTF-16 payload.
        const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
        let mut buf = vec![0u8; 8192];
        let mut ret_len = 0u32;
        // SAFETY: `buf` is uniquely owned and `ret_len` is valid for writes.
        let status = unsafe {
            NtQueryInformationProcess(
                process,
                PROCESS_COMMAND_LINE_INFORMATION,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len() as u32,
                &mut ret_len,
            )
        };
        if status != 0 || (ret_len as usize) < size_of::<UnicodeString>() {
            return None;
        }
        // SAFETY: `buf` is at least `size_of::<UnicodeString>()` bytes long.
        let us = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<UnicodeString>()) };
        let byte_len = usize::from(us.length);
        if us.buffer.is_null() || byte_len == 0 || !byte_len.is_multiple_of(2) {
            return None;
        }
        let start = us.buffer as usize;
        let base = buf.as_ptr() as usize;
        let end = base + buf.len();
        if start < base || start.checked_add(byte_len).is_none_or(|e| e > end) {
            return None;
        }
        let offset = start - base;
        let words: Vec<u16> = buf[offset..offset + byte_len]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Some(String::from_utf16_lossy(&words))
    }

    pub(super) fn classify_webview2_cmdline(cmdline: &str) -> (&'static str, Option<&'static str>) {
        let mut role = "webview2-browser";
        let mut sub_type = None;
        for token in cmdline.split_whitespace() {
            if let Some(val) = token.strip_prefix("--type=") {
                role = match val.trim_matches('"') {
                    "renderer" => "renderer",
                    "gpu-process" => "gpu-process",
                    "utility" => "utility",
                    "crashpad-handler" => "crashpad",
                    "ppapi" | "plugin" => "plugin",
                    _ => "webview2-other",
                };
            } else if let Some(val) = token.strip_prefix("--utility-sub-type=") {
                let lower = val.trim_matches('"').to_ascii_lowercase();
                sub_type = if lower.contains("network") {
                    Some("network")
                } else if lower.contains("audio") {
                    Some("audio")
                } else if lower.contains("storage") {
                    Some("storage")
                } else if lower.contains("video") || lower.contains("media") {
                    Some("media")
                } else {
                    Some("other")
                };
            }
        }
        (role, sub_type)
    }

    fn read_pid(pid: u32, parent_pid: u32, name: &str, root: u32) -> Value {
        let is_wv2 = name.eq_ignore_ascii_case("msedgewebview2.exe");
        let default_role = if pid == root {
            "browser"
        } else if is_wv2 {
            "webview2"
        } else {
            "child"
        };
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        let mut times = [FILETIME::default(); 4];
        let [start, end, kernel, user] = &mut times;
        let mut handles = 0;
        // SAFETY: the handle stays live throughout all reads. Output buffers are sized
        // for the corresponding Win32 structs and are used only after successful calls.
        unsafe {
            let Ok(raw) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) else {
                return json!({
                    "pid": pid, "parent_pid": parent_pid, "name": name, "role": default_role,
                    "observed": false
                });
            };
            let process = OwnedHandle(raw);
            let (role, utility_sub_type) = if is_wv2 {
                read_cmdline(process.0)
                    .map(|cmd| classify_webview2_cmdline(&cmd))
                    .unwrap_or((default_role, None))
            } else {
                (default_role, None)
            };
            let memory_ok = GetProcessMemoryInfo(process.0, &mut mem, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).is_ok();
            let time_ok = GetProcessTimes(process.0, start, end, kernel, user).is_ok();
            let count = GetProcessHandleCount(process.0, &mut handles).is_ok().then_some(handles);
            let mut row = json!({
                "pid": pid, "parent_pid": parent_pid, "name": name, "role": role, "observed": true,
                "working_set_bytes": memory_ok.then_some(mem.WorkingSetSize),
                "private_bytes": memory_ok.then_some(mem.PagefileUsage),
                "kernel_ms": time_ok.then(|| millis(*kernel)),
                "user_ms": time_ok.then(|| millis(*user)),
                "handles": count,
            });
            if let Some(sub) = utility_sub_type {
                row["utility_sub_type"] = json!(sub);
            }
            row
        }
    }

    pub fn sample(root: u32) -> Result<Value, String> {
        let mut children = HashMap::<u32, Vec<u32>>::new();
        let mut meta = HashMap::<u32, (u32, String)>::new();
        let mut found = false;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: snapshot remains owned during enumeration and entry has the required size.
        unsafe {
            let snapshot = OwnedHandle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                .map_err(|err| err.to_string())?);
            Process32FirstW(snapshot.0, &mut entry).map_err(|err| err.to_string())?;
            loop {
                found |= entry.th32ProcessID == root;
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..end]);
                meta.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe));
                children.entry(entry.th32ParentProcessID).or_default().push(entry.th32ProcessID);
                if let Err(err) = Process32NextW(snapshot.0, &mut entry) {
                    if err.code() != ERROR_NO_MORE_FILES.to_hresult() {
                        return Err(err.to_string());
                    }
                    break;
                }
            }
        }
        if !found || root == 0 {
            return Err("Root process unavailable".into());
        }
        let mut pending = vec![root];
        let mut seen = HashSet::new();
        let mut processes = Vec::new();
        while let Some(pid) = pending.pop() {
            if seen.insert(pid) {
                let (parent_pid, name) = meta
                    .get(&pid)
                    .map(|(p, n)| (*p, n.as_str()))
                    .unwrap_or((0, "unknown"));
                processes.push(read_pid(pid, parent_pid, name, root));
                pending.extend(children.remove(&pid).unwrap_or_default());
            }
        }
        let total = |key: &str| processes.iter().filter_map(|p| p[key].as_u64()).reduce(u64::saturating_add);
        Ok(json!({
            "root_pid": root, "process_count": processes.len(),
            "total_working_set_bytes": total("working_set_bytes"),
            "total_private_bytes": total("private_bytes"),
            "total_handles": total("handles"),
            "processes": processes,
        }))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::native::classify_webview2_cmdline;

    #[test]
    fn classifies_webview2_subprocess_roles() {
        assert_eq!(
            classify_webview2_cmdline("msedgewebview2.exe --embedded-browser-webview=1"),
            ("webview2-browser", None)
        );
        assert_eq!(
            classify_webview2_cmdline("msedgewebview2.exe --type=renderer --lang=ja"),
            ("renderer", None)
        );
        assert_eq!(
            classify_webview2_cmdline("msedgewebview2.exe --type=gpu-process --gpu-preferences=x"),
            ("gpu-process", None)
        );
        assert_eq!(
            classify_webview2_cmdline(
                "msedgewebview2.exe --type=utility --utility-sub-type=network.mojom.NetworkService"
            ),
            ("utility", Some("network"))
        );
        assert_eq!(
            classify_webview2_cmdline(
                "msedgewebview2.exe --type=utility --utility-sub-type=audio.mojom.AudioService"
            ),
            ("utility", Some("audio"))
        );
    }
}
