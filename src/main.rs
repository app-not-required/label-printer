mod drivers;

#[cfg(target_arch = "wasm32")]
mod ui;

#[cfg(target_arch = "wasm32")]
fn main() {
    dioxus::launch(ui::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    println!("Build the browser app with ./build-web");
}
