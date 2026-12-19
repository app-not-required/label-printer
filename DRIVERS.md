# Adding a printer

Drivers are compiled into the static editor. A rebranded printer that uses the same protocol can share an existing driver. Confirm the advertised name, service and status format before adding a brand to its list. Leave the brand list empty for unverified candidates.

1. Copy the structure of `src/drivers/hp6.rs` into a new module. Give it a stable, unique ID, a model name and a list of Bluetooth names. Put advertised names and model-level information here. Keep individual device IDs and raw hardware captures out of source, tests and screenshots.
2. Fill in the nominal print resolution and supported media. Sizes are pairs in millimetres, length along the feed direction first. Use an empty slice for unsupported media. Set `default_continuous` to start on tape or roll stock. Default indices are zero-based within each paper type. The first driver is the default.
3. Implement `dimensions` for each stock. Return the printable width and height in dots in the editor's orientation. Account for physical margins. The editor will fit text or images to this canvas.
4. Implement `encode`. Input is one byte per dot in row-major order, with 1 for ink and 0 for paper. The driver owns orientation, packing, direction, positioning, printer setup, framing and final feed. Output is a list of packets in transmission order.
5. Provide the WebAssembly transport hooks in the driver module. Import a local JavaScript module with wasm-bindgen as in the HP-6 driver. A driver can reuse the same Bluetooth transport if its protocol and status handling match.
6. In `src/drivers/mod.rs` declare the module and add its static driver to `DRIVERS`. The app shows the model selector automatically when more than one driver is registered. It is locked while connected. No UI source changes are necessary.
7. Add synthetic byte-level tests. Run `./build-web` and `npm test`. Verify media, orientation, readiness and completion on hardware before marking a model tested.

## Transport contract

- `connect(onLost, names)` starts the chooser during a tap and returns a Promise. Restrict it to the supplied Bluetooth names. Resolve after checking readiness with an array containing battery percentage (or -1), advertised name, browser device ID, manufacturer, reported model and serial. Supply empty strings for unavailable metadata. Treat device names and strings as untrusted display text.
- On unexpected disconnect, call `onLost` once and reject pending operations. `disconnect()` releases an intentional connection without calling that callback.
- `send(packets)` accepts a JavaScript array of Uint8Array packets. Check readiness again, chunk writes to the supported size, and confirm completion. Resolve with the latest battery percentage or -1. Reject with a user-facing string and close the connection on failure. Never retry a possibly printed job automatically.
- `mac` is optional. Leave it as `None` unless a matching native handler exists. The bundled macOS helper understands only HP-6 bitmaps and presets. It validates the bitmap and builds printer commands locally.
