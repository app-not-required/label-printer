use super::{Driver, Identity, Stock, hp6};

pub static DRIVER: Driver = Driver {
    id: "s001",
    dpi: 203,
    model: "Orgstra S001",
    summary: "12–15 mm labels · Bluetooth LE",
    rotated: true,
    verified: false,
    names: &[Identity::exact("S001", &["Orgstra", "Snap & Tag"])],
    labels: &LABELS,
    tape: &[
        (20, 15),
        (30, 15),
        (40, 15),
        (50, 15),
        (60, 15),
        (80, 15),
        (100, 15),
    ],
    default_continuous: false,
    default_label: 4,
    default_tape: 2,
    dimensions: S001::dimensions,
    encode: S001::job,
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
        send: |packets| send("s001", packets),
        mac: None,
    };
}

pub const LABELS: [(usize, usize); 6] =
    [(22, 14), (30, 14), (30, 15), (40, 12), (40, 14), (50, 14)];

trait S001 {
    fn dimensions(self) -> (usize, usize);
    fn raster(self, pixels: &[u8]) -> Vec<u8>;
    fn job(self, pixels: &[u8]) -> Vec<Vec<u8>>;
}

impl S001 for Stock {
    fn dimensions(self) -> (usize, usize) {
        let margin = if self.continuous {
            0
        } else if self.length < 40 {
            16
        } else {
            20
        };
        (
            self.length * 8 - 2 * margin,
            if self.width == 12 { 80 } else { 84 },
        )
    }

    // Rotate horizontal label into 96-dot feed rows (MSB-first, 6-dot left inset).
    fn raster(self, pixels: &[u8]) -> Vec<u8> {
        let (w, h) = self.dimensions();
        assert_eq!(pixels.len(), w * h);
        let mut bytes = vec![0; w * 12];
        let inset = 6;
        for x in 0..w {
            for y in 0..h {
                if pixels[y * w + x] != 0 {
                    let bit = y + inset;
                    bytes[(w - 1 - x) * 12 + bit / 8] |= 0x80 >> (bit % 8);
                }
            }
        }
        bytes
    }

    fn job(self, pixels: &[u8]) -> Vec<Vec<u8>> {
        let mut packets = vec![];
        let mut push = |cmd, data: &[u8]| {
            packets.push(hp6::frame(cmd, (packets.len() + 2) as u8, data));
        };
        push(0x0a, &[25]);
        push(0x09, &[9]);
        if self.continuous {
            push(0x28, &[0]);
            push(0x04, &12u16.to_le_bytes());
        } else {
            push(0x28, &[1]);
            push(0x03, &[2, 0x20, 0x03]);
            push(0x02, &2u16.to_le_bytes());
        }
        // S001 slices raster data into 4 rows (48 bytes) per packet.
        for block in self.raster(pixels).chunks(48) {
            push(0x00, block);
        }
        if self.continuous {
            push(0x02, &52u16.to_le_bytes());
            push(0x02, &12u16.to_le_bytes());
        } else {
            push(0x03, &[1, 0x20, 0x03]);
        }
        packets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_die_cut_and_continuous_jobs() {
        let label = Stock {
            length: 40,
            width: 14,
            continuous: false,
        };
        let (w, h) = label.dimensions();
        assert_eq!((w, h), (280, 84));
        let job = label.job(&vec![1; w * h]);
        assert_eq!(job[2][1], 0x28);
        assert_eq!(job[2][5], 1);
        assert_eq!(job[3][5..8], [2, 0x20, 0x03]);
        assert_eq!(job[4][5..7], [2, 0]);
        assert_eq!(job[5][1], 0x00);
        assert_eq!(job[5].len(), 48 + 10);
        assert_eq!(job.last().unwrap()[5..8], [1, 0x20, 0x03]);

        let tape = Stock {
            length: 30,
            width: 15,
            continuous: true,
        };
        let (tw, th) = tape.dimensions();
        let tjob = tape.job(&vec![1; tw * th]);
        assert_eq!(tjob[2][5], 0);
        assert_eq!(tjob[3][1], 0x04);
        assert_eq!(tjob[3][5..7], [12, 0]);
        assert_eq!(tjob[tjob.len() - 2][5..7], [52, 0]);
        assert_eq!(tjob.last().unwrap()[5..7], [12, 0]);
    }
}
