# SDRSweeper

English | [한국어](README.ko.md)

A cross-platform (macOS, Windows, Android) wideband RF spectrum and waterfall analyzer written in Rust and `egui`.  
Controls **HackRF One** and **PlutoSDR (ADALM-PLUTO)** directly in pure Rust (`nusb`, `TcpStream`, `rustfft`) with zero external C driver dependencies (`libhackrf`, `libiio`).

![SDRSweeper 5.8G VTX Spectrum and Waterfall](docs/screenshot.png)

---

## Motivation

This project was built from scratch in Rust + `egui` out of frustration from using [pavsa/hackrf-spectrum-analyzer](https://github.com/pavsa/hackrf-spectrum-analyzer) in the field — specifically Java and native library setup friction, clunky frequency zoom/pan controls, limited FPV VTX and regional RF band overlays, no PlutoSDR support, and lack of mobile/tablet support.

The goal of SDRSweeper is a fast, single-binary RF analyzer where you can explore any frequency span effortlessly with mouse wheel, pinch, and drag, using both HackRF One and PlutoSDR in one unified interface.

---

## Downloads

Pre-built binaries for macOS (Apple Silicon), Windows (x64), and Android (arm64-v8a) are available on the [Releases](https://github.com/hjji-DRT/SDRSweeper/releases) page.

---

## Key Features

### Supported SDR Hardware
- **HackRF One / PortaPack H2 (HackRF mode)**
  - Pure-Rust `nusb` 20 MSPS interleaved high-speed sweep (`1 MHz - 6000 MHz`)
  - RF Amp, LNA (`0 - 40 dB`), VGA (`0 - 62 dB`), and built-in 3.3V Bias-T control
  - Android USB OTG support via `UsbManager` file descriptor bridge
- **PlutoSDR (ADALM-PLUTO)**
  - Selectable **Stock (`325 MHz - 3800 MHz`)** and **Extended AD9364 (`70 MHz - 6000 MHz`)** modes
  - **Automatic Dual Transport**: Supports both direct USB IIO (`IIO@5` via `nusb`) and TCP (`iiod:30431`), working out-of-the-box on macOS/Windows even when `config.txt` is in default `rndis` mode
  - Stitches only the flat inner 40% (`+/-4 MHz` of `20 MSPS`, 8 MHz steps) with center LO/DC skirt interpolation (`+/-4 bins`) for a clean, flat noise floor
  - Manual RX gain control (`0 - 71 dB`)
- **Built-in Demo Simulator**: Realistic RF signal simulator when no hardware is connected

### Intuitive Frequency Exploration
- **Cursor-Centered Zoom**: In `Custom Range` mode (default), scroll wheel or two-finger pinch zooms smoothly around the exact frequency under your cursor
- **Scale-Preserving Pan**: Left-click and drag directly on the spectrum graph to pan across frequencies while keeping the current span scale
- **One-Click Band Presets**: Instantly jump to 5.8G VTX, 2.4G/5G Wi-Fi, GNSS, and other presets with matching frequency ranges and channel overlays automatically enabled
- **Live Readout & Adjustable Split**: Real-time cursor frequency/dBFS tooltip, automatic peak marker, and draggable horizontal splitter between spectrum and waterfall
- **13 Toggleable Bandwidth Label Overlay Groups (`1 MHz - 30 GHz`)**: Displays channels and services at their actual bandwidth widths with per-group ON/OFF toggles
  - 5.8G FPV VTX (Analog R/F/A/B/E, DJI O3/O4 20M/40M/60M & V1, Walksnail 25M/50M)
  - 1.2G / 2.4G VTX
  - 2.4G / 5G / 6E Wi-Fi, BLE / UWB
  - GNSS (GPS / GLONASS / Galileo / BeiDou)
  - Aviation / Maritime / ADS-B / Satellite / Radar / Starlink
  - License-Free ISM / LoRa / K-FRS, Amateur (HAM) / Commercial / PS-LTE
  - Cellular (LTE / 5G / Private 5G), Broadcast (FM / DMB / DTV)

### Spectrum & Waterfall UI
- Pure-black real-time spectrum and waterfall display (waterfall enabled by default)
- Decay trace (5.0s default), Peak Hold, Pause, Waterfall clear, and selectable colormaps
- Floating Settings Drawer toggled by the top-right gear icon (closed by default for maximum screen area)

---

## Build from Source

### Requirements
- Rust 1.85+ (Edition 2024)
- Windows cross-compile: `x86_64-pc-windows-gnu` target and MinGW-w64
- Android APK build: `aarch64-linux-android` target, Android SDK (API 35) + NDK, JDK 17+

For cross-compilation linkers, copy [`.cargo/config.toml.example`](.cargo/config.toml.example) to `.cargo/config.toml` and adjust paths for your environment.

### macOS
```bash
cargo build --release --bin sdr_sweeper
./target/release/sdr_sweeper
```

### Windows (Cross-Compile)
```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu --bin sdr_sweeper
# Output: target/x86_64-pc-windows-gnu/release/sdr_sweeper.exe
```

### Android APK
```bash
rustup target add aarch64-linux-android
cargo build --release --target aarch64-linux-android --lib
./android/build_apk.sh
# Output: dist/Android/SDRSweeper.apk
```

---

## CLI Hardware Diagnostics

Verify device detection and live sample capture directly from the terminal without launching the GUI:

```bash
# Check HackRF One connection, board ID, and firmware version
./target/release/sdr_sweeper --probe

# Check PlutoSDR connection (USB IIO / TCP) and IQ buffer capture
./target/release/sdr_sweeper --probe-pluto

# Probe a specific PlutoSDR IP address over TCP
./target/release/sdr_sweeper --probe-pluto 192.168.2.1
```

---

## Hardware Notes

- **PlutoSDR Bias-T**: The ADALM-PLUTO has AC-coupled SMA ports and no internal Bias-T circuit. Use an external inline Bias-T when powering active antennas (e.g., active GPS patch antennas) or external LNAs.
- **PlutoSDR USB Mode**: Direct USB IIO works on macOS and Windows even with default `usb_ethernet_mode = rndis` in `config.txt`. If you also want TCP networking (`192.168.2.1:30431`) on macOS, set `usb_ethernet_mode = ncm` in `config.txt`.

---

## Author & License

- **Author**: hjji-DRT (`hjji@drtdrone.com`)
- **License**: [MIT License](LICENSE)
