# SDRSweeper

[English](README.md) | 한국어

Rust와 `egui`로 작성된 크로스 플랫폼(macOS, Windows, Android) 광대역 RF 스펙트럼 및 워터폴 분석기입니다.  
외부 C 드라이버 라이브러리(`libhackrf`, `libiio`) 없이 순수 Rust(`nusb`, `TcpStream`, `rustfft`)만으로 **HackRF One**과 **PlutoSDR(ADALM-PLUTO)**을 직접 제어합니다.

![SDRSweeper 5.8G VTX Spectrum and Waterfall](docs/screenshot.png)

---

## 개발 배경

현장에서 [pavsa/hackrf-spectrum-analyzer](https://github.com/pavsa/hackrf-spectrum-analyzer)를 실제로 사용하면서 겪었던 불편함(Java/네이티브 라이브러리 의존성, 주파수 대역 확대·이동 조작의 번거로움, FPV VTX 및 주요 국내외 주파수 대역 오버레이 부족, PlutoSDR 미지원, 모바일/태블릿 환경 제약 등)을 해결하기 위해 처음부터 Rust + `egui` 기반으로 새로 제작했습니다.

단일 실행 파일로 즉시 실행되고, 마우스 휠·핀치·드래그만으로 원하는 대역을 빠르게 훑어볼 수 있으며, HackRF One과 PlutoSDR을 하나의 도구에서 동일하게 다루는 것을 목표로 합니다.

---

## 다운로드

macOS(Apple Silicon), Windows(x64), Android(arm64-v8a) 빌드 바이너리는 [Releases](https://github.com/hjji-DRT/SDRSweeper/releases) 페이지에서 바로 받을 수 있습니다.

---

## 주요 기능

### 지원 SDR 하드웨어
- **HackRF One / PortaPack H2 (HackRF 모드)**
  - 순수 Rust `nusb` 기반 20 MSPS 인터리브 고속 스윕 (`1 MHz - 6000 MHz`)
  - RF 앰프, LNA(0-40 dB), VGA(0-62 dB), 내장 3.3V Bias-T 제어
  - Android USB OTG `UsbManager` 파일 디스크립터 브리지 지원
- **PlutoSDR (ADALM-PLUTO)**
  - **기본 모드 (`325 MHz - 3800 MHz`)** 및 **AD9364 확장 모드 (`70 MHz - 6000 MHz`)** 선택 지원
  - **이중 전송 자동 선택**: USB 직접 연결(IIO@5, `nusb`)과 TCP 네트워크(`iiod:30431`)를 모두 지원하여 macOS/Windows에서 `config.txt`가 `rndis` 상태여도 별도 네트워크 드라이버 없이 USB로 즉시 연결
  - 20 MSPS 샘플링 중 평탄한 정중앙 40%(±4 MHz, 8 MHz 스텝)만 이어 붙이고 중앙 LO/DC 스커트(±4빈)를 보간하여 매끈한 노이즈 바닥 유지
  - 수동 RX 게인 조절 (`0 - 71 dB`)
- **내장 데모 시뮬레이터**: 하드웨어 미연결 시에도 UI와 대역 오버레이를 테스트할 수 있는 RF 신호 시뮬레이터

### 직관적인 주파수 탐색
- **커서 중심 확대/축소**: 기본 `Custom Range` 모드에서 마우스 휠 또는 트랙패드/터치 투핑거 핀치로 커서가 가리키는 주파수를 중심으로 즉시 줌 인/아웃
- **스케일 유지 좌우 이동(패닝)**: 그래프 영역에서 좌클릭 드래그로 현재 보고 있는 대역폭 스케일을 유지한 채 주파수 대역을 매끄럽게 이동
- **원클릭 대역 프리셋**: 5.8G VTX, 2.4G/5G Wi-Fi, GNSS 등 주요 대역 프리셋 선택 시 시작·끝 주파수와 해당 대역 채널 라벨을 한 번에 자동 적용
- **실시간 측정 및 화면 분할**: 커서 위치의 주파수/dBFS 툴팁, 자동 피크 마커, 스펙트럼과 워터폴 사이 분할선 드래그로 상하 비율 조절
- **13개 그룹 대역폭 라벨 오버레이 (`1 MHz - 30 GHz`)**: 각 채널과 서비스 대역을 실제 대역폭 너비로 오버레이 표시하며, 원하는 그룹만 개별적으로 ON/OFF 가능
  - 5.8G FPV VTX (아날로그 R/F/A/B/E, DJI O3/O4 20M/40M/60M & V1, Walksnail 25M/50M)
  - 1.2G / 2.4G VTX
  - 2.4G / 5G / 6E Wi-Fi, BLE / UWB
  - GNSS (GPS / GLONASS / Galileo / BeiDou)
  - 항공 / 해상 / ADS-B / 위성 / 레이더 / Starlink
  - 비면허 ISM / LoRa / K-FRS, 아마추어(HAM) / 업무용 / PS-LTE
  - 국내 이동통신(LTE / 5G / 이음5G), 방송(FM / DMB / DTV)

### 스펙트럼 & 워터폴 UI
- 블랙 배경 실시간 스펙트럼 + 워터폴 기본 표시
- 디케이 트레이스(기본 5.0초), Peak Hold, 일시정지, 워터폴 지우기, 색상표 선택
- 우측 상단 설정 아이콘을 눌러 여는 플로팅 설정 패널 (평상시 닫힘)

---

## 빌드 및 실행

### 요구 사항
- Rust 1.85+ (Edition 2024)
- Windows 크로스 컴파일 시: `x86_64-pc-windows-gnu` 타겟 및 MinGW-w64
- Android APK 빌드 시: `aarch64-linux-android` 타겟, Android SDK(API 35) 및 NDK, JDK 17+

크로스 컴파일 링커 설정은 [`.cargo/config.toml.example`](.cargo/config.toml.example)을 `.cargo/config.toml`로 복사해 환경에 맞게 수정하세요.

### macOS
```bash
cargo build --release --bin sdr_sweeper
./target/release/sdr_sweeper
```

### Windows (크로스 빌드)
```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu --bin sdr_sweeper
# 결과물: target/x86_64-pc-windows-gnu/release/sdr_sweeper.exe
```

### Android APK
```bash
rustup target add aarch64-linux-android
cargo build --release --target aarch64-linux-android --lib
./android/build_apk.sh
# 결과물: dist/Android/SDRSweeper.apk
```

---

## CLI 하드웨어 진단 옵션

GUI를 띄우지 않고 터미널에서 장치 인식 및 샘플 수신 여부를 바로 점검할 수 있습니다.

```bash
# HackRF One 연결 및 펌웨어/보드 확인
./target/release/sdr_sweeper --probe

# PlutoSDR 연결(USB IIO / TCP) 및 IQ 버퍼 수신 확인
./target/release/sdr_sweeper --probe-pluto

# 특정 IP의 원격 PlutoSDR 점검
./target/release/sdr_sweeper --probe-pluto 192.168.2.1
```

---

## 하드웨어 참고 사항

- **PlutoSDR Bias-T**: ADALM-PLUTO는 SMA 포트가 AC 커플링되어 있어 내장 Bias-T가 없습니다. 액티브 안테나(GPS 패치 안테나 등)나 외부 LNA를 사용할 때는 외장 인라인 Bias-T를 별도로 연결해야 합니다.
- **PlutoSDR USB 연결**: macOS에서 기본 `rndis` 모드일 때도 `nusb`로 USB IIO 인터페이스에 직접 연결되므로 `config.txt` 수정 없이 바로 사용할 수 있습니다. 네트워크(TCP `192.168.2.1:30431`) 연결이 필요한 경우 `config.txt`에서 `usb_ethernet_mode = ncm`을 설정할 수 있습니다.

---

## 작성자 및 라이선스

- **Author**: hjji-DRT (`hjji@drtdrone.com`)
- **License**: [MIT License](LICENSE)
