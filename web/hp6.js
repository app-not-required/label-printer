// Only pass a bounded bitmap and preset. The helper confirms and builds its own printer commands.
export function macAction(stock, pixels) {
    if (!stock) {
        location.href = 'labelpress-hp6://status';
        return;
    }
    const packed = new Uint8Array(pixels.length / 8);
    pixels.forEach((v,i) => { if (v) packed[i>>3] |= 128 >> (i%8); });
    const data = btoa(String.fromCharCode(...packed)).replaceAll('+','-').replaceAll('/','_').replaceAll('=','');
    location.href = 'labelpress-hp6://print/' + stock + '/' + data;
}

let active;

export function disconnect() {
    const link = active;
    active = undefined;
    if (link) {
        link.device.gatt.disconnect();
        link.fail?.(new Error('Printer disconnected.'));
    }
}

// Notifications can split or combine packets. Accept zero or calculated integrity, as on the HP6-C.
export function decoder(emit) {
    let buffer = [];
    return view => {
        buffer.push(...new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
        while (buffer.length) {
            if (buffer[0] !== 100) { buffer.shift(); continue; }
            if (buffer.length < 5) break;
            const size = buffer[3] + 256*buffer[4];
            if (size > 512) { buffer.shift(); continue; }
            const n = size + 10;
            if (buffer.length < n) break;
            const check = buffer.slice(n-5,n-1).reverse().reduce((a,b)=>a*256+b,0);
            const sum = buffer.slice(0,n-5).reduce((a,b)=>a+b,0x12345678 + 155);
            if (buffer[n-1] !== 155 || (check && check !== sum)) { buffer.shift(); continue; }
            const packet = buffer.splice(0,n);
            const cmd = packet[1];
            if (!(cmd === 255 ? [7,8,12].includes(size) : [128,129].includes(cmd) && size === 8)) continue;
            const bits = packet[7] + packet[8]*256;
            const errors = ['cover open','low battery','overheating','out of paper']
                .filter((_,i) => bits & (256<<i));
            if (!(bits & 1)) errors.push('cutter unavailable');
            emit({cmd, printing: !!(bits & 8), battery: size >= 8 && packet[12] <= 100 ? packet[12] : -1,
                  error: errors.join(', ')});
        }
    };
}

function bounded(link, task, ms) {
    let timer;
    const failure = new Promise((_,reject) => {
        link.fail = reject;
        timer = setTimeout(()=>reject(new Error('Printer timed out. Check the paper before retrying.')), ms);
    });
    return Promise.race([task(), failure]).finally(()=> {
        clearTimeout(timer);
        link.fail = undefined;
    });
}

async function ready(link, query) {
    let received;
    const response = new Promise(resolve => received = resolve);
    link.status = received;
    await link.write(query);
    const state = await response;
    if (state.printing) throw new Error('Printer is busy.');
    if (state.error) throw new Error('Printer reports ' + state.error + '.');
    return state.battery;
}

// Bluetooth Device Information is optional. Read only the fields used for identification.
async function identity(server, device) {
    const fields = [device.name, device.id || '', '', '', ''];
    try {
        const info = await server.getPrimaryService(0x180a);
        for (const [index, uuid] of [0x2a29, 0x2a24, 0x2a25].entries()) {
            try {
                const value = await (await info.getCharacteristic(uuid)).readValue();
                const text = new TextDecoder().decode(value).replace(/[\x00-\x1f\x7f]/g, '').trim();
                fields[index+2] = text.slice(0,64);
            } catch { /* Missing or restricted field. */ }
        }
    } catch { /* Many units expose only FF00. */ }
    return fields;
}

export async function connect(onLost, names, query) {
    try {
        const device = await navigator.bluetooth.requestDevice({
            filters:names.map(name=>({name})), optionalServices:[0xff00,0x180a]
        });
        if (!names.includes(device.name)) throw new Error('Choose a listed HP-6 printer.');
        const link = active = {device};
        device.addEventListener('gattserverdisconnected', () => {
            if (active !== link) return;
            active = undefined;
            link.fail?.(new Error('Printer disconnected.'));
            onLost();
        }, {once:true});
        return await bounded(link, async () => {
            const server = await device.gatt.connect();
            if (link !== active) { server.disconnect(); throw new Error('Connection expired.'); }
            const service = await server.getPrimaryService(0xff00);
            const input = await service.getCharacteristic(0xff01);
            const out = await service.getCharacteristic(0xff02);
            // Earlier iOS Bluetooth browsers expose only the original writeValue API.
            const write = out.writeValueWithResponse ?? out.writeValue;
            if (!write) throw new Error('No supported Bluetooth write method.');
            link.write = bytes => write.call(out, bytes);
            const parse = decoder(status => link.status?.(status));
            input.addEventListener('characteristicvaluechanged', e=>parse(e.target.value));
            await input.startNotifications();
            const battery = await ready(link,query);
            return [battery, ...await identity(server,device)];
        },15000);
    } catch (e) {
        disconnect();
        if (/not enabled Web Bluetooth/i.test(e.message)) throw 'Allow Bluetooth for this site in the beacio Safari menu and reconnect.';
        if (e.name === 'NotFoundError') throw 'No printer selected. Check that it’s on and available.';
        if (e.name === 'NotSupportedError') throw 'This device doesn’t support HP-6 printing.';
        throw e.message || String(e);
    }
}

export async function printJob(query, packets) {
    const link = active;
    if (!link || link.busy) throw 'Connect an idle printer first.';
    link.busy = true;
    try {
        const battery = await bounded(link, ()=>ready(link,query), 5000);
        return await bounded(link, async () => {
            let printing = false, final = false, finish;
            const done = new Promise(resolve=>finish=resolve);
            link.status = state => {
                if (state.error) return link.fail?.(new Error('Printer reports ' + state.error + '.'));
                if (state.printing) printing = true;
                if (final && (state.cmd === 129 || (printing && !state.printing))) finish(state.battery);
            };
            for (const packet of packets) {
                for (let i=0; i<packet.length; i+=20) {
                    if (active !== link) throw new Error('Printer disconnected.');
                    final = packet === packets.at(-1) && i+20 >= packet.length;
                    await link.write(packet.slice(i,i+20));
                }
            }
            const last = await done;
            return last < 0 ? battery : last;
        },75000);
    } catch(e) {
        disconnect();
        throw e.message;
    } finally {
        link.busy = false;
        link.status = undefined;
    }
}
