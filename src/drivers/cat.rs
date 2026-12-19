use super::{Driver, Identity, Stock};

pub static TINY: Driver = Driver {
    id: "cat_tiny",
    dpi: 200,
    model: "Cat / Pocket Printer (51 78)",
    summary: "58 mm thermal roll · Bluetooth LE",
    rotated: false,
    verified: false,
    names: &[
        Identity::exact("GB01", &["Cat Printer", "Tiny Print"]),
        Identity::exact("GB02", &["Cat Printer", "Tiny Print"]),
        Identity::exact("GB03", &["Cat Printer", "Tiny Print"]),
        Identity::exact("GT01", &["Cat Printer", "Tiny Print"]),
        Identity::exact("GT02", &["Cat Printer", "Tiny Print"]),
        Identity::exact("MX02", &["Fun Print"]),
        Identity::exact("MX03", &["Fun Print"]),
        Identity::exact("MX05", &["Fun Print"]),
        Identity::exact("MX06", &["Fun Print"]),
        Identity::exact("MX08", &["Fun Print"]),
        Identity::exact("MX09", &["Fun Print"]),
        Identity::exact("MX10", &["Fun Print"]),
        Identity::exact("MX11", &["Fun Print"]),
        Identity::exact("MX12", &["Fun Print"]),
        Identity::prefix("Pocket Printer", &["Tiny Print"]),
        Identity::prefix("IprintIt", &["Tiny Print"]),
        Identity::prefix("SeznikNeo", &["Tiny Print"]),
        Identity::prefix("CMT-0510", &["Tiny Print"]),
        Identity::prefix("ewtto ET-Z0504", &["Tiny Print"]),
        Identity::prefix("AZ-P2108X", &["Fun Print"]),
    ],
    labels: &[],
    tape: &TAPE,
    default_continuous: true,
    default_label: 0,
    default_tape: 1,
    dimensions: dimensions,
    encode: encode_tiny,
    #[cfg(target_arch = "wasm32")]
    transport: browser::TINY_TRANSPORT,
};

pub static V5X: Driver = Driver {
    id: "funprint_v5x",
    dpi: 203,
    model: "Fun Print MXW01 / X1 (V5X)",
    summary: "58 mm roll · 40–50 mm labels",
    rotated: false,
    verified: false,
    names: &[
        Identity::exact("MXW01", &["Fun Print", "iBleem"]),
        Identity::exact("MXW01-1", &["Fun Print", "iBleem"]),
        Identity::exact("X1", &["Fun Print", "iBleem"]),
        Identity::exact("X2", &["Fun Print", "iBleem"]),
        Identity::exact("YT01", &["Fun Print", "iBleem"]),
        Identity::exact("YT02", &["Fun Print", "iBleem"]),
        Identity::exact("KERUI", &["Fun Print"]),
        Identity::exact("BQ17", &["Fun Print"]),
        Identity::exact("AI01", &["Fun Print"]),
        Identity::exact("JK01", &["Fun Print"]),
        Identity::exact("BH03", &["Fun Print"]),
    ],
    labels: &LABELS,
    tape: &TAPE,
    default_continuous: false,
    default_label: 2,
    default_tape: 1,
    dimensions: dimensions,
    encode: encode_v5x,
    #[cfg(target_arch = "wasm32")]
    transport: browser::V5X_TRANSPORT,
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

    pub const TINY_TRANSPORT: Transport = Transport {
        send: |packets| send("cat_tiny", packets),
        mac: None,
    };

    pub const V5X_TRANSPORT: Transport = Transport {
        send: |packets| send("funprint_v5x", packets),
        mac: None,
    };
}

// 58 mm thermal roll (48 mm / 384-dot printable head).
pub const LABELS: [(usize, usize); 6] = [
    (20, 40), (15, 50), (30, 50), (50, 50), (70, 50), (80, 50),
];
pub const TAPE: [(usize, usize); 8] = [
    (30, 58), (50, 58), (80, 58), (100, 58),
    (30, 50), (50, 50), (80, 50), (100, 50),
];

const HEAD_WIDTH: usize = 384;
const ROW_BYTES: usize = HEAD_WIDTH / 8;

fn dimensions(stock: Stock) -> (usize, usize) {
    let w = (stock.width * 8).min(HEAD_WIDTH);
    let h = (stock.length * 8).max(32);
    (w, h)
}

pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn frame(prefix: [u8; 2], cmd: u8, payload: &[u8]) -> Vec<u8> {
    let len = (payload.len() as u16).to_le_bytes();
    let mut pkt = Vec::with_capacity(payload.len() + 8);
    pkt.extend_from_slice(&[prefix[0], prefix[1], cmd, 0x00, len[0], len[1]]);
    pkt.extend_from_slice(payload);
    pkt.push(crc8(payload));
    pkt.push(0xFF);
    pkt
}

// Both Tiny (51 78) and V5X (22 21) use LSB-first 48-byte rows across the 384-dot head.
fn pack_lsb_rows(stock: Stock, pixels: &[u8]) -> Vec<[u8; ROW_BYTES]> {
    let (w, h) = dimensions(stock);
    assert_eq!(pixels.len(), w * h);
    let left_pad = (HEAD_WIDTH - w) / 2;
    let mut rows = vec![[0u8; ROW_BYTES]; h];
    for y in 0..h {
        let row = &mut rows[y];
        for x in 0..w {
            if pixels[y * w + x] != 0 {
                let bit = x + left_pad;
                row[bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    rows
}

fn encode_tiny(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    let p = [0x51, 0x78];
    let mut packets = Vec::new();
    // Blackening level 3, thermal energy 8000, image mode, speed 25.
    packets.push(frame(p, 0xA4, &[0x33]));
    packets.push(frame(p, 0xAF, &8000u16.to_le_bytes()));
    packets.push(frame(p, 0xBE, &[0x00]));
    packets.push(frame(p, 0xBD, &[25]));
    for row in pack_lsb_rows(stock, pixels) {
        packets.push(frame(p, 0xA2, &row));
    }
    packets.push(frame(p, 0xA1, &[0x30, 0x00]));
    packets.push(frame(p, 0xA1, &[0x30, 0x00]));
    packets.push(frame(p, 0xA6, &[0x05]));
    packets
}

fn encode_v5x(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    let rows = pack_lsb_rows(stock, pixels);
    let h_le = (rows.len() as u16).to_le_bytes();
    let mode = if stock.continuous { 0x00 } else { 0x01 };

    // Packet 0: density (control char 0xAE01).
    let density = frame([0x22, 0x21], 0xA2, &[0x5D]);
    // Packet 1: start print header A9 (control char 0xAE01; literal zero footer).
    let start = vec![
        0x22, 0x21, 0xA9, 0x00, 0x04, 0x00, h_le[0], h_le[1], 0x30, mode, 0x00, 0x00,
    ];
    // Packet 2: raw LSB-first raster stream (bulk char 0xAE03).
    let mut raster = Vec::with_capacity(rows.len() * ROW_BYTES);
    for row in &rows {
        raster.extend_from_slice(row);
    }
    // Packet 3: finalize print (control char 0xAE01).
    let finalize = vec![0x22, 0x21, 0xAD, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
    vec![density, start, raster, finalize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_uses_5178_crc8_and_lsb_rows() {
        assert_eq!(crc8(&[0x10]), 0x70);
        let stock = Stock {
            length: 30,
            width: 50,
            continuous: true,
        };
        let (w, h) = dimensions(stock);
        assert_eq!((w, h), (384, 240));
        let mut pixels = vec![0u8; w * h];
        pixels[0] = 1; // bit 0 -> 0x01 in LSB-first row
        let job = encode_tiny(stock, &pixels);
        assert_eq!(&job[0][0..3], &[0x51, 0x78, 0xA4]);
        assert_eq!(job[4][2], 0xA2);
        assert_eq!(job[4][6], 0x01);
        assert_eq!(*job[4].last().unwrap(), 0xFF);
        assert_eq!(job.last().unwrap()[2], 0xA6);
    }

    #[test]
    fn v5x_splits_control_bulk_raster_and_finalize() {
        let stock = Stock {
            length: 30,
            width: 50,
            continuous: false,
        };
        let (w, h) = dimensions(stock);
        let job = encode_v5x(stock, &vec![0u8; w * h]);
        assert_eq!(job.len(), 4);
        assert_eq!(&job[0][0..3], &[0x22, 0x21, 0xA2]);
        assert_eq!(
            job[1],
            [0x22, 0x21, 0xA9, 0x00, 0x04, 0x00, 240, 0, 0x30, 0x01, 0, 0]
        );
        assert_eq!(job[2].len(), 240 * 48);
        assert_eq!(job[3], [0x22, 0x21, 0xAD, 0x00, 0x01, 0x00, 0, 0, 0]);
    }
}
