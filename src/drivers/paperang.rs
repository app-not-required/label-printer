use super::{Driver, Identity, Stock};

pub static P2: Driver = Driver {
    id: "paperang_p2",
    dpi: 300,
    model: "Paperang P2",
    summary: "57 mm roll · 300 dpi",
    rotated: false,
    verified: false,
    names: &[
        Identity::prefix("Paperang", &["Paperang"]),
        Identity::prefix("Miaomiaoji", &["Paperang"]),
    ],
    labels: &[],
    tape: &TAPE,
    default_continuous: true,
    default_label: 0,
    default_tape: 1,
    dimensions: dimensions_p2,
    encode: encode_p2,
    #[cfg(target_arch = "wasm32")]
    transport: browser::P2_TRANSPORT,
};

pub static P1: Driver = Driver {
    id: "paperang_p1",
    dpi: 200,
    model: "Paperang P1 / D1",
    summary: "57 mm roll · 200 dpi",
    rotated: false,
    verified: false,
    names: &[Identity::prefix("Paperang_P1", &["Paperang"])],
    labels: &[],
    tape: &TAPE,
    default_continuous: true,
    default_label: 0,
    default_tape: 1,
    dimensions: dimensions_p1,
    encode: encode_p1,
    #[cfg(target_arch = "wasm32")]
    transport: browser::P1_TRANSPORT,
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

    pub const P2_TRANSPORT: Transport = Transport {
        send: |packets| send("paperang_p2", packets),
        mac: None,
    };

    pub const P1_TRANSPORT: Transport = Transport {
        send: |packets| send("paperang_p1", packets),
        mac: None,
    };
}

// 57 mm thermal roll (48 mm printable head: 576 dots @ 300 DPI for P2, 384 dots @ 200 DPI for P1/D1).
pub const TAPE: [(usize, usize); 8] = [
    (30, 57), (50, 57), (80, 57), (100, 57),
    (30, 50), (50, 50), (80, 50), (100, 50),
];

const CRC_SEED: u32 = 0x3576_9521;
const MAX_PACKET_DATA: usize = 1023;
const P2_WIDTH: usize = 576;
const P1_WIDTH: usize = 384;

pub fn crc32_paperang(data: &[u8]) -> u32 {
    let mut crc = !CRC_SEED;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

pub fn pack_packet(cmd: u8, remain: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 10);
    out.push(0x02);
    out.push(cmd);
    out.push(remain);
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32_paperang(data).to_le_bytes());
    out.push(0x03);
    out
}

fn dimensions_p2(stock: Stock) -> (usize, usize) {
    // 300 DPI ~= 12 dots/mm; clamp width to 576-dot printhead.
    let w = (stock.width * 12).min(P2_WIDTH);
    let h = (stock.length * 12).max(48);
    (w, h)
}

fn dimensions_p1(stock: Stock) -> (usize, usize) {
    let w = (stock.width * 8).min(P1_WIDTH);
    let h = (stock.length * 8).max(32);
    (w, h)
}

fn encode_paperang(stock: Stock, pixels: &[u8], head_width: usize, dims: fn(Stock) -> (usize, usize)) -> Vec<Vec<u8>> {
    let (w, h) = dims(stock);
    assert_eq!(pixels.len(), w * h);
    let row_bytes = head_width / 8;
    let left_pad = (head_width - w) / 2;

    let mut raster = vec![0u8; h * row_bytes];
    for y in 0..h {
        let dst = y * row_bytes;
        for x in 0..w {
            if pixels[y * w + x] != 0 {
                let bit = x + left_pad;
                raster[dst + bit / 8] |= 0x80 >> (bit % 8);
            }
        }
    }

    let mut packets = Vec::new();
    // Set CRC key, heat density (75), and brief pre-feed.
    packets.push(pack_packet(0x18, 0, &CRC_SEED.to_le_bytes()));
    packets.push(pack_packet(0x19, 0, &75u16.to_le_bytes()));
    packets.push(pack_packet(0x1A, 0, &16u16.to_le_bytes()));

    let lines_per_packet = MAX_PACKET_DATA / row_bytes;
    let chunk_bytes = lines_per_packet * row_bytes;
    let chunks: Vec<&[u8]> = raster.chunks(chunk_bytes).collect();
    let total = chunks.len();
    for (idx, chunk) in chunks.into_iter().enumerate() {
        let remain = (total - 1 - idx).min(255) as u8;
        packets.push(pack_packet(0x00, remain, chunk));
    }

    // Tear-off feed after printing.
    let post_feed: u16 = if head_width == P2_WIDTH { 150 } else { 100 };
    packets.push(pack_packet(0x1A, 0, &post_feed.to_le_bytes()));
    packets
}

fn encode_p2(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    encode_paperang(stock, pixels, P2_WIDTH, dimensions_p2)
}

fn encode_p1(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    encode_paperang(stock, pixels, P1_WIDTH, dimensions_p1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_paperang_seed() {
        assert_eq!(crc32_paperang(b""), 0x3576_9521);
        assert_eq!(crc32_paperang(&75u16.to_le_bytes()), 0x5EAE_C36F);
        assert_eq!(crc32_paperang(b"test"), 0x14FF_D61F);
    }

    #[test]
    fn p2_encodes_576px_packets_with_framing() {
        let stock = Stock {
            length: 30,
            width: 50,
            continuous: true,
        };
        let (w, h) = dimensions_p2(stock);
        assert_eq!((w, h), (576, 360));
        let mut pixels = vec![0u8; w * h];
        pixels[0] = 1;
        let job = encode_p2(stock, &pixels);
        // Header packets: CRC key (0x18), heat (0x19), pre-feed (0x1A).
        assert_eq!(job[0][0], 0x02);
        assert_eq!(job[0][1], 0x18);
        assert_eq!(*job[0].last().unwrap(), 0x03);
        assert_eq!(job[1][1], 0x19);
        // First bitmap chunk (0x00): 14 lines * 72 bytes = 1008 bytes <= 1023.
        assert_eq!(job[3][1], 0x00);
        let len = u16::from_le_bytes([job[3][3], job[3][4]]) as usize;
        assert_eq!(len, 14 * 72);
        assert_eq!(job[3][5], 0x80);
        // Post-feed (0x1A).
        assert_eq!(job.last().unwrap()[1], 0x1A);
    }
}
