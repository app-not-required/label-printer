const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

(async () => {
    const browser = await chromium.launch({ channel: 'chrome' });
    try {
        const p = await browser.newPage({ viewport: { width: 1280, height: 820 } });
        const pageErrors = [];
        p.on('pageerror', e => pageErrors.push(e));
        p.setDefaultTimeout(5000);

        await p.addInitScript(() => {
            const NIIMBOT_SVC = 'e7810a71-73ae-499d-8c15-faa9aef0c3f2';
            const NIIMBOT_CHR = 'bef8d6c9-9c21-4c9e-b632-bd58c1009f9f';
            window.mockMode = 'niimbot';
            window.writes = [];

            function makeNiimbotReply(cmd, payload) {
                let xor = cmd ^ payload.length;
                for (const b of payload) xor ^= b;
                return new Uint8Array([0x55, 0x55, cmd, payload.length, ...payload, xor & 0xff, 0xaa, 0xaa]);
            }

            const niimbotReplies = {
                0xc1: [0xc2, [1]],
                0xdc: [0xdd, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3]], // 3 bars -> 75%
                0x21: [0x31, [1]],
                0x23: [0x33, [1]],
                0x01: [0x02, [1]],
                0x20: [0x30, [1]],
                0x03: [0x04, [1]],
                0x13: [0x14, [1]],
                0x15: [0x16, [1]],
                0xe3: [0xe4, [1]],
                0xa3: [0xb3, [0, 1]],
                0xf3: [0xf4, [1]],
            };

            function makeNiimbotDevice() {
                const io = new EventTarget();
                io.properties = { writeWithoutResponse: true, notify: true };
                io.startNotifications = async () => {};
                let rxBuf = [];
                io.writeValueWithoutResponse = async data => {
                    const bytes = [...new Uint8Array(data)];
                    window.writes.push(bytes);
                    rxBuf.push(...bytes);
                    while (rxBuf.length >= 7) {
                        const start = rxBuf.findIndex((b, i) => b === 0x55 && rxBuf[i + 1] === 0x55);
                        if (start < 0) { rxBuf = []; break; }
                        if (start > 0) rxBuf.splice(0, start);
                        if (rxBuf.length < 4) break;
                        const cmd = rxBuf[2], len = rxBuf[3], total = len + 7;
                        if (rxBuf.length < total) break;
                        rxBuf.splice(0, total);
                        const rep = niimbotReplies[cmd];
                        if (rep) {
                            const frame = makeNiimbotReply(rep[0], rep[1]);
                            queueMicrotask(() => {
                                io.value = new DataView(frame.buffer);
                                io.dispatchEvent(new Event('characteristicvaluechanged'));
                            });
                        }
                    }
                };
                const dev = new EventTarget();
                dev.name = 'D110-42AB';
                dev.id = 'mock-niimbot-d110';
                dev.gatt = {
                    disconnect() {},
                    async connect() {
                        return {
                            async getPrimaryService(uuid) {
                                if (uuid === NIIMBOT_SVC) {
                                    return { async getCharacteristic(c) { if (c === NIIMBOT_CHR) return io; throw Error(); } };
                                }
                                throw Error('no service');
                            },
                        };
                    },
                };
                return dev;
            }

            function makePhomemoDevice() {
                const out = {
                    properties: { writeWithoutResponse: true },
                    async writeValueWithoutResponse(data) {
                        window.writes.push([...new Uint8Array(data)]);
                    },
                };
                const dev = new EventTarget();
                dev.name = 'M110';
                dev.id = 'mock-phomemo-m110';
                dev.gatt = {
                    disconnect() {},
                    async connect() {
                        return {
                            async getPrimaryService(uuid) {
                                if (uuid === 0xff00) {
                                    return { async getCharacteristic(c) { if (c === 0xff02) return out; throw Error(); } };
                                }
                                throw Error('no service');
                            },
                        };
                    },
                };
                return dev;
            }

            function makeElephDevice() {
                const out = {
                    properties: { writeWithoutResponse: true },
                    async writeValueWithoutResponse(data) {
                        window.writes.push([...new Uint8Array(data)]);
                    },
                };
                const dev = new EventTarget();
                dev.name = 'P1_8842';
                dev.id = 'mock-eleph-p1';
                dev.gatt = {
                    disconnect() {},
                    async connect() {
                        return {
                            async getPrimaryService(uuid) {
                                if (uuid === 0x18f0) {
                                    return { async getCharacteristic(c) { if (c === 0x2af1) return out; throw Error(); } };
                                }
                                throw Error('no service');
                            },
                        };
                    },
                };
                return dev;
            }

            function makeCatDevice(withBulk) {
                const ctrl = {
                    properties: { writeWithoutResponse: true },
                    async writeValueWithoutResponse(data) {
                        window.writes.push(['ctrl', ...new Uint8Array(data)]);
                    },
                };
                const bulk = {
                    properties: { writeWithoutResponse: true },
                    async writeValueWithoutResponse(data) {
                        window.writes.push(['bulk', ...new Uint8Array(data)]);
                    },
                };
                const dev = new EventTarget();
                dev.name = withBulk ? 'MXW01' : 'GB02';
                dev.id = withBulk ? 'mock-v5x' : 'mock-tiny';
                dev.gatt = {
                    disconnect() {},
                    async connect() {
                        return {
                            async getPrimaryService(uuid) {
                                if (uuid === 0xae30) {
                                    return {
                                        async getCharacteristic(c) {
                                            if (c === 0xae01) return ctrl;
                                            if (withBulk && c === 0xae03) return bulk;
                                            throw Error();
                                        },
                                    };
                                }
                                throw Error('no service');
                            },
                        };
                    },
                };
                return dev;
            }

            function makePaperangUsb() {
                let lastCmd = 0;
                const makeReply = (cmd, payload) => {
                    const out = new Uint8Array(payload.length + 10);
                    out[0] = 0x02;
                    out[1] = cmd;
                    out[3] = payload.length & 0xff;
                    out[4] = (payload.length >> 8) & 0xff;
                    out.set(payload, 5);
                    out[9 + payload.length] = 0x03;
                    return out;
                };
                return {
                    vendorId: 0x4348,
                    productId: 0x5584,
                    manufacturerName: 'Paperang',
                    productName: 'Paperang P2',
                    serialNumber: 'P2-TEST-001',
                    configuration: {
                        interfaces: [{
                            interfaceNumber: 0,
                            alternate: {
                                endpoints: [
                                    { endpointNumber: 1, direction: 'out' },
                                    { endpointNumber: 2, direction: 'in' },
                                ],
                            },
                        }],
                    },
                    async open() {},
                    async close() {},
                    async selectConfiguration() {},
                    async claimInterface() {},
                    async transferOut(_ep, data) {
                        const bytes = [...new Uint8Array(data)];
                        window.writes.push(['usb', ...bytes]);
                        lastCmd = bytes[1];
                    },
                    async transferIn() {
                        if (lastCmd === 0x06) {
                            const rep = makeReply(0x07, new TextEncoder().encode('P2'));
                            return { data: new DataView(rep.buffer) };
                        }
                        if (lastCmd === 0x0a) {
                            const rep = makeReply(0x0b, new TextEncoder().encode('P2-TEST-001'));
                            return { data: new DataView(rep.buffer) };
                        }
                        if (lastCmd === 0x10) {
                            const rep = makeReply(0x11, new Uint8Array([88]));
                            return { data: new DataView(rep.buffer) };
                        }
                        return { data: new DataView(new ArrayBuffer(0)) };
                    },
                };
            }

            function makePaperangSerial() {
                const queue = [];
                let waiter = null;
                const push = bytes => {
                    if (waiter) {
                        const r = waiter;
                        waiter = null;
                        r({ value: bytes, done: false });
                    } else {
                        queue.push(bytes);
                    }
                };
                const makeReply = (cmd, payload) => {
                    const out = new Uint8Array(payload.length + 10);
                    out[0] = 0x02;
                    out[1] = cmd;
                    out[3] = payload.length & 0xff;
                    out[4] = (payload.length >> 8) & 0xff;
                    out.set(payload, 5);
                    out[9 + payload.length] = 0x03;
                    return out;
                };
                return {
                    getInfo() { return { bluetoothServiceClassId: '00001101-0000-1000-8000-00805f9b34fb' }; },
                    async open() {},
                    async close() {},
                    writable: {
                        getWriter() {
                            return {
                                releaseLock() {},
                                async write(data) {
                                    const bytes = [...new Uint8Array(data)];
                                    window.writes.push(['serial', ...bytes]);
                                    if (bytes[1] === 0x06) push(makeReply(0x07, new TextEncoder().encode('P1')));
                                    else if (bytes[1] === 0x0a) push(makeReply(0x0b, new TextEncoder().encode('P1-BT-001')));
                                    else if (bytes[1] === 0x10) push(makeReply(0x11, new Uint8Array([64])));
                                },
                            };
                        },
                    },
                    readable: {
                        getReader() {
                            return {
                                releaseLock() {},
                                async cancel() {},
                                read() {
                                    if (queue.length) return Promise.resolve({ value: queue.shift(), done: false });
                                    return new Promise(resolve => { waiter = resolve; });
                                },
                            };
                        },
                    },
                };
            }

            Object.defineProperty(navigator, 'serial', {
                value: {
                    addEventListener() {},
                    removeEventListener() {},
                    requestPort: async () => makePaperangSerial(),
                },
            });

            Object.defineProperty(navigator, 'usb', {
                value: {
                    addEventListener() {},
                    removeEventListener() {},
                    requestDevice: async () => makePaperangUsb(),
                },
            });

            Object.defineProperty(navigator, 'bluetooth', {
                value: {
                    requestDevice: async opts => {
                        window.lastRequestOptions = opts;
                        if (window.mockMode === 'niimbot') return makeNiimbotDevice();
                        if (window.mockMode === 'phomemo') return makePhomemoDevice();
                        if (window.mockMode === 'eleph') return makeElephDevice();
                        if (window.mockMode === 'tiny') return makeCatDevice(false);
                        return makeCatDevice(true);
                    },
                },
            });
        });

        await p.goto(pathToFileURL(path.resolve('dist/index.html')).href);
        await p.locator('#model').waitFor();
        assert.equal(await p.locator('#model').inputValue(), '0'); // Starts on HP-6

        // 1. Auto-detect NIIMBOT D110 from default HP-6 selection
        await p.locator('.connect').click();
        await p.getByText(/75%/).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '2'); // Switched to NIIMBOT D110
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const niimbotFlat = await p.evaluate(() => window.writes.flat());
        assert(niimbotFlat.includes(0x55), 'expected NIIMBOT 0x55 framing');
        assert(niimbotFlat.includes(0xf3), 'expected NIIMBOT PRINT_END 0xF3');

        // 2. Disconnect and auto-detect Phomemo M110
        await p.locator('.connect').click();
        await p.evaluate(() => { window.mockMode = 'phomemo'; window.writes = []; });
        await p.locator('.connect').click();
        await p.locator('.identity strong', { hasText: 'M110' }).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '4'); // Switched to Phomemo M110 / M120
        await p.getByText('384 × 216 dots').waitFor();
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const phomemoFlat = await p.evaluate(() => window.writes.flat());
        // Verify GS v 0 header (1D 76 30 00 30 00) is present
        let hasGsV0 = false;
        for (let i = 0; i + 5 < phomemoFlat.length; i++) {
            if (phomemoFlat[i] === 0x1d && phomemoFlat[i + 1] === 0x76 && phomemoFlat[i + 2] === 0x30
                && phomemoFlat[i + 3] === 0x00 && phomemoFlat[i + 4] === 48 && phomemoFlat[i + 5] === 0x00) {
                hasGsV0 = true;
                break;
            }
        }
        assert(hasGsV0, 'expected Phomemo GS v 0 raster command');

        // 3. Auto-detect Eleph-label P1 (0x18F0 -> TSPL)
        await p.locator('.connect').click();
        await p.evaluate(() => { window.mockMode = 'eleph'; window.writes = []; });
        await p.locator('.connect').click();
        await p.locator('.identity strong', { hasText: 'P1_8842' }).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '6');
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const elephText = await p.evaluate(() => new TextDecoder().decode(new Uint8Array(window.writes.flat())));
        assert(elephText.startsWith('SIZE 48 mm,30 mm\n'), 'expected TSPL SIZE header');
        assert(elephText.endsWith('\nPRINT 1,1\n'), 'expected TSPL PRINT trailer');

        // 4. Auto-detect Cat / Tiny Print (0xAE30 without 0xAE03 -> 51 78)
        await p.locator('.connect').click();
        await p.evaluate(() => { window.mockMode = 'tiny'; window.writes = []; });
        await p.locator('.connect').click();
        await p.locator('.identity strong', { hasText: 'GB02' }).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '7');
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const tinyFirst = await p.evaluate(() => window.writes[0]);
        assert.equal(tinyFirst[0], 'ctrl');
        assert.equal(tinyFirst[1], 0x51);
        assert.equal(tinyFirst[2], 0x78);

        // 5. Auto-detect Fun Print V5X (0xAE30 with 0xAE03 -> 22 21 + bulk AE03)
        await p.locator('.connect').click();
        await p.evaluate(() => { window.mockMode = 'v5x'; window.writes = []; });
        await p.locator('.connect').click();
        await p.locator('.identity strong', { hasText: 'MXW01' }).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '8');
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const v5xSummary = await p.evaluate(() => ({
            first: window.writes[0],
            hasBulk: window.writes.some(w => w[0] === 'bulk'),
            last: window.writes.at(-1),
        }));
        assert.equal(v5xSummary.first[1], 0x22);
        assert.equal(v5xSummary.first[2], 0x21);
        assert(v5xSummary.hasBulk, 'expected bulk writes on AE03');
        assert.equal(v5xSummary.last[3], 0xad);

        // 6. Disconnect BLE and auto-detect Paperang P2 via WebUSB
        await p.locator('.connect').click();
        await p.evaluate(() => { window.writes = []; });
        await p.locator('#connect-usb').click();
        await p.getByText(/88%/).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '9'); // Switched to Paperang P2 (USB)
        await p.getByText('576 × 600 dots').waitFor();
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const usbSummary = await p.evaluate(() => ({
            first: window.writes.find(w => w[1] === 0x02 && w[2] === 0x18),
            bitmap: window.writes.find(w => w[1] === 0x02 && w[2] === 0x00),
            last: window.writes.at(-1),
        }));
        assert(usbSummary.first, 'expected Paperang CMD_SET_CRC_KEY 0x18');
        assert(usbSummary.bitmap, 'expected Paperang CMD_PRINT_BITMAP 0x00');
        assert.equal(usbSummary.last[2], 0x1a);

        // 7. Disconnect USB and auto-detect Paperang P1 via Web Serial (Bluetooth SPP)
        await p.locator('.connect').click();
        await p.evaluate(() => { window.writes = []; });
        await p.locator('#connect-serial').click();
        await p.getByText(/64%/).waitFor();
        assert.equal(await p.locator('#model').inputValue(), '10'); // Switched to Paperang P1 / D1
        await p.getByText('384 × 400 dots').waitFor();
        await p.locator('.print').click();
        await p.getByText('Label printed.').waitFor();
        const serialSummary = await p.evaluate(() => ({
            crc: window.writes.find(w => w[0] === 'serial' && w[1] === 0x02 && w[2] === 0x18),
            bitmap: window.writes.find(w => w[0] === 'serial' && w[1] === 0x02 && w[2] === 0x00),
            last: window.writes.at(-1),
        }));
        assert(serialSummary.crc, 'expected Paperang CMD_SET_CRC_KEY over Web Serial');
        assert(serialSummary.bitmap, 'expected Paperang CMD_PRINT_BITMAP over Web Serial');
        assert.equal(serialSummary.last[2], 0x1a);

        assert.equal(pageErrors.length, 0);
        console.log('PASS autodetect (NIIMBOT D110 + Phomemo M110 + Eleph P1 + Cat Tiny + Fun Print V5X + Paperang P2 USB + Paperang P1 Web Serial)');
    } finally {
        await browser.close();
    }
})().catch(e => { console.error(e); process.exitCode = 1; });
