use super::{Driver, Identity, Stock};

pub static D110: Driver = Driver {
    id: "niimbot_d110",
    dpi: 203,
    model: "NIIMBOT D110",
    summary: "12–15 mm labels · Bluetooth LE",
    rotated: true,
    verified: false,
    names: &[
        Identity::exact("D110", &["NIIMBOT"]),
        Identity::prefix("D110-", &["NIIMBOT"]),
        Identity::prefix("D110_", &["NIIMBOT"]),
    ],
    labels: &LABELS,
    tape: &TAPE,
    default_continuous: false,
    default_label: 4,
    default_tape: 2,
    dimensions: dimensions,
    encode: encode_d110,
    #[cfg(target_arch = "wasm32")]
    transport: browser::D110_TRANSPORT,
};

pub static D11: Driver = Driver {
    id: "niimbot_d11",
    dpi: 203,
    model: "NIIMBOT D11 / D11S",
    summary: "12–15 mm labels · Bluetooth LE",
    rotated: true,
    verified: false,
    names: &[
        Identity::exact("D11", &["NIIMBOT"]),
        Identity::prefix("D11-", &["NIIMBOT"]),
        Identity::prefix("D11_", &["NIIMBOT"]),
        Identity::exact("D11S", &["NIIMBOT"]),
        Identity::prefix("D11S-", &["NIIMBOT"]),
        Identity::prefix("D11S_", &["NIIMBOT"]),
    ],
    labels: &LABELS,
    tape: &TAPE,
    default_continuous: false,
    default_label: 4,
    default_tape: 2,
    dimensions: dimensions,
    encode: encode_d11,
    #[cfg(target_arch = "wasm32")]
    transport: browser::D11_TRANSPORT,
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

    pub const D110_TRANSPORT: Transport = Transport {
        send: |packets| send("niimbot_d110", packets),
        mac: None,
    };

    pub const D11_TRANSPORT: Transport = Transport {
        send: |packets| send("niimbot_d11", packets),
        mac: None,
    };
}

pub const LABELS: [(usize, usize); 6] =
    [(22, 12), (30, 12), (30, 14), (40, 12), (40, 14), (50, 14)];

pub const TAPE: [(usize, usize); 6] =
    [(20, 15), (30, 15), (40, 15), (50, 15), (60, 15), (80, 15)];

const HEAD_WIDTH: usize = 96;
const ROW_BYTES: usize = HEAD_WIDTH / 8;

fn dimensions(stock: Stock) -> (usize, usize) {
    let margin = if stock.continuous {
        0
    } else if stock.length < 40 {
        16
    } else {
        20
    };
    (
        stock.length * 8 - 2 * margin,
        if stock.width == 12 { 80 } else { 88 },
    )
}

pub fn frame(cmd: u8, data: &[u8]) -> Vec<u8> {
    let len = data.len() as u8;
    let mut xor = cmd ^ len;
    for &b in data {
        xor ^= b;
    }
    let mut packet = Vec::with_capacity(data.len() + 8);
    if cmd == 0xC1 {
        packet.push(0x03);
    }
    packet.extend_from_slice(&[0x55, 0x55, cmd, len]);
    packet.extend_from_slice(data);
    packet.extend_from_slice(&[xor, 0xAA, 0xAA]);
    packet
}

fn rotate_rows(stock: Stock, pixels: &[u8]) -> Vec<[u8; ROW_BYTES]> {
    let (w, h) = dimensions(stock);
    assert_eq!(pixels.len(), w * h);
    let inset = (HEAD_WIDTH - h) / 2;
    let mut rows = vec![[0u8; ROW_BYTES]; w];
    for x in 0..w {
        let row = &mut rows[w - 1 - x];
        for y in 0..h {
            if pixels[y * w + x] != 0 {
                let bit = y + inset;
                row[bit / 8] |= 0x80 >> (bit % 8);
            }
        }
    }
    rows
}

fn pixel_counts(row: &[u8; ROW_BYTES]) -> [u8; 3] {
    let mut parts = [0u8; 3];
    for (i, &b) in row.iter().enumerate() {
        parts[i / 4] = parts[i / 4].wrapping_add(b.count_ones() as u8);
    }
    parts
}

fn encode_job(stock: Stock, pixels: &[u8], include_width: bool) -> Vec<Vec<u8>> {
    let rows = rotate_rows(stock, pixels);
    let total_rows = rows.len() as u16;
    let label_type = if stock.continuous { 3u8 } else { 1u8 };

    let mut packets = Vec::new();
    // Set density (2), label type, start print, clear buffer, start page.
    packets.push(frame(0x21, &[2]));
    packets.push(frame(0x23, &[label_type]));
    packets.push(frame(0x01, &[1]));
    packets.push(frame(0x20, &[1]));
    packets.push(frame(0x03, &[1]));

    // Set page size: D110 uses (rows, head_width); D11 v1 uses (rows).
    if include_width {
        let mut sz = [0u8; 4];
        sz[0..2].copy_from_slice(&total_rows.to_be_bytes());
        sz[2..4].copy_from_slice(&(HEAD_WIDTH as u16).to_be_bytes());
        packets.push(frame(0x13, &sz));
    } else {
        packets.push(frame(0x13, &total_rows.to_be_bytes()));
    }
    packets.push(frame(0x15, &1u16.to_be_bytes()));

    // Emit coalesced empty (0x84) and bitmap (0x85) rows.
    let mut idx = 0usize;
    while idx < rows.len() {
        let row = &rows[idx];
        let mut repeat = 1usize;
        while idx + repeat < rows.len() && repeat < 255 && &rows[idx + repeat] == row {
            repeat += 1;
        }
        let row_num = (idx as u16).to_be_bytes();
        if row.iter().all(|&b| b == 0) {
            packets.push(frame(0x84, &[row_num[0], row_num[1], repeat as u8]));
        } else {
            let counts = pixel_counts(row);
            let mut payload = Vec::with_capacity(6 + ROW_BYTES);
            payload.extend_from_slice(&row_num);
            payload.extend_from_slice(&counts);
            payload.push(repeat as u8);
            payload.extend_from_slice(row);
            packets.push(frame(0x85, &payload));
        }
        idx += repeat;
    }

    packets.push(frame(0xE3, &[1]));
    packets.push(frame(0xF3, &[1]));
    packets
}

fn encode_d110(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    encode_job(stock, pixels, true)
}

fn encode_d11(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    encode_job(stock, pixels, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_have_valid_xor_and_connect_prefix() {
        let pkt = frame(0xDC, &[1]);
        assert_eq!(pkt, [0x55, 0x55, 0xDC, 1, 1, 0xDC, 0xAA, 0xAA]);
        let conn = frame(0xC1, &[1]);
        assert_eq!(conn[0], 0x03);
        assert_eq!(&conn[1..3], &[0x55, 0x55]);
        assert_eq!(&conn[conn.len() - 2..], &[0xAA, 0xAA]);
    }

    #[test]
    fn d110_and_d11_page_size_and_coalescing() {
        let stock = Stock {
            length: 40,
            width: 14,
            continuous: false,
        };
        let (w, h) = dimensions(stock);
        assert_eq!((w, h), (280, 88));
        let mut pixels = vec![0u8; w * h];
        pixels[0] = 1;
        let d110 = encode_d110(stock, &pixels);
        let d11 = encode_d11(stock, &pixels);
        // SET_PAGE_SIZE is packet index 5.
        assert_eq!(d110[5][2], 0x13);
        assert_eq!(d110[5][3], 4);
        assert_eq!(&d110[5][4..8], &[0x01, 0x18, 0x00, 0x60]);
        assert_eq!(d11[5][2], 0x13);
        assert_eq!(d11[5][3], 2);
        assert_eq!(&d11[5][4..6], &[0x01, 0x18]);
        // Coalescing collapses the 279 blank rows into at most two 0x84 packets.
        assert!(d110.iter().any(|p| p[2] == 0x84));
        assert!(d110.iter().any(|p| p[2] == 0x85));
        assert_eq!(d110.last().unwrap()[2], 0xF3);
    }
}
