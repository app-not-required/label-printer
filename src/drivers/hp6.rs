use super::{Driver, Identity, Stock};

pub static DRIVER: Driver = Driver {
    id: "hp6",
    dpi: 203,
    model: "HP-6",
    names: &[
        Identity {
            bluetooth: "HP6-C",
            brands: &["VCKHRRY"],
        },
        // Candidate only. Require a matching service and valid status before enabling print.
        Identity {
            bluetooth: "HP-6",
            brands: &[],
        },
    ],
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
    default_label: 4,
    default_tape: 2,
    dimensions: Hp6::dimensions,
    encode: Hp6::job,
    #[cfg(target_arch = "wasm32")]
    transport: browser::TRANSPORT,
};

#[cfg(target_arch = "wasm32")]
mod browser {
    use crate::drivers::Transport;
    use js_sys::{Array, Function, Promise};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(module = "/web/hp6.js")]
    extern "C" {
        fn connect(lost: Function, names: Array, query: Vec<u8>) -> Promise;
        fn disconnect();
        #[wasm_bindgen(js_name=printJob)]
        fn send(query: Vec<u8>, packets: Array) -> Promise;
        #[wasm_bindgen(js_name=macAction)]
        fn mac(stock: &str, pixels: &[u8]);
    }

    pub const TRANSPORT: Transport = Transport {
        connect: |lost, names| connect(lost, names, super::frame(16, 1, &[])),
        disconnect,
        send: |packets| send(super::frame(16, 1, &[]), packets),
        mac: Some(mac),
    };
}

pub const LABELS: [(usize, usize); 6] =
    [(22, 14), (30, 14), (30, 15), (40, 12), (40, 14), (50, 14)];

trait Hp6 {
    fn dimensions(self) -> (usize, usize);
    fn raster(self, pixels: &[u8]) -> Vec<u8>;
    fn job(self, pixels: &[u8]) -> Vec<Vec<u8>>;
}

impl Hp6 for Stock {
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
            if self.width == 12 { 80 } else { 88 },
        )
    }

    // Rotate the horizontal bitmap into feed order. Each 96-dot row starts at the MSB.
    fn raster(self, pixels: &[u8]) -> Vec<u8> {
        let (w, h) = self.dimensions();
        assert_eq!(pixels.len(), w * h);
        let mut bytes = vec![0; w * 12];
        let inset = if self.width == 12 { 9 } else { 5 };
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
            // Sequence 1 is reserved for the status check just before printing.
            packets.push(frame(cmd, (packets.len() + 2) as u8, data));
        };
        push(10, &[25]);
        push(9, &[9]);
        if self.continuous {
            push(3, &[0x12, 32, 0]);
        } else {
            let dots = self.dimensions().0;
            let margin = (self.length * 8 - dots) / 2;
            let advance = ((margin - 4) as f64 - 0.015 * dots as f64) as u8;
            push(3, &[2, 32, 3]);
            push(2, &[advance, 0]);
        }
        for block in self.raster(pixels).chunks(288) {
            push(0, block);
        }
        if self.continuous {
            push(3, &[0x11, 32, 0]);
            push(2, &[8, 0]);
        } else {
            push(3, &[1, 32, 3]);
        }
        packets
    }
}

pub fn frame(command: u8, sequence: u8, data: &[u8]) -> Vec<u8> {
    let mut packet = vec![0x64, command, sequence % 64];
    packet.extend((data.len() as u16).to_le_bytes());
    packet.extend(data);
    packet.extend([0, 0, 0, 0, 0x9b]);
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_physical_test() {
        let s = Stock {
            length: 22,
            width: 14,
            continuous: false,
        };
        let mut pixels = vec![0; 144 * 88];
        pixels[143] = 1;
        pixels[87 * 144] = 1;
        let job = s.job(&pixels);
        assert_eq!(job[3], [100, 2, 5, 2, 0, 9, 0, 0, 0, 0, 0, 155]);
        assert_eq!(job[4][5], 4);
        assert_eq!(job[9][292], 8);
        assert_eq!(job.iter().map(|p| p.len().div_ceil(20)).sum::<usize>(), 95);
        assert_eq!(frame(16, 1, &[]), [100, 16, 1, 0, 0, 0, 0, 0, 0, 155]);
    }
    #[test]
    fn gap_position_and_paper_modes() {
        for (length, width) in LABELS {
            let s = Stock {
                length,
                width,
                continuous: false,
            };
            let (w, h) = s.dimensions();
            let job = s.job(&vec![1; w * h]);
            assert_eq!(job[2][5..8], [2, 32, 3]);
            assert_eq!(job.last().unwrap()[5..8], [1, 32, 3]);
            if length == 40 && width == 14 {
                assert_eq!((w, h), (280, 88));
                assert_eq!(job[3][5..7], [11, 0]);
            }
        }
        let tape = Stock {
            length: 30,
            width: 15,
            continuous: true,
        };
        let job = tape.job(&vec![1; 240 * 88]);
        assert_eq!(job[2][5..8], [0x12, 32, 0]);
        assert_eq!(job[job.len() - 2][5..8], [0x11, 32, 0]);
        assert_eq!(job.last().unwrap()[5..7], [8, 0]);
    }
}
