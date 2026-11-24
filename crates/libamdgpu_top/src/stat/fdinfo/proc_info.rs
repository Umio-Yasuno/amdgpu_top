use std::io::Read;
use std::fs;
use std::sync::Arc;
use std::time::Duration;
use std::path::{Path, PathBuf};
use crate::DevicePath;

#[derive(Debug, Default, Clone)]
pub struct ProcInfo {
    pub pid: i32,
    pub name: Arc<String>,
    pub fds: Vec<i32>,
    pub is_kfd_proc: bool,
}

fn get_fds<T: AsRef<Path>>(fd_list: fs::ReadDir, fd_dir_path: &mut PathBuf, device_path: &[T]) -> (Vec<i32>, bool) {
    let mut fds: Vec<i32> = Vec::with_capacity(16);
    let mut is_kfd_proc = false;

    for dir_entry in fd_list {
        let Ok(dir_entry) = dir_entry else { continue };
        let fd = dir_entry.file_name();
        let link = {
            fd_dir_path.push(&fd);
            let Ok(link) = fs::read_link(&fd_dir_path) else {
                fd_dir_path.pop();
                continue
            };
            fd_dir_path.pop();
            link
        };

        // e.g. "/dev/dri/renderD128" or "/dev/dri/card0"
        if device_path.iter().any(|path| link == path.as_ref()){
            let Some(fd) = fd.to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
            fds.push(fd);
        }

        if !is_kfd_proc && &link == "/dev/kfd" {
            is_kfd_proc = true;
        }
    }

    (fds, is_kfd_proc)
}

pub fn get_process_list() -> Vec<i32> {
    const SYSTEMD_CMDLINE: &[&[u8]] = &[ b"/lib/systemd", b"/usr/lib/systemd" ];

    let Ok(proc_dir) = fs::read_dir("/proc") else { return Vec::new() };
    let mut proc_list: Vec<i32> = Vec::with_capacity(128);
    let mut buf_cmdline_path = PathBuf::with_capacity(32);

    fn filter_proc(dir_entry: fs::DirEntry, buf_cmdline_path: &mut PathBuf) -> Option<i32> {
        let mut buf_cmdline = [0u8; 16];
        let pid = dir_entry.file_name().to_str()?.parse::<i32>().ok()?;
        if pid == 1 { return None } // init process, systemd

        if !dir_entry.metadata().ok()?.is_dir() {
            return None;
        }

        // filter systemd processes from fdinfo target
        // gnome-shell share the AMDGPU driver context with systemd processes
        {
            buf_cmdline_path.push(pid.to_string());
            buf_cmdline_path.push("cmdline");
            let Ok(mut f) = fs::File::open(&buf_cmdline_path) else {
                buf_cmdline_path.pop(); // pid
                buf_cmdline_path.pop(); // "cmdline"

                return None;
            };
            let _ = f.read_exact(&mut buf_cmdline);
            buf_cmdline_path.pop(); // pid
            buf_cmdline_path.pop(); // "cmdline"

            if SYSTEMD_CMDLINE.iter().any(|path| buf_cmdline.starts_with(path)) {
                return None;
            }
        }

        Some(pid)
    }

    buf_cmdline_path.push("/proc");

    for dir_entry in proc_dir {
        let Ok(dir_entry) = dir_entry else { continue };
        if let Some(pid) = filter_proc(dir_entry, &mut buf_cmdline_path) {
            proc_list.push(pid);
        }
    }

    proc_list
}

pub fn update_index_by_all_proc<T: AsRef<Path>>(
    vec_info: &mut Vec<ProcInfo>,
    device_path: &[T],
    all_proc: &[i32],
) {
    vec_info.clear();

    let mut buf_path = PathBuf::with_capacity(32);
    let mut buf_name = Vec::with_capacity(16);

    for p in all_proc {
        buf_path.clear();
        buf_name.clear();

        let pid = *p;

        buf_path.push("/proc");
        buf_path.push(pid.to_string());
        buf_path.push("fd/");

        let Ok(fd_list) = fs::read_dir(&buf_path) else { continue };
        let (fds, is_kfd_proc) = get_fds(fd_list, &mut buf_path, device_path);

        if fds.is_empty() && !is_kfd_proc { continue }

        buf_path.pop(); // "fd/"
        buf_path.push("comm");

        // Maximum 16 characters
        // https://www.kernel.org/doc/html/latest/filesystems/proc.html#proc-pid-comm-proc-pid-task-tid-comm
        let Ok(mut f) = fs::File::open(&buf_path) else { continue };
        if f.read_to_end(&mut buf_name).is_err() { continue };
        let mut name = String::from_utf8_lossy_owned(buf_name.clone());
        name.pop(); // trim '\n'
        // "�" -> "　"
        let name = name.replace("\u{FFFD}", "\u{3000}");
        let name = Arc::new(name);

        vec_info.push(ProcInfo { pid, name, fds, is_kfd_proc });
    }
}

/*
pub fn update_index(vec_info: &mut Vec<ProcInfo>, device_path: &DevicePath) {
    let paths = if device_path.is_amdgpu() {
        vec![&device_path.render, &device_path.card]
    } else {
        vec![&device_path.accel]
    };
    update_index_by_all_proc(
        vec_info,
        &paths,
        &get_process_list(),
    );
}
*/

pub fn spawn_update_index_thread(
    device_paths: Vec<DevicePath>,
    interval: u64,
) {
    let mut buf_index: Vec<ProcInfo> = Vec::new();
    let interval = Duration::from_secs(interval);

    std::thread::spawn(move || loop {
        let all_proc = get_process_list();

        for device_path in &device_paths {
            let paths: &[&PathBuf] = if device_path.is_amdgpu() {
                &[&device_path.render, &device_path.card]
            } else {
                &[&device_path.accel]
            };

            update_index_by_all_proc(
                &mut buf_index,
                paths,
                &all_proc,
            );

            let lock = device_path.arc_proc_index.lock();
            if let Ok(mut index) = lock {
                std::mem::swap(&mut *index, &mut buf_index);
            }
        }

        std::thread::sleep(interval);
    });
}

// Calculate usage (%) from previous and current usage (ns)
pub fn diff_usage(pre_usage_ns: i64, cur_usage_ns: i64, interval: &Duration) -> i64 {
    let diff_ns = if pre_usage_ns == 0 || cur_usage_ns < pre_usage_ns {
        return 0;
    } else {
        cur_usage_ns.saturating_sub(pre_usage_ns) as u128
    };

    (diff_ns * 100)
        .checked_div(interval.as_nanos())
        .unwrap_or(0) as i64
}
