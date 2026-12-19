use crate::drivers::{DRIVERS, Stock};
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
    fn photo(w: usize, h: usize, dither: bool, darkness: u8) -> Array;
    fn fonts() -> Array;
    fn transport() -> String;
    fn nickname(driver: &str, id: &str) -> String;
    #[wasm_bindgen(js_name=saveNickname)]
    fn save_nickname(driver: &str, id: &str, value: &str) -> bool;
    #[wasm_bindgen(js_namespace=images,js_name=listen)]
    fn listen_images(update: Function);
    #[wasm_bindgen(js_namespace=images,js_name=clear)]
    fn clear_image();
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
}

impl Printer {
    fn read(value: JsValue, driver: &str) -> Self {
        let data = Array::from(&value);
        let field = |i| data.get(i).as_string().unwrap_or_default();
        let id = field(2);
        Self {
            battery: data.get(0).as_f64().unwrap_or(-1.) as i32,
            name: field(1),
            alias: nickname(driver, &id),
            id,
            maker: field(3),
            model: field(4),
            serial: field(5),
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
        _ => "M6 6l12 12-6 4V2l6 4L6 18",
    };
    rsx! { svg { width:"19",height:"19",view_box:"0 0 24 24", fill:"none",stroke:"currentColor",stroke_width:"1.85",stroke_linecap:"round",stroke_linejoin:"round","aria-hidden":"true",path{d:"{path}"} } }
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
    let mac = route == "mac" && driver.transport.mac.is_some();
    let connected = printer().is_some();
    let connection = if mac {
        "Check printer"
    } else if connected {
        "Disconnect"
    } else if busy() {
        "Connecting…"
    } else {
        "Connect printer"
    };
    let model = driver.model;
    rsx! {
        section {class:"printer",
            div {class:"line",
                h2 {"Printer"}
                if route=="ios" {
                    a {class:"connect",href:"https://beacio.com/setup",target:"_blank",rel:"noopener noreferrer","iPhone setup"}
                } else if route=="web" || mac {
                    button {class:"connect",disabled:busy(),onclick:move |_|{
                        if mac {driver.transport.mac.unwrap()("",&[]);return;}
                        test.set(false);
                        message.set(String::new());
                        naming.set(String::new());
                        if connected {(driver.transport.disconnect)();printer.set(None);return;}
                        busy.set(true);
                        let lost=Closure::once_into_js(move ||{
                            printer.set(None);
                            test.set(false);
                            message.set("Printer disconnected.".into());
                        });
                        let names: Array=driver.names.iter().map(|n|JsValue::from_str(n.bluetooth)).collect();
                        // Start the chooser during the user gesture.
                        let selection=(driver.transport.connect)(lost.unchecked_into(),names);
                        spawn(async move {
                            match JsFuture::from(selection).await {
                                Ok(value)=>{
                                    let device=Printer::read(value,driver.id);
                                    draft.set(device.alias.clone());
                                    printer.set(Some(device));
                                }
                                Err(e)=>message.set(e.as_string().unwrap_or_else(||"Connection failed.".into()))
                            }
                            busy.set(false);
                        });
                    }, if !connected && !mac {{icon("bluetooth")}} "{connection}" }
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
            }
            if let Some(device)=printer() {
                div {class:"identity",
                    strong {if device.alias.is_empty() {"{device.name}"} else {"{device.alias}"}}
                    if device.battery>=0 { span {"Battery {device.battery}%"} }
                }
                details {
                    summary {"Identify or rename"}
                    dl {
                        dt {"Bluetooth name"} dd {"{device.name}"}
                        dt {"Printer type"} dd {"{model}"}
                        if device.maker.is_empty() {
                            if let Some(name)=driver.names.iter().find(|n|n.bluetooth==device.name && !n.brands.is_empty()){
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
                if route=="ios" {
                    p {"Open the HTTPS page in Safari, enable beacio for this site and reload. Requires iOS 18 or later."}
                } else if route!="web" && !mac {
                    p {"To print, open this page in a browser with Bluetooth access."}
                }
                for name in driver.names.iter().filter(|n|!n.brands.is_empty()) {
                    p {class:"mapping", strong {{name.brands.join(", ")}} " appears as " strong {"{name.bluetooth}"} " over Bluetooth." }
                }
                details {
                    summary {"Which printer is mine?"}
                    p {"Check the model underneath your printer. The {model} driver looks for these Bluetooth names."}
                    dl {
                        for name in driver.names.iter(){
                            dt {if name.brands.is_empty() {"Other possible name"} else {{name.brands.join(", ")}}}
                            dd {"{name.bluetooth}"}
                        }
                    }
                    p {"Several brands can share a Bluetooth name. If two printers look alike, switch off the others before connecting."}
                    if mac { p {"Choose the printer in Labelpress Helper when you print."} }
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
    let mut text = use_signal(|| "Coffee beans".to_owned());
    let mut family = use_signal(|| "Roboto".to_owned());
    let mut bold = use_signal(|| true);
    let mut align = use_signal(|| 1u8);
    let mut scale = use_signal(|| 100u8);
    let mut image_mode = use_signal(|| false);
    let mut filename = use_signal(String::new);
    let mut image_error = use_signal(String::new);
    let mut dither = use_signal(|| true);
    let mut darkness = use_signal(|| 50u8);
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
    use_hook(move || {
        let update =
            Closure::<dyn FnMut(String, String)>::new(move |name: String, error: String| {
                test.set(false);
                image_mode.set(true);
                filename.set(name);
                image_error.set(error);
                message.set(String::new());
            });
        listen_images(update.into_js_value().unchecked_into());
    });

    let tape = driver.labels.is_empty() || (!driver.tape.is_empty() && continuous());
    let (sizes, default_index, mut index) = if tape {
        (driver.tape, driver.default_tape, tape_index)
    } else {
        (driver.labels, driver.default_label, label_index)
    };
    let selected = index()
        .filter(|&i| i < sizes.len())
        .unwrap_or(default_index);
    let (length, width) = sizes[selected];
    let stock = Stock {
        length,
        width,
        continuous: tape,
    };
    let (w, h) = (driver.dimensions)(stock);
    let dpi = driver.dpi;
    let ratio = length as f64 / width as f64;
    let percent_w = (w as f64 * 2540. / dpi as f64 / length as f64).min(100.);
    let percent_h = (h as f64 * 2540. / dpi as f64 / width as f64).min(100.);
    let clean = text().trim().to_owned();
    let test_title = printer()
        .map(|p| format!("{} {}", p.name, p.suffix()))
        .unwrap_or_default();
    let art = if test() {
        render(&test_title, w, h, true, 1, 100, "Roboto")
    } else if image_mode() {
        photo(w, h, dither(), darkness())
    } else {
        render(&clean, w, h, bold(), align(), scale(), &family())
    };
    let png = art.get(0).as_string().unwrap();
    let pixels = Uint8Array::new(&art.get(1)).to_vec();
    let empty = !pixels.contains(&1);
    let validation = if test() {
        String::new()
    } else if image_mode() && !image_error().is_empty() {
        image_error()
    } else if empty && image_mode() && !filename().is_empty() {
        "No dark pixels. Increase darkness or try a different image.".to_owned()
    } else if empty && !image_mode() && !clean.is_empty() {
        "Shorten the text or choose a longer label.".to_owned()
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
    } else if image_mode() {
        filename()
    } else {
        clean
    };
    let mut changed = move || {
        message.set(String::new());
        test.set(false);
    };
    rsx! {
        header {
            div {class:"bar",
                h1 {
                    svg {view_box:"0 0 32 32",width:"32",height:"32","aria-hidden":"true",
                        rect {width:"32",height:"32",rx:"7",fill:"currentColor"}
                        path {d:"M6 10h14l6 6-6 6H6z",fill:"var(--surface)"}
                        circle {cx:"19",cy:"16",r:"1.8",fill:"currentColor"}
                    }
                    "Labelpress"
                }
                button {class:"reset",disabled:busy(),onclick:move |_|{
                    clear_image();image_mode.set(false);filename.set(String::new());image_error.set(String::new());
                    dither.set(true);darkness.set(50);
                    text.set("Coffee beans".into());family.set("Roboto".into());
                    scale.set(100);bold.set(true);align.set(1);
                    continuous.set(driver.labels.is_empty());label_index.set(None);tape_index.set(None); changed();
                },"Reset"}
            }
        }
        main {
            div {class:"editor","inert":if busy(){Some("")}else{None},
                section {class:"stage","aria-label":"Label preview",
                    div {class:"spec","{w} × {h} dots · {dpi} dpi"}
                    div {class:"paper-zone",div {class:"paper",class:if tape {"tape"},
                        style:"--ratio:{ratio};--paper:{length};",
                        img {src:"{png}",alt:"Label preview: {alt}",draggable:"false",style:"width:{percent_w}%;height:{percent_h}%"}
                        span {class:"measure horiz","{length} mm"}
                        span {class:"measure vert","{width} mm"}
                    }}
                    div {class:"drop-hint","Drop an image here"}
                }
                if test() {
                    div {class:"testbar",
                        "Printing this test uses one label."
                        button {class:"link",onclick:move |_|changed(),"Back to design"}
                    }
                } else {
                    div {class:"composer",
                        div {class:"line",
                            div {class:"tabs",role:"group","aria-label":"Label content",
                                for (i,tab) in ["Text","Image"].into_iter().enumerate(){
                                    button {"aria-pressed":image_mode()==(i==1),onclick:move |_|{image_mode.set(i==1);changed();},"{tab}"}
                                }
                            }
                            if !image_mode(){
                                div {class:"tools",
                                    button {"aria-label":"Bold",title:"Bold","aria-pressed":bold(),onclick:move |_|{bold.toggle();changed();},strong {"B"}}
                                    for (i,key) in ["left","center","right"].into_iter().enumerate(){
                                        button {"aria-label":"Align {key}",title:"Align {key}","aria-pressed":align()==i as u8,
                                            onclick:move |_|{align.set(i as u8);changed();},{icon(key)}}
                                    }
                                }
                            } else if !filename().is_empty(){
                                button {class:"link",onclick:move |_|{clear_image();filename.set(String::new());changed();},"Remove image"}
                            }
                        }
                        if !image_mode(){
                            input {id:"text","aria-label":"Label text",r#type:"text",maxlength:"100",autocomplete:"off",placeholder:"Label text",value:text(),
                                oninput:move |e|{text.set(e.value());changed();}}
                            div {class:"adjust",
                                div {label {r#for:"family","Font"}
                                    select {id:"family",value:family(),onchange:move |e|{family.set(e.value());changed();},
                                        for f in font_names {option {value:"{f}",selected:f==family(),style:"font-family:'{f}'","{f}"}}
                                    }
                                }
                                div {div {class:"line",label {r#for:"scale","Text size"} output {"for":"scale","{scale}%"}}
                                    input {id:"scale",r#type:"range",min:"20",max:"100",step:"5",value:"{scale}",
                                        oninput:move |e|{scale.set(e.value().parse().unwrap_or(100));changed();}}
                                }
                            }
                        }else{
                            label {class:"upload",
                                input {id:"file",r#type:"file",accept:"image/png,image/jpeg,image/webp,image/bmp,image/gif","aria-label":"Choose image"}
                                if filename().is_empty(){strong {"Choose image"} span {"or drop it here"}}
                                else {span {"{filename}"} strong {"Replace"}}
                            }
                            div {class:"adjust",
                                div {
                                    label {r#for:"conversion","Black and white"}
                                    select {id:"conversion",value:if dither(){"dither"}else{"threshold"},onchange:move |e|{dither.set(e.value()=="dither");changed();},
                                        option {value:"dither","Dithered"}
                                        option {value:"threshold","Solid"}
                                    }
                                }
                                div {div {class:"line",label {r#for:"darkness","Darkness"} output {"for":"darkness","{darkness}%"}}
                                    input {id:"darkness",r#type:"range",min:"0",max:"100",step:"1",value:"{darkness}",
                                        oninput:move |e|{darkness.set(e.value().parse().unwrap_or(50));changed();}}
                                }
                            }
                        }
                        if !validation.is_empty() {p {class:"error",role:"alert","{validation}"}}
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
                    label {r#for:"size",if tape {"Tape size"}else{"Label size"}}
                    select {id:"size",disabled:busy(),value:"{selected}",onchange:move |e|{index.set(e.value().parse().ok());message.set(String::new());},
                        for (i,(l,b)) in sizes.iter().enumerate(){
                            option {value:"{i}",selected:i==selected,"{l} × {b} mm"}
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
