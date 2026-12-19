use super::{Driver, Identity, Stock};

pub static M110: Driver = Driver {
    id: "phomemo_m110",
    dpi: 203,
    model: "Phomemo M110 / M120",
    summary: "30–50 mm labels · Bluetooth LE",
    rotated: false,
    verified: false,
    names: &[
        Identity::exact("M110", &["Phomemo", "Print Master"]),
        Identity::exact("M110S", &["Phomemo", "Print Master"]),
        Identity::exact("M110s", &["Phomemo", "Print Master"]),
        Identity::exact("M110R", &["Phomemo", "Print Master"]),
        Identity::exact("M110r", &["Phomemo", "Print Master"]),
        Identity::exact("M120", &["Phomemo", "Print Master"]),
        Identity::exact("M108", &["Phomemo", "Print Master"]),
        Identity::exact("M108_Z", &["Phomemo", "Print Master"]),
        Identity::exact("M108TA", &["Phomemo", "Print Master"]),
        Identity::exact("M109", &["Phomemo", "Print Master"]),
        Identity::exact("M105", &["Phomemo", "Print Master"]),
        Identity::exact("M102", &["Phomemo", "Print Master"]),
        Identity::prefix("Q042", &["Print Master"]),
        Identity::prefix("Q045", &["Print Master"]),
        Identity::prefix("Q061", &["Print Master"]),
        Identity::prefix("Q062", &["Print Master"]),
        Identity::prefix("Q194", &["Print Master"]),
        Identity::prefix("Q306", &["Print Master"]),
        Identity::prefix("Q481", &["Print Master"]),
        Identity::prefix("Q485", &["Print Master"]),
    ],
    labels: &M110_LABELS,
    tape: &TAPE,
    default_continuous: false,
    default_label: 3,
    default_tape: 1,
    dimensions: dimensions,
    encode: encode_m110,
    #[cfg(target_arch = "wasm32")]
    transport: browser::M110_TRANSPORT,
};

pub static M02: Driver = Driver {
    id: "phomemo_m02",
    dpi: 203,
    model: "Phomemo M02 / T02",
    summary: "53 mm roll · 50 mm stickers",
    rotated: false,
    verified: false,
    names: &[
        Identity::exact("M02", &["Phomemo"]),
        Identity::exact("M02C", &["Phomemo"]),
        Identity::exact("M02X", &["Phomemo"]),
        Identity::exact("M02D", &["Phomemo"]),
        Identity::exact("M02E", &["Phomemo"]),
        Identity::exact("T02", &["Phomemo"]),
        Identity::exact("T02E", &["Phomemo"]),
        Identity::exact("C02E", &["Phomemo"]),
        Identity::exact("Mr.in", &["Phomemo"]),
        Identity::exact("Mr.in_M02", &["Phomemo"]),
    ],
    labels: &M02_LABELS,
    tape: &M02_TAPE,
    default_continuous: true,
    default_label: 0,
    default_tape: 1,
    dimensions: dimensions,
    encode: encode_m02,
    #[cfg(target_arch = "wasm32")]
    transport: browser::M02_TRANSPORT,
};

#[cfg(target_arch = "wasm32")]
mod browser {
    use crate::drivers::Transport;
    use js_sys::{Array, Promise};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(module = "/web/bluetooth.js")]
    extern "C" {
        #[wasm_bindgen(js_name = sendJob)]
        fn send(driver: &str, packets: Array) -> Promise;
    }

    pub const M110_TRANSPORT: Transport = Transport {
        send: |packets| send("phomemo_m110", packets),
        mac: None,
    };

    pub const M02_TRANSPORT: Transport = Transport {
        send: |packets| send("phomemo_m02", packets),
        mac: None,
    };
}

// Sizes are (length along feed direction, width across thermal head) in mm.
pub const M110_LABELS: [(usize, usize); 6] = [
    (20, 30),
    (20, 40),
    (30, 40),
    (30, 50),
    (50, 50),
    (80, 50),
];

pub const M02_LABELS: [(usize, usize); 3] = [(30, 50), (50, 50), (80, 50)];

pub const TAPE: [(usize, usize); 4] = [(30, 50), (50, 50), (80, 50), (100, 50)];

const M02_TAPE: [(usize, usize); 8] = [
    (30, 53), (50, 53), (80, 53), (100, 53),
    (30, 50), (50, 50), (80, 50), (100, 50),
];

const HEAD_WIDTH: usize = 384;
const ROW_BYTES: usize = HEAD_WIDTH / 8;

fn dimensions(stock: Stock) -> (usize, usize) {
    let w = (stock.width * 8).min(HEAD_WIDTH);
    let margin = if stock.continuous { 0 } else { 12 };
    let h = (stock.length * 8).saturating_sub(2 * margin).max(32);
    (w, h)
}

fn pack_centered_rows(stock: Stock, pixels: &[u8], top_pad: usize) -> (usize, Vec<u8>) {
    let (w, h) = dimensions(stock);
    assert_eq!(pixels.len(), w * h);
    let total_h = h + top_pad;
    let left_pad = (HEAD_WIDTH - w) / 2;
    let mut out = vec![0u8; total_h * ROW_BYTES];
    for y in 0..h {
        let dst = (y + top_pad) * ROW_BYTES;
        for x in 0..w {
            if pixels[y * w + x] != 0 {
                let bit = x + left_pad;
                out[dst + bit / 8] |= 0x80 >> (bit % 8);
            }
        }
    }
    (total_h, out)
}

fn gs_v0_packet(rows: usize, raster: &[u8]) -> Vec<u8> {
    let x_bytes = (ROW_BYTES as u16).to_le_bytes();
    let y_lines = (rows as u16).to_le_bytes();
    let mut pkt = Vec::with_capacity(8 + raster.len());
    pkt.extend_from_slice(&[
        0x1D, 0x76, 0x30, 0x00, x_bytes[0], x_bytes[1], y_lines[0], y_lines[1],
    ]);
    pkt.extend_from_slice(raster);
    pkt
}

fn encode_m110(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    let (rows, raster) = pack_centered_rows(stock, pixels, 0);
    let setup = vec![0x1F, 0x11, 0x02, 0x0A, 0x1B, 0x40];
    vec![setup, gs_v0_packet(rows, &raster)]
}

fn encode_m02(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    let (rows, raster) = pack_centered_rows(stock, pixels, 4);
    let setup = vec![
        0x1B, 0x40, // ESC @ init
        0x1F, 0x11, 0x02, 0x02, // density level 2
        0x1F, 0x11, 0x37, 0x64, // density coefficient 100
        0x1F, 0x11, 0x0B, // paper media
        0x1F, 0x11, 0x35, 0x00, // uncompressed raster
    ];
    let feed = vec![0x1B, 0x64, 0x02, 0x1B, 0x64, 0x02];
    vec![setup, gs_v0_packet(rows, &raster), feed]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m110_centers_narrow_labels_and_emits_gs_v0() {
        let stock = Stock {
            length: 30,
            width: 40,
            continuous: false,
        };
        let (w, h) = dimensions(stock);
        assert_eq!((w, h), (320, 216));
        let mut pixels = vec![0u8; w * h];
        pixels[0] = 1; // top-left pixel -> bit 32 (byte 4, MSB 0x80)
        let job = encode_m110(stock, &pixels);
        assert_eq!(job.len(), 2);
        assert_eq!(job[0], [0x1F, 0x11, 0x02, 0x0A, 0x1B, 0x40]);
        assert_eq!(&job[1][0..8], &[0x1D, 0x76, 0x30, 0x00, 48, 0, 216, 0]);
        assert_eq!(job[1][8 + 4], 0x80);
    }

    #[test]
    fn m02_includes_top_padding_and_feed_trailer() {
        let stock = Stock {
            length: 50,
            width: 50,
            continuous: true,
        };
        let (w, h) = dimensions(stock);
        assert_eq!((w, h), (384, 400));
        let job = encode_m02(stock, &vec![0u8; w * h]);
        assert_eq!(job.len(), 3);
        assert_eq!(&job[1][0..8], &[0x1D, 0x76, 0x30, 0x00, 48, 0, 148, 1]);
        assert_eq!(job[2], [0x1B, 0x64, 0x02, 0x1B, 0x64, 0x02]);
    }
}
