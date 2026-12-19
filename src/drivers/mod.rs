//! Built-in printer plug-ins. Add a module and one registry entry per protocol family.
mod cat;
mod eleph;
mod hp6;
mod niimbot;
mod paperang;
mod phomemo;
mod s001;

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
    // When true, matches any advertised Bluetooth name starting with `bluetooth`.
    pub prefix: bool,
}

impl Identity {
    pub const fn exact(bluetooth: &'static str, brands: &'static [&'static str]) -> Self {
        Self {
            bluetooth,
            brands,
            prefix: false,
        }
    }

    pub const fn prefix(bluetooth: &'static str, brands: &'static [&'static str]) -> Self {
        Self {
            bluetooth,
            brands,
            prefix: true,
        }
    }

    pub fn matches(&self, name: &str) -> bool {
        if self.prefix {
            name.starts_with(self.bluetooth)
        } else {
            name == self.bluetooth
        }
    }
}

pub struct Driver {
    pub id: &'static str,
    pub dpi: usize,
    pub model: &'static str,
    pub summary: &'static str,
    pub rotated: bool,
    pub verified: bool,
    pub names: &'static [Identity],
    pub labels: &'static [(usize, usize)],
    pub tape: &'static [(usize, usize)],
    pub default_continuous: bool,
    pub default_label: usize,
    pub default_tape: usize,
    pub dimensions: fn(Stock) -> (usize, usize),
    pub encode: fn(Stock, &[u8]) -> Vec<Vec<u8>>,
    #[cfg(target_arch = "wasm32")]
    pub transport: Transport,
}

#[cfg(target_arch = "wasm32")]
impl Driver {
    pub fn is_paperang(&self) -> bool {
        self.id.starts_with("paperang_")
    }
}

#[cfg(target_arch = "wasm32")]
pub struct Transport {
    // Resolve with battery percentage or -1 after the printer finishes.
    pub send: fn(js_sys::Array) -> js_sys::Promise,
    pub mac: Option<fn(&str, &[u8])>,
}

pub static DRIVERS: &[&Driver] = &[
    &hp6::DRIVER,
    &s001::DRIVER,
    &niimbot::D110,
    &niimbot::D11,
    &phomemo::M110,
    &phomemo::M02,
    &eleph::P1,
    &cat::TINY,
    &cat::V5X,
    &paperang::P2,
    &paperang::P1,
];

pub fn find_driver(id: &str) -> Option<usize> {
    DRIVERS.iter().position(|d| d.id == id)
}

#[cfg(test)]
pub fn match_drivers(name: &str) -> Vec<usize> {
    let exact: Vec<usize> = DRIVERS
        .iter()
        .enumerate()
        .filter(|(_, d)| d.names.iter().any(|n| !n.prefix && n.matches(name)))
        .map(|(i, _)| i)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    DRIVERS
        .iter()
        .enumerate()
        .filter(|(_, d)| d.names.iter().any(|n| n.prefix && n.matches(name)))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(target_arch = "wasm32")]
pub fn catalog_json() -> String {
    let mut out = String::from("[");
    for (i, d) in DRIVERS.iter().filter(|d| !d.is_paperang()).enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("{{\"id\":\"{}\",\"names\":[", d.id));
        for (j, n) in d.names.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"bluetooth\":\"{}\",\"prefix\":{}}}",
                n.bluetooth, n.prefix
            ));
        }
        out.push_str("]}");
    }
    out.push(']');
    out
}

#[cfg(target_arch = "wasm32")]
pub mod auto {
    use js_sys::{Function, Promise};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(module = "/web/bluetooth.js")]
    extern "C" {
        #[wasm_bindgen(js_name = autoConnect)]
        pub fn connect(lost: Function, catalog_json: &str, preferred_driver: &str) -> Promise;
        #[wasm_bindgen(js_name = connectUsb)]
        pub fn connect_usb(lost: Function, preferred_driver: &str) -> Promise;
        #[wasm_bindgen(js_name = hasUsb)]
        pub fn has_usb() -> bool;
        #[wasm_bindgen(js_name = connectSerial)]
        pub fn connect_serial(lost: Function, preferred_driver: &str) -> Promise;
        #[wasm_bindgen(js_name = hasSerial)]
        pub fn has_serial() -> bool;
        pub fn disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_are_usable_and_unique() {
        let mut ids = std::collections::HashSet::new();
        for d in DRIVERS {
            assert!(ids.insert(d.id) && d.dpi > 0 && !d.id.is_empty() && !d.model.is_empty() && !d.summary.is_empty());
            assert_eq!(d.verified, d.id == "hp6");
            let _ = d.rotated;
            assert!(!d.names.is_empty() && d.names.iter().all(|n| !n.bluetooth.is_empty()));
            assert!(
                d.names
                    .iter()
                    .all(|n| n.brands.iter().all(|s| !s.is_empty()))
            );
            let initial = if d.default_continuous { d.tape } else { d.labels };
            assert!(!initial.is_empty());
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

    #[test]
    fn matches_exact_and_prefix_bluetooth_names() {
        assert_eq!(find_driver("hp6"), Some(0));
        assert_eq!(match_drivers("HP6-C"), vec![find_driver("hp6").unwrap()]);
        assert_eq!(match_drivers("S001"), vec![find_driver("s001").unwrap()]);
        assert_eq!(
            match_drivers("D110-1A2B"),
            vec![find_driver("niimbot_d110").unwrap()]
        );
        assert_eq!(
            match_drivers("D11S_9988"),
            vec![find_driver("niimbot_d11").unwrap()]
        );
        assert_eq!(
            match_drivers("M110"),
            vec![find_driver("phomemo_m110").unwrap()]
        );
        assert_eq!(
            match_drivers("Q042-ABCD"),
            vec![find_driver("phomemo_m110").unwrap()]
        );
        assert_eq!(
            match_drivers("T02"),
            vec![find_driver("phomemo_m02").unwrap()]
        );
        assert_eq!(
            match_drivers("P1_8842"),
            vec![find_driver("eleph_p1").unwrap()]
        );
        assert_eq!(
            match_drivers("GB02"),
            vec![find_driver("cat_tiny").unwrap()]
        );
        assert_eq!(
            match_drivers("MXW01"),
            vec![find_driver("funprint_v5x").unwrap()]
        );
        assert!(match_drivers("UnknownDevice").is_empty());
    }
}
