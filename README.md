# Label Printer

I made this project because I didn't want to install an app on my phone just to print a label.

**[Open Label Printer](https://app-not-required.github.io/label-printer/)**

<img src="vckhrry_printer.jpg" alt="VCKHRRY HP6-C thermal label printer with a printed QR code sticker" width="420">

It runs completely in the browser—no account, no server, no phone app—and talks directly to the printer over Bluetooth. You can lay out multi-line text, images, and QR codes right on the label canvas and print straight from the page.

It's built and hardware-tested for the **VCKHRRY HP6-C**, and now includes auto-detecting Web Bluetooth drivers for several popular thermal label printers:

- **VCKHRRY HP6-C / HP-6** (`HP6-C`, `HP-6`) — hardware-tested
- **Orgstra S001 / Snap & Tag** (`S001`)
- **NIIMBOT D110** (`D110`, `D110-*`, `D110_*`)
- **NIIMBOT D11 / D11S** (`D11`, `D11-*`, `D11S*`)
- **Phomemo / Print Master M110 / M120 / M108** (`M110`, `M120`, `M108`, `Q042*`, etc.)
- **Phomemo M02 / T02** (`M02`, `M02X`, `T02`, etc.)
- **Eleph-label P1 (TSPL)** (`P1_*`)
- **Cat / Pocket Printers (`51 78`)** (`GB01`–`GB03`, `GT01`, `GT02`, `MX02`–`MX12`, `Pocket Printer*`, `IprintIt*`, `SeznikNeo*`, etc.)
- **Fun Print / iBleem V5X** (`MXW01`, `X1`, `X2`, `YT01`, `KERUI`, `BQ17`, `AI01`, etc.)
- **Paperang P2 & P1 / D1** (via **WebUSB** `VID 0x4348` or **Web Serial Bluetooth SPP** in desktop Chrome / Edge — pair in OS Bluetooth settings first for wireless printing)

For Bluetooth LE printers, leave **Auto-detect model** selected and click **Connect via Bluetooth**. Choose your printer from the browser’s list. The canvas and label sizes update to match. You can also select a model first to preview its paper sizes.

For Paperang, select **Paperang P2** or **Paperang P1 / D1** first. Then connect by USB or pair the printer in your computer’s Bluetooth settings and choose **Bluetooth Serial**.

> **Disclaimer:** This software is provided **as-is**, without warranty of any kind. It has only been physically tested and proven to work on my own **VCKHRRY HP6-C** — all other printer drivers are implemented from protocol specifications and have not been verified on physical hardware. Use at your own risk.

Contributions are very welcome! If you want to add support for another printer, fix a bug, or improve the editor, feel free to open an issue or PR. See [DRIVERS.md](DRIVERS.md) for how printer drivers are structured.

## Browser support

- **Desktop Chrome / Edge:** Works directly via Web Bluetooth.
- **iPhone / iPad:** Regular Safari doesn't support Web Bluetooth on its own, so open the [hosted page](https://app-not-required.github.io/label-printer/) in Safari with the [beacio extension](https://beacio.com/setup) (iOS 18+) or use [WebBLE](https://apps.apple.com/app/webble/id1193531073).
- **Mac Safari:** Run `./build-helper` once (requires Apple's Command Line Tools) to build the optional local CoreBluetooth helper.

## Building locally

Requires stable Rust (`wasm32-unknown-unknown` target), `wasm-bindgen-cli 0.2.130`, and Node.js:

```sh
npm ci
./build-web
```

That outputs a single self-contained `dist/index.html` and runs the Rust protocol tests. On macOS, you can also run the Playwright browser tests with `npm test` (requires Chrome and `npx playwright install webkit`).

There is also a small original macOS Swift CLI (`./label inspect`, `./label preview "Text"`, `./label print "Text"`).

## Credits

Printer wire-protocol references and model presets were informed by [TiMini Print](https://github.com/Dejniel/TiMini-Print) (Apache-2.0), including its [XEasyLabel HP6-C](https://github.com/Dejniel/TiMini-Print/blob/361af97b7559fd7c8f77323b66ccd6a9388b6b44/docs/xeasylabel.md) and [Phomemo BLE](https://github.com/Dejniel/TiMini-Print/blob/master/docs/phomemo-ble.md) documentation, and [paperang-p2-lib](https://github.com/mdj2812/paperang-p2-lib) (MIT). All Rust drivers and browser transports in this repository are implemented independently.
