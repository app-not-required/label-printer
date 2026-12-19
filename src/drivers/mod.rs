//! Built-in printer plug-ins. Add a module and one registry entry per protocol family.
mod hp6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stock {
    pub length: usize,
    pub width: usize,
    pub continuous: bool,
}

#[derive(Clone, Copy)]
pub struct Identity {
    pub bluetooth: &'static str,
    // Printed brands confirmed to use this name. A Bluetooth name alone cannot prove brand.
    pub brands: &'static [&'static str],
}

pub struct Driver {
    pub id: &'static str,
    pub dpi: usize,
    pub model: &'static str,
    pub names: &'static [Identity],
    pub labels: &'static [(usize, usize)],
    pub tape: &'static [(usize, usize)],
    pub default_label: usize,
    pub default_tape: usize,
    pub dimensions: fn(Stock) -> (usize, usize),
    pub encode: fn(Stock, &[u8]) -> Vec<Vec<u8>>,
    #[cfg(target_arch = "wasm32")]
    pub transport: Transport,
}

#[cfg(target_arch = "wasm32")]
pub struct Transport {
    // Open the picker synchronously. Resolve with [battery or -1, name, device ID, maker, model, serial].
    pub connect: fn(js_sys::Function, js_sys::Array) -> js_sys::Promise,
    pub disconnect: fn(),
    // Resolve with battery percentage or -1 after the printer finishes.
    pub send: fn(js_sys::Array) -> js_sys::Promise,
    pub mac: Option<fn(&str, &[u8])>,
}

pub static DRIVERS: &[&Driver] = &[&hp6::DRIVER];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_are_usable_and_unique() {
        let mut ids = std::collections::HashSet::new();
        for d in DRIVERS {
            assert!(ids.insert(d.id) && d.dpi > 0 && !d.id.is_empty() && !d.model.is_empty());
            assert!(!d.names.is_empty() && d.names.iter().all(|n| !n.bluetooth.is_empty()));
            assert!(
                d.names
                    .iter()
                    .all(|n| n.brands.iter().all(|s| !s.is_empty()))
            );
            assert!(!d.labels.is_empty() || !d.tape.is_empty());
            for (sizes, index, continuous) in [
                (d.labels, d.default_label, false),
                (d.tape, d.default_tape, true),
            ] {
                if sizes.is_empty() {
                    continue;
                }
                assert!(index < sizes.len());
                for &(length, width) in sizes {
                    let stock = Stock {
                        length,
                        width,
                        continuous,
                    };
                    let (w, h) = (d.dimensions)(stock);
                    assert!(w > 0 && h > 0 && length > 0 && width > 0);
                    assert!(!(d.encode)(stock, &vec![1; w * h]).is_empty());
                }
            }
        }
    }
}
