# Label Printer

I made this project because I didn't want to install an app on my phone just to print a label.

**[Open Label Printer](https://app-not-required.github.io/label-printer/)**

<img src="vckhrry_printer.jpg" alt="VCKHRRY HP6-C thermal label printer with a printed QR code sticker" width="420">

It runs completely in the browser—no account, no server, no phone app—and talks directly to the printer over Bluetooth. You can lay out multi-line text, images, and QR codes right on the label canvas and print straight from the page.

It's built and tested for the **VCKHRRY HP6-C**, and might also work with other HP-6 or rebranded Bluetooth thermal printers that share the same protocol.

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

The HP6-C packet format and label presets are based on [TiMini Print's HP6-C documentation](https://github.com/Dejniel/TiMini-Print/blob/361af97b7559fd7c8f77323b66ccd6a9388b6b44/docs/xeasylabel.md).
