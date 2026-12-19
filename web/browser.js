// Minimal ISO/IEC 18004 QR Code encoder (Byte mode, Versions 1-10, ECC L & M).
// Produces exact 1-bit modules with zero external dependencies.

const ALIGN = [
    [], [], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34],
    [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50],
];

// [ecPerBlock, g1Blocks, g1Data, g2Blocks, g2Data]
const SPEC = {
    L: [
        null,
        [7, 1, 19, 0, 0], [10, 1, 34, 0, 0], [15, 1, 55, 0, 0], [20, 1, 80, 0, 0],
        [26, 1, 108, 0, 0], [18, 2, 68, 0, 0], [20, 2, 78, 0, 0], [24, 2, 97, 0, 0],
        [30, 2, 116, 0, 0], [18, 2, 68, 2, 69],
    ],
    M: [
        null,
        [10, 1, 16, 0, 0], [16, 1, 28, 0, 0], [26, 1, 44, 0, 0], [18, 2, 32, 0, 0],
        [24, 2, 43, 0, 0], [16, 4, 27, 0, 0], [18, 4, 31, 0, 0], [22, 2, 38, 2, 39],
        [22, 3, 36, 2, 37], [26, 4, 43, 1, 44],
    ],
};

const EXP = new Uint8Array(512);
const LOG = new Uint8Array(256);
for (let i = 0, x = 1; i < 255; i++) {
    EXP[i] = EXP[i + 255] = x;
    LOG[x] = i;
    x <<= 1;
    if (x & 0x100) x ^= 0x11d;
}

function gfMul(a, b) {
    return a && b ? EXP[LOG[a] + LOG[b]] : 0;
}

function rsPoly(deg) {
    let poly = [1];
    for (let i = 0; i < deg; i++) {
        const next = new Array(poly.length + 1).fill(0);
        const factor = EXP[i];
        for (let j = 0; j < poly.length; j++) {
            next[j] ^= poly[j];
            next[j + 1] ^= gfMul(poly[j], factor);
        }
        poly = next;
    }
    return poly;
}

function rsEncode(data, ecLen) {
    const gen = rsPoly(ecLen);
    const rem = new Uint8Array(ecLen);
    for (const byte of data) {
        const factor = byte ^ rem[0];
        rem.copyWithin(0, 1);
        rem[ecLen - 1] = 0;
        for (let j = 0; j < ecLen; j++) rem[j] ^= gfMul(gen[j + 1], factor);
    }
    return rem;
}

function bchFormat(ecBits, mask) {
    const data = (ecBits << 3) | mask;
    let rem = data << 10;
    for (let i = 4; i >= 0; i--) {
        if (rem & (1 << (i + 10))) rem ^= 0x537 << i;
    }
    return ((data << 10) | rem) ^ 0x5412;
}

function bchVersion(ver) {
    let rem = ver << 12;
    for (let i = 5; i >= 0; i--) {
        if (rem & (1 << (i + 12))) rem ^= 0x1f25 << i;
    }
    return (ver << 12) | rem;
}

const MASKS = [
    (r, c) => (r + c) % 2 === 0,
    (r) => r % 2 === 0,
    (_, c) => c % 3 === 0,
    (r, c) => (r + c) % 3 === 0,
    (r, c) => (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0,
    (r, c) => ((r * c) % 2) + ((r * c) % 3) === 0,
    (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2 === 0,
    (r, c) => (((r + c) % 2) + ((r * c) % 3)) % 2 === 0,
];

function penalty(grid, size) {
    let score = 0, dark = 0;
    const at = (r, c) => grid[r * size + c];
    for (let r = 0; r < size; r++) {
        let run = 1;
        for (let c = 0; c < size; c++) {
            const v = at(r, c);
            if (v) dark++;
            if (c > 0) {
                if (v === at(r, c - 1)) {
                    run++;
                    if (run === 5) score += 3;
                    else if (run > 5) score += 1;
                } else run = 1;
            }
            if (r < size - 1 && c < size - 1 && v === at(r, c + 1) && v === at(r + 1, c) && v === at(r + 1, c + 1)) {
                score += 3;
            }
        }
    }
    for (let c = 0; c < size; c++) {
        let run = 1;
        for (let r = 1; r < size; r++) {
            if (at(r, c) === at(r - 1, c)) {
                run++;
                if (run === 5) score += 3;
                else if (run > 5) score += 1;
            } else run = 1;
        }
    }
    const pat1 = [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0];
    const pat2 = [0, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1];
    for (let r = 0; r < size; r++) {
        for (let c = 0; c <= size - 11; c++) {
            let m1 = true, m2 = true, v1 = true, v2 = true;
            for (let k = 0; k < 11; k++) {
                const h = at(r, c + k);
                if (h !== pat1[k]) m1 = false;
                if (h !== pat2[k]) m2 = false;
                const v = at(c + k, r);
                if (v !== pat1[k]) v1 = false;
                if (v !== pat2[k]) v2 = false;
            }
            if (m1 || m2) score += 40;
            if (v1 || v2) score += 40;
        }
    }
    const pct = Math.abs((dark * 100) / (size * size) - 50);
    score += Math.floor(pct / 5) * 10;
    return score;
}

export function encodeQR(text, ecc = 'L') {
    const bytes = new TextEncoder().encode(text);
    const level = ecc === 'M' ? 'M' : 'L';
    const table = SPEC[level];
    let ver = 0;
    for (let v = 1; v <= 10; v++) {
        const [, g1, d1, g2, d2] = table[v];
        const capacity = g1 * d1 + g2 * d2;
        const headerBits = 4 + (v < 10 ? 8 : 16);
        if (Math.ceil((headerBits + bytes.length * 8) / 8) <= capacity) {
            ver = v;
            break;
        }
    }
    if (!ver) return null;

    const [ecLen, g1, d1, g2, d2] = table[ver];
    const totalData = g1 * d1 + g2 * d2;
    const bits = [];
    const pushBits = (val, len) => {
        for (let i = len - 1; i >= 0; i--) bits.push((val >> i) & 1);
    };
    pushBits(0b0100, 4); // Byte mode
    pushBits(bytes.length, ver < 10 ? 8 : 16);
    for (const b of bytes) pushBits(b, 8);
    const maxBits = totalData * 8;
    for (let i = 0; i < 4 && bits.length < maxBits; i++) bits.push(0);
    while (bits.length % 8) bits.push(0);
    const data = new Uint8Array(totalData);
    for (let i = 0; i < bits.length; i += 8) {
        let byte = 0;
        for (let j = 0; j < 8; j++) byte = (byte << 1) | bits[i + j];
        data[i >> 3] = byte;
    }
    for (let i = bits.length >> 3, pad = 0; i < totalData; i++, pad ^= 1) {
        data[i] = pad ? 0x11 : 0xec;
    }

    const blocks = [];
    const ecs = [];
    let offset = 0;
    for (const [count, len] of [[g1, d1], [g2, d2]]) {
        for (let b = 0; b < count; b++) {
            const slice = data.subarray(offset, offset + len);
            offset += len;
            blocks.push(slice);
            ecs.push(rsEncode(slice, ecLen));
        }
    }

    const stream = [];
    const maxBlockLen = Math.max(d1, d2);
    for (let i = 0; i < maxBlockLen; i++) {
        for (const blk of blocks) if (i < blk.length) stream.push(blk[i]);
    }
    for (let i = 0; i < ecLen; i++) {
        for (const ec of ecs) stream.push(ec[i]);
    }

    const size = ver * 4 + 17;
    const base = new Uint8Array(size * size);
    const fixed = new Uint8Array(size * size);
    const setFixed = (r, c, v) => {
        if (r < 0 || c < 0 || r >= size || c >= size) return;
        base[r * size + c] = v ? 1 : 0;
        fixed[r * size + c] = 1;
    };

    const finder = (tr, tc) => {
        for (let dr = -1; dr <= 7; dr++) {
            for (let dc = -1; dc <= 7; dc++) {
                const inside = dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6;
                const dark = inside && (dr === 0 || dr === 6 || dc === 0 || dc === 6 || (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
                setFixed(tr + dr, tc + dc, dark);
            }
        }
    };
    finder(0, 0);
    finder(0, size - 7);
    finder(size - 7, 0);

    for (let i = 8; i < size - 8; i++) {
        setFixed(6, i, i % 2 === 0);
        setFixed(i, 6, i % 2 === 0);
    }

    const centers = ALIGN[ver];
    for (const cr of centers) {
        for (const cc of centers) {
            if (fixed[cr * size + cc]) continue;
            for (let dr = -2; dr <= 2; dr++) {
                for (let dc = -2; dc <= 2; dc++) {
                    const dark = Math.abs(dr) === 2 || Math.abs(dc) === 2 || (dr === 0 && dc === 0);
                    setFixed(cr + dr, cc + dc, dark);
                }
            }
        }
    }

    // Reserve format areas + dark module
    for (let i = 0; i < 9; i++) {
        if (!fixed[8 * size + i]) fixed[8 * size + i] = 1;
        if (!fixed[i * size + 8]) fixed[i * size + 8] = 1;
    }
    for (let i = 0; i < 8; i++) {
        fixed[8 * size + (size - 1 - i)] = 1;
        fixed[(size - 1 - i) * size + 8] = 1;
    }
    setFixed(size - 8, 8, 1);

    if (ver >= 7) {
        const vi = bchVersion(ver);
        for (let i = 0; i < 18; i++) {
            const b = (vi >> i) & 1;
            const r = Math.floor(i / 3);
            const c = size - 11 + (i % 3);
            setFixed(r, c, b);
            setFixed(c, r, b);
        }
    }

    // Place data bits in upward/downward 2-column zigzag
    let bitIdx = 0;
    const totalStreamBits = stream.length * 8;
    for (let col = size - 1; col >= 1; col -= 2) {
        if (col === 6) col--;
        const upward = (((size - 1 - col) >> 1) & 1) === 0;
        for (let step = 0; step < size; step++) {
            const r = upward ? size - 1 - step : step;
            for (const c of [col, col - 1]) {
                if (fixed[r * size + c]) continue;
                const bit = bitIdx < totalStreamBits
                    ? (stream[bitIdx >> 3] >> (7 - (bitIdx & 7))) & 1
                    : 0;
                base[r * size + c] = bit;
                bitIdx++;
            }
        }
    }

    const ecBits = level === 'L' ? 0b01 : 0b00;
    let bestGrid = null, bestScore = Infinity;
    for (let m = 0; m < 8; m++) {
        const grid = base.slice();
        const fn = MASKS[m];
        for (let r = 0; r < size; r++) {
            for (let c = 0; c < size; c++) {
                if (!fixed[r * size + c] && fn(r, c)) grid[r * size + c] ^= 1;
            }
        }
        const fmt = bchFormat(ecBits, m);
        const putFmt = (bitIndex, r, c) => {
            grid[r * size + c] = (fmt >> bitIndex) & 1;
        };
        for (let i = 0; i <= 5; i++) putFmt(14 - i, 8, i);
        putFmt(8, 8, 7);
        putFmt(7, 8, 8);
        putFmt(6, 7, 8);
        for (let i = 0; i <= 5; i++) putFmt(i, i, 8);
        for (let i = 0; i < 7; i++) putFmt(14 - i, size - 1 - i, 8);
        for (let i = 0; i < 8; i++) putFmt(7 - i, 8, size - 8 + i);

        const s = penalty(grid, size);
        if (s < bestScore) {
            bestScore = s;
            bestGrid = grid;
        }
    }

    return { size, modules: bestGrid, version: ver };
}

// Optical multi-line text renderer. Fits glyphs edge-to-edge inside (w, h) using
// actualBoundingBox metrics, removing artificial font-size ceilings and wasted margins.
function renderTextBlock(text, w, h, { bold = true, align = 1, valign = 1, scale = 100, family = 'Roboto', padding = 0, rotate = 0, invert = false }) {
    const swap = rotate % 180 === 90;
    const lw = swap ? h : w;
    const lh = swap ? w : h;
    const canvas = document.createElement('canvas');
    canvas.width = lw;
    canvas.height = lh;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    ctx.fillStyle = invert ? 'black' : 'white';
    ctx.fillRect(0, 0, lw, lh);

    const rawLines = String(text ?? '').replace(/\r\n?/g, '\n').split('\n');
    while (rawLines.length && !rawLines[0].trim()) rawLines.shift();
    while (rawLines.length && !rawLines[rawLines.length - 1].trim()) rawLines.pop();
    const lines = rawLines.map(l => l.trimEnd());
    const hasText = lines.some(l => l.trim().length > 0);
    let warning = '';

    if (hasText) {
        const pad = invert ? Math.max(padding, 3) : Math.max(0, padding);
        const aw = Math.max(1, lw - 2 * pad);
        const ah = Math.max(1, lh - 2 * pad);
        const font = size => `${bold ? '700 ' : '400 '}${size}px "${family}", system-ui, sans-serif`;
        ctx.textBaseline = 'alphabetic';

        const measure = size => {
            ctx.font = font(size);
            const gap = Math.max(1, Math.round(size * 0.14));
            const items = lines.map(line => {
                if (!line.trim()) {
                    const a = Math.round(size * 0.55);
                    return { line, left: 0, width: 0, ascent: a, descent: 0 };
                }
                const m = ctx.measureText(line);
                const left = m.actualBoundingBoxLeft;
                const width = left + m.actualBoundingBoxRight;
                const ascent = Math.max(1, m.actualBoundingBoxAscent);
                const descent = Math.max(0, m.actualBoundingBoxDescent);
                return { line, left, width, ascent, descent };
            });
            let maxWidth = 0;
            for (const it of items) if (it.width > maxWidth) maxWidth = it.width;
            let step = 0;
            for (let i = 0; i < items.length - 1; i++) {
                const pair = items[i].descent + items[i + 1].ascent + gap;
                if (pair > step) step = pair;
            }
            step = Math.ceil(step);
            const totalHeight = items[0].ascent + (items.length - 1) * step + items[items.length - 1].descent;
            return { items, maxWidth, totalHeight, step };
        };

        const minSize = 6;
        const maxCeiling = Math.max(minSize, Math.ceil(ah * 1.65));
        let lo = minSize, hi = maxCeiling, best = 0;
        while (lo <= hi) {
            const mid = (lo + hi) >> 1;
            const m = measure(mid);
            if (m.maxWidth <= aw && m.totalHeight <= ah) {
                best = mid;
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        let chosen = best;
        if (!chosen) {
            chosen = minSize;
            warning = 'Text is tight for this box — enlarge box or shorten text.';
        } else if (scale < 100) {
            chosen = Math.max(minSize, Math.round((chosen * scale) / 100));
        }

        const layout = measure(chosen);
        ctx.font = font(chosen);
        ctx.fillStyle = invert ? 'white' : 'black';
        const top = valign === 0
            ? pad
            : valign === 2
                ? pad + ah - layout.totalHeight
                : pad + (ah - layout.totalHeight) / 2;

        layout.items.forEach((it, i) => {
            if (!it.line.trim()) return;
            const x = align === 0
                ? pad + it.left
                : align === 2
                    ? pad + aw - it.width + it.left
                    : pad + (aw - it.width) / 2 + it.left;
            const y = top + layout.items[0].ascent + i * layout.step;
            ctx.fillText(it.line, Math.round(x), Math.round(y));
        });
    }

    const src = ctx.getImageData(0, 0, lw, lh).data;
    const pixels = new Uint8Array(w * h);
    for (let ly = 0; ly < lh; ly++) {
        for (let lx = 0; lx < lw; lx++) {
            const lum = src[(ly * lw + lx) * 4];
            const ink = lum < 150 ? 1 : 0;
            let dx = lx, dy = ly;
            if (rotate === 90) { dx = lh - 1 - ly; dy = lx; }
            else if (rotate === 180) { dx = lw - 1 - lx; dy = lh - 1 - ly; }
            else if (rotate === 270) { dx = ly; dy = lw - 1 - lx; }
            pixels[dy * w + dx] = ink;
        }
    }
    return { pixels, warning, opaque: invert };
}

function renderImageBlock(source, w, h, { fit = 'fill', zoom = 100, panX = 0, panY = 0, rotate = 0, dither = true, darkness = 50, invert = false }) {
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    ctx.fillStyle = 'white';
    ctx.fillRect(0, 0, w, h);

    if (source) {
        const swap = rotate % 180 === 90;
        const sw = swap ? source.naturalHeight : source.naturalWidth;
        const sh = swap ? source.naturalWidth : source.naturalHeight;
        const base = fit === 'fill'
            ? Math.max(w / sw, h / sh)
            : Math.min(w / sw, h / sh);
        const eff = base * Math.max(0.25, zoom / 100);
        const dw = sw * eff;
        const dh = sh * eff;
        const rangeX = Math.abs(dw - w) / 2;
        const rangeY = Math.abs(dh - h) / 2;
        const ox = (panX / 100) * rangeX * (dw > w ? -1 : 1);
        const oy = (panY / 100) * rangeY * (dh > h ? -1 : 1);

        ctx.save();
        ctx.imageSmoothingQuality = 'high';
        ctx.translate(w / 2 + ox, h / 2 + oy);
        if (rotate) ctx.rotate((rotate * Math.PI) / 180);
        const rawW = source.naturalWidth * eff;
        const rawH = source.naturalHeight * eff;
        ctx.drawImage(source, -rawW / 2, -rawH / 2, rawW, rawH);
        ctx.restore();
    }

    const image = ctx.getImageData(0, 0, w, h);
    const pixels = new Uint8Array(w * h);
    const errors = new Float32Array(w * h);
    const gamma = Math.pow(2, (darkness - 50) / 30);
    for (let i = 0; i < pixels.length; i++) {
        const offset = i * 4;
        let luminance = (0.299 * image.data[offset] + 0.587 * image.data[offset + 1] + 0.114 * image.data[offset + 2]) / 255;
        if (invert) luminance = 1 - luminance;
        const gray = Math.pow(Math.max(0, Math.min(1, luminance)), gamma) + errors[i];
        const white = gray >= 0.5;
        pixels[i] = white ? 0 : 1;
        if (!dither) continue;
        // Floyd–Steinberg. Never send error across a row boundary.
        const error = (gray - Number(white)) / 16;
        const x = i % w;
        if (x + 1 < w) errors[i + 1] += 7 * error;
        if (i + w < pixels.length) {
            if (x) errors[i + w - 1] += 3 * error;
            errors[i + w] += 5 * error;
            if (x + 1 < w) errors[i + w + 1] += error;
        }
    }
    return { pixels, warning: '', opaque: Boolean(source) };
}

function renderQrBlock(text, w, h, { ecc = 'L', invert = false }) {
    const pixels = new Uint8Array(w * h);
    const clean = String(text ?? '');
    if (!clean.length) return { pixels, warning: '', opaque: false };

    const qr = encodeQR(clean, ecc);
    if (!qr) {
        return { pixels, warning: 'QR text is too long (max ~270 bytes).', opaque: false };
    }
    const side = Math.min(w, h);
    let qz = 2;
    let mod = Math.floor(side / (qr.size + 4));
    if (mod < 2) {
        const tight = Math.floor(side / (qr.size + 2));
        if (tight >= 2) {
            qz = 1;
            mod = tight;
        } else {
            qz = 1;
            mod = Math.floor(side / (qr.size + 2));
        }
    }
    if (mod < 1) {
        return { pixels, warning: 'Box too small for QR code — enlarge box or shorten text.', opaque: false };
    }

    const total = (qr.size + qz * 2) * mod;
    const ox = Math.floor((w - total) / 2);
    const oy = Math.floor((h - total) / 2);
    const bg = invert ? 1 : 0;
    const fg = invert ? 0 : 1;
    pixels.fill(bg);
    for (let r = 0; r < qr.size; r++) {
        for (let c = 0; c < qr.size; c++) {
            const bit = qr.modules[r * qr.size + c] ? fg : bg;
            const py0 = oy + (r + qz) * mod;
            const px0 = ox + (c + qz) * mod;
            for (let dy = 0; dy < mod; dy++) {
                const row = (py0 + dy) * w;
                for (let dx = 0; dx < mod; dx++) {
                    pixels[row + px0 + dx] = bit;
                }
            }
        }
    }
    const warning = mod < 2 ? 'QR modules are 1 dot wide — enlarge box or shorten text to scan reliably.' : '';
    return { pixels, warning, opaque: true };
}

// Single-line helper preserved for printer test labels.
export function render(text, w, h, bold, align, scale, family) {
    const { pixels } = renderTextBlock(text, w, h, { bold, align, scale, family, padding: 2 });
    return [pixelsToDataUrl(pixels, w, h), pixels];
}

function pixelsToDataUrl(pixels, w, h) {
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d');
    const img = ctx.createImageData(w, h);
    for (let i = 0; i < pixels.length; i++) {
        const v = pixels[i] ? 0 : 255;
        const o = i * 4;
        img.data[o] = v;
        img.data[o + 1] = v;
        img.data[o + 2] = v;
        img.data[o + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);
    return canvas.toDataURL();
}

const imageStore = new Map();
let nextImageSeq = 1;

export function compose(w, h, itemsJson) {
    const items = JSON.parse(itemsJson);
    const pixels = new Uint8Array(w * h);
    const warnings = [];

    for (const item of items) {
        const rx = Math.max(0, Math.min(w - 1, Math.round(item.x * w)));
        const ry = Math.max(0, Math.min(h - 1, Math.round(item.y * h)));
        const rx2 = Math.max(rx + 1, Math.min(w, Math.round((item.x + item.w) * w)));
        const ry2 = Math.max(ry + 1, Math.min(h, Math.round((item.y + item.h) * h)));
        const rw = rx2 - rx;
        const rh = ry2 - ry;

        let res;
        if (item.kind === 'text') {
            res = renderTextBlock(item.text, rw, rh, item);
        } else if (item.kind === 'image') {
            res = renderImageBlock(imageStore.get(item.imageId), rw, rh, item);
        } else if (item.kind === 'qr') {
            res = renderQrBlock(item.text, rw, rh, item);
        } else {
            continue;
        }
        if (res.warning) warnings.push({ id: item.id, message: res.warning });

        // Opaque elements (images, QR, inverted blocks) overwrite underlying pixels cleanly;
        // normal text composites ink on top so overlapping elements stay legible.
        for (let dy = 0; dy < rh; dy++) {
            const dstRow = (ry + dy) * w + rx;
            const srcRow = dy * rw;
            for (let dx = 0; dx < rw; dx++) {
                const v = res.pixels[srcRow + dx];
                if (res.opaque || v) pixels[dstRow + dx] = v;
            }
        }
    }

    return [pixelsToDataUrl(pixels, w, h), pixels, warnings.length ? warnings[0].message : ''];
}

export function transport() {
    if (navigator.bluetooth?.requestDevice) return 'web';
    if (/iPhone|iPad|iPod/.test(navigator.userAgent) ||
        (/Mac/.test(navigator.platform) && navigator.maxTouchPoints > 1)) return 'ios';
    if (/Mac/.test(navigator.platform)) return 'mac';
    return 'unsupported';
}

// Browser IDs are scoped to this origin. Never use a shared model name as an identity.
export function nickname(driver, id) {
    if (!id) return '';
    try { return localStorage.getItem('labelpress.name.' + driver + '.' + id) || ''; }
    catch { return ''; }
}

export function saveNickname(driver, id, name) {
    if (!id) return false;
    try {
        const key = 'labelpress.name.' + driver + '.' + id;
        if (name) localStorage.setItem(key, name);
        else localStorage.removeItem(key);
        return true;
    } catch { return false; }
}

export function fonts() { return window.labelFonts; }

let request = 0;
function clearImages() {
    request++;
    imageStore.clear();
}
function removeImage(id) {
    if (id) imageStore.delete(id);
}

function listenImages(update) {
    const editor = () => document.querySelector('.editor');
    const hasFile = e => e.dataTransfer?.types.includes('Files');
    document.addEventListener('dragover', e => {
        if (!hasFile(e)) return;
        e.preventDefault();
        if (!editor()?.hasAttribute('inert')) editor()?.classList.add('dragging');
    });
    document.addEventListener('dragleave', e => {
        if (!e.relatedTarget) editor()?.classList.remove('dragging');
    });
    document.addEventListener('drop', e => {
        if (!hasFile(e)) return;
        e.preventDefault();
        editor()?.classList.remove('dragging');
        take(e.dataTransfer.files[0], 'drop');
    });
    document.addEventListener('change', e => {
        if (e.target.id !== 'file') return;
        take(e.target.files[0], 'picker');
        e.target.value = '';
    });
    async function take(file, origin) {
        if (!file || editor()?.hasAttribute('inert')) return;
        const token = ++request;
        if (!/^image\/(png|jpeg|webp|gif|bmp)$/.test(file.type) || file.size > 20 * 1024 * 1024) {
            update(0, '', 0, 0, 'Choose a PNG, JPEG, WebP, GIF or BMP under 20 MB.', origin);
            return;
        }
        const url = URL.createObjectURL(file);
        try {
            const img = new Image();
            img.src = url;
            await img.decode();
            if (token !== request) return;
            if (img.naturalWidth * img.naturalHeight > 50000000) throw Error();
            const imageId = nextImageSeq++;
            imageStore.set(imageId, img);
            update(imageId, file.name, img.naturalWidth, img.naturalHeight, '', origin);
        } catch {
            if (token === request) update(0, '', 0, 0, 'Couldn’t open this image. Try a smaller PNG or JPEG.', origin);
        } finally { URL.revokeObjectURL(url); }
    }
}

export const images = { clear: clearImages, remove: removeImage, listen: listenImages };

// Interactive pointer-capture drag, resize, snapping & keyboard nudge controller.
let layoutState = { items: [], w: 280, h: 88, selected: 0 };
let canvasReady = false;

export function syncCanvas(itemsJson, w, h, selected) {
    layoutState = { items: JSON.parse(itemsJson), w, h, selected };
}

export function initCanvas(onSelect, onRect, onKeyAction) {
    if (canvasReady) return;
    canvasReady = true;

    let drag = null;
    let raf = 0;
    let pending = null;

    const getGuides = () => {
        const overlay = document.querySelector('.canvas-overlay');
        if (!overlay) return {};
        return {
            v: overlay.querySelector('.guide-v'),
            h: overlay.querySelector('.guide-h'),
        };
    };

    const showGuides = (gx, gy) => {
        const g = getGuides();
        if (g.v) {
            if (gx !== null) {
                g.v.style.left = (gx * 100).toFixed(3) + '%';
                g.v.style.display = 'block';
            } else g.v.style.display = 'none';
        }
        if (g.h) {
            if (gy !== null) {
                g.h.style.top = (gy * 100).toFixed(3) + '%';
                g.h.style.display = 'block';
            } else g.h.style.display = 'none';
        }
    };

    const flush = () => {
        raf = 0;
        if (!pending) return;
        const p = pending;
        pending = null;
        onRect(p.id, p.x, p.y, p.w, p.h);
    };

    const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));

    const snapTargets = (id, wDots, hDots) => {
        const xs = [0, 0.5, 1];
        const ys = [0, 0.5, 1];
        const gapX = 4 / Math.max(1, wDots);
        const gapY = 4 / Math.max(1, hDots);
        for (const it of layoutState.items) {
            if (it.id === id) continue;
            xs.push(it.x, it.x + it.w / 2, it.x + it.w);
            if (it.x - gapX > 0) xs.push(it.x - gapX);
            if (it.x + it.w + gapX < 1) xs.push(it.x + it.w + gapX);
            ys.push(it.y, it.y + it.h / 2, it.y + it.h);
            if (it.y - gapY > 0) ys.push(it.y - gapY);
            if (it.y + it.h + gapY < 1) ys.push(it.y + it.h + gapY);
        }
        return { xs, ys };
    };

    const bestSnap = (candidates, targets, tol) => {
        let bestDelta = 0, bestDist = tol, guide = null;
        for (const c of candidates) {
            for (const t of targets) {
                const d = Math.abs(t - c);
                if (d < bestDist) {
                    bestDist = d;
                    bestDelta = t - c;
                    guide = t;
                }
            }
        }
        return { delta: bestDelta, guide };
    };

    document.addEventListener('pointerdown', e => {
        if (e.button !== 0 && e.pointerType === 'mouse') return;
        const overlay = e.target.closest('.canvas-overlay');
        if (!overlay) return;
        const handle = e.target.closest('.handle');
        const box = e.target.closest('.el-box');
        if (!box) return;
        const id = Number(box.dataset.id);
        const item = layoutState.items.find(it => it.id === id);
        if (!item) return;

        e.preventDefault();
        onSelect(id);
        const rect = overlay.getBoundingClientRect();
        if (!rect.width || !rect.height) return;

        const dir = handle ? handle.dataset.dir : 'move';
        drag = {
            id,
            dir,
            overlay,
            pointerId: e.pointerId,
            startX: e.clientX,
            startY: e.clientY,
            rect,
            orig: { x: item.x, y: item.y, w: item.w, h: item.h },
            targets: snapTargets(id, layoutState.w, layoutState.h),
            moved: false,
        };
        try { overlay.setPointerCapture(e.pointerId); } catch {}
    });

    document.addEventListener('pointermove', e => {
        if (!drag || e.pointerId !== drag.pointerId) return;
        const dx = (e.clientX - drag.startX) / drag.rect.width;
        const dy = (e.clientY - drag.startY) / drag.rect.height;
        if (!drag.moved && Math.abs(e.clientX - drag.startX) < 2 && Math.abs(e.clientY - drag.startY) < 2) return;
        drag.moved = true;

        const minW = Math.min(0.18, 16 / Math.max(1, layoutState.w));
        const minH = Math.min(0.24, 16 / Math.max(1, layoutState.h));
        const tolX = e.altKey ? 0 : 7 / drag.rect.width;
        const tolY = e.altKey ? 0 : 7 / drag.rect.height;
        let { x, y, w, h } = drag.orig;
        let gx = null, gy = null;

        if (drag.dir === 'move') {
            x = clamp(x + dx, 0, 1 - w);
            y = clamp(y + dy, 0, 1 - h);
            if (tolX > 0) {
                const sx = bestSnap([x, x + w / 2, x + w], drag.targets.xs, tolX);
                if (sx.guide !== null) { x = clamp(x + sx.delta, 0, 1 - w); gx = sx.guide; }
            }
            if (tolY > 0) {
                const sy = bestSnap([y, y + h / 2, y + h], drag.targets.ys, tolY);
                if (sy.guide !== null) { y = clamp(y + sy.delta, 0, 1 - h); gy = sy.guide; }
            }
        } else {
            let x1 = x, y1 = y, x2 = x + w, y2 = y + h;
            if (drag.dir.includes('w')) {
                x1 = clamp(x + dx, 0, x2 - minW);
                if (tolX > 0) {
                    const s = bestSnap([x1], drag.targets.xs, tolX);
                    if (s.guide !== null) { x1 = clamp(x1 + s.delta, 0, x2 - minW); gx = s.guide; }
                }
            }
            if (drag.dir.includes('e')) {
                x2 = clamp(x + w + dx, x1 + minW, 1);
                if (tolX > 0) {
                    const s = bestSnap([x2], drag.targets.xs, tolX);
                    if (s.guide !== null) { x2 = clamp(x2 + s.delta, x1 + minW, 1); gx = s.guide; }
                }
            }
            if (drag.dir.includes('n')) {
                y1 = clamp(y + dy, 0, y2 - minH);
                if (tolY > 0) {
                    const s = bestSnap([y1], drag.targets.ys, tolY);
                    if (s.guide !== null) { y1 = clamp(y1 + s.delta, 0, y2 - minH); gy = s.guide; }
                }
            }
            if (drag.dir.includes('s')) {
                y2 = clamp(y + h + dy, y1 + minH, 1);
                if (tolY > 0) {
                    const s = bestSnap([y2], drag.targets.ys, tolY);
                    if (s.guide !== null) { y2 = clamp(y2 + s.delta, y1 + minH, 1); gy = s.guide; }
                }
            }
            x = x1; y = y1; w = x2 - x1; h = y2 - y1;
        }

        showGuides(gx, gy);
        pending = { id: drag.id, x, y, w, h };
        if (!raf) raf = requestAnimationFrame(flush);
    });

    const endDrag = e => {
        if (!drag || e.pointerId !== drag.pointerId) return;
        try { drag.overlay.releasePointerCapture(e.pointerId); } catch {}
        if (raf) { cancelAnimationFrame(raf); raf = 0; }
        flush();
        showGuides(null, null);
        drag = null;
    };
    document.addEventListener('pointerup', endDrag);
    document.addEventListener('pointercancel', endDrag);

    document.addEventListener('keydown', e => {
        const tag = e.target?.tagName;
        if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || e.target?.isContentEditable) return;
        const editor = document.querySelector('.editor');
        if (!editor || editor.hasAttribute('inert')) return;
        if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) {
            const step = e.shiftKey ? 8 : 1;
            const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
            const dy = e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0;
            e.preventDefault();
            onKeyAction('nudge', dx, dy);
        } else if (e.key === 'Delete' || e.key === 'Backspace') {
            if (layoutState.items.length > 1) {
                e.preventDefault();
                onKeyAction('delete', 0, 0);
            }
        }
    });
}
