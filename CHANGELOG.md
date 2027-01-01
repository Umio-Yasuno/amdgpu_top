# Changelog
## Unreleased
 * add KFD stat
 * add `--keep-active` option
 * add `AGT_NO_PC` env var
 * support `AGT_DARK_THEME_MODE` and `AGT_LIGHT_THEME_MODE` env vars
 * support `AGT_TUI_HIDE_FDINFO` env var
 * support `drm_{total,shared,resident,purgeable}_{cpu,vram,gtt}` fdinfo keys
 * improve proc_info
 * display process name with invalid UTF-8
 * fix GpuActivity for VanGogh APU
 * clear GpuActivity to None during d3hot migration
 * remove `AGT_NO_DROP` env var
 * add `device_keep_active` field to AppAmdgpuTop
    * prevent spikes caused by monitoring when rendering the GUI mode on a dGPU
 * disable dynamic_no_pc when device_keep_active is true
 * remove dump pp_table mode
 * deprecate JSON FIFO mode
 * remove AppImage build
 * update libdrm_amdgpu_sys
 * update dependencies
 * add CONTRIBUTING.md
 * add README.md for libamdgpu_top
 * fix KfdStat GPU detection
 * accept "true" as well as "1" for boolean env vars
 * remove fd field from DevicePath

### XDNA
 * add max clock and max tops info
 * skip XDNA device if fdinfo is not supported (#158, #162)
 * support `drm-engine-amdxdna_accel_driver` fdinfo key
 * remove fd field from DevicePath

### TUI
 * add KFD view
 * display NPU stat using NpuMetrics
 * display XDNA NPU max clock and max tops info
 * add `--tui-default-color` option
 * add `--tui-custom-color` option (#173)
 * display the custom color error message in a dialog
 * trim key-value string for custom color
 * minor improve Color::parse error message
 * remove avg_activity from gpu_metrics_v3_x
 * merge amdgpu_top-tui.desktop into amdgpu_top.desktop (#174)

### SMI
 * add KFD view
 * add NPU info
 * add VDDNB (SoC Voltage)
 * update GTT label

### GUI
 * add Kfd stat
 * add XDNA NPU max clock and max tops info
 * use arc_swap crate
 * update eframe, wgpu, egui_plot

### JSON
 * add Kfd stat
 * add timestamp with jiff (RFC 3339, ISO 8601) (#164)
 * fix average_ipu_writes
 * add comment for compatibility

## 0.11.5 (2026-05-19)
 * fix fd leak (#163)
 * update libdrm_amdgpu_sys

### TUI
 * change the background color in dark mode

### JSON
 * fix average_dram_writes (#161)

## 0.11.4 (2026-04-23)
 * fix memory leak of pre_proc_usage_map
 * remove pre proc usage from the hashmap if the process has already exited, or if ids_count is 0
 * improve FdInfoStat::{get_cpu_time,get_proc_usage}
 * fix compared values for fdinfo sorting
 * remove duplicate read for power_cap
 * update dependencies

### TUI
 * fix the case of selected device is suspended
 * use GTT sort when VRAM sort type is selected on APU

### GUI
 * update plot data in data thread

## 0.11.3 (2026-03-30)
 * support `--json` with `-p` option
 * update firmware info

### XDNA
 * add get_xdna_resource_info
 * update bindings

### TUI
 * specify 24-bit color (#151)

### GUI
 * double the CPU plot height when APU has 8 or more cores (#155)

### JSON
 * add NpuMetrics
 * update GpuMetrics for gpu_metrics_v3_0 and XDNA NPU

## 0.11.2 (2026-02-05)
 * update dependencies

## 0.11.1 (2026-02-05)
 * add `--single-gui` option
 * persist GUI mode
 * fix gfx and media activity for Strix Point, Krackan Point and Strix Halo (#139)
 * improve cpu usage calculation
 * update kfd process detection logic
 * improve to_d3hot check logic (#142)
 * apply input power workaround for SMU v13.0.5 to Granite Ridge only
 * add support for vcn_busy_percent sysfs
 * impl has_vcn, has_vcn_unified and has_vpe for AppDeviceInfo
 * add `max_od_gpu_clk` and `max_od_mem_clk` to AppDeviceInfo
 * update EXCLUDE_PROC_NAMES
 * add default feature

### TUI
 * print throttle_residency_* for gpu_metrics_v3_0
 * count 0x3000 or later as full-width char
 * fix xdna fdinfo header

### GUI
 * persist main tab and info tab
 * use `GpuMetrics::get_throttle_status_info`
 * use `max_od_gpu_clk` and `max_od_mem_clk` for Sensors plot
 * update VCLK/DCLK plot
 * print throttle_residency_* for gpu_metrics_v3_0

## 0.11.0 (2025-09-02)
 * fix Appstream metainfo by @malfisya
 * fix the process to get gpu_metrics when resuming from suspended state
 * stop monitoring when no VRAM-using processes are found
 * fix getting sensors when resuming monitoring
 * stop reading PC (GRBM, GRBM2) for RDNA 4 dGPU when no VRAM-using processes are found
 * add exclude process names (`amdgpu_top`, `steamwebhelper`) for no_process_using_vram
 * add memory_vendor to AppDeviceInfo
 * fix DevicePath::init when libdrm_amdgpu is None (#133)
 * fix combination of `--single/--single-gpu` and `--pci` options (#134)
 * reorder the device path list if a device is specified in the options
 * add support for FCLK (Fabric Clock) DPM
 * update vram usage when pre-dropping device handle
 * update logic for dropping device handle
 * add supports_gpu_metrics field to AppDeviceInfo
 * fix get_rocm_version for TheRock
 * remove dependency on anyhow

### XDNA
 * update bindings for 32bit targets

### TUI
 * do not display average_socket_power if gpu_metrics_v3_0
 * clear gpu_metrics_view when metrics is None
 * check stapm_limit and current_stapm_limit

### SMI
 * print the suspended state
 * print PCI power state
 * set FdInfoSortType::GTT when the device is APU
 * print junction temp instead of edge temp, if junction temp is available
 * add memory temp.
 * remove ECC status
 * update layout for the suspending device

### GUI
 * do not display average_socket_power if gpu_metrics_v3_0
 * add tab_gui mode
 * set striped to side panel

### JSON
 * add some info to json_info dump (#137)
