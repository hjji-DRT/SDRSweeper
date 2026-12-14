pub const MIN_FREQ_MHZ: f64 = 1.0;
pub const MAX_FREQ_MHZ: f64 = 6000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandPreset {
    Custom,
    Vtx58G,
    Wifi24G,
    Wifi5G,
    Wifi5GUnii3,
    GnssL1,
    GnssFull,
    Adsb1090,
    Cellular5G,
    AirbandVhf,
    UhfRadio,
    Ism900,
    FmRadio,
    FullSpan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VtxBandTable {
    Raceband,
    FatShark,
    BoscamA,
    BoscamB,
    BoscamE,
}

impl VtxBandTable {
    pub const ALL: [VtxBandTable; 5] = [
        VtxBandTable::Raceband,
        VtxBandTable::FatShark,
        VtxBandTable::BoscamA,
        VtxBandTable::BoscamB,
        VtxBandTable::BoscamE,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VtxBandTable::Raceband => "Analog Raceband (R1-R8)",
            VtxBandTable::FatShark => "Analog FatShark (F1-F8)",
            VtxBandTable::BoscamA => "Analog Boscam A (A1-A8)",
            VtxBandTable::BoscamB => "Analog Boscam B (B1-B8)",
            VtxBandTable::BoscamE => "Analog Boscam E (E1-E8)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            VtxBandTable::Raceband => "R",
            VtxBandTable::FatShark => "F",
            VtxBandTable::BoscamA => "A",
            VtxBandTable::BoscamB => "B",
            VtxBandTable::BoscamE => "E",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DjiVtxMode {
    O3O4Bw20,
    O3O4Bw40,
    O4Bw60,
    V1Vista,
}

impl DjiVtxMode {
    pub const ALL: [DjiVtxMode; 4] = [
        DjiVtxMode::O3O4Bw20,
        DjiVtxMode::O3O4Bw40,
        DjiVtxMode::O4Bw60,
        DjiVtxMode::V1Vista,
    ];

    pub fn short_label(self) -> &'static str {
        match self {
            DjiVtxMode::O3O4Bw20 => "O3/O4 20M",
            DjiVtxMode::O3O4Bw40 => "O3/O4 40M",
            DjiVtxMode::O4Bw60 => "O4 60M",
            DjiVtxMode::V1Vista => "V1/Vista",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalksnailMode {
    Bw20M,
    Bw40M,
}

impl WalksnailMode {
    pub const ALL: [WalksnailMode; 2] = [WalksnailMode::Bw20M, WalksnailMode::Bw40M];

    pub fn short_label(self) -> &'static str {
        match self {
            WalksnailMode::Bw20M => "25Mbps (20M)",
            WalksnailMode::Bw40M => "50Mbps (40M)",
        }
    }

    pub fn bandwidth_mhz(self) -> f64 {
        match self {
            WalksnailMode::Bw20M => 20.0,
            WalksnailMode::Bw40M => 40.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayGroup {
    VtxAnalog,
    VtxDji,
    VtxWalksnail,
    Vtx12G,
    Wifi5G,
    Wifi24G,
    BluetoothBle,
    Gnss,
    AviationSat,
    LicenseFreeIsm,
    LicensedRadio,
    Cellular,
    Broadcast,
}

impl OverlayGroup {
    pub const ALL_ORDERED: [OverlayGroup; 13] = [
        OverlayGroup::VtxAnalog,
        OverlayGroup::VtxDji,
        OverlayGroup::VtxWalksnail,
        OverlayGroup::Wifi5G,
        OverlayGroup::Wifi24G,
        OverlayGroup::BluetoothBle,
        OverlayGroup::Gnss,
        OverlayGroup::Vtx12G,
        OverlayGroup::AviationSat,
        OverlayGroup::LicenseFreeIsm,
        OverlayGroup::LicensedRadio,
        OverlayGroup::Cellular,
        OverlayGroup::Broadcast,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayOptions {
    // FPV VTX
    pub show_vtx_analog: bool,
    pub analog_table: VtxBandTable,
    pub show_vtx_dji: bool,
    pub dji_mode: DjiVtxMode,
    pub show_vtx_walksnail: bool,
    pub walksnail_mode: WalksnailMode,
    pub show_vtx_12g: bool,

    // Wi-Fi / BLE / UWB / GNSS
    pub show_wifi_5g: bool,
    pub show_wifi_24g: bool,
    pub show_ble_uwb: bool,
    pub show_gnss: bool,

    // Aviation & Sat / License-Free / Licensed / Cellular / Broadcast
    pub show_aviation_sat: bool,
    pub show_license_free_ism: bool,
    pub show_licensed_radio: bool,
    pub show_cellular: bool,
    pub show_broadcast: bool,
}

impl Default for OverlayOptions {
    fn default() -> Self {
        Self {
            show_vtx_analog: true,
            analog_table: VtxBandTable::Raceband,
            show_vtx_dji: true,
            dji_mode: DjiVtxMode::O3O4Bw20,
            show_vtx_walksnail: true,
            walksnail_mode: WalksnailMode::Bw20M,
            show_vtx_12g: true,
            show_wifi_5g: false,
            show_wifi_24g: true,
            show_ble_uwb: true,
            show_gnss: true,
            show_aviation_sat: true,
            show_license_free_ism: true,
            show_licensed_radio: true,
            show_cellular: true,
            show_broadcast: true,
        }
    }
}

impl OverlayOptions {
    pub fn set_all(&mut self, enabled: bool) {
        self.show_vtx_analog = enabled;
        self.show_vtx_dji = enabled;
        self.show_vtx_walksnail = enabled;
        self.show_vtx_12g = enabled;
        self.show_wifi_5g = enabled;
        self.show_wifi_24g = enabled;
        self.show_ble_uwb = enabled;
        self.show_gnss = enabled;
        self.show_aviation_sat = enabled;
        self.show_license_free_ism = enabled;
        self.show_licensed_radio = enabled;
        self.show_cellular = enabled;
        self.show_broadcast = enabled;
    }

    pub fn enable_for_preset(&mut self, preset: BandPreset) {
        match preset {
            BandPreset::Vtx58G => {
                self.show_vtx_analog = true;
                self.show_vtx_dji = true;
                self.show_vtx_walksnail = true;
            }
            BandPreset::Wifi24G => {
                self.show_wifi_24g = true;
                self.show_ble_uwb = true;
            }
            BandPreset::Wifi5G | BandPreset::Wifi5GUnii3 => {
                self.show_wifi_5g = true;
            }
            BandPreset::GnssL1 | BandPreset::GnssFull => {
                self.show_gnss = true;
            }
            BandPreset::Adsb1090 => {
                self.show_aviation_sat = true;
            }
            BandPreset::Cellular5G => {
                self.show_cellular = true;
            }
            BandPreset::AirbandVhf => {
                self.show_aviation_sat = true;
                self.show_licensed_radio = true;
            }
            BandPreset::UhfRadio => {
                self.show_license_free_ism = true;
                self.show_licensed_radio = true;
            }
            BandPreset::Ism900 => {
                self.show_license_free_ism = true;
            }
            BandPreset::FmRadio => {
                self.show_broadcast = true;
            }
            BandPreset::FullSpan | BandPreset::Custom => {}
        }
    }

    pub fn collect_channels(self) -> Vec<ChannelInfo> {
        let mut out = Vec::new();
        if self.show_vtx_analog {
            out.extend(vtx_analog_channels(self.analog_table));
        }
        if self.show_vtx_dji {
            out.extend(vtx_dji_channels(self.dji_mode));
        }
        if self.show_vtx_walksnail {
            out.extend(vtx_walksnail_channels(self.walksnail_mode));
        }
        if self.show_vtx_12g {
            out.extend(vtx_12g_channels());
        }
        if self.show_wifi_5g {
            out.extend(wifi_5g_channels());
        }
        if self.show_wifi_24g {
            out.extend(wifi_24g_channels());
        }
        if self.show_ble_uwb {
            out.extend(ble_uwb_channels());
        }
        if self.show_gnss {
            out.extend(gnss_channels());
        }
        if self.show_aviation_sat {
            out.extend(aviation_sat_channels());
        }
        if self.show_license_free_ism {
            out.extend(license_free_ism_channels());
        }
        if self.show_licensed_radio {
            out.extend(licensed_radio_channels());
        }
        if self.show_cellular {
            out.extend(cellular_kr_channels());
        }
        if self.show_broadcast {
            out.extend(broadcast_channels());
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct ChannelInfo {
    pub name: &'static str,
    pub center_mhz: f64,
    pub bandwidth_mhz: f64,
    pub primary: bool,
    pub group: OverlayGroup,
}

impl BandPreset {
    pub const ALL: [BandPreset; 14] = [
        BandPreset::Custom,
        BandPreset::Vtx58G,
        BandPreset::Wifi24G,
        BandPreset::Wifi5G,
        BandPreset::Wifi5GUnii3,
        BandPreset::GnssL1,
        BandPreset::GnssFull,
        BandPreset::Adsb1090,
        BandPreset::Cellular5G,
        BandPreset::AirbandVhf,
        BandPreset::UhfRadio,
        BandPreset::Ism900,
        BandPreset::FmRadio,
        BandPreset::FullSpan,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BandPreset::Custom => "Custom Range (스크롤 확대/축소)",
            BandPreset::Vtx58G => "5.8 GHz VTX - Analog / DJI / Walksnail (5645 - 5945 MHz)",
            BandPreset::Wifi24G => "2.4 GHz Wi-Fi / BLE (2400 - 2495 MHz)",
            BandPreset::Wifi5G => "5 GHz Wi-Fi Full (5150 - 5850 MHz)",
            BandPreset::Wifi5GUnii3 => "5 GHz Wi-Fi UNII-3 (5725 - 5850 MHz)",
            BandPreset::GnssL1 => "GNSS L1 (1555 - 1615 MHz)",
            BandPreset::GnssFull => "GNSS Full L5/L2/L1 (1160 - 1615 MHz)",
            BandPreset::Adsb1090 => "ADS-B / SSR (1020 - 1105 MHz)",
            BandPreset::Cellular5G => "5G NR 3.5 GHz KR (3400 - 3720 MHz)",
            BandPreset::AirbandVhf => "Airband / HAM 2m / AIS (118 - 166 MHz)",
            BandPreset::UhfRadio => "UHF 무전 / HAM 70cm / K-FRS (420 - 455 MHz)",
            BandPreset::Ism900 => "900 MHz ISM / LoRa KR920 / ELRS (865 - 930 MHz)",
            BandPreset::FmRadio => "FM Broadcast (88 - 108 MHz)",
            BandPreset::FullSpan => "Full Span (1 - 6000 MHz)",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            BandPreset::Custom => "Custom",
            BandPreset::Vtx58G => "5.8G VTX",
            BandPreset::Wifi24G => "2.4G Wi-Fi/BLE",
            BandPreset::Wifi5G => "5G Wi-Fi",
            BandPreset::Wifi5GUnii3 => "5G UNII-3",
            BandPreset::GnssL1 => "GNSS L1",
            BandPreset::GnssFull => "GNSS Full",
            BandPreset::Adsb1090 => "ADS-B 1090",
            BandPreset::Cellular5G => "5G NR 3.5G",
            BandPreset::AirbandVhf => "Air/VHF",
            BandPreset::UhfRadio => "UHF Radio",
            BandPreset::Ism900 => "900M/LoRa",
            BandPreset::FmRadio => "FM Radio",
            BandPreset::FullSpan => "Full 1M-6G",
        }
    }

    pub fn default_range_mhz(self) -> Option<(f64, f64)> {
        match self {
            BandPreset::Custom => None,
            BandPreset::Vtx58G => Some((5645.0, 5945.0)),
            BandPreset::Wifi24G => Some((2400.0, 2495.0)),
            BandPreset::Wifi5G => Some((5150.0, 5850.0)),
            BandPreset::Wifi5GUnii3 => Some((5725.0, 5850.0)),
            BandPreset::GnssL1 => Some((1555.0, 1615.0)),
            BandPreset::GnssFull => Some((1160.0, 1615.0)),
            BandPreset::Adsb1090 => Some((1020.0, 1105.0)),
            BandPreset::Cellular5G => Some((3400.0, 3720.0)),
            BandPreset::AirbandVhf => Some((118.0, 166.0)),
            BandPreset::UhfRadio => Some((420.0, 455.0)),
            BandPreset::Ism900 => Some((865.0, 930.0)),
            BandPreset::FmRadio => Some((88.0, 108.0)),
            BandPreset::FullSpan => Some((1.0, 6000.0)),
        }
    }
}

fn vtx_analog_channels(table: VtxBandTable) -> Vec<ChannelInfo> {
    let mut pairs: [(&'static str, f64); 8] = match table {
        VtxBandTable::Raceband => [
            ("R1", 5658.0),
            ("R2", 5695.0),
            ("R3", 5732.0),
            ("R4", 5769.0),
            ("R5", 5806.0),
            ("R6", 5843.0),
            ("R7", 5880.0),
            ("R8", 5917.0),
        ],
        VtxBandTable::FatShark => [
            ("F1", 5740.0),
            ("F2", 5760.0),
            ("F3", 5780.0),
            ("F4", 5800.0),
            ("F5", 5820.0),
            ("F6", 5840.0),
            ("F7", 5860.0),
            ("F8", 5880.0),
        ],
        VtxBandTable::BoscamA => [
            ("A1", 5865.0),
            ("A2", 5845.0),
            ("A3", 5825.0),
            ("A4", 5805.0),
            ("A5", 5785.0),
            ("A6", 5765.0),
            ("A7", 5745.0),
            ("A8", 5725.0),
        ],
        VtxBandTable::BoscamB => [
            ("B1", 5733.0),
            ("B2", 5752.0),
            ("B3", 5771.0),
            ("B4", 5790.0),
            ("B5", 5809.0),
            ("B6", 5828.0),
            ("B7", 5847.0),
            ("B8", 5866.0),
        ],
        VtxBandTable::BoscamE => [
            ("E1", 5705.0),
            ("E2", 5685.0),
            ("E3", 5665.0),
            ("E4", 5645.0),
            ("E5", 5885.0),
            ("E6", 5905.0),
            ("E7", 5925.0),
            ("E8", 5945.0),
        ],
    };

    pairs.sort_by(|a, b| a.1.total_cmp(&b.1));

    pairs
        .into_iter()
        .map(|(name, center_mhz)| ChannelInfo {
            name,
            center_mhz,
            bandwidth_mhz: 16.0,
            primary: true,
            group: OverlayGroup::VtxAnalog,
        })
        .collect()
}

fn vtx_dji_channels(mode: DjiVtxMode) -> Vec<ChannelInfo> {
    let defs: &[(&'static str, f64, f64)] = match mode {
        DjiVtxMode::O3O4Bw20 => &[
            ("DJI1", 5669.5, 20.0),
            ("DJI2", 5705.5, 20.0),
            ("DJI3", 5768.5, 20.0),
            ("DJI4", 5804.5, 20.0),
            ("DJI5", 5839.5, 20.0),
            ("DJI6", 5876.5, 20.0),
            ("DJI7", 5912.5, 20.0),
        ],
        DjiVtxMode::O3O4Bw40 => &[
            ("DJI-40M 1", 5677.5, 40.0),
            ("DJI-40M 2", 5794.5, 40.0),
            ("DJI-40M 3", 5902.5, 40.0),
        ],
        DjiVtxMode::O4Bw60 => &[("DJI-60M 1", 5794.5, 60.0)],
        DjiVtxMode::V1Vista => &[
            ("DJI1", 5660.0, 20.0),
            ("DJI2", 5695.0, 20.0),
            ("DJI3", 5735.0, 20.0),
            ("DJI4", 5770.0, 20.0),
            ("DJI5", 5805.0, 20.0),
            ("DJI8(P)", 5839.0, 20.0),
            ("DJI6", 5878.0, 20.0),
            ("DJI7", 5914.0, 20.0),
        ],
    };

    defs.iter()
        .map(|&(name, center_mhz, bandwidth_mhz)| ChannelInfo {
            name,
            center_mhz,
            bandwidth_mhz,
            primary: true,
            group: OverlayGroup::VtxDji,
        })
        .collect()
}

fn vtx_walksnail_channels(mode: WalksnailMode) -> Vec<ChannelInfo> {
    let bw = mode.bandwidth_mhz();
    let defs: [(&'static str, f64); 8] = [
        ("WS1", 5660.0),
        ("WS2", 5695.0),
        ("WS3", 5735.0),
        ("WS4", 5770.0),
        ("WS5", 5805.0),
        ("WSP(8)", 5839.0),
        ("WS6", 5878.0),
        ("WS7", 5914.0),
    ];

    defs.into_iter()
        .map(|(name, center_mhz)| ChannelInfo {
            name,
            center_mhz,
            bandwidth_mhz: bw,
            primary: true,
            group: OverlayGroup::VtxWalksnail,
        })
        .collect()
}

fn vtx_12g_channels() -> Vec<ChannelInfo> {
    let defs: [(&'static str, f64); 12] = [
        ("1.2G-1", 1080.0),
        ("1.2G-2", 1120.0),
        ("1.2G-3", 1160.0),
        ("1.2G-4", 1200.0),
        ("1.2G-5", 1240.0),
        ("1.2G-6", 1280.0),
        ("1.2G-7", 1320.0),
        ("1.2G-8", 1360.0),
        ("2.4VTX-1", 2370.0),
        ("2.4VTX-4", 2430.0),
        ("2.4VTX-6", 2470.0),
        ("2.4VTX-8", 2510.0),
    ];

    defs.into_iter()
        .map(|(name, center_mhz)| ChannelInfo {
            name,
            center_mhz,
            bandwidth_mhz: 16.0,
            primary: true,
            group: OverlayGroup::Vtx12G,
        })
        .collect()
}

fn wifi_24g_channels() -> Vec<ChannelInfo> {
    let defs: [(&'static str, f64, bool); 14] = [
        ("CH1", 2412.0, true),
        ("CH2", 2417.0, false),
        ("CH3", 2422.0, false),
        ("CH4", 2427.0, false),
        ("CH5", 2432.0, false),
        ("CH6", 2437.0, true),
        ("CH7", 2442.0, false),
        ("CH8", 2447.0, false),
        ("CH9", 2452.0, false),
        ("CH10", 2457.0, false),
        ("CH11", 2462.0, true),
        ("CH12", 2467.0, false),
        ("CH13", 2472.0, false),
        ("CH14", 2484.0, false),
    ];

    defs.into_iter()
        .map(|(name, center_mhz, primary)| ChannelInfo {
            name,
            center_mhz,
            bandwidth_mhz: if primary { 20.0 } else { 0.0 },
            primary,
            group: OverlayGroup::Wifi24G,
        })
        .collect()
}

fn ble_uwb_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "BLE37",
            center_mhz: 2402.0,
            bandwidth_mhz: 2.0,
            primary: true,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "BLE38",
            center_mhz: 2426.0,
            bandwidth_mhz: 2.0,
            primary: true,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "BLE39",
            center_mhz: 2480.0,
            bandwidth_mhz: 2.0,
            primary: true,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "UWB Ch1",
            center_mhz: 3494.4,
            bandwidth_mhz: 499.2,
            primary: false,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "UWB Ch2",
            center_mhz: 3993.6,
            bandwidth_mhz: 499.2,
            primary: true,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "UWB Ch3",
            center_mhz: 4492.8,
            bandwidth_mhz: 499.2,
            primary: false,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "UWB Ch5",
            center_mhz: 6489.6,
            bandwidth_mhz: 499.2,
            primary: false,
            group: OverlayGroup::BluetoothBle,
        },
        ChannelInfo {
            name: "UWB Ch9",
            center_mhz: 7987.2,
            bandwidth_mhz: 499.2,
            primary: false,
            group: OverlayGroup::BluetoothBle,
        },
    ]
}

fn wifi_5g_channels() -> Vec<ChannelInfo> {
    let defs: [(&'static str, f64, bool); 26] = [
        ("CH36", 5180.0, true),
        ("CH40", 5200.0, true),
        ("CH44", 5220.0, true),
        ("CH48", 5240.0, true),
        ("CH52", 5260.0, false),
        ("CH56", 5280.0, false),
        ("CH60", 5300.0, false),
        ("CH64", 5320.0, false),
        ("CH100", 5500.0, false),
        ("CH104", 5520.0, false),
        ("CH108", 5540.0, false),
        ("CH112", 5560.0, false),
        ("CH116", 5580.0, false),
        ("CH120", 5600.0, false),
        ("CH124", 5620.0, false),
        ("CH128", 5640.0, false),
        ("CH132", 5660.0, false),
        ("CH136", 5680.0, false),
        ("CH140", 5700.0, false),
        ("CH144", 5720.0, false),
        ("CH149", 5745.0, true),
        ("CH153", 5765.0, true),
        ("CH157", 5785.0, true),
        ("CH161", 5805.0, true),
        ("CH165", 5825.0, true),
        ("Wi-Fi 6E", 5962.5, true),
    ];

    defs.into_iter()
        .map(|(name, center_mhz, primary)| ChannelInfo {
            name,
            center_mhz,
            bandwidth_mhz: if name == "Wi-Fi 6E" { 75.0 } else { 20.0 },
            primary,
            group: OverlayGroup::Wifi5G,
        })
        .collect()
}

fn gnss_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "GPS L5 / GAL E5a",
            center_mhz: 1176.45,
            bandwidth_mhz: 24.0,
            primary: true,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "GAL E5b / BDS B2b",
            center_mhz: 1207.14,
            bandwidth_mhz: 24.0,
            primary: false,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "GPS L2",
            center_mhz: 1227.60,
            bandwidth_mhz: 20.46,
            primary: true,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "GLO L2",
            center_mhz: 1246.00,
            bandwidth_mhz: 12.0,
            primary: false,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "GAL E6",
            center_mhz: 1278.75,
            bandwidth_mhz: 40.0,
            primary: false,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "BDS B1I",
            center_mhz: 1561.10,
            bandwidth_mhz: 4.1,
            primary: false,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "GPS L1 / GAL E1",
            center_mhz: 1575.42,
            bandwidth_mhz: 20.46,
            primary: true,
            group: OverlayGroup::Gnss,
        },
        ChannelInfo {
            name: "GLO L1",
            center_mhz: 1602.00,
            bandwidth_mhz: 14.0,
            primary: true,
            group: OverlayGroup::Gnss,
        },
    ]
}

fn aviation_sat_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "VOR/ILS",
            center_mhz: 113.0,
            bandwidth_mhz: 10.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Air Guard 121.5",
            center_mhz: 121.5,
            bandwidth_mhz: 0.2,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Airband AM",
            center_mhz: 127.5,
            bandwidth_mhz: 19.0,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "ACARS",
            center_mhz: 131.55,
            bandwidth_mhz: 0.1,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "NOAA APT",
            center_mhz: 137.5,
            bandwidth_mhz: 1.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "ISS Voice",
            center_mhz: 145.8,
            bandwidth_mhz: 0.1,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Marine Ch16",
            center_mhz: 156.8,
            bandwidth_mhz: 0.1,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "AIS 1/2",
            center_mhz: 162.0,
            bandwidth_mhz: 0.2,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Mil Air Guard",
            center_mhz: 243.0,
            bandwidth_mhz: 0.5,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Mil Air UHF",
            center_mhz: 312.5,
            bandwidth_mhz: 175.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Radiosonde",
            center_mhz: 403.0,
            bandwidth_mhz: 4.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "EPIRB 406",
            center_mhz: 406.05,
            bandwidth_mhz: 0.1,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "SSR 1030",
            center_mhz: 1030.0,
            bandwidth_mhz: 4.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "ADS-B 1090",
            center_mhz: 1090.0,
            bandwidth_mhz: 2.0,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Inmarsat L",
            center_mhz: 1542.0,
            bandwidth_mhz: 34.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Iridium",
            center_mhz: 1621.25,
            bandwidth_mhz: 10.5,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Weather Sat HRPT",
            center_mhz: 1695.0,
            bandwidth_mhz: 20.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "S-Band Sat",
            center_mhz: 2245.0,
            bandwidth_mhz: 90.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Globalstar Sat",
            center_mhz: 2491.75,
            bandwidth_mhz: 16.5,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "S-Band Radar (ASR/Wx)",
            center_mhz: 2850.0,
            bandwidth_mhz: 300.0,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "S-Band Mil/Nav Radar",
            center_mhz: 3200.0,
            bandwidth_mhz: 400.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "C-Band Sat DL",
            center_mhz: 3950.0,
            bandwidth_mhz: 500.0,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Radio Altimeter",
            center_mhz: 4300.0,
            bandwidth_mhz: 200.0,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Weather Radar C",
            center_mhz: 5625.0,
            bandwidth_mhz: 50.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "C-Band Sat UL",
            center_mhz: 6175.0,
            bandwidth_mhz: 500.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Starlink Ku DL",
            center_mhz: 11700.0,
            bandwidth_mhz: 2000.0,
            primary: true,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Starlink Ku UL",
            center_mhz: 14250.0,
            bandwidth_mhz: 500.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Starlink Ka DL",
            center_mhz: 18550.0,
            bandwidth_mhz: 1500.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
        ChannelInfo {
            name: "Starlink Ka UL",
            center_mhz: 28750.0,
            bandwidth_mhz: 2500.0,
            primary: false,
            group: OverlayGroup::AviationSat,
        },
    ]
}

fn license_free_ism_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "NFC/RFID 13.56",
            center_mhz: 13.56,
            bandwidth_mhz: 0.1,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "CB 27M",
            center_mhz: 27.185,
            bandwidth_mhz: 0.44,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "RC 40M",
            center_mhz: 40.68,
            bandwidth_mhz: 0.2,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "RC 72M",
            center_mhz: 72.5,
            bandwidth_mhz: 1.0,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "Key/TPMS 315",
            center_mhz: 315.0,
            bandwidth_mhz: 1.0,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "ISM 433.92",
            center_mhz: 433.92,
            bandwidth_mhz: 1.74,
            primary: true,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "PMR446 (EU)",
            center_mhz: 446.1,
            bandwidth_mhz: 0.2,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "특정소출력 447",
            center_mhz: 447.75,
            bandwidth_mhz: 0.3,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "생활무전 K-FRS",
            center_mhz: 449.006,
            bandwidth_mhz: 0.52,
            primary: true,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "US FRS/GMRS",
            center_mhz: 462.6,
            bandwidth_mhz: 0.5,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "LoRa EU868",
            center_mhz: 868.3,
            bandwidth_mhz: 2.0,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "ISM 915 / ELRS",
            center_mhz: 915.0,
            bandwidth_mhz: 26.0,
            primary: true,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "LoRa KR920",
            center_mhz: 922.1,
            bandwidth_mhz: 2.4,
            primary: true,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "Hi-Pass DSRC",
            center_mhz: 5800.0,
            bandwidth_mhz: 20.0,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
        ChannelInfo {
            name: "C-V2X / ITS",
            center_mhz: 5890.0,
            bandwidth_mhz: 70.0,
            primary: false,
            group: OverlayGroup::LicenseFreeIsm,
        },
    ]
}

fn licensed_radio_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "HAM 160m",
            center_mhz: 1.9,
            bandwidth_mhz: 0.2,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 80m",
            center_mhz: 3.65,
            bandwidth_mhz: 0.3,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 40m",
            center_mhz: 7.1,
            bandwidth_mhz: 0.2,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 20m",
            center_mhz: 14.175,
            bandwidth_mhz: 0.35,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 15m",
            center_mhz: 21.225,
            bandwidth_mhz: 0.45,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 10m",
            center_mhz: 28.85,
            bandwidth_mhz: 1.7,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 6m",
            center_mhz: 52.0,
            bandwidth_mhz: 4.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 2m",
            center_mhz: 145.0,
            bandwidth_mhz: 2.0,
            primary: true,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "업무 VHF",
            center_mhz: 160.0,
            bandwidth_mhz: 28.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "TRS / TETRA",
            center_mhz: 390.0,
            bandwidth_mhz: 20.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "업무 UHF 423",
            center_mhz: 423.0,
            bandwidth_mhz: 2.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 70cm",
            center_mhz: 435.0,
            bandwidth_mhz: 10.0,
            primary: true,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "업무 UHF 449",
            center_mhz: 449.5,
            bandwidth_mhz: 1.5,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "PS-LTE UL",
            center_mhz: 723.0,
            bandwidth_mhz: 10.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "PS-LTE DL",
            center_mhz: 778.0,
            bandwidth_mhz: 10.0,
            primary: true,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 23cm",
            center_mhz: 1280.0,
            bandwidth_mhz: 40.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 13cm",
            center_mhz: 2425.0,
            bandwidth_mhz: 50.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "M/W Backhaul / Mil",
            center_mhz: 4600.0,
            bandwidth_mhz: 400.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
        ChannelInfo {
            name: "HAM 5cm",
            center_mhz: 5750.0,
            bandwidth_mhz: 200.0,
            primary: false,
            group: OverlayGroup::LicensedRadio,
        },
    ]
}

fn cellular_kr_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "LTE B28 (700)",
            center_mhz: 780.5,
            bandwidth_mhz: 45.0,
            primary: false,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "LTE B5 (850)",
            center_mhz: 881.5,
            bandwidth_mhz: 25.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "LTE B8 (900)",
            center_mhz: 954.5,
            bandwidth_mhz: 11.0,
            primary: false,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "LTE B3 (1.8G)",
            center_mhz: 1842.5,
            bandwidth_mhz: 75.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "LTE B1 (2.1G)",
            center_mhz: 2140.0,
            bandwidth_mhz: 60.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "LTE B40 (2.3G)",
            center_mhz: 2350.0,
            bandwidth_mhz: 100.0,
            primary: false,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "LTE B7 (2.6G)",
            center_mhz: 2655.0,
            bandwidth_mhz: 70.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "5G LGU+ n78",
            center_mhz: 3460.0,
            bandwidth_mhz: 80.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "5G KT n78",
            center_mhz: 3550.0,
            bandwidth_mhz: 100.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "5G SKT n78",
            center_mhz: 3650.0,
            bandwidth_mhz: 100.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "5G n79 (4.7G)",
            center_mhz: 4700.0,
            bandwidth_mhz: 600.0,
            primary: false,
            group: OverlayGroup::Cellular,
        },
        ChannelInfo {
            name: "이음5G KR",
            center_mhz: 4770.0,
            bandwidth_mhz: 100.0,
            primary: true,
            group: OverlayGroup::Cellular,
        },
    ]
}

fn broadcast_channels() -> Vec<ChannelInfo> {
    vec![
        ChannelInfo {
            name: "AM MW",
            center_mhz: 1.35,
            bandwidth_mhz: 0.7,
            primary: false,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "SW 49m",
            center_mhz: 6.05,
            bandwidth_mhz: 0.3,
            primary: false,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "SW 31m",
            center_mhz: 9.65,
            bandwidth_mhz: 0.5,
            primary: false,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "SW 25m",
            center_mhz: 11.85,
            bandwidth_mhz: 0.5,
            primary: false,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "FM 91.9",
            center_mhz: 91.9,
            bandwidth_mhz: 0.2,
            primary: false,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "FM 95.9",
            center_mhz: 95.9,
            bandwidth_mhz: 0.2,
            primary: true,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "FM 98.1",
            center_mhz: 98.1,
            bandwidth_mhz: 0.2,
            primary: false,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "FM 107.7",
            center_mhz: 107.7,
            bandwidth_mhz: 0.2,
            primary: true,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "T-DMB",
            center_mhz: 195.0,
            bandwidth_mhz: 42.0,
            primary: true,
            group: OverlayGroup::Broadcast,
        },
        ChannelInfo {
            name: "UHF DTV",
            center_mhz: 584.0,
            bandwidth_mhz: 228.0,
            primary: true,
            group: OverlayGroup::Broadcast,
        },
    ]
}
