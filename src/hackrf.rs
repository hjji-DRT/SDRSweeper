use std::f32::consts::PI;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, ControlIn, ControlOut, ControlType, In, Recipient};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

#[cfg(not(target_os = "android"))]
const HACKRF_VID: u16 = 0x1d50;
#[cfg(not(target_os = "android"))]
const HACKRF_PIDS: [u16; 3] = [0x6089, 0x604b, 0xcc15];

const REQ_SET_TRANSCEIVER_MODE: u8 = 1;
const REQ_SAMPLE_RATE_SET: u8 = 6;
const REQ_BASEBAND_FILTER_BW_SET: u8 = 7;
const REQ_BOARD_ID_READ: u8 = 14;
const REQ_VERSION_STRING_READ: u8 = 15;
const REQ_AMP_ENABLE: u8 = 17;
const REQ_BOARD_PARTID_SERIALNO_READ: u8 = 18;
const REQ_SET_LNA_GAIN: u8 = 19;
const REQ_SET_VGA_GAIN: u8 = 20;
const REQ_ANTENNA_ENABLE: u8 = 23;
const REQ_INIT_SWEEP: u8 = 26;

const MODE_OFF: u16 = 0;
const MODE_RX_SWEEP: u16 = 5;

const SAMPLE_RATE_HZ: u32 = 20_000_000;
const BASEBAND_FILTER_BW_HZ: u32 = 15_000_000;
const INTERLEAVED_OFFSET_HZ: u32 = 7_500_000;
const SWEEP_STYLE_INTERLEAVED: u8 = 1;

const BYTES_PER_BLOCK: usize = 16_384;
const BLOCKS_PER_TRANSFER: usize = 16;
const TRANSFER_BUFFER_SIZE: usize = BYTES_PER_BLOCK * BLOCKS_PER_TRANSFER;
const NUM_INFLIGHT_TRANSFERS: usize = 8;

const MAX_DISPLAY_BINS: usize = 2048;

#[cfg(target_os = "android")]
static ANDROID_USB_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

#[cfg(target_os = "android")]
pub fn set_android_usb_fd(fd: i32) {
    ANDROID_USB_FD.store(fd, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(target_os = "android")]
pub fn clear_android_usb_fd() {
    ANDROID_USB_FD.store(-1, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(not(target_os = "android"))]
fn open_hackrf_device() -> Result<nusb::Device, String> {
    let dev_info = nusb::list_devices()
        .wait()
        .map_err(|e| format!("USB scan error: {}", e))?
        .find(|d| d.vendor_id() == HACKRF_VID && HACKRF_PIDS.contains(&d.product_id()))
        .ok_or_else(|| String::from("HackRF One not detected on USB"))?;

    dev_info
        .open()
        .wait()
        .map_err(|e| format!("USB open error: {}", e))
}

#[cfg(target_os = "android")]
fn open_hackrf_device() -> Result<nusb::Device, String> {
    use std::os::fd::{FromRawFd, OwnedFd};

    let fd = ANDROID_USB_FD.load(std::sync::atomic::Ordering::SeqCst);
    if fd < 0 {
        return Err(String::from("Waiting for HackRF One USB OTG permission"));
    }

    let dup_fd = unsafe { libc::dup(fd) };
    if dup_fd < 0 {
        return Err(String::from("Failed to duplicate Android USB fd"));
    }

    let owned = unsafe { OwnedFd::from_raw_fd(dup_fd) };
    nusb::Device::from_fd(owned)
        .wait()
        .map_err(|e| format!("Android USB from_fd error: {}", e))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMode {
    AutoHackRf,
    PlutoSdrStock,
    PlutoSdrExtended,
    Simulator,
}

impl SourceMode {
    pub const ALL: [SourceMode; 4] = [
        SourceMode::AutoHackRf,
        SourceMode::PlutoSdrStock,
        SourceMode::PlutoSdrExtended,
        SourceMode::Simulator,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SourceMode::AutoHackRf => "HackRF One (USB 1M - 6G)",
            SourceMode::PlutoSdrStock => "PlutoSDR (기본 325M - 3.8G)",
            SourceMode::PlutoSdrExtended => "PlutoSDR (확장 70M - 6G)",
            SourceMode::Simulator => "Synthetic Signal (Demo)",
        }
    }

    pub fn is_pluto(self) -> bool {
        matches!(self, SourceMode::PlutoSdrStock | SourceMode::PlutoSdrExtended)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SweepConfig {
    pub source_mode: SourceMode,
    pub start_mhz: f64,
    pub stop_mhz: f64,
    pub lna_gain_db: u32,
    pub vga_gain_db: u32,
    pub rf_amp_enable: bool,
    pub bias_tee_enable: bool,
    pub pluto_host: String,
    pub pluto_gain_db: i32,
    pub fft_size: usize,
    pub paused: bool,
}

impl Default for SweepConfig {
    fn default() -> Self {
        Self {
            source_mode: SourceMode::AutoHackRf,
            start_mhz: 5645.0,
            stop_mhz: 5945.0,
            lna_gain_db: 24,
            vga_gain_db: 24,
            rf_amp_enable: false,
            bias_tee_enable: false,
            pluto_host: String::from("192.168.2.1"),
            pluto_gain_db: 40,
            fft_size: 1024,
            paused: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceStatus {
    pub connected: bool,
    pub using_simulator: bool,
    pub device_name: String,
    pub firmware_version: String,
    pub serial_short: String,
    pub status_text: String,
    pub sweeps_per_sec: f32,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self {
            connected: false,
            using_simulator: false,
            device_name: String::from("Searching..."),
            firmware_version: String::from("-"),
            serial_short: String::from("-"),
            status_text: String::from("Initializing SDR engine"),
            sweeps_per_sec: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SweepFrame {
    pub start_mhz: f64,
    pub stop_mhz: f64,
    pub bins_db: Vec<f32>,
    pub rbw_khz: f64,
}

pub struct SdrEngineHandle {
    config_tx: Sender<SweepConfig>,
    frame_rx: Receiver<SweepFrame>,
    pub status: Arc<Mutex<DeviceStatus>>,
}

impl SdrEngineHandle {
    pub fn spawn(initial_config: SweepConfig, ctx: eframe::egui::Context) -> Self {
        let (config_tx, config_rx) = mpsc::channel::<SweepConfig>();
        let (frame_tx, frame_rx) = mpsc::channel::<SweepFrame>();
        let status = Arc::new(Mutex::new(DeviceStatus::default()));
        let status_clone = Arc::clone(&status);

        thread::Builder::new()
            .name("sdr-sweeper-worker".to_string())
            .spawn(move || {
                worker_loop(initial_config, config_rx, frame_tx, status_clone, ctx);
            })
            .expect("failed to spawn SDR worker thread");

        Self {
            config_tx,
            frame_rx,
            status,
        }
    }

    pub fn update_config(&self, config: SweepConfig) {
        let _ = self.config_tx.send(config);
    }

    pub fn poll_latest_frame(&self) -> Option<SweepFrame> {
        let mut latest = None;
        while let Ok(frame) = self.frame_rx.try_recv() {
            latest = Some(frame);
        }
        latest
    }
}

fn worker_loop(
    mut cfg: SweepConfig,
    config_rx: Receiver<SweepConfig>,
    frame_tx: Sender<SweepFrame>,
    status: Arc<Mutex<DeviceStatus>>,
    ctx: eframe::egui::Context,
) {
    let mut planner = FftPlanner::<f32>::new();
    let mut sim_phase: f64 = 0.0;

    loop {
        while let Ok(new_cfg) = config_rx.try_recv() {
            cfg = new_cfg;
        }

        if cfg.paused {
            update_status_field(&status, |s| {
                s.status_text = String::from("Paused");
                s.sweeps_per_sec = 0.0;
            });
            thread::sleep(Duration::from_millis(40));
            continue;
        }

        match cfg.source_mode {
            SourceMode::Simulator => {
                update_status_field(&status, |s| {
                    s.connected = false;
                    s.using_simulator = true;
                    s.device_name = String::from("Synthetic RF Generator");
                    s.firmware_version = String::from("SIM-1.0");
                    s.serial_short = String::from("VIRTUAL");
                    s.status_text = String::from("Running synthetic sweep");
                });
                run_simulator_step(&cfg, &mut sim_phase, &frame_tx, &status, &ctx);
                thread::sleep(Duration::from_millis(33));
            }
            SourceMode::PlutoSdrStock | SourceMode::PlutoSdrExtended => {
                match crate::pluto::run_pluto_session(
                    &mut cfg,
                    &config_rx,
                    &frame_tx,
                    &status,
                    &ctx,
                    &mut planner,
                ) {
                    Ok(()) => {}
                    Err(err_msg) => {
                        update_status_field(&status, |s| {
                            s.connected = false;
                            s.using_simulator = false;
                            s.device_name = String::from("PlutoSDR (Not Ready)");
                            s.status_text = format!("Pluto wait: {}", err_msg);
                            s.sweeps_per_sec = 0.0;
                        });
                        for _ in 0..20 {
                            match config_rx.try_recv() {
                                Ok(new_cfg) => {
                                    cfg = new_cfg;
                                    break;
                                }
                                Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(50)),
                                Err(TryRecvError::Disconnected) => return,
                            }
                        }
                    }
                }
            }
            SourceMode::AutoHackRf => {
                match run_hackrf_session(&mut cfg, &config_rx, &frame_tx, &status, &ctx, &mut planner)
                {
                    Ok(()) => {}
                    Err(err_msg) => {
                        update_status_field(&status, |s| {
                            s.connected = false;
                            s.using_simulator = false;
                            s.device_name = String::from("HackRF One (Not Ready)");
                            s.status_text = format!("USB wait: {}", err_msg);
                            s.sweeps_per_sec = 0.0;
                        });
                        // Sleep briefly before retrying USB discovery, while remaining responsive to UI changes
                        for _ in 0..15 {
                            match config_rx.try_recv() {
                                Ok(new_cfg) => {
                                    cfg = new_cfg;
                                    break;
                                }
                                Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(50)),
                                Err(TryRecvError::Disconnected) => return,
                            }
                        }
                    }
                }
            }
        }
    }
}

fn update_status_field<F: FnOnce(&mut DeviceStatus)>(status: &Arc<Mutex<DeviceStatus>>, f: F) {
    if let Ok(mut guard) = status.lock() {
        f(&mut guard);
    }
}

fn control_out(
    iface: &nusb::Interface,
    request: u8,
    value: u16,
    index: u16,
    data: &[u8],
) -> Result<(), String> {
    iface
        .control_out(
            ControlOut {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request,
                value,
                index,
                data,
            },
            Duration::from_millis(500),
        )
        .wait()
        .map_err(|e| format!("control_out(req={}) failed: {}", request, e))
}

fn control_in(
    iface: &nusb::Interface,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
) -> Result<Vec<u8>, String> {
    iface
        .control_in(
            ControlIn {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request,
                value,
                index,
                length,
            },
            Duration::from_millis(500),
        )
        .wait()
        .map_err(|e| format!("control_in(req={}) failed: {}", request, e))
}

fn compute_hw_bounds_mhz(start_mhz: f64, stop_mhz: f64) -> (u16, u16) {
    let s = start_mhz.clamp(1.0, 5999.0);
    let e = stop_mhz.clamp(s + 1.0, 6000.0);

    let mut hw_start = (s.floor() as u16).clamp(1, 5980);
    let raw_stop = (e.ceil() as u16).clamp(hw_start + 1, 6000);
    let span = raw_stop - hw_start;
    let steps_20m = span.div_ceil(20).max(1);
    let mut hw_stop = hw_start.saturating_add(steps_20m * 20);
    if hw_stop > 6000 {
        hw_stop = 6000;
        hw_start = hw_stop.saturating_sub(steps_20m * 20).max(1);
        // Re-align if 6000 - hw_start is still a multiple of 20
    }
    (hw_start, hw_stop)
}

fn configure_hackrf_sweep(
    iface: &nusb::Interface,
    cfg: &SweepConfig,
    hw_start_mhz: u16,
    hw_stop_mhz: u16,
) -> Result<(), String> {
    let _ = control_out(iface, REQ_SET_TRANSCEIVER_MODE, MODE_OFF, 0, &[]);
    thread::sleep(Duration::from_millis(15));

    // Set 20 MSPS sample rate (freq_hz = 20_000_000, divider = 1)
    let mut sr_payload = [0u8; 8];
    sr_payload[0..4].copy_from_slice(&SAMPLE_RATE_HZ.to_le_bytes());
    sr_payload[4..8].copy_from_slice(&1u32.to_le_bytes());
    control_out(iface, REQ_SAMPLE_RATE_SET, 0, 0, &sr_payload)?;

    // Set 15 MHz baseband filter bandwidth
    let bw_low = (BASEBAND_FILTER_BW_HZ & 0xffff) as u16;
    let bw_high = ((BASEBAND_FILTER_BW_HZ >> 16) & 0xffff) as u16;
    control_out(iface, REQ_BASEBAND_FILTER_BW_SET, bw_low, bw_high, &[])?;

    // Set LNA (0..40 step 8) and VGA (0..62 step 2) gains
    let lna = (cfg.lna_gain_db.min(40) & !0x07) as u16;
    let vga = (cfg.vga_gain_db.min(62) & !0x01) as u16;
    let _ = control_in(iface, REQ_SET_LNA_GAIN, 0, lna, 1)?;
    let _ = control_in(iface, REQ_SET_VGA_GAIN, 0, vga, 1)?;

    // RF Amp and Bias-T
    control_out(
        iface,
        REQ_AMP_ENABLE,
        if cfg.rf_amp_enable { 1 } else { 0 },
        0,
        &[],
    )?;
    control_out(
        iface,
        REQ_ANTENNA_ENABLE,
        if cfg.bias_tee_enable { 1 } else { 0 },
        0,
        &[],
    )?;

    // Pack HACKRF_VENDOR_REQUEST_INIT_SWEEP payload
    let mut sweep_data = [0u8; 13];
    sweep_data[0..4].copy_from_slice(&SAMPLE_RATE_HZ.to_le_bytes());
    sweep_data[4..8].copy_from_slice(&INTERLEAVED_OFFSET_HZ.to_le_bytes());
    sweep_data[8] = SWEEP_STYLE_INTERLEAVED;
    sweep_data[9..11].copy_from_slice(&hw_start_mhz.to_le_bytes());
    sweep_data[11..13].copy_from_slice(&hw_stop_mhz.to_le_bytes());

    let num_bytes = BYTES_PER_BLOCK as u32;
    control_out(
        iface,
        REQ_INIT_SWEEP,
        (num_bytes & 0xffff) as u16,
        ((num_bytes >> 16) & 0xffff) as u16,
        &sweep_data,
    )?;

    // Enter RX_SWEEP transceiver mode
    control_out(iface, REQ_SET_TRANSCEIVER_MODE, MODE_RX_SWEEP, 0, &[])?;
    Ok(())
}

fn read_device_metadata(iface: &nusb::Interface) -> (String, String, String) {
    let board_name = match control_in(iface, REQ_BOARD_ID_READ, 0, 0, 1) {
        Ok(b) if !b.is_empty() => match b[0] {
            2 => "HackRF One",
            1 => "Jawbreaker",
            3 => "rad1o",
            4 => "HackRF Pro",
            _ => "HackRF Device",
        },
        _ => "HackRF One",
    };

    let fw_version = match control_in(iface, REQ_VERSION_STRING_READ, 0, 0, 128) {
        Ok(bytes) => {
            let clean: Vec<u8> = bytes.into_iter().take_while(|&c| c != 0).collect();
            String::from_utf8_lossy(&clean).trim().to_string()
        }
        Err(_) => String::from("Unknown"),
    };

    let serial_short = match control_in(iface, REQ_BOARD_PARTID_SERIALNO_READ, 0, 0, 24) {
        Ok(bytes) if bytes.len() >= 24 => {
            let s2 = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
            let s3 = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
            format!("{:08x}{:08x}", s2, s3)
        }
        _ => String::from("-"),
    };

    (board_name.to_string(), fw_version, serial_short)
}

pub fn probe_hackrf_once() -> Result<String, String> {
    let device = open_hackrf_device()?;

    let iface = device
        .claim_interface(0)
        .wait()
        .map_err(|e| format!("Interface 0 claim error: {}", e))?;

    let (board_name, fw_ver, serial_short) = read_device_metadata(&iface);
    let cfg = SweepConfig::default();
    let (hw_start, hw_stop) = compute_hw_bounds_mhz(cfg.start_mhz, cfg.stop_mhz);
    configure_hackrf_sweep(&iface, &cfg, hw_start, hw_stop)?;

    let mut ep_in = iface
        .endpoint::<Bulk, In>(0x81)
        .map_err(|e| format!("Bulk endpoint 0x81 error: {}", e))?;
    ep_in.submit(Buffer::new(TRANSFER_BUFFER_SIZE));

    let completion = ep_in
        .wait_next_complete(Duration::from_millis(1000))
        .ok_or_else(|| String::from("Timeout waiting for HackRF sweep packets"))?;

    let _ = control_out(&iface, REQ_SET_TRANSCEIVER_MODE, MODE_OFF, 0, &[]);

    if let Err(e) = completion.status {
        return Err(format!("Bulk transfer error: {}", e));
    }

    let data: &[u8] = &completion.buffer;
    let mut valid_blocks = 0usize;
    let mut first_freq_mhz = 0.0f64;
    for block in data.chunks_exact(BYTES_PER_BLOCK) {
        if block[0] == 0x7F && block[1] == 0x7F {
            let hz = u64::from_le_bytes([
                block[2], block[3], block[4], block[5], block[6], block[7], block[8], block[9],
            ]);
            if valid_blocks == 0 {
                first_freq_mhz = hz as f64 / 1_000_000.0;
            }
            valid_blocks += 1;
        }
    }

    Ok(format!(
        "Device: {} | FW: {} | Serial: {} | Transfer: {} bytes | Valid 0x7F7F sweep blocks: {} (first block {:.1} MHz)",
        board_name,
        fw_ver,
        serial_short,
        data.len(),
        valid_blocks,
        first_freq_mhz
    ))
}

fn run_hackrf_session(
    cfg: &mut SweepConfig,
    config_rx: &Receiver<SweepConfig>,
    frame_tx: &Sender<SweepFrame>,
    status: &Arc<Mutex<DeviceStatus>>,
    ctx: &eframe::egui::Context,
    planner: &mut FftPlanner<f32>,
) -> Result<(), String> {
    let device = open_hackrf_device()?;

    let iface = device
        .claim_interface(0)
        .wait()
        .map_err(|e| format!("Interface 0 busy or blocked: {}", e))?;

    let (board_name, fw_ver, serial_short) = read_device_metadata(&iface);

    loop {
        if cfg.paused || cfg.source_mode != SourceMode::AutoHackRf {
            let _ = control_out(&iface, REQ_SET_TRANSCEIVER_MODE, MODE_OFF, 0, &[]);
            return Ok(());
        }

        let fft_size = cfg.fft_size.clamp(256, 4096).next_power_of_two();
        let (hw_start_mhz, hw_stop_mhz) = compute_hw_bounds_mhz(cfg.start_mhz, cfg.stop_mhz);
        configure_hackrf_sweep(&iface, cfg, hw_start_mhz, hw_stop_mhz)?;

        update_status_field(status, |s| {
            s.connected = true;
            s.using_simulator = false;
            s.device_name = board_name.clone();
            s.firmware_version = fw_ver.clone();
            s.serial_short = serial_short.clone();
            s.status_text = format!("Streaming {} - {} MHz", hw_start_mhz, hw_stop_mhz);
        });
        ctx.request_repaint();

        let mut ep_in = iface
            .endpoint::<Bulk, In>(0x81)
            .map_err(|e| format!("Bulk endpoint 0x81 error: {}", e))?;

        for _ in 0..NUM_INFLIGHT_TRANSFERS {
            ep_in.submit(Buffer::new(TRANSFER_BUFFER_SIZE));
        }

        let fft = planner.plan_fft_forward(fft_size);
        let window = build_hann_window(fft_size);
        let norm_scale = 2.0 / (fft_size as f32 * 128.0);
        let mut fft_buf = vec![Complex::<f32>::new(0.0, 0.0); fft_size];
        let mut pwr_buf = vec![-110.0f32; fft_size];

        let quarter_bins = fft_size / 4; // 5 MHz slice
        let num_5m_slices = ((hw_stop_mhz - hw_start_mhz) as usize) / 5;
        let total_hw_bins = num_5m_slices * quarter_bins;
        let mut spectrum_db = vec![-105.0f32; total_hw_bins.max(quarter_bins)];
        let mut slice_seen = vec![false; num_5m_slices.max(1)];

        let hw_start_hz = (hw_start_mhz as u64) * 1_000_000;
        let rbw_khz = (SAMPLE_RATE_HZ as f64 / fft_size as f64) / 1000.0;

        let mut last_emit = Instant::now();
        let mut rate_timer = Instant::now();
        let mut sweep_counter: u32 = 0;
        let mut any_data_filled = false;
        let mut need_reconfig = false;

        while !need_reconfig {
            while let Ok(new_cfg) = config_rx.try_recv() {
                if new_cfg != *cfg {
                    *cfg = new_cfg;
                    need_reconfig = true;
                }
            }
            if need_reconfig {
                break;
            }

            let completion = match ep_in.wait_next_complete(Duration::from_millis(600)) {
                Some(c) => c,
                None => {
                    let _ = control_out(&iface, REQ_SET_TRANSCEIVER_MODE, MODE_OFF, 0, &[]);
                    return Err(String::from("Sweep USB transfer timeout"));
                }
            };

            if let Err(e) = completion.status {
                let _ = control_out(&iface, REQ_SET_TRANSCEIVER_MODE, MODE_OFF, 0, &[]);
                return Err(format!("USB bulk error: {}", e));
            }

            let data: &[u8] = &completion.buffer;
            for block in data.chunks_exact(BYTES_PER_BLOCK) {
                if block[0] != 0x7F || block[1] != 0x7F {
                    continue;
                }

                let freq_hz = u64::from_le_bytes([
                    block[2], block[3], block[4], block[5], block[6], block[7], block[8], block[9],
                ]);

                // New sweep pass started at hw_start_hz
                if freq_hz == hw_start_hz && any_data_filled {
                    sweep_counter += 1;
                    if last_emit.elapsed() >= Duration::from_millis(22) {
                        let cropped = extract_display_bins(
                            &spectrum_db,
                            hw_start_mhz as f64,
                            hw_stop_mhz as f64,
                            cfg.start_mhz,
                            cfg.stop_mhz,
                        );
                        let _ = frame_tx.send(SweepFrame {
                            start_mhz: cfg.start_mhz,
                            stop_mhz: cfg.stop_mhz,
                            bins_db: cropped,
                            rbw_khz,
                        });
                        ctx.request_repaint();
                        last_emit = Instant::now();
                    }
                    slice_seen.fill(false);
                }

                let iq_bytes = &block[10..];
                compute_block_power_db(
                    iq_bytes,
                    fft_size,
                    &window,
                    norm_scale,
                    fft.as_ref(),
                    &mut fft_buf,
                    &mut pwr_buf,
                );

                if freq_hz >= hw_start_hz {
                    let offset_mhz = ((freq_hz - hw_start_hz) / 1_000_000) as usize;
                    let slice_low = offset_mhz / 5;
                    let slice_high = (offset_mhz + 10) / 5;

                    let low_src_start = (1 + (fft_size * 5) / 8).min(fft_size - quarter_bins);
                    let high_src_start = (1 + fft_size / 8).min(fft_size - quarter_bins);

                    if slice_low < num_5m_slices {
                        let dst = slice_low * quarter_bins;
                        spectrum_db[dst..dst + quarter_bins]
                            .copy_from_slice(&pwr_buf[low_src_start..low_src_start + quarter_bins]);
                        slice_seen[slice_low] = true;
                        any_data_filled = true;
                    }

                    if slice_high < num_5m_slices {
                        let dst = slice_high * quarter_bins;
                        spectrum_db[dst..dst + quarter_bins].copy_from_slice(
                            &pwr_buf[high_src_start..high_src_start + quarter_bins],
                        );
                        slice_seen[slice_high] = true;
                        any_data_filled = true;
                    }
                }
            }

            // Also emit partial progressive updates during very wide (e.g. 1-6000 MHz) sweeps
            if any_data_filled && last_emit.elapsed() >= Duration::from_millis(60) {
                let cropped = extract_display_bins(
                    &spectrum_db,
                    hw_start_mhz as f64,
                    hw_stop_mhz as f64,
                    cfg.start_mhz,
                    cfg.stop_mhz,
                );
                let _ = frame_tx.send(SweepFrame {
                    start_mhz: cfg.start_mhz,
                    stop_mhz: cfg.stop_mhz,
                    bins_db: cropped,
                    rbw_khz,
                });
                ctx.request_repaint();
                last_emit = Instant::now();
            }

            let elapsed = rate_timer.elapsed().as_secs_f32();
            if elapsed >= 0.5 {
                let rate = sweep_counter as f32 / elapsed;
                update_status_field(status, |s| {
                    s.sweeps_per_sec = rate;
                });
                sweep_counter = 0;
                rate_timer = Instant::now();
            }

            let mut reused = completion.buffer;
            reused.clear();
            if reused.capacity() < TRANSFER_BUFFER_SIZE {
                ep_in.submit(Buffer::new(TRANSFER_BUFFER_SIZE));
            } else {
                reused.set_requested_len(TRANSFER_BUFFER_SIZE);
                ep_in.submit(reused);
            }
        }

        ep_in.cancel_all();
        while ep_in.pending() > 0 {
            if ep_in.wait_next_complete(Duration::from_millis(50)).is_none() {
                break;
            }
        }
        let _ = control_out(&iface, REQ_SET_TRANSCEIVER_MODE, MODE_OFF, 0, &[]);
    }
}

fn build_hann_window(fft_size: usize) -> Vec<f32> {
    (0..fft_size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (fft_size as f32)).cos()))
        .collect()
}

fn compute_block_power_db(
    iq_bytes: &[u8],
    fft_size: usize,
    window: &[f32],
    norm_scale: f32,
    fft: &dyn rustfft::Fft<f32>,
    fft_buf: &mut [Complex<f32>],
    pwr_db: &mut [f32],
) {
    let available_samples = iq_bytes.len() / 2;
    if available_samples < fft_size {
        return;
    }

    // Average up to 2 non-overlapping segments inside the 8187-sample block to reduce variance
    let max_segments = (available_samples / fft_size).clamp(1, 2);
    let mut accum_lin = vec![0.0f32; fft_size];

    for seg in 0..max_segments {
        let byte_offset = seg * fft_size * 2;
        let slice = &iq_bytes[byte_offset..byte_offset + fft_size * 2];

        let mut mean_i = 0.0f32;
        let mut mean_q = 0.0f32;
        for pair in slice.chunks_exact(2) {
            mean_i += (pair[0] as i8) as f32;
            mean_q += (pair[1] as i8) as f32;
        }
        mean_i /= fft_size as f32;
        mean_q /= fft_size as f32;

        for (k, pair) in slice.chunks_exact(2).enumerate() {
            let i_val = ((pair[0] as i8) as f32 - mean_i) * window[k] * norm_scale;
            let q_val = ((pair[1] as i8) as f32 - mean_q) * window[k] * norm_scale;
            fft_buf[k] = Complex::new(i_val, q_val);
        }

        fft.process(fft_buf);

        for (k, c) in fft_buf.iter().enumerate() {
            accum_lin[k] += c.norm_sqr();
        }
    }

    let inv_seg = 1.0 / (max_segments as f32);
    for k in 0..fft_size {
        let avg_pwr = (accum_lin[k] * inv_seg).max(1.0e-11);
        pwr_db[k] = 10.0 * avg_pwr.log10();
    }
}

fn extract_display_bins(
    hw_bins: &[f32],
    hw_start_mhz: f64,
    hw_stop_mhz: f64,
    req_start_mhz: f64,
    req_stop_mhz: f64,
) -> Vec<f32> {
    if hw_bins.is_empty() || hw_stop_mhz <= hw_start_mhz {
        return vec![-100.0; 256];
    }

    let total = hw_bins.len();
    let hw_span = hw_stop_mhz - hw_start_mhz;
    let f0 = ((req_start_mhz - hw_start_mhz) / hw_span).clamp(0.0, 1.0);
    let f1 = ((req_stop_mhz - hw_start_mhz) / hw_span).clamp(f0, 1.0);

    let i0 = ((f0 * total as f64).floor() as usize).min(total.saturating_sub(1));
    let i1 = ((f1 * total as f64).ceil() as usize).clamp(i0 + 1, total);
    let sub = &hw_bins[i0..i1];

    if sub.len() <= MAX_DISPLAY_BINS {
        return sub.to_vec();
    }

    // Peak-preserving max-pooling so narrowband carriers remain visible on wide spans
    let mut out = Vec::with_capacity(MAX_DISPLAY_BINS);
    for col in 0..MAX_DISPLAY_BINS {
        let s = col * sub.len() / MAX_DISPLAY_BINS;
        let e = ((col + 1) * sub.len() / MAX_DISPLAY_BINS).max(s + 1).min(sub.len());
        let mut peak = f32::NEG_INFINITY;
        for &v in &sub[s..e] {
            if v > peak {
                peak = v;
            }
        }
        out.push(peak);
    }
    out
}

fn run_simulator_step(
    cfg: &SweepConfig,
    phase: &mut f64,
    frame_tx: &Sender<SweepFrame>,
    status: &Arc<Mutex<DeviceStatus>>,
    ctx: &eframe::egui::Context,
) {
    *phase += 0.08;
    let num_bins = 1024usize;
    let start = cfg.start_mhz;
    let stop = cfg.stop_mhz.max(start + 1.0);
    let span = stop - start;

    let gain_offset = ((cfg.lna_gain_db + cfg.vga_gain_db) as f32 - 48.0) * 0.25
        + if cfg.rf_amp_enable { 8.0 } else { 0.0 };

    // Deterministic pseudo-random noise + realistic RF emitters across key bands
    let emitters: [(f64, f64, f32); 11] = [
        (95.9, 0.18, -38.0),
        (107.7, 0.18, -42.0),
        (433.92, 0.25, -45.0),
        (915.0 + (*phase * 3.1).sin() * 6.0, 0.5, -44.0),
        (1575.42, 2.0, -72.0),
        (2412.0, 16.0, -46.0 + (*phase * 1.7).sin() as f32 * 5.0),
        (2437.0, 16.0, -39.0 + (*phase * 2.3).cos() as f32 * 4.0),
        (2462.0, 16.0, -52.0),
        (5220.0, 18.0, -50.0),
        (5769.0, 14.0, -34.0 + (*phase * 0.6).sin() as f32 * 1.5), // VTX R4
        (5806.0, 14.0, -47.0),                                     // VTX R5
    ];

    let mut bins = Vec::with_capacity(num_bins);
    let mut seed = ((*phase * 1000.0) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);

    for i in 0..num_bins {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let rand_u = ((seed >> 33) as f32) / (u32::MAX as f32 / 2.0) - 1.0;
        let freq = start + (i as f64 / (num_bins - 1) as f64) * span;

        let mut pwr_db = -86.0 + rand_u * 2.4 + gain_offset;
        for &(center, bw, amp_db) in &emitters {
            let dist = (freq - center).abs();
            if dist < bw * 2.5 {
                let norm = (dist / (bw * 0.5)) as f32;
                let shape = (-norm * norm * 1.4).exp();
                if shape > 0.01 {
                    let sig_db = amp_db + gain_offset + 10.0 * shape.log10() + rand_u * 1.2;
                    // Power sum in linear scale
                    let lin = 10.0f32.powf(pwr_db * 0.1) + 10.0f32.powf(sig_db * 0.1);
                    pwr_db = 10.0 * lin.log10();
                }
            }
        }
        bins.push(pwr_db.clamp(-115.0, 0.0));
    }

    let rbw_khz = (SAMPLE_RATE_HZ as f64 / cfg.fft_size.max(256) as f64) / 1000.0;
    let _ = frame_tx.send(SweepFrame {
        start_mhz: start,
        stop_mhz: stop,
        bins_db: bins,
        rbw_khz,
    });
    update_status_field(status, |s| {
        s.sweeps_per_sec = 30.0;
    });
    ctx.request_repaint();
}
