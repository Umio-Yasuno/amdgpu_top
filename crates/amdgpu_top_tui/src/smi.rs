use std::fmt::Write;
use cursive::align::HAlign;
use cursive::view::{Nameable, Scrollable};
use cursive::views::{HideableView, LinearLayout, TextContent, TextView, Panel};

use libamdgpu_top::AMDGPU::MetricsInfo;
use libamdgpu_top::{stat, DevicePath, Sampling, UiArgs, GetNpuMetrics};
use stat::{GfxoffMonitor, GfxoffStatus, FdInfoSortType, KfdStat};

use crate::{Text, AppTextView};

const GPU_NAME_LEN: usize = 25;
const LINE_LEN: usize = 150;
const THR_LEN: usize = 57;
const PROC_TITLE: &str = "Processes";

use libamdgpu_top::app::AppAmdgpuTop;

struct SmiApp {
    app_amdgpu_top: AppAmdgpuTop,
    index: usize,
    gfxoff_monitor: Option<GfxoffMonitor>,
    fdinfo_view: AppTextView,
    kfd_view: AppTextView,
    info_text: Text,
}

impl SmiApp {
    fn info_header() -> TextView {
        let text = format!(concat!(
            "GPU {name:<name_len$} {pad:10}|{pci:<16}|{vram:^18}|\n",
            "SCLK    MCLK    VDDGFX  Power           | GFX% UMC%Media%|{gtt:^18}|\n",
            "GPU/MEM_T  {fan:<7} {thr:<THR_LEN$}|"
            ),
            name = "Name",
            name_len = GPU_NAME_LEN,
            pci = " PCI Bus",
            vram = "VRAM Usage",
            gtt = " GTT (RAM) Usage",
            pad = "",
            fan = "Fan",
            thr = "Throttle_Status",
            THR_LEN = THR_LEN,
        );

        TextView::new(text).no_wrap()
    }

    fn update_info_text(&mut self) -> Result<(), std::fmt::Error> {
        let sensors = self.app_amdgpu_top.stat.sensors.as_ref();
        self.info_text.clear();

        writeln!(
            self.info_text.buf,
            "#{i:<2} [{name:GPU_NAME_LEN$}]({gfx_ver:>7})| {pci}   |{vu:6}/{vt:6} MiB |",
            i = self.index,
            name = self.app_amdgpu_top.device_info.marketing_name
                .get(..GPU_NAME_LEN)
                .unwrap_or_else(|| &self.app_amdgpu_top.device_info.marketing_name),
            gfx_ver = match &self.app_amdgpu_top.device_info.gfx_target_version {
                Some(ver) => &ver,
                None => "",
            },
            pci = self.app_amdgpu_top.device_info.pci_bus,
            vu = self.app_amdgpu_top.stat.vram_usage.0.vram.heap_usage >> 20,
            vt = self.app_amdgpu_top.stat.vram_usage.0.vram.total_heap_size >> 20,
        )?;

        if let Some(sclk) = sensors.and_then(|s| s.sclk) {
            write!(self.info_text.buf, "{sclk:4}MHz ")?;
        } else {
            write!(self.info_text.buf, "____MHz ")?;
        }
        if let Some(mclk) = sensors.and_then(|s| s.mclk) {
            write!(self.info_text.buf, "{mclk:4}MHz ")?;
        } else {
            write!(self.info_text.buf, "____MHz ")?;
        }

        if let Some(vddgfx) = sensors.and_then(|s| s.vddgfx) {
            write!(self.info_text.buf, "{vddgfx:4}mV ")?;
        } else {
            write!(self.info_text.buf, "____mV ")?;
        }

        match (
            sensors.and_then(|s| s.any_hwmon_power()),
            sensors.and_then(|s| s.power_cap.as_ref()),
        ) {
            (Some(power), Some(cap)) =>
                write!(self.info_text.buf, " {:>3}/{:>3}W ", power.value, cap.current)?,
            (Some(power), None) => write!(self.info_text.buf, " {:>3}/___W ", power.value)?,
            _ => write!(self.info_text.buf, " ___/___W ")?,
        }

        if let Some(ref mut gfxoff_monitor) = self.gfxoff_monitor {
            let _ = gfxoff_monitor.update();

            match gfxoff_monitor.status {
                GfxoffStatus::InGFXOFF => write!(self.info_text.buf, "GFXOFF |")?,
                _ => write!(self.info_text.buf, "       |")?,
            }
        } else {
            write!(self.info_text.buf, "       |")?;
        }

        for usage in [
            self.app_amdgpu_top.stat.activity.gfx,
            self.app_amdgpu_top.stat.activity.umc,
            self.app_amdgpu_top.stat.activity.media,
        ] {
            if let Some(usage) = usage {
                write!(self.info_text.buf, " {usage:>3}%")?;
            } else {
                write!(self.info_text.buf, " ___%")?;
            }
        }

        writeln!(
            self.info_text.buf,
            " |{gu:>6}/{gt:>6} MiB |",
            gu = self.app_amdgpu_top.stat.vram_usage.0.gtt.heap_usage >> 20,
            gt = self.app_amdgpu_top.stat.vram_usage.0.gtt.total_heap_size >> 20,
        )?;

        if let Some(temp) = sensors.and_then(|s| s.junction_temp.as_ref().or(s.edge_temp.as_ref())) {
            if let Some(mem_temp) = sensors.and_then(|s| s.memory_temp.as_ref()) {
                write!(self.info_text.buf, "{:>3}C/{:>3}C", temp.current, mem_temp.current)?;
            } else {
                write!(self.info_text.buf, "{:>3}C/___C", temp.current)?;
            }
        } else {
            write!(self.info_text.buf, "___C/___C")?;
        }

        if let Some(fan_rpm) = sensors.and_then(|s| s.fan_rpm) {
            write!(self.info_text.buf, "  {fan_rpm:4}RPM ")?;
        } else {
            write!(self.info_text.buf, "  ____RPM ")?;
        }

        let gpu_metrics = self.app_amdgpu_top.stat.metrics.as_ref();

        if let Some(thr) = gpu_metrics.and_then(|m| m.get_throttle_status_info()) {
            let thr = format!("{:?}", thr.get_all_throttler());
            write!(
                self.info_text.buf,
                "{:<THR_LEN$}|",
                thr.get(..THR_LEN).unwrap_or_else(|| &thr)
            )?;
        } else {
            let pci_power_state = if sensors.is_some_and(|s| s.is_idle) {
                sensors.and_then(|sensors| sensors.pci_power_state.as_ref())
            } else {
                None
            };
            let s = if let Some(s) = pci_power_state {
                &format!("N/A ({s})")
            } else {
                "N/A"
            };

            write!(self.info_text.buf, "{s:<THR_LEN$}|")?;
        }

        // CPU/APU Info
        if self.app_amdgpu_top.device_info.is_apu && let Some(sensors) = sensors {
            writeln!(self.info_text.buf)?;

            if let Some(vddnb) = sensors.vddnb {
                write!(self.info_text.buf, " VDDNB:{:>4}mV", vddnb)?;
            } else {
                write!(self.info_text.buf, " VDDNB:____mV")?;
            }

            if let Some(tctl) = sensors.tctl {
                write!(self.info_text.buf, " Tctl:{:>3}C", tctl / 1000)?;
            } else {
                write!(self.info_text.buf, " Tctl:___C")?;
            }

            sensors.print_all_cpu_core_cur_freq(
                &mut self.info_text.buf,
                " CPU freq (100MHz)",
                true,
            )?;
        }

        let xdna_device_path = self.app_amdgpu_top.xdna_device_path.as_ref();
        let xdna_res_info = self.app_amdgpu_top.xdna_resouce_info.as_ref();
        let npu_metrics = gpu_metrics.and_then(|m| m.get_npu_metrics());

        // NPU Info
        if let (
            Some(xdna_device_path),
            Some(xdna_res_info),
            Some(npu_metrics),
        ) = (
            xdna_device_path,
            xdna_res_info,
            npu_metrics,
        ) {
            writeln!(self.info_text.buf)?;
            write!(
                self.info_text.buf,
                " NPU: [{}] {}TOPS {:4}/{:4}MHz {:5}mW",
                xdna_device_path.device_name,
                xdna_res_info.npu_tops_max,
                npu_metrics.npuclk_freq,
                xdna_res_info.npu_clk_max,
                npu_metrics.npu_power,
            )?;

            write!(self.info_text.buf, " [")?;

            for busy in npu_metrics.npu_busy.iter() {
                write!(self.info_text.buf, "{busy:3}%,")?;
            }

            let _ = self.info_text.buf.pop(); // remove ','
            write!(self.info_text.buf, "]")?;
        }

        self.info_text.set();

        Ok(())
    }

    fn update(&mut self, sample: &Sampling) {
        self.app_amdgpu_top.update(sample.to_duration());

        let _ = self.fdinfo_view.print_fdinfo(
            &mut self.app_amdgpu_top.stat.fdinfo,
            if self.app_amdgpu_top.device_info.is_apu {
                FdInfoSortType::GTT
            } else {
                FdInfoSortType::default()
            },
            false,
        );

        if let Some(kfd_stat) = &self.app_amdgpu_top.kfd_stat {
            let _ = self.kfd_view.print_kfd_stat(kfd_stat);
        }

        let _ = self.update_info_text();
        self.fdinfo_view.text.set();
        self.kfd_view.text.set();
    }
}

struct SuspendedSmiApp {
    device_path: DevicePath,
    kfd_stat: Option<KfdStat>,
    index: usize,
    fdinfo_view: AppTextView,
    kfd_view: AppTextView,
    info_text: Text,
}

impl SuspendedSmiApp {
    fn new(device_path: DevicePath, index: usize) -> Self {
        let mut info_text: Text = Default::default();

        let _ = writeln!(
            info_text.buf,
            "#{index:<2} [{name:<GPU_NAME_LEN$}]         | {pci}   | Suspended        |",
            name = device_path.device_name,
            pci = device_path.pci,
        );

        info_text.set();

        let kfd_stat = KfdStat::from_device_path(&device_path);

        Self {
            device_path,
            kfd_stat,
            index,
            fdinfo_view: Default::default(),
            kfd_view: Default::default(),
            info_text,
        }
    }

    fn info_text(&mut self) -> TextView {
        TextView::new_with_content(self.info_text.content.clone()).no_wrap()
    }

    fn device_title(&self) -> String {
        format!("#{:<2} {}", self.index, self.device_path.device_name)
    }

    fn fdinfo_panel(&self) -> Panel<TextView> {
        let text = TextView::new_with_content(self.fdinfo_view.text.content.clone()).no_wrap();
        Panel::new(text)
            .title("fdinfo")
            .title_position(HAlign::Left)
    }

    fn kfd_panel(&self, kfd_stat: &KfdStat) -> Panel<TextView> {
        let text = TextView::new_with_content(self.kfd_view.text.content.clone()).no_wrap();
        Panel::new(text)
            .title(format!(
                "KFD - gpu_id: {} - {}CU",
                kfd_stat.gpu_id,
                kfd_stat.cu_count,
            ))
            .title_position(HAlign::Left)
    }

    fn to_smi_app(&self) -> Option<SmiApp> {
        let amdgpu_dev = self.device_path.init().ok()?;
        let app_amdgpu_top = AppAmdgpuTop::new(amdgpu_dev, self.device_path.clone(), &Default::default())?;
        let gfxoff_monitor = GfxoffMonitor::new(self.device_path.pci).ok();

        Some(SmiApp {
            app_amdgpu_top,
            index: self.index,
            gfxoff_monitor,
            fdinfo_view: self.fdinfo_view.clone(),
            kfd_view: self.kfd_view.clone(),
            info_text: self.info_text.clone(),
        })
    }
}

pub fn run_smi(
    title: &str,
    UiArgs {
        device_path_list,
        update_process_index,
        ..
    }: UiArgs,
) {
    let sample = Sampling::low();
    let mut vec_app: Vec<SmiApp> = Vec::with_capacity(device_path_list.len());
    let mut sus_app_devices: Vec<_> = device_path_list
        .iter()
        .enumerate()
        .map(|(i, device_path)| SuspendedSmiApp::new(device_path.clone(), i))
        .collect();

    let mut siv = cursive::default();
    {
        let mut layout = LinearLayout::vertical().child(TextView::new(title));
        let line = TextContent::new(format!("{:->LINE_LEN$}", ""));
        {
            let mut info = LinearLayout::vertical()
                .child(SmiApp::info_header())
                .child(TextView::new_with_content(line.clone()).no_wrap());
            for sus_app in sus_app_devices.iter_mut() {
                info.add_child(sus_app.info_text());
                info.add_child(TextView::new_with_content(line.clone()).no_wrap());
            }
            info.remove_child(info.len()-1);
            layout.add_child(Panel::new(info));
        }
        {
            let mut proc = LinearLayout::vertical();
            for sus_app in sus_app_devices.iter_mut() {
                let mut device_proc = LinearLayout::vertical();
                device_proc.add_child(sus_app.fdinfo_panel());

                if let Some(kfd_stat) = &sus_app.kfd_stat {
                    device_proc.add_child(sus_app.kfd_panel(kfd_stat));
                }

                let p = Panel::new(device_proc)
                    .title(sus_app.device_title())
                    .title_position(HAlign::Left);
                proc.add_child(p);
            }
            let h = HideableView::new(proc).with_name(PROC_TITLE);
            layout.add_child(Panel::new(h).title(PROC_TITLE).title_position(HAlign::Left));
        }
        layout.add_child(TextView::new("\n(p)rocesses (q)uit"));

        siv.add_fullscreen_layer(
            layout
                .scrollable()
                .scroll_y(true)
        );
    }

    {
        let device_paths: Vec<DevicePath> = device_path_list.to_vec();
        stat::spawn_update_index_thread(device_paths, update_process_index);
    }

    siv.add_global_callback('q', cursive::Cursive::quit);
    siv.add_global_callback('p', |s| {
        s.call_on_name(PROC_TITLE, |view: &mut HideableView<LinearLayout>| {
            view.set_visible(!view.is_visible());
        });
    });
    siv.set_theme(cursive::theme::Theme::terminal_default());

    let cb_sink = siv.cb_sink().clone();

    {
        extract_active_devices(&mut vec_app, &mut sus_app_devices);

        for app in vec_app.iter_mut() {
            app.update(&sample);
        }
    }

    const N: u32 = 10;
    let interval = sample.to_duration(); // 1s
    let interval = interval / N;

    std::thread::spawn(move || loop {
        for app in vec_app.iter_mut() {
            app.app_amdgpu_top.update_kfd_stat();
        }

        for _ in 0..N {
            for app in vec_app.iter_mut() {
                app.app_amdgpu_top.update_kfd_proc_cu_occupancy();
            }

            std::thread::sleep(interval);
        }

        for app in vec_app.iter_mut() {
            app.app_amdgpu_top.calc_kfd_cu_occupancy_percent();
            app.update(&sample);
        }

        extract_active_devices(&mut vec_app, &mut sus_app_devices);

        cb_sink.send(Box::new(cursive::Cursive::noop)).unwrap();
    });

    siv.run();
}

fn extract_active_devices(vec_app: &mut Vec<SmiApp>, sus_app_devices: &mut Vec<SuspendedSmiApp>) {
    sus_app_devices.retain(|sus_app| {
        let is_active = sus_app.device_path.check_if_device_is_active();

        if is_active {
            let Some(smi_app) = sus_app.to_smi_app() else { return true };
            vec_app.push(smi_app);
        }

        !is_active
    });
}
