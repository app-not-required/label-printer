// Unified Web Bluetooth auto-detection and protocol transport for supported thermal label printers.

const YK_SERVICE = 0xff00;
const YK_NOTIFY = 0xff01;
const YK_WRITE = 0xff02;
const NIIMBOT_SERVICE = 'e7810a71-73ae-499d-8c15-faa9aef0c3f2';
const NIIMBOT_CHAR = 'bef8d6c9-9c21-4c9e-b632-bd58c1009f9f';
const ELEPH_SERVICE = 0x18f0;
const ELEPH_NOTIFY = 0x2af0;
const ELEPH_WRITE = 0x2af1;
const CAT_SERVICE = 0xae30;
const CAT_WRITE = 0xae01;
const CAT_NOTIFY = 0xae02;
const CAT_BULK = 0xae03;
const YK_STATUS_QUERY = new Uint8Array([100, 16, 1, 0, 0, 0, 0, 0, 0, 155]);

let active;

export function disconnect() {
    const link = active;
    active = undefined;
    if (link) {
        if (link.usbDevice) {
            if (link.usbDisconnectListener) {
                navigator.usb?.removeEventListener('disconnect', link.usbDisconnectListener);
            }
            try { link.usbDevice.close(); } catch { /* Already closed. */ }
        } else if (link.serialPort) {
            if (link.serialDisconnectListener) {
                navigator.serial?.removeEventListener('disconnect', link.serialDisconnectListener);
            }
            try { link.serialWriter?.releaseLock(); } catch { /* Already released. */ }
            try { link.serialReader?.cancel().catch(() => {}); } catch { /* Ignore. */ }
            try { link.serialReader?.releaseLock(); } catch { /* Already released. */ }
            try { link.serialPort.close().catch(() => {}); } catch { /* Already closed. */ }
        } else {
            try { link.device.gatt.disconnect(); } catch { /* Already closed. */ }
        }
        link.fail?.(new Error('Printer disconnected.'));
    }
}

function sleep(ms) {
    return new Promise(resolve => setTimeout(resolve, ms));
}

function bounded(link, task, ms) {
    let timer;
    const failure = new Promise((_, reject) => {
        link.fail = reject;
        timer = setTimeout(() => reject(new Error('Printer timed out. Check the paper before retrying.')), ms);
    });
    return Promise.race([task(), failure]).finally(() => {
        clearTimeout(timer);
        link.fail = undefined;
    });
}

// --- YK Astra P1 (HP-6, Orgstra S001) framing ---

function ykDecoder(emit) {
    let buffer = [];
    return view => {
        buffer.push(...new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
        while (buffer.length) {
            if (buffer[0] !== 100) { buffer.shift(); continue; }
            if (buffer.length < 5) break;
            const size = buffer[3] + 256 * buffer[4];
            if (size > 512) { buffer.shift(); continue; }
            const n = size + 10;
            if (buffer.length < n) break;
            const check = buffer.slice(n - 5, n - 1).reverse().reduce((a, b) => a * 256 + b, 0);
            const sum = buffer.slice(0, n - 5).reduce((a, b) => a + b, 0x12345678 + 155);
            if (buffer[n - 1] !== 155 || (check && check !== sum)) { buffer.shift(); continue; }
            const packet = buffer.splice(0, n);
            const cmd = packet[1];
            if (!(cmd === 255 ? [7, 8, 12].includes(size) : [128, 129].includes(cmd) && size === 8)) continue;
            const bits = packet[7] + packet[8] * 256;
            const errors = ['cover open', 'low battery', 'overheating', 'out of paper']
                .filter((_, i) => bits & (256 << i));
            if (!(bits & 1)) errors.push('cutter unavailable');
            emit({
                cmd,
                printing: !!(bits & 8),
                battery: size >= 8 && packet[12] <= 100 ? packet[12] : -1,
                error: errors.join(', '),
            });
        }
    };
}

async function ykReady(link) {
    let received;
    const response = new Promise(resolve => { received = resolve; });
    link.onStatus = received;
    await link.write(YK_STATUS_QUERY);
    const state = await response;
    if (state.printing) throw new Error('Printer is busy.');
    if (state.error) throw new Error('Printer reports ' + state.error + '.');
    return state.battery;
}

// --- NIIMBOT (D110, D11 / D11S) framing ---

function niimbotFrame(cmd, data = [1]) {
    let xor = cmd ^ data.length;
    for (const b of data) xor ^= b;
    const out = cmd === 0xC1 ? [0x03] : [];
    out.push(0x55, 0x55, cmd, data.length, ...data, xor & 0xFF, 0xAA, 0xAA);
    return new Uint8Array(out);
}

function niimbotDecoder(emit) {
    let buf = [];
    return view => {
        buf.push(...new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
        while (buf.length >= 7) {
            const idx = buf.findIndex((b, i) => b === 0x55 && buf[i + 1] === 0x55);
            if (idx < 0) {
                buf = buf.at(-1) === 0x55 ? [0x55] : [];
                break;
            }
            if (idx > 0) buf.splice(0, idx);
            if (buf.length < 4) break;
            const cmd = buf[2];
            const len = buf[3];
            const total = len + 7;
            if (buf.length < total) break;
            if (buf[total - 2] !== 0xAA || buf[total - 1] !== 0xAA) {
                buf.shift();
                continue;
            }
            const payload = buf.slice(4, 4 + len);
            let xor = cmd ^ len;
            for (const b of payload) xor ^= b;
            if ((xor & 0xFF) !== buf[4 + len]) {
                buf.shift();
                continue;
            }
            buf.splice(0, total);
            emit({ cmd, data: new Uint8Array(payload) });
        }
    };
}

const NIIMBOT_EXPECTED_REPLY = {
    0xC1: 0xC2,
    0xDC: 0xDD,
    0x21: 0x31,
    0x23: 0x33,
    0x01: 0x02,
    0x20: 0x30,
    0x03: 0x04,
    0x13: 0x14,
    0x15: 0x16,
    0xE3: 0xE4,
    0xA3: 0xB3,
    0xF3: 0xF4,
};

async function niimbotQuery(link, packet, expectedCmd, timeoutMs = 4000) {
    return await new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
            link.onPacket = undefined;
            reject(new Error('Printer did not respond in time.'));
        }, timeoutMs);
        link.onPacket = pkt => {
            if (pkt.cmd === 0xDB) {
                clearTimeout(timer);
                link.onPacket = undefined;
                reject(new Error('Printer reported an error. Check paper and cover.'));
                return;
            }
            if (pkt.cmd === expectedCmd || (expectedCmd === 0xDD && pkt.cmd === 0xD9)) {
                clearTimeout(timer);
                link.onPacket = undefined;
                resolve(pkt);
            }
        };
        (async () => {
            try {
                for (let i = 0; i < packet.length; i += 20) {
                    if (active !== link) throw new Error('Printer disconnected.');
                    await link.write(packet.slice(i, i + 20));
                }
            } catch (err) {
                clearTimeout(timer);
                link.onPacket = undefined;
                reject(err);
            }
        })();
    });
}

function parseNiimbotBattery(pkt) {
    if (!pkt?.data?.length) return -1;
    // Standard NIIMBOT heartbeat reports battery level (1-4 bars or 0-100%) at offset 10 or 9.
    const raw = pkt.data.length >= 11 ? pkt.data[10] : pkt.data.length >= 2 ? pkt.data[1] : -1;
    if (raw < 0) return -1;
    if (raw <= 4) return raw * 25;
    if (raw <= 100) return raw;
    return -1;
}

// --- Shared GATT helpers ---

async function readDeviceInfo(server, device) {
    const fields = [device.name || '', device.id || '', '', '', ''];
    try {
        const info = await server.getPrimaryService(0x180a);
        for (const [index, uuid] of [0x2a29, 0x2a24, 0x2a25].entries()) {
            try {
                const value = await (await info.getCharacteristic(uuid)).readValue();
                const text = new TextDecoder().decode(value).replace(/[\x00-\x1f\x7f]/g, '').trim();
                fields[index + 2] = text.slice(0, 64);
            } catch { /* Missing or restricted field. */ }
        }
    } catch { /* Device Information service is optional. */ }
    return fields;
}

async function readBatteryService(server) {
    try {
        const svc = await server.getPrimaryService(0x180f);
        const ch = await svc.getCharacteristic(0x2a19);
        const view = await ch.readValue();
        const pct = view.getUint8(0);
        return pct <= 100 ? pct : -1;
    } catch {
        return -1;
    }
}

function makeWriter(char, preferWithoutResponse = false) {
    const wnr = char.writeValueWithoutResponse && (!char.properties || char.properties.writeWithoutResponse);
    const wwr = char.writeValueWithResponse ?? char.writeValue;
    if (preferWithoutResponse && wnr) return bytes => char.writeValueWithoutResponse(bytes);
    if (wwr) return bytes => wwr.call(char, bytes);
    if (wnr) return bytes => char.writeValueWithoutResponse(bytes);
    throw new Error('No supported Bluetooth write method.');
}

function matchCatalog(catalog, deviceName) {
    const name = deviceName || '';
    const exact = [];
    const prefix = [];
    for (const d of catalog) {
        for (const n of d.names) {
            if (!n.prefix && name === n.bluetooth) {
                if (!exact.includes(d.id)) exact.push(d.id);
            } else if (n.prefix && name.startsWith(n.bluetooth)) {
                if (!prefix.includes(d.id)) prefix.push(d.id);
            }
        }
    }
    return exact.length ? exact : prefix;
}

function buildFilters(catalog) {
    const seen = new Set();
    const filters = [];
    for (const d of catalog) {
        for (const n of d.names) {
            const key = (n.prefix ? 'p:' : 'e:') + n.bluetooth;
            if (seen.has(key)) continue;
            seen.add(key);
            filters.push(n.prefix ? { namePrefix: n.bluetooth } : { name: n.bluetooth });
        }
    }
    filters.push({ services: [NIIMBOT_SERVICE] });
    filters.push({ services: [ELEPH_SERVICE] });
    filters.push({ services: [CAT_SERVICE] });
    return filters;
}

async function setupYk(link, server, driverId) {
    const service = await server.getPrimaryService(YK_SERVICE);
    const input = await service.getCharacteristic(YK_NOTIFY);
    const out = await service.getCharacteristic(YK_WRITE);
    link.protocol = 'yk';
    link.driverId = driverId;
    link.write = makeWriter(out, false);
    const parse = ykDecoder(status => link.onStatus?.(status));
    input.addEventListener('characteristicvaluechanged', e => parse(e.target.value));
    await input.startNotifications();
    const battery = await ykReady(link);
    return battery;
}

async function setupNiimbot(link, server, driverId) {
    const service = await server.getPrimaryService(NIIMBOT_SERVICE);
    let io;
    try {
        io = await service.getCharacteristic(NIIMBOT_CHAR);
    } catch {
        const chars = await service.getCharacteristics();
        io = chars.find(c => c.properties?.write || c.properties?.writeWithoutResponse);
        if (!io) throw new Error('NIIMBOT data characteristic not found.');
    }
    link.protocol = 'niimbot';
    link.driverId = driverId;
    link.write = makeWriter(io, true);
    const parse = niimbotDecoder(pkt => link.onPacket?.(pkt));
    io.addEventListener('characteristicvaluechanged', e => parse(e.target.value));
    await io.startNotifications();
    try {
        await niimbotQuery(link, niimbotFrame(0xC1, [1]), 0xC2, 2500);
    } catch { /* Some units already accept commands without CONNECT ack. */ }
    let battery = -1;
    try {
        const hb = await niimbotQuery(link, niimbotFrame(0xDC, [1]), 0xDD, 2500);
        battery = parseNiimbotBattery(hb);
    } catch { /* Optional heartbeat. */ }
    if (battery < 0) battery = await readBatteryService(server);
    link.battery = battery;
    return battery;
}

async function setupPhomemo(link, server, driverId) {
    const service = await server.getPrimaryService(YK_SERVICE);
    const out = await service.getCharacteristic(YK_WRITE);
    link.protocol = 'phomemo';
    link.driverId = driverId;
    link.write = makeWriter(out, true);
    link.chunkSize = out.properties?.writeWithoutResponse ? 128 : 20;
    for (const uuid of [0xff01, 0xff03]) {
        try {
            const ch = await service.getCharacteristic(uuid);
            if (!ch.properties || ch.properties.notify || ch.properties.indicate) {
                ch.addEventListener('characteristicvaluechanged', e => {
                    const bytes = new Uint8Array(e.target.value.buffer, e.target.value.byteOffset, e.target.value.byteLength);
                    // Common Phomemo status notifications: 0x1A 0x04 <battery>, or cover/paper error codes.
                    if (bytes.length >= 3 && bytes[0] === 0x1A && bytes[1] === 0x04 && bytes[2] <= 100) {
                        link.battery = bytes[2];
                    }
                });
                await ch.startNotifications();
            }
        } catch { /* Optional notify channel. */ }
    }
    const battery = await readBatteryService(server);
    link.battery = battery;
    return battery;
}

async function setupEleph(link, server) {
    const service = await server.getPrimaryService(ELEPH_SERVICE);
    const out = await service.getCharacteristic(ELEPH_WRITE);
    link.protocol = 'eleph';
    link.driverId = 'eleph_p1';
    link.write = makeWriter(out, true);
    link.chunkSize = out.properties?.writeWithoutResponse ? 128 : 20;
    try {
        const notify = await service.getCharacteristic(ELEPH_NOTIFY);
        await notify.startNotifications();
    } catch { /* Optional notify. */ }
    const battery = await readBatteryService(server);
    link.battery = battery;
    return battery;
}

function isPauseMarker(hex) {
    return hex === 'aa01' || hex === '5178ae0101001070ff'
        || hex === '2221a800010020e0ff' || hex === '2221ae0101001070ff' || hex === '2221ae0001000000';
}

function isResumeMarker(hex) {
    return hex === 'aa00' || hex === '5178ae0101000000ff'
        || hex === '2221a80001003090ff' || hex === '2221ae0101000000ff' || hex === '2221ae0001001000';
}

async function setupCat(link, server) {
    const service = await server.getPrimaryService(CAT_SERVICE);
    const ctrl = await service.getCharacteristic(CAT_WRITE);
    let bulk = null;
    try {
        bulk = await service.getCharacteristic(CAT_BULK);
    } catch { /* Classic 51 78 tiny printer (no AE03 bulk char). */ }
    link.paused = false;
    link.onResume = undefined;
    try {
        const notify = await service.getCharacteristic(CAT_NOTIFY);
        notify.addEventListener('characteristicvaluechanged', e => {
            const bytes = new Uint8Array(e.target.value.buffer, e.target.value.byteOffset, e.target.value.byteLength);
            const hex = Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
            if (isPauseMarker(hex)) {
                link.paused = true;
            } else if (isResumeMarker(hex)) {
                link.paused = false;
                link.onResume?.();
                link.onResume = undefined;
            }
        });
        await notify.startNotifications();
    } catch { /* Optional notify. */ }

    const driverId = bulk ? 'funprint_v5x' : 'cat_tiny';
    link.protocol = bulk ? 'v5x' : 'tiny';
    link.driverId = driverId;
    link.write = makeWriter(ctrl, true);
    if (bulk) link.writeBulk = makeWriter(bulk, true);
    const battery = await readBatteryService(server);
    link.battery = battery;
    return [driverId, battery];
}

async function waitFlow(link) {
    if (!link.paused) return;
    await new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
            link.paused = false;
            link.onResume = undefined;
            resolve();
        }, 5000);
        link.onResume = () => {
            clearTimeout(timer);
            resolve();
        };
        if (active !== link) {
            clearTimeout(timer);
            reject(new Error('Printer disconnected.'));
        }
    });
}

async function detectAndSetup(link, server, device, catalog, preferredDriver) {
    const nameMatches = matchCatalog(catalog, device.name);

    // 1. Check NIIMBOT dedicated GATT service first (unambiguous).
    let hasNiimbot = false;
    try {
        await server.getPrimaryService(NIIMBOT_SERVICE);
        hasNiimbot = true;
    } catch { /* Not NIIMBOT. */ }

    if (hasNiimbot) {
        const niimbotMatch = nameMatches.find(id => id.startsWith('niimbot_'));
        const driverId = niimbotMatch
            || ((device.name || '').startsWith('D110') ? 'niimbot_d110'
                : preferredDriver?.startsWith('niimbot_') ? preferredDriver : 'niimbot_d11');
        const battery = await setupNiimbot(link, server, driverId);
        return [driverId, battery];
    }

    // 2. Check Eleph-label TSPL service (0x18F0).
    let hasEleph = false;
    try {
        await server.getPrimaryService(ELEPH_SERVICE);
        hasEleph = true;
    } catch { /* Not Eleph. */ }
    if (hasEleph) {
        const battery = await setupEleph(link, server);
        return ['eleph_p1', battery];
    }

    // 3. Check Cat / Tiny Print / Fun Print V5X service (0xAE30).
    let hasCat = false;
    try {
        await server.getPrimaryService(CAT_SERVICE);
        hasCat = true;
    } catch { /* Not 0xAE30. */ }
    if (hasCat) {
        return await setupCat(link, server);
    }

    // 2. Check 0xFF00 service (shared by HP-6, Orgstra S001, Phomemo M110/M02).
    let hasFF00 = false;
    try {
        await server.getPrimaryService(YK_SERVICE);
        hasFF00 = true;
    } catch { /* No 0xFF00 service. */ }

    if (!hasFF00) {
        throw new Error('This Bluetooth device doesn’t expose a supported label printer service.');
    }

    let chosen = nameMatches.length === 1
        ? nameMatches[0]
        : nameMatches.includes(preferredDriver) ? preferredDriver : nameMatches[0];

    if (chosen === 'hp6' || chosen === 's001') {
        const battery = await setupYk(link, server, chosen);
        return [chosen, battery];
    }
    if (chosen === 'phomemo_m110' || chosen === 'phomemo_m02') {
        const battery = await setupPhomemo(link, server, chosen);
        return [chosen, battery];
    }

    // 3. Unknown name on 0xFF00: probe with a non-destructive HP-6 status query.
    try {
        const battery = await bounded(link, () => setupYk(link, server, 'hp6'), 2000);
        return ['hp6', battery];
    } catch {
        if (preferredDriver === 'phomemo_m110' || preferredDriver === 'phomemo_m02') {
            const battery = await setupPhomemo(link, server, preferredDriver);
            return [preferredDriver, battery];
        }
        throw new Error('Could not identify this printer automatically. Select its model and try again.');
    }
}

export async function autoConnect(onLost, catalogJson, preferredDriver) {
    try {
        const catalog = JSON.parse(catalogJson);
        const filters = buildFilters(catalog);
        const device = await navigator.bluetooth.requestDevice({
            filters,
            optionalServices: [YK_SERVICE, NIIMBOT_SERVICE, ELEPH_SERVICE, CAT_SERVICE, 0x180a, 0x180f],
        });
        const link = active = { device, battery: -1 };
        device.addEventListener('gattserverdisconnected', () => {
            if (active !== link) return;
            active = undefined;
            link.fail?.(new Error('Printer disconnected.'));
            onLost();
        }, { once: true });
        return await bounded(link, async () => {
            const server = await device.gatt.connect();
            if (link !== active) { server.disconnect(); throw new Error('Connection expired.'); }
            const [driverId, battery] = await detectAndSetup(link, server, device, catalog, preferredDriver);
            return [driverId, battery, ...await readDeviceInfo(server, device), 'ble'];
        }, 15000);
    } catch (e) {
        disconnect();
        if (/not enabled Web Bluetooth/i.test(e.message || '')) {
            throw 'Allow Bluetooth for this site in the beacio Safari menu and reconnect.';
        }
        if (e.name === 'NotFoundError') throw 'No printer selected. Check that it’s on and available.';
        if (e.name === 'NotSupportedError') throw 'This device doesn’t support label printing.';
        throw e.message || String(e);
    }
}

export async function connectDriver(driverId, onLost) {
    return autoConnect(onLost, JSON.stringify([{ id: driverId, names: [] }]), driverId);
}

async function sendYk(link, packets) {
    const battery = await bounded(link, () => ykReady(link), 5000);
    return await bounded(link, async () => {
        let printing = false, final = false, finish;
        const done = new Promise(resolve => { finish = resolve; });
        link.onStatus = state => {
            if (state.error) return link.fail?.(new Error('Printer reports ' + state.error + '.'));
            if (state.printing) printing = true;
            if (final && (state.cmd === 129 || (printing && !state.printing))) finish(state.battery);
        };
        for (const packet of packets) {
            for (let i = 0; i < packet.length; i += 20) {
                if (active !== link) throw new Error('Printer disconnected.');
                final = packet === packets.at(-1) && i + 20 >= packet.length;
                await link.write(packet.slice(i, i + 20));
            }
        }
        const last = await done;
        return last < 0 ? battery : last;
    }, 75000);
}

async function sendNiimbot(link, packets) {
    return await bounded(link, async () => {
        for (const packet of packets) {
            if (active !== link) throw new Error('Printer disconnected.');
            const cmd = packet[0] === 0x03 ? packet[3] : packet[2];
            const expected = NIIMBOT_EXPECTED_REPLY[cmd];
            if (expected) {
                await niimbotQuery(link, packet, expected, cmd === 0xE3 || cmd === 0x13 ? 10000 : 4000);
                if (cmd === 0xE3) {
                    // Poll print status briefly until the page finishes feeding.
                    for (let tries = 0; tries < 15; tries++) {
                        try {
                            const st = await niimbotQuery(link, niimbotFrame(0xA3, [1]), 0xB3, 1000);
                            if (st.data.length >= 2 && ((st.data[0] << 8) | st.data[1]) >= 1) break;
                        } catch { break; }
                        await sleep(200);
                    }
                }
            } else {
                for (let i = 0; i < packet.length; i += 20) {
                    if (active !== link) throw new Error('Printer disconnected.');
                    await link.write(packet.slice(i, i + 20));
                }
                await sleep(10);
            }
        }
        return link.battery ?? -1;
    }, 75000);
}

async function sendPhomemo(link, packets) {
    const chunk = link.chunkSize || 20;
    return await bounded(link, async () => {
        for (const packet of packets) {
            for (let i = 0; i < packet.length; i += chunk) {
                if (active !== link) throw new Error('Printer disconnected.');
                await link.write(packet.slice(i, i + chunk));
                await sleep(10);
            }
        }
        return link.battery ?? -1;
    }, 75000);
}

async function sendTiny(link, packets) {
    return await bounded(link, async () => {
        for (const packet of packets) {
            await waitFlow(link);
            for (let i = 0; i < packet.length; i += 20) {
                if (active !== link) throw new Error('Printer disconnected.');
                await link.write(packet.slice(i, i + 20));
            }
            await sleep(8);
        }
        return link.battery ?? -1;
    }, 90000);
}

async function sendV5x(link, packets) {
    return await bounded(link, async () => {
        const [density, start, raster, finalize] = packets;
        await link.write(density);
        await sleep(20);
        await link.write(start);
        await sleep(30);
        for (let i = 0; i < raster.length; i += 180) {
            await waitFlow(link);
            if (active !== link) throw new Error('Printer disconnected.');
            await link.writeBulk(raster.slice(i, i + 180));
            await sleep(20);
        }
        await sleep(30);
        await link.write(finalize);
        return link.battery ?? -1;
    }, 90000);
}

// --- Paperang P1 / P2 WebUSB (VID 0x4348) ---

const PAPERANG_VID = 0x4348;
const PAPERANG_CRC_SEED = 0x35769521;

function paperangCrc32(data) {
    let crc = (~PAPERANG_CRC_SEED) >>> 0;
    for (const b of data) {
        crc ^= b;
        for (let i = 0; i < 8; i++) {
            crc = (crc & 1) ? ((crc >>> 1) ^ 0xedb88320) >>> 0 : (crc >>> 1);
        }
    }
    return (~crc) >>> 0;
}

function paperangPacket(cmd, data = new Uint8Array(0)) {
    const out = new Uint8Array(data.length + 10);
    const view = new DataView(out.buffer);
    out[0] = 0x02;
    out[1] = cmd & 0xff;
    out[2] = 0x00;
    view.setUint16(3, data.length, true);
    out.set(data, 5);
    view.setUint32(5 + data.length, paperangCrc32(data), true);
    out[9 + data.length] = 0x03;
    return out;
}

function parsePaperangReply(bytes) {
    if (!bytes || bytes.length < 10 || bytes[0] !== 0x02) return null;
    const len = bytes[3] | (bytes[4] << 8);
    if (bytes.length < len + 10 || bytes[9 + len] !== 0x03) return null;
    return { cmd: bytes[1], data: bytes.slice(5, 5 + len) };
}

async function paperangQuery(link, cmd, timeoutMs = 1000) {
    await link.usbDevice.transferOut(link.epOut, paperangPacket(cmd));
    const read = link.usbDevice.transferIn(link.epIn, 64);
    const res = await Promise.race([
        read,
        new Promise((_, reject) => setTimeout(() => reject(new Error('timeout')), timeoutMs)),
    ]);
    if (!res?.data?.byteLength) return null;
    const bytes = new Uint8Array(res.data.buffer, res.data.byteOffset, res.data.byteLength);
    return parsePaperangReply(bytes);
}

export function hasUsb() {
    return Boolean(navigator.usb?.requestDevice);
}

export function hasSerial() {
    return Boolean(navigator.serial?.requestPort);
}

async function paperangSerialQuery(link, cmd, timeoutMs = 1000) {
    if (!link.serialWriter || !link.serialReader) return null;
    await link.serialWriter.write(paperangPacket(cmd));
    const buf = [];
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
        const remaining = Math.max(10, deadline - Date.now());
        let chunk;
        try {
            chunk = await Promise.race([
                link.serialReader.read(),
                new Promise((_, reject) => setTimeout(() => reject(new Error('timeout')), remaining)),
            ]);
        } catch {
            break;
        }
        if (chunk?.done || !chunk?.value) break;
        buf.push(...chunk.value);
        const start = buf.indexOf(0x02);
        if (start > 0) buf.splice(0, start);
        if (buf.length >= 10 && buf[0] === 0x02) {
            const len = buf[3] | (buf[4] << 8);
            if (buf.length >= len + 10) {
                return parsePaperangReply(new Uint8Array(buf.slice(0, len + 10)));
            }
        }
    }
    return null;
}

export async function connectSerial(onLost, preferredDriver) {
    try {
        if (!navigator.serial?.requestPort) {
            throw new Error('Web Serial is not available in this browser. Use Chrome or Edge.');
        }
        let port;
        try {
            port = await navigator.serial.requestPort({
                allowedBluetoothServiceClassIds: ['00001101-0000-1000-8000-00805f9b34fb'],
            });
        } catch (err) {
            if (err?.name === 'NotFoundError') throw err;
            port = await navigator.serial.requestPort();
        }
        const link = active = { serialPort: port, protocol: 'paperang_serial', battery: -1 };
        const onSerialDisconnect = e => {
            if ((e.target && e.target !== port) || active !== link) return;
            active = undefined;
            navigator.serial.removeEventListener('disconnect', onSerialDisconnect);
            link.fail?.(new Error('Printer disconnected.'));
            onLost();
        };
        link.serialDisconnectListener = onSerialDisconnect;
        navigator.serial.addEventListener('disconnect', onSerialDisconnect);

        return await bounded(link, async () => {
            await port.open({ baudRate: 115200 });
            link.serialWriter = port.writable.getWriter();
            link.serialReader = port.readable ? port.readable.getReader() : null;

            let modelText = '';
            let serial = '';
            let battery = -1;
            if (link.serialReader) {
                try {
                    const m = await paperangSerialQuery(link, 0x06, 900);
                    if (m?.data?.length) {
                        modelText = new TextDecoder().decode(m.data).replace(/[\x00-\x1f\x7f]/g, '').trim();
                    }
                } catch { /* Optional query. */ }
                try {
                    const s = await paperangSerialQuery(link, 0x0a, 900);
                    if (s?.data?.length) {
                        serial = new TextDecoder().decode(s.data).replace(/[\x00-\x1f\x7f]/g, '').trim();
                    }
                } catch { /* Optional query. */ }
                try {
                    const b = await paperangSerialQuery(link, 0x10, 900);
                    if (b?.data?.length && b.data[0] <= 100) battery = b.data[0];
                } catch { /* Optional query. */ }
            }

            const upper = modelText.toUpperCase();
            let driverId = preferredDriver === 'paperang_p1' ? 'paperang_p1' : 'paperang_p2';
            if (upper.includes('P1') || upper.includes('D1')) driverId = 'paperang_p1';
            else if (upper.includes('P2')) driverId = 'paperang_p2';

            link.driverId = driverId;
            link.battery = battery;
            const displayName = modelText || (driverId === 'paperang_p1' ? 'Paperang P1 (Serial)' : 'Paperang P2 (Serial)');
            const info = port.getInfo ? port.getInfo() : {};
            const deviceId = serial || info.bluetoothServiceClassId || `serial-${driverId}`;
            return [driverId, battery, displayName, deviceId, 'Paperang', modelText, serial, 'serial'];
        }, 12000);
    } catch (e) {
        disconnect();
        if (e.name === 'NotFoundError') throw 'No serial port selected. Pair your Paperang in Bluetooth settings first.';
        throw e.message || String(e);
    }
}

async function sendPaperangSerial(link, packets) {
    return await bounded(link, async () => {
        for (const packet of packets) {
            if (active !== link) throw new Error('Printer disconnected.');
            await link.serialWriter.write(packet);
            await sleep(10);
        }
        return link.battery ?? -1;
    }, 60000);
}

export async function connectUsb(onLost, preferredDriver) {
    try {
        if (!navigator.usb?.requestDevice) {
            throw new Error('WebUSB is not available in this browser. Use Chrome or Edge.');
        }
        const device = await navigator.usb.requestDevice({
            filters: [{ vendorId: PAPERANG_VID }],
        });
        const link = active = { usbDevice: device, protocol: 'paperang_usb', battery: -1 };
        const onUsbDisconnect = e => {
            if (e.device !== device || active !== link) return;
            active = undefined;
            navigator.usb.removeEventListener('disconnect', onUsbDisconnect);
            link.fail?.(new Error('Printer disconnected.'));
            onLost();
        };
        link.usbDisconnectListener = onUsbDisconnect;
        navigator.usb.addEventListener('disconnect', onUsbDisconnect);

        return await bounded(link, async () => {
            await device.open();
            if (!device.configuration) await device.selectConfiguration(1);
            const iface = device.configuration.interfaces[0];
            await device.claimInterface(iface.interfaceNumber);
            const eps = iface.alternate.endpoints || [];
            const epOut = eps.find(e => e.direction === 'out');
            const epIn = eps.find(e => e.direction === 'in');
            if (!epOut) throw new Error('Paperang USB output endpoint not found.');
            link.epOut = epOut.endpointNumber;
            link.epIn = epIn ? epIn.endpointNumber : null;

            let modelText = device.productName || '';
            let serial = device.serialNumber || '';
            let battery = -1;
            if (link.epIn !== null) {
                try {
                    const m = await paperangQuery(link, 0x06, 800);
                    if (m?.data?.length) {
                        modelText = new TextDecoder().decode(m.data).replace(/[\x00-\x1f\x7f]/g, '').trim();
                    }
                } catch { /* Optional query. */ }
                try {
                    const s = await paperangQuery(link, 0x0a, 800);
                    if (s?.data?.length) {
                        serial = new TextDecoder().decode(s.data).replace(/[\x00-\x1f\x7f]/g, '').trim();
                    }
                } catch { /* Optional query. */ }
                try {
                    const b = await paperangQuery(link, 0x10, 800);
                    if (b?.data?.length && b.data[0] <= 100) battery = b.data[0];
                } catch { /* Optional query. */ }
            }

            const upper = modelText.toUpperCase();
            let driverId = 'paperang_p2';
            if (device.productId === 0x5585 || upper.includes('P1') || upper.includes('D1')) {
                driverId = 'paperang_p1';
            } else if (device.productId === 0x5584 || upper.includes('P2')) {
                driverId = 'paperang_p2';
            } else if (preferredDriver === 'paperang_p1') {
                driverId = 'paperang_p1';
            }

            link.driverId = driverId;
            link.battery = battery;
            const displayName = modelText || (driverId === 'paperang_p1' ? 'Paperang P1' : 'Paperang P2');
            const deviceId = serial || `usb-${device.vendorId.toString(16)}-${device.productId.toString(16)}`;
            return [driverId, battery, displayName, deviceId, device.manufacturerName || 'Paperang', modelText, serial, 'usb'];
        }, 12000);
    } catch (e) {
        disconnect();
        if (e.name === 'NotFoundError') throw 'No USB printer selected. Check that it’s plugged in and powered on.';
        throw e.message || String(e);
    }
}

async function sendPaperangUsb(link, packets) {
    return await bounded(link, async () => {
        for (const packet of packets) {
            if (active !== link) throw new Error('Printer disconnected.');
            await link.usbDevice.transferOut(link.epOut, packet);
            await sleep(5);
        }
        return link.battery ?? -1;
    }, 60000);
}

export async function sendJob(driverId, packets) {
    const link = active;
    if (!link || link.busy) throw 'Connect an idle printer first.';
    link.busy = true;
    try {
        if (link.protocol === 'paperang_usb') return await sendPaperangUsb(link, packets);
        if (link.protocol === 'paperang_serial') return await sendPaperangSerial(link, packets);
        if (link.protocol === 'niimbot') return await sendNiimbot(link, packets);
        if (link.protocol === 'phomemo' || link.protocol === 'eleph') return await sendPhomemo(link, packets);
        if (link.protocol === 'tiny') return await sendTiny(link, packets);
        if (link.protocol === 'v5x') return await sendV5x(link, packets);
        return await sendYk(link, packets);
    } catch (e) {
        disconnect();
        throw e.message || String(e);
    } finally {
        link.busy = false;
        link.onStatus = undefined;
        link.onPacket = undefined;
    }
}
