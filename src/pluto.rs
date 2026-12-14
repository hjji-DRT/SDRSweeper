use std::collections::VecDeque;
use std::f32::consts::PI;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, ControlOut, ControlType, In, Out, Recipient};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

use crate::hackrf::{DeviceStatus, SourceMode, SweepConfig, SweepFrame};

pub const PLUTO_STOCK_MIN_MHZ: f64 = 325.0;
pub const PLUTO_STOCK_MAX_MHZ: f64 = 3800.0;
pub const PLUTO_EXT_MIN_MHZ: f64 = 70.0;
pub const PLUTO_EXT_MAX_MHZ: f64 = 6000.0;

#[cfg(not(target_os = "android"))]
const PLUTO_VID: u16 = 0x0456;
#[cfg(not(target_os = "android"))]
const PLUTO_PID: u16 = 0xb673;

const IIO_USD_CMD_RESET_PIPES: u8 = 0;
const IIO_USD_CMD_OPEN_PIPE: u8 = 1;
const IIO_USD_CMD_CLOSE_PIPE: u8 = 2;

const IIOD_PORT: u16 = 30431;
const PLUTO_SAMPLE_RATE_HZ: u64 = 20_000_000;
const PLUTO_RF_BW_HZ: u64 = 12_000_000;
// Keep only the flat inner 40% (+/-4 MHz of 20 MSPS) for minimal edge roll-off and noise shaping
const PLUTO_USABLE_SPAN_MHZ: f64 = 8.0;
const PLUTO_BUF_SAMPLES: usize = 4096;
const PLUTO_BUF_BYTES: usize = PLUTO_BUF_SAMPLES * 4;
const MAX_DISPLAY_BINS: usize = 2048;

struct UsbPipeConn {
    iface: nusb::Interface,
    iface_num: u16,
    pipe_id: u16,
    ep_out: nusb::Endpoint<Bulk, Out>,
    ep_in: nusb::Endpoint<Bulk, In>,
    rx_queue: VecDeque<u8>,
}

impl UsbPipeConn {
    fn open(
        iface: nusb::Interface,
        iface_num: u16,
        pipe_id: u16,
        out_addr: u8,
        in_addr: u8,
    ) -> Result<Self, String> {
        iface
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Interface,
                    request: IIO_USD_CMD_OPEN_PIPE,
                    value: pipe_id,
                    index: iface_num,
                    data: &[],
                },
                Duration::from_millis(500),
            )
            .wait()
            .map_err(|e| format!("Pluto USB OPEN_PIPE({}) failed: {}", pipe_id, e))?;

        let ep_out = iface
            .endpoint::<Bulk, Out>(out_addr)
            .map_err(|e| format!("Pluto USB OUT ep 0x{:02x} error: {}", out_addr, e))?;
        let ep_in = iface
            .endpoint::<Bulk, In>(in_addr)
            .map_err(|e| format!("Pluto USB IN ep 0x{:02x} error: {}", in_addr, e))?;

        Ok(Self {
            iface,
            iface_num,
            pipe_id,
            ep_out,
            ep_in,
            rx_queue: VecDeque::with_capacity(32_768),
        })
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        let mut buf = Buffer::new(data.len());
        buf.extend_from_slice(data);
        self.ep_out
            .transfer_blocking(buf, Duration::from_millis(1500))
            .into_result()
            .map(|_| ())
            .map_err(|e| format!("Pluto USB bulk write error: {}", e))
    }

    fn fill_more(&mut self, min_want: usize) -> Result<(), String> {
        let req_len = min_want.clamp(512, 65_536);
        let req_len = req_len.div_ceil(512) * 512;
        let completion = self
            .ep_in
            .transfer_blocking(Buffer::new(req_len), Duration::from_millis(2000));
        let buf = completion
            .into_result()
            .map_err(|e| format!("Pluto USB bulk read error: {}", e))?;
        if buf.is_empty() {
            return Err(String::from("Pluto USB bulk read returned 0 bytes"));
        }
        self.rx_queue.extend(buf.iter().copied());
        Ok(())
    }

    fn read_line_trimmed(&mut self) -> Result<String, String> {
        let mut line = Vec::with_capacity(64);
        loop {
            if let Some(b) = self.rx_queue.pop_front() {
                if b == b'\n' {
                    break;
                }
                if b != b'\r' {
                    line.push(b);
                }
            } else {
                self.fill_more(512)?;
            }
        }
        Ok(String::from_utf8_lossy(&line).trim().to_string())
    }

    fn read_exact_bytes(&mut self, out: &mut [u8]) -> Result<(), String> {
        let mut pos = 0usize;
        while pos < out.len() {
            if self.rx_queue.is_empty() {
                self.fill_more(out.len() - pos)?;
            }
            let take = (out.len() - pos).min(self.rx_queue.len());
            for dst in &mut out[pos..pos + take] {
                *dst = self.rx_queue.pop_front().unwrap();
            }
            pos += take;
        }
        Ok(())
    }

    fn close_pipe(&self) {
        let _ = self
            .iface
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Interface,
                    request: IIO_USD_CMD_CLOSE_PIPE,
                    value: self.pipe_id,
                    index: self.iface_num,
                    data: &[],
                },
                Duration::from_millis(300),
            )
            .wait();
    }
}

impl Drop for UsbPipeConn {
    fn drop(&mut self) {
        self.close_pipe();
    }
}

enum IiodTransport {
    Tcp(BufReader<TcpStream>),
    Usb(UsbPipeConn),
}

struct IiodConn {
    transport: IiodTransport,
}

impl IiodConn {
    fn connect_tcp(host: &str) -> Result<Self, String> {
        let addr_str = if host.contains(':') {
            host.to_string()
        } else {
            format!("{}:{}", host.trim(), IIOD_PORT)
        };

        let sock_addr: SocketAddr = addr_str
            .to_socket_addrs()
            .map_err(|e| format!("Pluto address '{}' error: {}", addr_str, e))?
            .next()
            .ok_or_else(|| format!("Cannot resolve '{}'", addr_str))?;

        let stream = TcpStream::connect_timeout(&sock_addr, Duration::from_millis(1000))
            .map_err(|e| format!("Pluto TCP {} unreachable: {}", sock_addr, e))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));

        Ok(Self {
            transport: IiodTransport::Tcp(BufReader::new(stream)),
        })
    }

    fn from_usb(pipe: UsbPipeConn) -> Self {
        Self {
            transport: IiodTransport::Usb(pipe),
        }
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        match &mut self.transport {
            IiodTransport::Tcp(reader) => {
                reader
                    .get_mut()
                    .write_all(data)
                    .map_err(|e| format!("iiod write error: {}", e))?;
                reader
                    .get_mut()
                    .flush()
                    .map_err(|e| format!("iiod flush error: {}", e))
            }
            IiodTransport::Usb(usb) => usb.write_all(data),
        }
    }

    fn read_line_trimmed(&mut self) -> Result<String, String> {
        match &mut self.transport {
            IiodTransport::Tcp(reader) => {
                let mut line = String::new();
                let n = reader
                    .read_line(&mut line)
                    .map_err(|e| format!("iiod read_line error: {}", e))?;
                if n == 0 {
                    return Err(String::from("iiod connection closed"));
                }
                Ok(line.trim().to_string())
            }
            IiodTransport::Usb(usb) => usb.read_line_trimmed(),
        }
    }

    fn read_exact_bytes(&mut self, buf: &mut [u8]) -> Result<(), String> {
        match &mut self.transport {
            IiodTransport::Tcp(reader) => reader
                .read_exact(buf)
                .map_err(|e| format!("iiod read_exact error: {}", e)),
            IiodTransport::Usb(usb) => usb.read_exact_bytes(buf),
        }
    }

    fn fetch_context_xml(&mut self) -> Result<String, String> {
        self.write_all(b"PRINT\r\n")?;
        let len_line = self.read_line_trimmed()?;
        let len: usize = len_line
            .parse::<i64>()
            .map_err(|_| format!("Invalid PRINT length '{}'", len_line))
            .and_then(|v| {
                if v > 0 {
                    Ok(v as usize)
                } else {
                    Err(format!("PRINT returned {}", v))
                }
            })?;

        let mut xml_bytes = vec![0u8; len];
        self.read_exact_bytes(&mut xml_bytes)?;
        let _ = self.read_line_trimmed();
        Ok(String::from_utf8_lossy(&xml_bytes).to_string())
    }

    fn write_channel_attr(
        &mut self,
        dev_id: &str,
        dir: &str,
        chan_id: &str,
        attr: &str,
        val: &str,
    ) -> Result<(), String> {
        // iiod over USB FunctionFS reads the command line and the payload in two separate reads
        let header = format!(
            "WRITE {} {} {} {} {}\r\n",
            dev_id,
            dir,
            chan_id,
            attr,
            val.len()
        );
        self.write_all(header.as_bytes())?;
        self.write_all(val.as_bytes())?;
        let resp = self.read_line_trimmed()?;
        let code: i64 = resp
            .parse()
            .map_err(|_| format!("iiod WRITE {} unexpected reply '{}'", attr, resp))?;
        if code < 0 {
            return Err(format!("iiod WRITE {} failed (errno {})", attr, code));
        }
        Ok(())
    }

    fn open_rx_buffer(&mut self, rx_dev_id: &str, samples: usize) -> Result<(), String> {
        let cmd = format!("OPEN {} {} 00000003\r\n", rx_dev_id, samples);
        self.write_all(cmd.as_bytes())?;
        let resp = self.read_line_trimmed()?;
        let code: i64 = resp
            .parse()
            .map_err(|_| format!("iiod OPEN unexpected reply '{}'", resp))?;
        if code < 0 {
            return Err(format!("iiod OPEN {} failed (errno {})", rx_dev_id, code));
        }
        Ok(())
    }

    fn close_rx_buffer(&mut self, rx_dev_id: &str) {
        let cmd = format!("CLOSE {}\r\n", rx_dev_id);
        let _ = self.write_all(cmd.as_bytes());
        let _ = self.read_line_trimmed();
    }

    fn read_rx_buffer(&mut self, rx_dev_id: &str, out: &mut [u8]) -> Result<usize, String> {
        let cmd = format!("READBUF {} {}\r\n", rx_dev_id, out.len());
        self.write_all(cmd.as_bytes())?;
        let len_line = self.read_line_trimmed()?;
        let n: i64 = len_line
            .parse()
            .map_err(|_| format!("iiod READBUF invalid header '{}'", len_line))?;
        if n <= 0 {
            return Err(format!("iiod READBUF failed ({})", n));
        }
        let n_bytes = (n as usize).min(out.len());

        let _mask_line = self.read_line_trimmed()?;
        self.read_exact_bytes(&mut out[..n_bytes])?;
        Ok(n_bytes)
    }
}

#[cfg(not(target_os = "android"))]
fn open_pluto_usb_pipes() -> Result<(IiodConn, IiodConn, String), String> {
    let dev_info = nusb::list_devices()
        .wait()
        .map_err(|e| format!("USB scan error: {}", e))?
        .find(|d| d.vendor_id() == PLUTO_VID && d.product_id() == PLUTO_PID)
        .ok_or_else(|| String::from("PlutoSDR not found on USB"))?;

    let device = dev_info
        .open()
        .wait()
        .map_err(|e| format!("Pluto USB open error: {}", e))?;

    // Locate the vendor-specific IIO interface (class 0xFF, typically interface #5) and its Bulk endpoint pairs
    let config = device
        .active_configuration()
        .map_err(|e| format!("Pluto USB active_configuration error: {}", e))?;

    let mut iio_iface_num: Option<u8> = None;
    let mut iio_alt_setting: u8 = 0;
    let mut bulk_outs: Vec<u8> = Vec::new();
    let mut bulk_ins: Vec<u8> = Vec::new();
    let mut desc_summary = Vec::new();

    for group in config.interfaces() {
        for alt in group.alt_settings() {
            let mut outs = Vec::new();
            let mut ins = Vec::new();
            for ep in alt.endpoints() {
                if ep.transfer_type() == nusb::descriptors::TransferType::Bulk {
                    if ep.direction() == nusb::transfer::Direction::Out {
                        outs.push(ep.address());
                    } else {
                        ins.push(ep.address());
                    }
                }
            }
            desc_summary.push(format!(
                "if{}alt{}(cls=0x{:02x},out={:x?},in={:x?})",
                alt.interface_number(),
                alt.alternate_setting(),
                alt.class(),
                outs,
                ins
            ));
            if (alt.class() == 0xFF || outs.len() >= 2) && !outs.is_empty() && !ins.is_empty() {
                iio_iface_num = Some(alt.interface_number());
                iio_alt_setting = alt.alternate_setting();
                bulk_outs = outs;
                bulk_ins = ins;
            }
        }
    }

    let iface_num = iio_iface_num.ok_or_else(|| {
        format!(
            "Pluto USB IIO interface not found [{}]",
            desc_summary.join(", ")
        )
    })?;
    let iface = device
        .claim_interface(iface_num)
        .wait()
        .map_err(|e| format!("Pluto USB claim_interface({}) error: {}", iface_num, e))?;
    if iio_alt_setting != 0 {
        let _ = iface.set_alt_setting(iio_alt_setting).wait();
    }

    // Reset pipes cleanly before opening pipe 0 (control) and pipe 1 (data)
    let _ = iface
        .control_out(
            ControlOut {
                control_type: ControlType::Vendor,
                recipient: Recipient::Interface,
                request: IIO_USD_CMD_RESET_PIPES,
                value: 0,
                index: iface_num as u16,
                data: &[],
            },
            Duration::from_millis(1000),
        )
        .wait();

    let ctrl_out = bulk_outs[0];
    let ctrl_in = bulk_ins[0];
    let data_pipe_id: u16 = if bulk_outs.len() >= 2 && bulk_ins.len() >= 2 {
        1
    } else {
        0
    };
    let data_out = bulk_outs.get(1).copied().unwrap_or(ctrl_out);
    let data_in = bulk_ins.get(1).copied().unwrap_or(ctrl_in);

    let ctrl_pipe = UsbPipeConn::open(iface.clone(), iface_num as u16, 0, ctrl_out, ctrl_in)?;
    let data_pipe = if data_pipe_id == 1 {
        UsbPipeConn::open(iface, iface_num as u16, 1, data_out, data_in)?
    } else {
        return Err(String::from("Pluto USB IIO interface missing second bulk pipe"));
    };

    Ok((
        IiodConn::from_usb(ctrl_pipe),
        IiodConn::from_usb(data_pipe),
        format!("USB IIO@{}", iface_num),
    ))
}

#[cfg(target_os = "android")]
fn open_pluto_usb_pipes() -> Result<(IiodConn, IiodConn, String), String> {
    Err(String::from("Android uses TCP iiod for PlutoSDR"))
}

fn connect_pluto_pair(host: &str) -> Result<(IiodConn, IiodConn, String), String> {
    let trimmed = host.trim();
    let prefer_usb = trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("usb")
        || trimmed == "192.168.2.1"
        || trimmed == "192.168.2.1:30431";

    if prefer_usb {
        match open_pluto_usb_pipes() {
            Ok(pair) => Ok(pair),
            Err(usb_err) => {
                let tcp_host = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("usb") {
                    "192.168.2.1"
                } else {
                    trimmed
                };
                let ctrl = IiodConn::connect_tcp(tcp_host)
                    .map_err(|tcp_err| format!("USB({}), TCP({})", usb_err, tcp_err))?;
                let data = IiodConn::connect_tcp(tcp_host)?;
                Ok((ctrl, data, format!("TCP {}", tcp_host)))
            }
        }
    } else {
        match IiodConn::connect_tcp(trimmed) {
            Ok(ctrl) => {
                let data = IiodConn::connect_tcp(trimmed)?;
                Ok((ctrl, data, format!("TCP {}", trimmed)))
            }
            Err(tcp_err) => open_pluto_usb_pipes()
                .map_err(|usb_err| format!("TCP({}), USB({})", tcp_err, usb_err)),
        }
    }
}

pub fn probe_pluto_once(host: &str) -> Result<String, String> {
    let (mut ctrl, mut data_conn, transport_label) = connect_pluto_pair(host)?;
    let xml = ctrl.fetch_context_xml()?;
    let phy_id = find_iio_device_id(&xml, "ad9361-phy")
        .ok_or_else(|| String::from("ad9361-phy not found"))?;
    let rx_id = find_iio_device_id(&xml, "cf-ad9361-lpc")
        .ok_or_else(|| String::from("cf-ad9361-lpc not found"))?;
    let fw_ver = parse_firmware_tag(&xml);

    ctrl.write_channel_attr(
        &phy_id,
        "INPUT",
        "voltage0",
        "sampling_frequency",
        &PLUTO_SAMPLE_RATE_HZ.to_string(),
    )?;
    ctrl.write_channel_attr(
        &phy_id,
        "OUTPUT",
        "altvoltage0",
        "frequency",
        "2440000000",
    )?;
    data_conn.open_rx_buffer(&rx_id, PLUTO_BUF_SAMPLES)?;
    let mut iq = vec![0u8; PLUTO_BUF_BYTES];
    let n = data_conn.read_rx_buffer(&rx_id, &mut iq)?;
    data_conn.close_rx_buffer(&rx_id);

    Ok(format!(
        "Transport: {} | FW: {} | PHY: {} | RX: {} | Captured {} bytes IQ",
        transport_label, fw_ver, phy_id, rx_id, n
    ))
}

fn find_iio_device_id(xml: &str, target_name: &str) -> Option<String> {
    let needle = format!("name=\"{}\"", target_name);
    let pos = xml.find(&needle)?;
    let prefix = &xml[..pos];
    let dev_start = prefix.rfind("<device")?;
    let tag_slice = &xml[dev_start..pos + needle.len()];
    let id_key = "id=\"";
    let id_pos = tag_slice.find(id_key)? + id_key.len();
    let rest = &tag_slice[id_pos..];
    let id_end = rest.find('"')?;
    Some(rest[..id_end].to_string())
}

fn parse_firmware_tag(xml: &str) -> String {
    if let Some(pos) = xml.find("fw_version\" value=\"") {
        let rest = &xml[pos + "fw_version\" value=\"".len()..];
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    String::from("PlutoSDR iiod")
}

fn update_status<F: FnOnce(&mut DeviceStatus)>(status: &Arc<Mutex<DeviceStatus>>, f: F) {
    if let Ok(mut guard) = status.lock() {
        f(&mut guard);
    }
}

pub fn run_pluto_session(
    cfg: &mut SweepConfig,
    config_rx: &Receiver<SweepConfig>,
    frame_tx: &Sender<SweepFrame>,
    status: &Arc<Mutex<DeviceStatus>>,
    ctx: &eframe::egui::Context,
    planner: &mut FftPlanner<f32>,
) -> Result<(), String> {
    let extended = cfg.source_mode == SourceMode::PlutoSdrExtended;
    let (hw_min_mhz, hw_max_mhz) = if extended {
        (PLUTO_EXT_MIN_MHZ, PLUTO_EXT_MAX_MHZ)
    } else {
        (PLUTO_STOCK_MIN_MHZ, PLUTO_STOCK_MAX_MHZ)
    };

    let host = cfg.pluto_host.clone();
    let (mut ctrl, mut data_conn, transport_label) = connect_pluto_pair(&host)?;
    let xml = ctrl.fetch_context_xml()?;

    let phy_id = find_iio_device_id(&xml, "ad9361-phy")
        .ok_or_else(|| String::from("ad9361-phy not found on PlutoSDR"))?;
    let rx_id = find_iio_device_id(&xml, "cf-ad9361-lpc")
        .ok_or_else(|| String::from("cf-ad9361-lpc not found on PlutoSDR"))?;
    let fw_ver = parse_firmware_tag(&xml);

    ctrl.write_channel_attr(
        &phy_id,
        "INPUT",
        "voltage0",
        "sampling_frequency",
        &PLUTO_SAMPLE_RATE_HZ.to_string(),
    )?;
    ctrl.write_channel_attr(
        &phy_id,
        "INPUT",
        "voltage0",
        "rf_bandwidth",
        &PLUTO_RF_BW_HZ.to_string(),
    )?;
    let _ = ctrl.write_channel_attr(&phy_id, "INPUT", "voltage0", "gain_control_mode", "manual");

    data_conn.open_rx_buffer(&rx_id, PLUTO_BUF_SAMPLES)?;

    let mode_tag = if extended {
        "PlutoSDR (Ext 70M-6G)"
    } else {
        "PlutoSDR (325M-3.8G)"
    };

    let mut raw_iq = vec![0u8; PLUTO_BUF_BYTES];

    loop {
        if cfg.paused
            || !matches!(
                cfg.source_mode,
                SourceMode::PlutoSdrStock | SourceMode::PlutoSdrExtended
            )
            || (cfg.source_mode == SourceMode::PlutoSdrExtended) != extended
            || cfg.pluto_host != host
        {
            data_conn.close_rx_buffer(&rx_id);
            return Ok(());
        }

        let gain_db = cfg.pluto_gain_db.min(71);
        let _ = ctrl.write_channel_attr(
            &phy_id,
            "INPUT",
            "voltage0",
            "hardwaregain",
            &gain_db.to_string(),
        );

        let req_start = cfg.start_mhz;
        let req_stop = cfg.stop_mhz.max(req_start + 1.0);
        let eff_start = req_start.max(hw_min_mhz);
        let eff_stop = req_stop.min(hw_max_mhz);

        let fft_size = cfg.fft_size.clamp(256, 4096).next_power_of_two();
        let fft = planner.plan_fft_forward(fft_size);
        let window = build_hann_window(fft_size);
        let norm_scale = 2.0 / (fft_size as f32 * 2048.0);
        let mut fft_buf = vec![Complex::<f32>::new(0.0, 0.0); fft_size];
        let mut shifted_db = vec![-115.0f32; fft_size];

        // Exact inner 40% of the 20 MSPS FFT (8 MHz usable span, +/-4 MHz around LO)
        let usable_bins = ((fft_size * 2) / 5).max(16);
        let bin_offset = (fft_size - usable_bins) / 2;
        let bin_mhz = (PLUTO_SAMPLE_RATE_HZ as f64 / 1_000_000.0) / fft_size as f64;
        let rbw_khz = (PLUTO_SAMPLE_RATE_HZ as f64 / fft_size as f64) / 1000.0;

        let mut centers_mhz: Vec<f64> = Vec::new();
        if eff_stop > eff_start {
            let eff_span = eff_stop - eff_start;
            if eff_span <= PLUTO_USABLE_SPAN_MHZ {
                let c = ((eff_start + eff_stop) * 0.5).clamp(hw_min_mhz, hw_max_mhz);
                centers_mhz.push(c);
            } else {
                let mut f = eff_start + PLUTO_USABLE_SPAN_MHZ * 0.5;
                while f - PLUTO_USABLE_SPAN_MHZ * 0.5 < eff_stop {
                    centers_mhz.push(f.clamp(hw_min_mhz, hw_max_mhz));
                    f += PLUTO_USABLE_SPAN_MHZ;
                }
            }
        }

        let total_req_bins =
            (((req_stop - req_start) / bin_mhz).ceil() as usize).clamp(64, 131_072);
        let mut sweep_bins = vec![-115.0f32; total_req_bins];

        update_status(status, |s| {
            s.connected = true;
            s.using_simulator = false;
            s.device_name = mode_tag.to_string();
            s.firmware_version = fw_ver.clone();
            s.serial_short = transport_label.clone();
            s.status_text = if centers_mhz.is_empty() {
                format!(
                    "Out of range ({:.0}-{:.0} MHz supported)",
                    hw_min_mhz, hw_max_mhz
                )
            } else {
                format!("Pluto {} ({} steps)", transport_label, centers_mhz.len())
            };
        });
        ctx.request_repaint();

        let mut sweep_counter: u32 = 0;
        let mut rate_timer = Instant::now();
        let mut last_emit = Instant::now();
        let mut last_tuned_hz: u64 = 0;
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

            if centers_mhz.is_empty() {
                let _ = frame_tx.send(SweepFrame {
                    start_mhz: req_start,
                    stop_mhz: req_stop,
                    bins_db: vec![-115.0; 256],
                    rbw_khz,
                });
                ctx.request_repaint();
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }

            let multi_hop = centers_mhz.len() > 1;
            for &center_mhz in &centers_mhz {
                while let Ok(new_cfg) = config_rx.try_recv() {
                    if new_cfg != *cfg {
                        *cfg = new_cfg;
                        need_reconfig = true;
                    }
                }
                if need_reconfig {
                    break;
                }

                let lo_hz = (center_mhz * 1_000_000.0).round() as u64;
                if lo_hz != last_tuned_hz {
                    if let Err(e) = ctrl.write_channel_attr(
                        &phy_id,
                        "OUTPUT",
                        "altvoltage0",
                        "frequency",
                        &lo_hz.to_string(),
                    ) {
                        data_conn.close_rx_buffer(&rx_id);
                        return Err(e);
                    }
                    last_tuned_hz = lo_hz;
                    if multi_hop {
                        let _ = data_conn.read_rx_buffer(&rx_id, &mut raw_iq);
                    }
                }

                let got = match data_conn.read_rx_buffer(&rx_id, &mut raw_iq) {
                    Ok(n) => n,
                    Err(e) => {
                        data_conn.close_rx_buffer(&rx_id);
                        return Err(e);
                    }
                };
                if got < fft_size * 4 {
                    continue;
                }

                compute_pluto_fft_shifted_db(
                    &raw_iq[..got],
                    fft_size,
                    &window,
                    norm_scale,
                    fft.as_ref(),
                    &mut fft_buf,
                    &mut shifted_db,
                );

                let slice_start_mhz =
                    center_mhz + (bin_offset as f64 - fft_size as f64 * 0.5) * bin_mhz;
                for k in 0..usable_bins {
                    let f_mhz = slice_start_mhz + (k as f64) * bin_mhz;
                    if f_mhz < req_start || f_mhz > req_stop {
                        continue;
                    }
                    let idx = (((f_mhz - req_start) / (req_stop - req_start))
                        * (total_req_bins - 1) as f64)
                        .round() as usize;
                    if idx < total_req_bins {
                        sweep_bins[idx] = shifted_db[bin_offset + k];
                    }
                }

                if multi_hop && last_emit.elapsed() >= Duration::from_millis(80) {
                    let out_bins = downsample_max_pool(&sweep_bins, MAX_DISPLAY_BINS);
                    let _ = frame_tx.send(SweepFrame {
                        start_mhz: req_start,
                        stop_mhz: req_stop,
                        bins_db: out_bins,
                        rbw_khz,
                    });
                    ctx.request_repaint();
                    last_emit = Instant::now();
                }
            }

            if need_reconfig {
                break;
            }

            sweep_counter += 1;
            let out_bins = downsample_max_pool(&sweep_bins, MAX_DISPLAY_BINS);
            let _ = frame_tx.send(SweepFrame {
                start_mhz: req_start,
                stop_mhz: req_stop,
                bins_db: out_bins,
                rbw_khz,
            });
            ctx.request_repaint();
            last_emit = Instant::now();

            let elapsed = rate_timer.elapsed().as_secs_f32();
            if elapsed >= 0.5 {
                let rate = sweep_counter as f32 / elapsed;
                update_status(status, |s| {
                    s.sweeps_per_sec = rate;
                });
                sweep_counter = 0;
                rate_timer = Instant::now();
            }
        }
    }
}

fn build_hann_window(fft_size: usize) -> Vec<f32> {
    (0..fft_size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (fft_size as f32)).cos()))
        .collect()
}

fn compute_pluto_fft_shifted_db(
    iq_bytes: &[u8],
    fft_size: usize,
    window: &[f32],
    norm_scale: f32,
    fft: &dyn rustfft::Fft<f32>,
    fft_buf: &mut [Complex<f32>],
    shifted_db: &mut [f32],
) {
    let avail_samples = iq_bytes.len() / 4;
    if avail_samples < fft_size {
        return;
    }

    let max_segments = (avail_samples / fft_size).clamp(1, 2);
    let mut accum_lin = vec![0.0f32; fft_size];

    for seg in 0..max_segments {
        let base = seg * fft_size * 4;
        let slice = &iq_bytes[base..base + fft_size * 4];

        let mut mean_i = 0.0f32;
        let mut mean_q = 0.0f32;
        for chunk in slice.chunks_exact(4) {
            let iv = i16::from_le_bytes([chunk[0], chunk[1]]) as f32;
            let qv = i16::from_le_bytes([chunk[2], chunk[3]]) as f32;
            mean_i += iv;
            mean_q += qv;
        }
        mean_i /= fft_size as f32;
        mean_q /= fft_size as f32;

        for (k, chunk) in slice.chunks_exact(4).enumerate() {
            let iv = (i16::from_le_bytes([chunk[0], chunk[1]]) as f32 - mean_i)
                * window[k]
                * norm_scale;
            let qv = (i16::from_le_bytes([chunk[2], chunk[3]]) as f32 - mean_q)
                * window[k]
                * norm_scale;
            fft_buf[k] = Complex::new(iv, qv);
        }

        fft.process(fft_buf);

        for (k, c) in fft_buf.iter().enumerate() {
            accum_lin[k] += c.norm_sqr();
        }
    }

    let half = fft_size / 2;
    let inv_seg = 1.0 / (max_segments as f32);
    for k in 0..fft_size {
        let src_idx = (k + half) % fft_size;
        let pwr = (accum_lin[src_idx] * inv_seg).max(1.0e-12);
        shifted_db[k] = 10.0 * pwr.log10();
    }

    // Suppress residual LO/DC leakage skirt (+/-4 bins around DC)
    let dc_half = 4usize.min(half.saturating_sub(2));
    if dc_half >= 1 && half + dc_half + 1 < fft_size {
        let left = shifted_db[half - dc_half - 1];
        let right = shifted_db[half + dc_half + 1];
        let span = (2 * dc_half + 2) as f32;
        for step in 1..=(2 * dc_half + 1) {
            let t = step as f32 / span;
            shifted_db[half - dc_half - 1 + step] = left * (1.0 - t) + right * t;
        }
    }
}

fn downsample_max_pool(src: &[f32], max_bins: usize) -> Vec<f32> {
    if src.len() <= max_bins {
        return src.to_vec();
    }
    let mut out = Vec::with_capacity(max_bins);
    for col in 0..max_bins {
        let s = col * src.len() / max_bins;
        let e = ((col + 1) * src.len() / max_bins)
            .max(s + 1)
            .min(src.len());
        let mut peak = f32::NEG_INFINITY;
        for &v in &src[s..e] {
            if v > peak {
                peak = v;
            }
        }
        out.push(peak);
    }
    out
}
