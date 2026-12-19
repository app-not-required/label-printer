# Labelpress

[Open the built editor](dist/index.html) in a browser. The release is one self-contained HTML file. The Rust/Dioxus app, WebAssembly, images, JavaScript and CSS all run locally. No server process, accounts, remote assets or print service are needed. To host it later on GitHub Pages, copy just `dist/index.html` to the root of your Pages publishing source. The build does not publish anything.

## Print a label

1. Turn on the printer and disconnect it from other apps.
2. Select **Die-cut** for individual stickers. The default is **40 × 14 mm**, length first. Use **Continuous** only with an uncut 15 mm roll. The length selector controls the printable canvas. Feed adds some extra tape.
3. Choose **Text** or **Image**. The preview shows the actual monochrome dots sent to the printer.
4. Choose **Connect printer** and select HP6-C. Click **Print label** to print one copy. Keep the page in front until the job finishes. If the printer disconnects or times out, check your label before retrying.

## Identify the printer

The HP-6 driver recognizes **HP6-C** as the Bluetooth name used by VCKHRRY. A name can be shared by multiple brands. **HP-6** is also a candidate name. Its hardware compatibility is unconfirmed. The browser checks the expected service and a valid printer status response before printing. The connection uses Bluetooth even if a USB cable is attached.

When identical names appear, turn off the other printers before pairing. In **Identify or rename**, check any available manufacturer, model and serial information. If there is no serial number, the app displays the end of the browser device ID when available. It can differ between browsers and sites. **Preview test label** shows the name and a short identifier. Only **Print one test label** uses paper. **Back to design** restores the original content.

A nickname is optional and stored in this browser for this site and device. Clear the name and save to forget it. The system Bluetooth chooser keeps the original name. Neither the serial number nor the nickname is written into the project. Label text and images are held in memory.

## Design a label

- **Interactive canvas** starts ready to type with one text block filling the printable area. Combine multiple **Text**, **Image** and **QR** elements on the same label. Drag elements to move them, drag any of the 8 handles to resize with magnetic edge/center/gutter snapping (hold `Alt` to disable snapping), or nudge with arrow keys. Click **Fill** on any element to snap it edge-to-edge across the entire printable area.
- **Text** supports multiple lines (`Enter` for new lines) with true optical edge-to-edge fitting down to `0 px` margin. Adjust bold, alignment, 90° rotation, white-on-black invert, text size, margin and font. The app includes regular and bold Latin and Latin Extended subsets of ten Google Fonts via Fontsource. Roboto is the default. Font licenses are included in the generated HTML.
- **Image** accepts PNG, JPEG, WebP, BMP and GIF files up to 20 MB. Drop a file on the page or use **+ Image** / the file picker. Choose **Fill (crop)** to eliminate letterbox margins or **Fit (whole)** to show the entire image, plus **Zoom**, **Pan X / Y**, **90° rotate**, **Invert**, **Dithered** / **Solid** conversion and darkness.
- **QR** encodes URLs or text offline into pixel-aligned modules on the thermal dot grid, with selectable error correction and a **Square** fit helper.
- The HP-6 profile uses 203 dpi. A 40 × 14 mm label has a printable area of 280 × 88 dots. The preview scales this for the screen. The printer receives the same one-bit pixels.

## Browser options

- **Mac Chrome or Edge** uses Web Bluetooth directly. Open `dist/index.html` or an HTTPS copy. The local file was tested in Chrome.
- **Safari on Mac** uses the local helper if no Web Bluetooth API is available. Run `./build-helper` once per Mac with Apple's Command Line Tools installed. This compiles and registers `.build/Labelpress Helper.app`. Keep that bundle in place. The status and print buttons open a `labelpress-hp6://` URL. The helper validates the size and packed pixels, asks for confirmation with a preview, builds the commands itself and connects through CoreBluetooth. Select the destination using its Bluetooth name and short Mac identifier. The helper displays the result separately. No listening port or background service is involved. Only confirm labels you requested.
- **iPhone or iPad** needs a Bluetooth-capable browser or extension. Ordinary Safari cannot print by itself. Use a regular Safari tab on iOS 18+ with the third-party [beacio extension](https://beacio.com/setup). Install it, enable it under Settings → Apps → Safari → Extensions and grant access to the page. Open the **HTTPS** version of Labelpress, allow Web Bluetooth for that site in the beacio menu and reload. Select HP6-C when prompted. The phone talks directly to the printer. Opening a downloaded file in Files or a Home Screen web app does not load this Safari extension. [WebBLE](https://apps.apple.com/pl/app/webble/id1193531073) is another browser option for HTTPS pages. No iPhone app is bundled with this project.

## Build and verification

A fresh checkout needs stable Rust with the `wasm32-unknown-unknown` target, wasm-bindgen-cli 0.2.130 and Node.js with npm. Dioxus CLI is unnecessary.

```sh
npm ci
./build-web
```

The build runs the Rust protocol tests. To run the browser checks on macOS, install Google Chrome, run `npx playwright install webkit`, then `npm test`. The tests use mock Bluetooth, load the file directly on desktop, and intercept a test URL locally for mobile WebKit. When built, the Mac helper also checks packet parity without printing.

- `src/drivers/` contains the driver registry, layout rules and packet encoders. See [Adding a printer](DRIVERS.md).
- `src/ui.rs` manages editor controls and the print flow.
- `web/browser.js` handles canvas rendering, image input and local nicknames.
- `web/hp6.js` handles HP-6 Bluetooth, optional device information and the Mac handoff.
- `Tests/browser.cjs` checks desktop and emulated iPhone paths using synthetic devices.
- `Tests/editor.cjs` checks the bundled fonts and image conversion in Chrome and WebKit.

The original Swift command-line test printed a physical sticker. The web and Mac helper paths were tested with simulated Bluetooth and packet comparisons. Physical iPhone printing, the Safari extension, the corrected 40 × 14 mm position and continuous tape still need hardware verification.

## Original Mac command-line tool

This Swift command-line tool sends one text label directly to a VCKHRRY HP6-C over Bluetooth Low Energy. It uses CoreBluetooth and AppKit. Install Apple's Command Line Tools if needed. The launcher compiles and signs a local helper on first use and after source changes.

### Use

Switch the printer on and disconnect any phone app using it. In this folder, run

```sh
./label inspect
./label status
./label preview "Mac test"
open .build/preview.png
```

Allow LabelProbe to use Bluetooth if prompted. The offline preview shows the black and white pixels of the printable area. Each preview replaces the previous PNG.

The default matches your 40 × 14 mm gap labels. For a different roll, specify the stock before the text. Dimensions are **length × width** in millimeters, with length along the feed direction. Gap presets are `22x14`, `30x14`, `30x15`, `40x12`, `40x14`, and `50x14`. Use `continuous` only for uncut 15 mm tape. It uses a fixed 30 mm canvas plus feed.

This command uses one label on a 40 × 14 mm gap roll.

```sh
./label print "Mac test"
```

Text is centered within the selected layout. A shorter preset than the actual sticker can put the text too far right. First match the preset to the sticker. If the print still sits off-center, add a horizontal adjustment in millimeters. For example, to move the text 2 mm left, preview with `./label preview 40x14 "Mac test" -2`. Use the same arguments with `print` to send it. Positive values move right. The tool shrinks text to fit and rejects blank or excessively long lines before connecting.

It connects to the first HP6-C found. To select a specific unit, prefix the command with `HP6_ID=...` using the UUID printed by `./label inspect` on this Mac. If completion times out, check the paper before trying again. There are no automatic reprints.

### Protocol and checks

The Mac discovered service FF00 with notifications on FF01 and FF03 and writes on FF02. The driver queries status with command 0x10, parses FF01 notifications and waits for each FF02 write acknowledgement. It checks status before sending the job and waits for a completion reply or a printing-to-idle transition after the final write starts.

The frame format and stock presets follow the [TiMini Print HP6-C reference](https://github.com/Dejniel/TiMini-Print/blob/361af97b7559fd7c8f77323b66ccd6a9388b6b44/docs/xeasylabel.md). The first Bluetooth LE test with the 22x14 preset received all 95 write acknowledgements and reported ready, printing, then ready. The physical text appeared on the right. Other presets and horizontal adjustments have only been checked offline.

Run the offline checks without connecting to a printer.

```sh
mkdir -p .build
swiftc HP6.swift Render.swift Tests/main.swift -o .build/tests
.build/tests
```
