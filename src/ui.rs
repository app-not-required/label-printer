use crate::drivers::{DRIVERS, Stock, auto, catalog_json, find_driver};
use dioxus::prelude::*;
use js_sys::{Array, Function, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(module = "/web/browser.js")]
extern "C" {
    fn render(
        text: &str,
        w: usize,
        h: usize,
        bold: bool,
        align: u8,
        scale: u8,
        family: &str,
    ) -> Array;
    fn compose(w: usize, h: usize, items_json: &str) -> Array;
    #[wasm_bindgen(js_name=syncCanvas)]
    fn sync_canvas(items_json: &str, w: usize, h: usize, selected: u32);
    #[wasm_bindgen(js_name=initCanvas)]
    fn init_canvas(on_select: Function, on_rect: Function, on_key: Function);
    fn fonts() -> Array;
    fn transport() -> String;
    fn nickname(driver: &str, id: &str) -> String;
    #[wasm_bindgen(js_name=saveNickname)]
    fn save_nickname(driver: &str, id: &str, value: &str) -> bool;
    #[wasm_bindgen(js_namespace=images,js_name=listen)]
    fn listen_images(update: Function);
    #[wasm_bindgen(js_namespace=images,js_name=remove)]
    fn remove_image(id: u32);
    #[wasm_bindgen(js_namespace=images,js_name=clear)]
    fn clear_images();
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Image,
    Qr,
}

#[derive(Clone, PartialEq)]
struct CanvasItem {
    id: u32,
    kind: Kind,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rotate: u16,
    invert: bool,
    // Text
    text: String,
    family: String,
    bold: bool,
    align: u8,
    valign: u8,
    scale: u8,
    padding: u8,
    // Image
    image_id: u32,
    filename: String,
    fit_fill: bool,
    zoom: u16,
    pan_x: i8,
    pan_y: i8,
    dither: bool,
    darkness: u8,
    // QR
    qr_ecc: &'static str,
}

impl CanvasItem {
    fn text(id: u32, content: &str, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            id,
            kind: Kind::Text,
            x,
            y,
            w,
            h,
            rotate: 0,
            invert: false,
            text: content.to_owned(),
            family: "Roboto".to_owned(),
            bold: true,
            align: 1,
            valign: 1,
            scale: 100,
            padding: 0,
            image_id: 0,
            filename: String::new(),
            fit_fill: true,
            zoom: 100,
            pan_x: 0,
            pan_y: 0,
            dither: true,
            darkness: 50,
            qr_ecc: "L",
        }
    }

    fn image(id: u32, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            kind: Kind::Image,
            text: String::new(),
            ..Self::text(id, "", x, y, w, h)
        }
    }

    fn qr(id: u32, content: &str, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            kind: Kind::Qr,
            text: content.to_owned(),
            ..Self::text(id, "", x, y, w, h)
        }
    }

    fn chip_label(&self) -> String {
        match self.kind {
            Kind::Text => {
                let first = self.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                if first.is_empty() {
                    "Text".to_owned()
                } else {
                    let short: String = first.chars().take(12).collect();
                    if first.chars().count() > 12 {
                        format!("{short}…")
                    } else {
                        short
                    }
                }
            }
            Kind::Image => {
                if self.filename.is_empty() {
                    "Image".to_owned()
                } else {
                    let short: String = self.filename.chars().take(12).collect();
                    if self.filename.chars().count() > 12 {
                        format!("{short}…")
                    } else {
                        short
                    }
                }
            }
            Kind::Qr => "QR".to_owned(),
        }
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn items_to_json(items: &[CanvasItem]) -> String {
    let mut out = String::from("[");
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let kind = match it.kind {
            Kind::Text => "text",
            Kind::Image => "image",
            Kind::Qr => "qr",
        };
        let fit = if it.fit_fill { "fill" } else { "fit" };
        out.push_str(&format!(
            "{{\"id\":{},\"kind\":\"{}\",\"x\":{:.5},\"y\":{:.5},\"w\":{:.5},\"h\":{:.5},\
             \"rotate\":{},\"invert\":{},\"text\":{},\"family\":{},\"bold\":{},\"align\":{},\
             \"valign\":{},\"scale\":{},\"padding\":{},\"imageId\":{},\"fit\":\"{}\",\
             \"zoom\":{},\"panX\":{},\"panY\":{},\"dither\":{},\"darkness\":{},\"ecc\":\"{}\"}}",
            it.id,
            kind,
            it.x,
            it.y,
            it.w,
            it.h,
            it.rotate,
            it.invert,
            json_escape(&it.text),
            json_escape(&it.family),
            it.bold,
            it.align,
            it.valign,
            it.scale,
            it.padding,
            it.image_id,
            fit,
            it.zoom,
            it.pan_x,
            it.pan_y,
            it.dither,
            it.darkness,
            it.qr_ecc
        ));
    }
    out.push(']');
    out
}

fn smart_place_and_push(
    list: &mut Vec<CanvasItem>,
    mut new_item: CanvasItem,
    label_w: usize,
    label_h: usize,
) -> u32 {
    let id = new_item.id;
    let gap_x = (4.0 / label_w.max(1) as f64).min(0.03);
    let gap_y = (4.0 / label_h.max(1) as f64).min(0.05);
    let square_w = (label_h as f64 / label_w.max(1) as f64).clamp(0.24, 0.44);

    if list.len() == 1 && list[0].w >= 0.88 && list[0].h >= 0.88 {
        match new_item.kind {
            Kind::Image | Kind::Qr => {
                // Place new Image/QR on the left and shrink existing element cleanly to the right.
                list[0].x = square_w + gap_x;
                list[0].y = 0.0;
                list[0].w = (1.0 - square_w - gap_x).max(0.2);
                list[0].h = 1.0;
                new_item.x = 0.0;
                new_item.y = 0.0;
                new_item.w = square_w;
                new_item.h = 1.0;
            }
            Kind::Text => {
                // Split vertically into Title (top) + Subtitle (bottom) using full width.
                let top_h = (0.54 - gap_y / 2.0).max(0.3);
                list[0].x = 0.0;
                list[0].y = 0.0;
                list[0].w = 1.0;
                list[0].h = top_h;
                new_item.x = 0.0;
                new_item.y = top_h + gap_y;
                new_item.w = 1.0;
                new_item.h = (1.0 - new_item.y).max(0.25);
            }
        }
    } else {
        match new_item.kind {
            Kind::Image | Kind::Qr => {
                if let Some((idx, _)) = list
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.w.total_cmp(&b.1.w))
                    .filter(|(_, it)| it.w >= square_w + gap_x + 0.18)
                {
                    let host = &mut list[idx];
                    host.w -= square_w + gap_x;
                    new_item.x = host.x + host.w + gap_x;
                    new_item.y = host.y;
                    new_item.w = square_w;
                    new_item.h = host.h;
                } else {
                    new_item.x = ((1.0 - square_w) / 2.0).clamp(0.0, 1.0 - square_w);
                    new_item.y = 0.0;
                    new_item.w = square_w;
                    new_item.h = 1.0;
                }
            }
            Kind::Text => {
                if let Some((idx, _)) = list
                    .iter()
                    .enumerate()
                    .max_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)))
                    .filter(|(_, it)| it.h >= 0.55)
                {
                    let host = &mut list[idx];
                    let top_h = (host.h * 0.52 - gap_y / 2.0).max(0.24);
                    let orig_y = host.y;
                    let orig_h = host.h;
                    let orig_x = host.x;
                    let orig_w = host.w;
                    host.h = top_h;
                    new_item.x = orig_x;
                    new_item.y = orig_y + top_h + gap_y;
                    new_item.w = orig_w;
                    new_item.h = (orig_y + orig_h - new_item.y).max(0.22);
                } else {
                    new_item.x = 0.08;
                    new_item.y = 0.52;
                    new_item.w = 0.84;
                    new_item.h = 0.44;
                }
            }
        }
    }
    list.push(new_item);
    id
}

#[derive(Clone, PartialEq)]
struct Printer {
    name: String,
    id: String,
    alias: String,
    maker: String,
    model: String,
    serial: String,
    battery: i32,
    via: String,
}

impl Printer {
    fn read_auto(value: JsValue, fallback_driver: usize) -> (usize, Self) {
        let data = Array::from(&value);
        let field = |i| data.get(i).as_string().unwrap_or_default();
        let driver_id = field(0);
        let index = find_driver(&driver_id).unwrap_or(fallback_driver);
        let id = field(3);
        let via = field(7);
        let printer = Self {
            battery: data.get(1).as_f64().unwrap_or(-1.) as i32,
            name: field(2),
            alias: nickname(DRIVERS[index].id, &id),
            id,
            maker: field(4),
            model: field(5),
            serial: field(6),
            via: if via.is_empty() { "ble".into() } else { via },
        };
        (index, printer)
    }
    fn via_label(&self) -> &'static str {
        match self.via.as_str() {
            "usb" => "USB",
            "serial" => "Bluetooth Serial",
            _ => "Bluetooth LE",
        }
    }
    fn suffix(&self) -> String {
        let id = if self.serial.is_empty() {
            &self.id
        } else {
            &self.serial
        };
        let safe: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
        safe[safe.len().saturating_sub(6)..].to_string()
    }
}

fn icon(name: &str) -> Element {
    let path = match name {
        "print" => "M6 9V3h12v6M6 17H3V9h18v8h-3M6 14h12v7H6zM17 11.5h1",
        "left" => "M4 5h16M4 10h10M4 15h16M4 20h10",
        "right" => "M4 5h16M10 10h10M4 15h16M10 20h10",
        "center" => "M4 5h16M7 10h10M4 15h16M7 20h10",
        "fill" => "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
        "rotate" => "M21 12a9 9 0 1 1-3-6.7L21 8M21 3v5h-5",
        "invert" => "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm0 0v18",
        "plus" => "M12 5v14M5 12h14",
        "trash" => "M4 7h16M9 7V4h6v3M7 7l1 13h8l1-13",
        "usb" => "M12 3v14M8 7l4-4 4 4M7 13v2a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2v-1M7 11a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zm10 0h2v2h-2zM12 17a2 2 0 1 0 0 4 2 2 0 0 0 0-4z",
        _ => "M6 6l12 12-6 4V2l6 4L6 18",
    };
    rsx! { svg { width:"18",height:"18",view_box:"0 0 24 24", fill:"none",stroke:"currentColor",stroke_width:"1.85",stroke_linecap:"round",stroke_linejoin:"round","aria-hidden":"true",path{d:"{path}"} } }
}

#[component]
fn PrinterPanel(
    mut profile: Signal<usize>,
    mut printer: Signal<Option<Printer>>,
    mut busy: Signal<bool>,
    mut message: Signal<String>,
    mut test: Signal<bool>,
) -> Element {
    let mut draft = use_signal(String::new);
    let mut naming = use_signal(String::new);
    let driver = DRIVERS[profile()];
    let route = transport();
    let usb_only = driver.id.starts_with("paperang_");
    let usb_available = auto::has_usb();
    let serial_available = auto::has_serial();
    let mac = route == "mac" && driver.transport.mac.is_some();
    let connected = printer().is_some();
    let connection = if mac {
        "Check printer"
    } else if connected {
        "Disconnect"
    } else if busy() {
        "Connecting…"
    } else if usb_only && !usb_available && serial_available {
        "Connect Bluetooth (Serial)"
    } else if usb_only {
        "Connect USB"
    } else {
        "Connect printer"
    };
    let connect_icon = if usb_only && usb_available {
        "usb"
    } else {
        "bluetooth"
    };
    let model = driver.model;
    rsx! {
        section {class:"printer",
            div {class:"line",
                h2 {"Printer"}
                if route=="ios" && !usb_only {
                    a {class:"connect",href:"https://beacio.com/setup",target:"_blank",rel:"noopener noreferrer","iPhone setup"}
                } else if route=="web" || mac || (usb_only && (usb_available || serial_available)) {
                    button {class:"connect",disabled:busy(),onclick:move |_|{
                        if mac {driver.transport.mac.unwrap()("",&[]);return;}
                        test.set(false);
                        message.set(String::new());
                        naming.set(String::new());
                        if connected {auto::disconnect();printer.set(None);return;}
                        busy.set(true);
                        let lost=Closure::once_into_js(move ||{
                            printer.set(None);
                            test.set(false);
                            message.set("Printer disconnected.".into());
                        });
                        let current = profile();
                        // Start the chooser during the user gesture.
                        let selection = if usb_only && usb_available {
                            auto::connect_usb(lost.unchecked_into(), driver.id)
                        } else if usb_only && serial_available {
                            auto::connect_serial(lost.unchecked_into(), driver.id)
                        } else {
                            let catalog = catalog_json();
                            auto::connect(lost.unchecked_into(), &catalog, driver.id)
                        };
                        spawn(async move {
                            match JsFuture::from(selection).await {
                                Ok(value)=>{
                                    let (detected, device)=Printer::read_auto(value,current);
                                    if detected != current {
                                        profile.set(detected);
                                    }
                                    draft.set(device.alias.clone());
                                    printer.set(Some(device));
                                }
                                Err(e)=>message.set(e.as_string().unwrap_or_else(||"Connection failed.".into()))
                            }
                            busy.set(false);
                        });
                    }, if !connected && !mac {{icon(connect_icon)}} "{connection}" }
                }
            }
            if DRIVERS.len()>1 {
                label {r#for:"model","Printer model"}
                select {id:"model",disabled:busy()||connected,value:"{profile}",onchange:move |e| {
                    profile.set(e.value().parse().unwrap_or(0)); message.set(String::new());
                },
                    for (i,d) in DRIVERS.iter().enumerate() {
                        option {value:"{i}",selected:i==profile(),"{d.model}"}
                    }
                }
                div {class:"printer-meta",
                    span {"{driver.summary}"}
                    span {class:if driver.verified {"status-pill verified"} else {"status-pill"},
                        if driver.verified {"Tested"} else {"Untested"}
                    }
                }
            }
            if let Some(device)=printer() {
                div {class:"identity",
                    strong {if device.alias.is_empty() {"{device.name}"} else {"{device.alias}"}}
                    div {class:"identity-right",
                        span {class:"conn-via","{device.via_label()}"}
                        if device.battery>=0 { span {"Battery {device.battery}%"} }
                    }
                }
                details {
                    summary {"Identify or rename"}
                    dl {
                        dt {if device.via == "ble" {"Bluetooth name"} else {"Device name"}} dd {"{device.name}"}
                        dt {"Connection"} dd {"{device.via_label()}"}
                        dt {"Printer type"} dd {"{model}"}
                        if device.maker.is_empty() {
                            if let Some(name)=driver.names.iter().find(|n|n.matches(&device.name) && !n.brands.is_empty()){
                                dt {"Possible brand"} dd {{name.brands.join(", ")}}
                            }
                        }
                        if !device.maker.is_empty(){dt {"Manufacturer"} dd {"{device.maker}"}}
                        if !device.model.is_empty(){dt {"Reported model"} dd {"{device.model}"}}
                        if !device.serial.is_empty(){dt {"Serial number"} dd {"{device.serial}"}}
                        else if !device.id.is_empty(){dt {"Browser ID ending"} dd {"{device.suffix()}"}}
                    }
                    if !device.id.is_empty(){
                        form {onsubmit:move |e| {
                            e.prevent_default();
                            let value=draft().trim().to_string();
                            if save_nickname(driver.id,&device.id,&value){
                                if let Some(p)=printer.write().as_mut(){p.alias=value.clone();}
                                draft.set(value);
                                naming.set("Saved.".into());
                            }else{naming.set("This browser couldn’t save the name.".into());}
                        },
                            label {r#for:"alias","Name in this browser"}
                            div {class:"rename",input {id:"alias",maxlength:"32",placeholder:"Office printer",disabled:busy(),value:draft(),
                                oninput:move |e|{draft.set(e.value());naming.set(String::new());}}
                                button {r#type:"submit",disabled:busy(),"Save"}
                            }
                            if !naming().is_empty(){p {role:"status","{naming}"}}
                        }
                    }
                    button {class:"link",disabled:busy(),onclick:move |_|{test.set(!test());message.set(String::new());},
                        if test() {"Cancel test"} else {"Preview test label"}
                    }
                }
            } else {
                if route=="ios" && !usb_only {
                    p {"Open the HTTPS page in Safari, enable beacio for this site and reload. Requires iOS 18 or later."}
                } else if usb_only && !usb_available && !serial_available {
                    p {"Paperang requires desktop Chrome or Edge with WebUSB or Web Serial."}
                } else if !usb_only && route!="web" && !mac {
                    p {"To print, open this page in Chrome or Edge with Bluetooth access."}
                }
                if (usb_available && !usb_only) || (serial_available && (!usb_only || usb_available)) {
                    div {class:"alt-connect",
                        span {class:"alt-label", if usb_only {"Wireless:"} else {"Paperang:"}}
                        if usb_available && !usb_only {
                            button {class:"alt-btn",id:"connect-usb",disabled:busy(),onclick:move |_|{
                                test.set(false);
                                message.set(String::new());
                                naming.set(String::new());
                                busy.set(true);
                                let lost=Closure::once_into_js(move ||{
                                    printer.set(None);
                                    test.set(false);
                                    message.set("Printer disconnected.".into());
                                });
                                let current = profile();
                                let selection = auto::connect_usb(lost.unchecked_into(), driver.id);
                                spawn(async move {
                                    match JsFuture::from(selection).await {
                                        Ok(value)=>{
                                            let (detected, device)=Printer::read_auto(value,current);
                                            if detected != current {
                                                profile.set(detected);
                                            }
                                            draft.set(device.alias.clone());
                                            printer.set(Some(device));
                                        }
                                        Err(e)=>message.set(e.as_string().unwrap_or_else(||"Connection failed.".into()))
                                    }
                                    busy.set(false);
                                });
                            }, {icon("usb")} "USB"}
                        }
                        if serial_available && (!usb_only || usb_available) {
                            button {class:"alt-btn",id:"connect-serial",disabled:busy(),onclick:move |_|{
                                test.set(false);
                                message.set(String::new());
                                naming.set(String::new());
                                busy.set(true);
                                let lost=Closure::once_into_js(move ||{
                                    printer.set(None);
                                    test.set(false);
                                    message.set("Printer disconnected.".into());
                                });
                                let current = profile();
                                let selection = auto::connect_serial(lost.unchecked_into(), driver.id);
                                spawn(async move {
                                    match JsFuture::from(selection).await {
                                        Ok(value)=>{
                                            let (detected, device)=Printer::read_auto(value,current);
                                            if detected != current {
                                                profile.set(detected);
                                            }
                                            draft.set(device.alias.clone());
                                            printer.set(Some(device));
                                        }
                                        Err(e)=>message.set(e.as_string().unwrap_or_else(||"Connection failed.".into()))
                                    }
                                    busy.set(false);
                                });
                            }, {icon("bluetooth")} "BT Serial"}
                        }
                    }
                }
                if usb_only {
                    p {class:"mapping", "Connect over USB, or pair in your OS Bluetooth settings and connect with BT Serial. Model is auto-detected."}
                } else if let Some(first) = driver.names.iter().find(|n| !n.brands.is_empty()) {
                    p {class:"mapping", strong {{first.brands.join(", ")}} " appears as " strong {if first.prefix {"{first.bluetooth}*"} else {"{first.bluetooth}"}} ". Connect auto-detects any supported Bluetooth printer." }
                }
                details {
                    summary {"Which printer is mine?"}
                    if usb_only {
                        p {"Paperang P2 and P1/D1 connect via USB (VID 0x4348) or paired Bluetooth SPP in desktop Chrome or Edge. Model and head width are detected automatically after connecting."}
                    } else {
                        p {"Connect printer automatically detects supported Bluetooth models by name and service. The {model} driver matches:"}
                        dl {
                            for name in driver.names.iter(){
                                dt {if name.brands.is_empty() {"Other possible name"} else {{name.brands.join(", ")}}}
                                dd {if name.prefix {"{name.bluetooth}*"} else {"{name.bluetooth}"}}
                            }
                        }
                        p {"Several brands can share a Bluetooth name. If two printers look alike, switch off the others before connecting."}
                    }
                    if mac { p {"Choose the printer in Label Printer Helper when you print."} }
                    else {p {"After connecting, open Identify or rename to check the device and give it a name."}}
                }
            }
        }
    }
}

#[component]
pub fn App() -> Element {
    let profile = use_signal(|| 0usize);
    let mut printer = use_signal(|| None::<Printer>);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut test = use_signal(|| false);

    let mut items = use_signal(|| vec![CanvasItem::text(1, "Coffee beans", 0.0, 0.0, 1.0, 1.0)]);
    let mut selected_id = use_signal(|| 1u32);
    let mut next_id = use_signal(|| 2u32);
    let mut image_error = use_signal(String::new);
    let mut canvas_dims = use_signal(|| (280usize, 88usize));

    let mut continuous = use_signal(|| false);
    let mut label_index = use_signal(|| None::<usize>);
    let mut tape_index = use_signal(|| None::<usize>);
    let driver = DRIVERS[profile()];

    use_effect(move || {
        let d = DRIVERS[profile()];
        continuous.set(d.labels.is_empty());
        label_index.set(None);
        tape_index.set(None);
    });

    // Listen for file picker and drag-and-drop image events from JS.
    use_hook(move || {
        let update = Closure::<dyn FnMut(u32, String, u32, u32, String, String)>::new(
            move |img_id: u32, name: String, _nw: u32, _nh: u32, error: String, origin: String| {
                test.set(false);
                message.set(String::new());
                image_error.set(error.clone());
                if !error.is_empty() || img_id == 0 {
                    return;
                }
                let (lw, lh) = canvas_dims();
                let mut list = items.write();
                let cur_sel = selected_id();
                if let Some(existing) = list
                    .iter_mut()
                    .find(|it| it.id == cur_sel && it.kind == Kind::Image)
                {
                    if existing.image_id != 0 {
                        remove_image(existing.image_id);
                    }
                    existing.image_id = img_id;
                    existing.filename = name;
                    return;
                }
                if origin == "drop"
                    && list.len() == 1
                    && list[0].kind == Kind::Text
                    && list[0].text.trim().is_empty()
                {
                    let id = list[0].id;
                    let mut el = CanvasItem::image(id, 0.0, 0.0, 1.0, 1.0);
                    el.image_id = img_id;
                    el.filename = name;
                    list[0] = el;
                    selected_id.set(id);
                    return;
                }
                let id = next_id();
                next_id.set(id + 1);
                let mut el = CanvasItem::image(id, 0.0, 0.0, 1.0, 1.0);
                el.image_id = img_id;
                el.filename = name;
                let placed = smart_place_and_push(&mut list, el, lw, lh);
                selected_id.set(placed);
            },
        );
        listen_images(update.into_js_value().unchecked_into());

        // Interactive drag, resize, snapping and keyboard nudging on `.canvas-overlay`.
        let on_select = Closure::<dyn FnMut(u32)>::new(move |id: u32| {
            selected_id.set(id);
            image_error.set(String::new());
        });
        let on_rect = Closure::<dyn FnMut(u32, f64, f64, f64, f64)>::new(
            move |id: u32, x: f64, y: f64, w: f64, h: f64| {
                let mut list = items.write();
                if let Some(it) = list.iter_mut().find(|it| it.id == id) {
                    it.x = x;
                    it.y = y;
                    it.w = w;
                    it.h = h;
                }
                message.set(String::new());
                test.set(false);
            },
        );
        let on_key = Closure::<dyn FnMut(String, i32, i32)>::new(
            move |action: String, dx: i32, dy: i32| {
                let (lw, lh) = canvas_dims();
                let cur = selected_id();
                if action == "nudge" {
                    let mut list = items.write();
                    if let Some(it) = list.iter_mut().find(|it| it.id == cur) {
                        let nx = (it.x + dx as f64 / lw.max(1) as f64).clamp(0.0, 1.0 - it.w);
                        let ny = (it.y + dy as f64 / lh.max(1) as f64).clamp(0.0, 1.0 - it.h);
                        it.x = nx;
                        it.y = ny;
                    }
                    message.set(String::new());
                } else if action == "delete" {
                    let mut list = items.write();
                    if list.len() > 1 {
                        if let Some(pos) = list.iter().position(|it| it.id == cur) {
                            let removed = list.remove(pos);
                            if removed.image_id != 0 {
                                remove_image(removed.image_id);
                            }
                            if let Some(first) = list.first() {
                                selected_id.set(first.id);
                            }
                        }
                        message.set(String::new());
                    }
                }
            },
        );
        init_canvas(
            on_select.into_js_value().unchecked_into(),
            on_rect.into_js_value().unchecked_into(),
            on_key.into_js_value().unchecked_into(),
        );
    });

    let tape = driver.labels.is_empty() || (!driver.tape.is_empty() && continuous());
    let (sizes, default_index, mut index) = if tape {
        (driver.tape, driver.default_tape, tape_index)
    } else {
        (driver.labels, driver.default_label, label_index)
    };
    let selected_size = index()
        .filter(|&i| i < sizes.len())
        .unwrap_or(default_index);
    let (length, width) = sizes[selected_size];
    let stock = Stock {
        length,
        width,
        continuous: tape,
    };
    let (w, h) = (driver.dimensions)(stock);
    if canvas_dims() != (w, h) {
        canvas_dims.set((w, h));
    }
    let dpi = driver.dpi;
    let (paper_w, paper_h) = if driver.rotated {
        (length, width)
    } else {
        (width, length)
    };
    let ratio = paper_w as f64 / paper_h as f64;
    let percent_w = (w as f64 * 2540. / dpi as f64 / paper_w as f64).min(100.);
    let percent_h = (h as f64 * 2540. / dpi as f64 / paper_h as f64).min(100.);

    let current_items = items();
    let active_id = current_items
        .iter()
        .find(|it| it.id == selected_id())
        .map(|it| it.id)
        .unwrap_or_else(|| current_items.first().map(|it| it.id).unwrap_or(1));
    let active_item = current_items
        .iter()
        .find(|it| it.id == active_id)
        .cloned();

    let items_json = items_to_json(&current_items);
    sync_canvas(&items_json, w, h, active_id);

    let test_title = printer()
        .map(|p| format!("{} {}", p.name, p.suffix()))
        .unwrap_or_default();
    let (png, pixels, compose_warning) = if test() {
        let art = render(&test_title, w, h, true, 1, 100, "Roboto");
        (
            art.get(0).as_string().unwrap(),
            Uint8Array::new(&art.get(1)).to_vec(),
            String::new(),
        )
    } else {
        let art = compose(w, h, &items_json);
        (
            art.get(0).as_string().unwrap(),
            Uint8Array::new(&art.get(1)).to_vec(),
            art.get(2).as_string().unwrap_or_default(),
        )
    };

    let empty = !pixels.contains(&1);
    let any_loaded_image = current_items
        .iter()
        .any(|it| it.kind == Kind::Image && it.image_id != 0);
    let validation = if test() {
        String::new()
    } else if !image_error().is_empty() {
        image_error()
    } else if !compose_warning.is_empty() {
        compose_warning
    } else if empty && any_loaded_image {
        "No dark pixels. Increase darkness or try a different image.".to_owned()
    } else {
        String::new()
    };

    let mac = driver.transport.mac.filter(|_| transport() == "mac");
    let can_print = mac.is_some() || printer().is_some();
    let printing = busy() && can_print;
    let print_text = if printing {
        "Printing…"
    } else if test() {
        "Print one test label"
    } else if mac.is_some() {
        "Print with Mac helper"
    } else {
        "Print label"
    };
    let font_names = fonts()
        .iter()
        .filter_map(|v| v.as_string())
        .collect::<Vec<_>>();
    let alt = if test() {
        test_title
    } else {
        active_item
            .as_ref()
            .map(|it| it.chip_label())
            .unwrap_or_else(|| "Label".to_owned())
    };
    let (sel_dots_w, sel_dots_h) = active_item
        .as_ref()
        .map(|it| {
            let rx = (it.x * w as f64).round() as usize;
            let ry = (it.y * h as f64).round() as usize;
            let rx2 = ((it.x + it.w) * w as f64).round().max((rx + 1) as f64) as usize;
            let ry2 = ((it.y + it.h) * h as f64).round().max((ry + 1) as f64) as usize;
            (rx2.min(w).saturating_sub(rx), ry2.min(h).saturating_sub(ry))
        })
        .unwrap_or((w, h));

    let mut changed = move || {
        message.set(String::new());
        image_error.set(String::new());
        test.set(false);
    };

    let mut update_active = move |f: &dyn Fn(&mut CanvasItem)| {
        let mut list = items.write();
        if let Some(it) = list.iter_mut().find(|it| it.id == active_id) {
            f(it);
        }
        changed();
    };

    let multi = current_items.len() > 1;

    rsx! {
        header {
            div {class:"bar",
                h1 {
                    svg {view_box:"0 0 32 32",width:"32",height:"32","aria-hidden":"true",
                        rect {width:"32",height:"32",rx:"7",fill:"currentColor"}
                        path {d:"M6 10h14l6 6-6 6H6z",fill:"var(--surface)"}
                        circle {cx:"19",cy:"16",r:"1.8",fill:"currentColor"}
                    }
                    "Label Printer"
                }
                button {class:"reset",disabled:busy(),onclick:move |_|{
                    clear_images();
                    items.set(vec![CanvasItem::text(1, "Coffee beans", 0.0, 0.0, 1.0, 1.0)]);
                    selected_id.set(1);
                    next_id.set(2);
                    continuous.set(driver.labels.is_empty());
                    label_index.set(None);
                    tape_index.set(None);
                    changed();
                },"Reset"}
            }
        }
        main {
            div {class:"editor","inert":if busy(){Some("")}else{None},
                section {class:"stage","aria-label":"Label preview",
                    div {class:"spec",
                        span {"{w} × {h} dots · {dpi} dpi"}
                        if !test() {
                            span {class:"box-meta","Box {sel_dots_w} × {sel_dots_h}"}
                        }
                    }
                    div {class:"paper-zone",
                        div {class:"paper",class:if tape {"tape"},
                            style:"--ratio:{ratio};--paper:{paper_w};",
                            img {src:"{png}",alt:"Label preview: {alt}",draggable:"false",style:"width:{percent_w}%;height:{percent_h}%"}
                            if !test() {
                                div {class:"canvas-overlay",style:"width:{percent_w}%;height:{percent_h}%",
                                    for it in current_items.iter() {
                                        div {
                                            key:"{it.id}",
                                            class:if it.id == active_id {"el-box selected"} else {"el-box"},
                                            "data-id":"{it.id}",
                                            style:"left:{it.x * 100.0:.3}%;top:{it.y * 100.0:.3}%;width:{it.w * 100.0:.3}%;height:{it.h * 100.0:.3}%;",
                                            if it.id == active_id {
                                                for dir in ["nw","n","ne","e","se","s","sw","w"] {
                                                    span {class:"handle h-{dir}","data-dir":"{dir}"}
                                                }
                                            }
                                        }
                                    }
                                    div {class:"guide guide-v"}
                                    div {class:"guide guide-h"}
                                }
                            }
                            span {class:"measure horiz","{paper_w} mm"}
                            span {class:"measure vert","{paper_h} mm"}
                        }
                    }
                    div {class:"drop-hint","Drop an image here"}
                }
                if test() {
                    div {class:"testbar",
                        "Printing this test uses one label."
                        button {class:"link",onclick:move |_|changed(),"Back to design"}
                    }
                } else {
                    div {class:"canvas-bar",
                        div {class:"layers",role:"group","aria-label":"Label elements",
                            for it in current_items.iter() {
                                {
                                    let id = it.id;
                                    let chip = it.chip_label();
                                    let is_sel = id == active_id;
                                    let kind_tag = match it.kind {
                                        Kind::Text => "T",
                                        Kind::Image => "IMG",
                                        Kind::Qr => "QR",
                                    };
                                    rsx! {
                                        div {key:"{id}",class:if is_sel {"chip selected"} else {"chip"},
                                            button {class:"chip-main","aria-pressed":is_sel,onclick:move |_|{
                                                selected_id.set(id);
                                                image_error.set(String::new());
                                            },
                                                span {class:"chip-tag","{kind_tag}"}
                                                span {class:"chip-name","{chip}"}
                                            }
                                            if multi {
                                                button {class:"chip-del","aria-label":"Remove {chip}",title:"Remove",onclick:move |_|{
                                                    let mut list = items.write();
                                                    if list.len() > 1 {
                                                        if let Some(pos) = list.iter().position(|x| x.id == id) {
                                                            let removed = list.remove(pos);
                                                            if removed.image_id != 0 { remove_image(removed.image_id); }
                                                            if active_id == id {
                                                                if let Some(first) = list.first() { selected_id.set(first.id); }
                                                            }
                                                        }
                                                    }
                                                    changed();
                                                },"×"}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div {class:"add-bar",role:"group","aria-label":"Add element",
                            button {class:"add-btn",onclick:move |_|{
                                let id = next_id();
                                next_id.set(id + 1);
                                let el = CanvasItem::text(id, "Subtitle", 0.0, 0.0, 1.0, 1.0);
                                let placed = smart_place_and_push(&mut items.write(), el, w, h);
                                selected_id.set(placed);
                                changed();
                            }, {icon("plus")} "Text"}
                            button {class:"add-btn",onclick:move |_|{
                                let id = next_id();
                                next_id.set(id + 1);
                                let el = CanvasItem::image(id, 0.0, 0.0, 1.0, 1.0);
                                let placed = smart_place_and_push(&mut items.write(), el, w, h);
                                selected_id.set(placed);
                                changed();
                            }, {icon("plus")} "Image"}
                            button {class:"add-btn",onclick:move |_|{
                                let id = next_id();
                                next_id.set(id + 1);
                                let el = CanvasItem::qr(id, "https://app-not-required.github.io/label-printer/", 0.0, 0.0, 1.0, 1.0);
                                let placed = smart_place_and_push(&mut items.write(), el, w, h);
                                selected_id.set(placed);
                                changed();
                            }, {icon("plus")} "QR"}
                        }
                    }

                    if let Some(item) = active_item {
                        div {class:"composer",
                            div {class:"line",
                                div {class:"tools",
                                    if item.kind == Kind::Text {
                                        button {"aria-label":"Bold",title:"Bold","aria-pressed":item.bold,
                                            onclick:move |_| update_active(&|it| it.bold = !it.bold),
                                            strong {"B"}
                                        }
                                        for (i,key) in ["left","center","right"].into_iter().enumerate() {
                                            button {"aria-label":"Align {key}",title:"Align {key}","aria-pressed":item.align == i as u8,
                                                onclick:move |_| update_active(&|it| it.align = i as u8),
                                                {icon(key)}
                                            }
                                        }
                                    }
                                    button {
                                        "aria-label":"Fill label",
                                        title:"Fill entire printable area",
                                        "aria-pressed":item.x <= 0.001 && item.y <= 0.001 && item.w >= 0.999 && item.h >= 0.999,
                                        onclick:move |_| update_active(&|it| { it.x = 0.0; it.y = 0.0; it.w = 1.0; it.h = 1.0; }),
                                        {icon("fill")} span {class:"tool-lbl","Fill"}
                                    }
                                    if item.kind != Kind::Qr {
                                        button {
                                            "aria-label":"Rotate 90°",
                                            title:"Rotate 90°",
                                            "aria-pressed":item.rotate != 0,
                                            onclick:move |_| update_active(&|it| it.rotate = (it.rotate + 90) % 360),
                                            {icon("rotate")}
                                            if item.rotate != 0 { span {class:"tool-lbl","{item.rotate}°"} }
                                        }
                                    } else {
                                        button {
                                            "aria-label":"Square fit",
                                            title:"Snap to square aspect ratio",
                                            onclick:move |_| {
                                                let sq_w = (h as f64 / w.max(1) as f64).clamp(0.15, 1.0);
                                                update_active(&|it| {
                                                    let cx = it.x + it.w / 2.0;
                                                    it.w = sq_w;
                                                    it.h = 1.0;
                                                    it.y = 0.0;
                                                    it.x = (cx - sq_w / 2.0).clamp(0.0, 1.0 - sq_w);
                                                });
                                            },
                                            span {class:"tool-lbl","Square"}
                                        }
                                    }
                                    button {
                                        "aria-label":"Invert colors",
                                        title:"White on black",
                                        "aria-pressed":item.invert,
                                        onclick:move |_| update_active(&|it| it.invert = !it.invert),
                                        {icon("invert")}
                                    }
                                }
                                div {class:"tools-right",
                                    if item.kind == Kind::Image && item.image_id != 0 {
                                        button {class:"link",onclick:move |_|{
                                            let old = item.image_id;
                                            update_active(&|it| { it.image_id = 0; it.filename.clear(); });
                                            remove_image(old);
                                        },"Remove image"}
                                    }
                                }
                            }

                            match item.kind {
                                Kind::Text => rsx! {
                                    textarea {
                                        id:"text",
                                        "aria-label":"Label text",
                                        rows:"2",
                                        maxlength:"200",
                                        autocomplete:"off",
                                        placeholder:"Label text (Enter for new line)",
                                        value:"{item.text}",
                                        oninput:move |e| {
                                            let v = e.value();
                                            update_active(&|it| it.text = v.clone());
                                        }
                                    }
                                    div {class:"adjust three",
                                        div {
                                            label {r#for:"family","Font"}
                                            select {id:"family",value:"{item.family}",
                                                onchange:move |e|{
                                                    let v = e.value();
                                                    update_active(&|it| it.family = v.clone());
                                                },
                                                for f in font_names {
                                                    option {value:"{f}",selected:f == item.family,style:"font-family:'{f}'","{f}"}
                                                }
                                            }
                                        }
                                        div {
                                            div {class:"line",label {r#for:"scale","Text size"} output {"for":"scale","{item.scale}%"}}
                                            input {id:"scale",r#type:"range",min:"20",max:"100",step:"5",value:"{item.scale}",
                                                oninput:move |e|{
                                                    let v = e.value().parse().unwrap_or(100);
                                                    update_active(&|it| it.scale = v);
                                                }
                                            }
                                        }
                                        div {
                                            div {class:"line",label {r#for:"padding","Margin"} output {"for":"padding","{item.padding} px"}}
                                            input {id:"padding",r#type:"range",min:"0",max:"12",step:"1",value:"{item.padding}",
                                                oninput:move |e|{
                                                    let v = e.value().parse().unwrap_or(0);
                                                    update_active(&|it| it.padding = v);
                                                }
                                            }
                                        }
                                    }
                                },
                                Kind::Image => rsx! {
                                    label {class:"upload",
                                        input {id:"file",r#type:"file",accept:"image/png,image/jpeg,image/webp,image/bmp,image/gif","aria-label":"Choose image"}
                                        if item.filename.is_empty() {
                                            strong {"Choose image"} span {"or drop it here"}
                                        } else {
                                            span {"{item.filename}"} strong {"Replace"}
                                        }
                                    }
                                    div {class:"adjust three",
                                        div {
                                            label {r#for:"fit","Framing"}
                                            select {id:"fit",value:if item.fit_fill {"fill"} else {"fit"},
                                                onchange:move |e|{
                                                    let fill = e.value() == "fill";
                                                    update_active(&|it| it.fit_fill = fill);
                                                },
                                                option {value:"fill","Fill (crop)"}
                                                option {value:"fit","Fit (whole)"}
                                            }
                                        }
                                        div {
                                            label {r#for:"conversion","Black and white"}
                                            select {id:"conversion",value:if item.dither {"dither"} else {"threshold"},
                                                onchange:move |e|{
                                                    let d = e.value() == "dither";
                                                    update_active(&|it| it.dither = d);
                                                },
                                                option {value:"dither","Dithered"}
                                                option {value:"threshold","Solid"}
                                            }
                                        }
                                        div {
                                            div {class:"line",label {r#for:"darkness","Darkness"} output {"for":"darkness","{item.darkness}%"}}
                                            input {id:"darkness",r#type:"range",min:"0",max:"100",step:"1",value:"{item.darkness}",
                                                oninput:move |e|{
                                                    let v = e.value().parse().unwrap_or(50);
                                                    update_active(&|it| it.darkness = v);
                                                }
                                            }
                                        }
                                    }
                                    if item.image_id != 0 {
                                        div {class:"adjust three",
                                            div {
                                                div {class:"line",label {r#for:"zoom","Zoom"} output {"for":"zoom","{item.zoom}%"}}
                                                input {id:"zoom",r#type:"range",min:"100",max:"300",step:"5",value:"{item.zoom}",
                                                    oninput:move |e|{
                                                        let v = e.value().parse().unwrap_or(100);
                                                        update_active(&|it| it.zoom = v);
                                                    }
                                                }
                                            }
                                            div {
                                                div {class:"line",label {r#for:"pan-x","Pan X"} output {"for":"pan-x","{item.pan_x}%"}}
                                                input {id:"pan-x",r#type:"range",min:"-100",max:"100",step:"5",value:"{item.pan_x}",
                                                    oninput:move |e|{
                                                        let v = e.value().parse().unwrap_or(0);
                                                        update_active(&|it| it.pan_x = v);
                                                    }
                                                }
                                            }
                                            div {
                                                div {class:"line",label {r#for:"pan-y","Pan Y"} output {"for":"pan-y","{item.pan_y}%"}}
                                                input {id:"pan-y",r#type:"range",min:"-100",max:"100",step:"5",value:"{item.pan_y}",
                                                    oninput:move |e|{
                                                        let v = e.value().parse().unwrap_or(0);
                                                        update_active(&|it| it.pan_y = v);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                },
                                Kind::Qr => rsx! {
                                    input {
                                        id:"qr-text",
                                        "aria-label":"QR code content",
                                        r#type:"text",
                                        maxlength:"270",
                                        autocomplete:"off",
                                        placeholder:"URL or text to encode",
                                        value:"{item.text}",
                                        oninput:move |e|{
                                            let v = e.value();
                                            update_active(&|it| it.text = v.clone());
                                        }
                                    }
                                    div {class:"adjust",
                                        div {
                                            label {r#for:"qr-ecc","Error correction"}
                                            select {id:"qr-ecc",value:"{item.qr_ecc}",
                                                onchange:move |e|{
                                                    let ecc = if e.value() == "M" { "M" } else { "L" };
                                                    update_active(&|it| it.qr_ecc = ecc);
                                                },
                                                option {value:"L","Low (largest dots)"}
                                                option {value:"M","Medium (more resilient)"}
                                            }
                                        }
                                        div {
                                            p {class:"tip","Drag edges on the preview to resize or move. Hold Alt to disable snapping."}
                                        }
                                    }
                                },
                            }
                            if !validation.is_empty() {p {class:"error",role:"alert","{validation}"}}
                        }
                    }
                }
            }
            aside {
                PrinterPanel {profile,printer,busy,message,test}
                section {class:"media",
                    if !driver.labels.is_empty() && !driver.tape.is_empty() {
                        fieldset {disabled:busy(),
                            legend {"Paper type"}
                            div {class:"segment",
                                for (i,name) in ["Die-cut","Continuous"].into_iter().enumerate(){
                                    button {"aria-pressed":tape==(i==1),onclick:move |_|{continuous.set(i==1);message.set(String::new());},"{name}"}
                                }
                            }
                        }
                    }
                    label {r#for:"size",if driver.labels.is_empty() {"Roll size"} else if tape {"Tape size"} else {"Label size"}}
                    select {id:"size",disabled:busy(),value:"{selected_size}",onchange:move |e|{index.set(e.value().parse().ok());message.set(String::new());},
                        for (i,(l,b)) in sizes.iter().enumerate(){
                            {
                                let (ow, oh) = if driver.rotated { (*l, *b) } else { (*b, *l) };
                                rsx! { option {value:"{i}",selected:i==selected_size,"{ow} × {oh} mm"} }
                            }
                        }
                    }
                }
                div {class:"action",
                    button {class:"print",disabled:busy()||empty||!can_print,
                        onclick:move |_|{
                            if busy()||empty||!can_print{return;}
                            if let Some(send)=mac {
                                let key=if tape {format!("t{length}")}else{format!("{length}x{width}")};
                                send(&key,&pixels);return;
                            }
                            busy.set(true);message.set(String::new());
                            let packets=Array::new();
                            for packet in (driver.encode)(stock,&pixels){packets.push(&Uint8Array::from(packet.as_slice()));}
                            spawn(async move {
                                match JsFuture::from((driver.transport.send)(packets)).await {
                                    Ok(level)=>{
                                        if let Some(p)=printer.write().as_mut(){p.battery=level.as_f64().unwrap_or(-1.) as i32;}
                                        message.set("Label printed.".into());
                                    }
                                    Err(e)=>{printer.set(None);message.set(e.as_string().unwrap_or_else(||"Check your printer before retrying.".into()));}
                                }
                                test.set(false);
                                busy.set(false);
                            });
                        }, {icon("print")} "{print_text}"
                    }
                    p {role:"status",class:if message()!="Label printed." {"error"},"{message}"}
                }
            }
        }
    }
}
