use super::{Driver, Identity, Stock};

pub static P1: Driver = Driver {
    id: "eleph_p1",
    dpi: 203,
    model: "Eleph-label P1 (TSPL)",
    summary: "40–50 mm TSPL labels · Bluetooth LE",
    rotated: false,
    verified: false,
    names: &[Identity::prefix("P1_", &["Eleph-label", "ToPrint"])],
    labels: &LABELS,
    tape: &TAPE,
    default_continuous: false,
    default_label: 2,
    default_tape: 1,
    dimensions: dimensions,
    encode: encode_p1,
    #[cfg(target_arch = "wasm32")]
    transport: browser::TRANSPORT,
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

    pub const TRANSPORT: Transport = Transport {
        send: |packets| send("eleph_p1", packets),
        mac: None,
    };
}

// Sizes are (length along feed direction, width across thermal head) in mm.
pub const LABELS: [(usize, usize); 5] = [(20, 40), (30, 40), (30, 50), (50, 50), (80, 50)];
pub const TAPE: [(usize, usize); 4] = [(30, 50), (50, 50), (80, 50), (100, 50)];

const HEAD_WIDTH: usize = 384;
const ROW_BYTES: usize = HEAD_WIDTH / 8;

fn dimensions(stock: Stock) -> (usize, usize) {
    let w = (stock.width * 8).min(HEAD_WIDTH);
    let h = (stock.length * 8).max(32);
    (w, h)
}

fn encode_p1(stock: Stock, pixels: &[u8]) -> Vec<Vec<u8>> {
    let (w, h) = dimensions(stock);
    assert_eq!(pixels.len(), w * h);
    let left_pad = (HEAD_WIDTH - w) / 2;

    // TSPL BITMAP uses inverted polarity (0 = ink, 1 = paper), MSB-first.
    let mut raster = vec![0xFFu8; h * ROW_BYTES];
    for y in 0..h {
        let dst = y * ROW_BYTES;
        for x in 0..w {
            if pixels[y * w + x] != 0 {
                let bit = x + left_pad;
                raster[dst + bit / 8] &= !(0x80 >> (bit % 8));
            }
        }
    }

    let w_mm = HEAD_WIDTH / 8;
    let h_mm = h / 8;
    let mut job = Vec::with_capacity(64 + raster.len());
    job.extend_from_slice(
        format!(
            "SIZE {w_mm} mm,{h_mm} mm\nDENSITY 8\nCLS\nDIRECTION 0\nBITMAP 0,0,{ROW_BYTES},{h},0,"
        )
        .as_bytes(),
    );
    job.extend_from_slice(&raster);
    job.extend_from_slice(b"\nPRINT 1,1\n");
    vec![job]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_tspl_header_and_inverted_bitmap() {
        let stock = Stock {
            length: 30,
            width: 50,
            continuous: false,
        };
        let (w, h) = dimensions(stock);
        assert_eq!((w, h), (384, 240));
        let mut pixels = vec![0u8; w * h];
        pixels[0] = 1;
        let job = encode_p1(stock, &pixels);
        assert_eq!(job.len(), 1);
        let prefix = b"SIZE 48 mm,30 mm\nDENSITY 8\nCLS\nDIRECTION 0\nBITMAP 0,0,48,240,0,";
        assert!(job[0].starts_with(prefix));
        // Top-left ink pixel clears MSB (0xFF -> 0x7F).
        assert_eq!(job[0][prefix.len()], 0x7F);
        assert!(job[0].ends_with(b"\nPRINT 1,1\n"));
    }
}
