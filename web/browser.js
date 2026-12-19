// The same monochrome pixels drive the on-screen proof and the printer.
export function render(text, w, h, bold, align, scale, family) {
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d', {willReadFrequently: true});
    ctx.fillStyle = 'white';
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = 'black';
    ctx.textBaseline = 'alphabetic';
    const font = size => (bold ? '700 ' : '400 ') + size + 'px "'+family+'", system-ui, sans-serif';
    // Express the slider relative to the largest point size that fits this text.
    let fitted = false;
    for (let size = Math.floor(h * .85); size >= 8; --size) {
        ctx.font = font(size);
        const m = ctx.measureText(text);
        const width = m.actualBoundingBoxLeft + m.actualBoundingBoxRight;
        const height = m.actualBoundingBoxAscent + m.actualBoundingBoxDescent;
        if (width > w - 12 || height > h - 6) continue;
        if (!fitted && scale !== 100) {
            fitted = true;
            size = Math.max(8, Math.round(size * scale / 100)) + 1;
            continue;
        }
        const left = align === 0 ? 6 : align === 2 ? w - width - 6 : (w - width) / 2;
        ctx.fillText(text, Math.round(left + m.actualBoundingBoxLeft),
            Math.round((h - height) / 2 + m.actualBoundingBoxAscent));
        break;
    }
    const image = ctx.getImageData(0,0,w,h);
    const pixels = new Uint8Array(w*h);
    for (let i=0; i<pixels.length; ++i) {
        const black = image.data[4*i] < 150;
        pixels[i] = +black;
        image.data.fill(black ? 0 : 255, 4*i, 4*i+3);
    }
    ctx.putImageData(image,0,0);
    return [canvas.toDataURL(), pixels];
}

export function transport() {
    if (navigator.bluetooth?.requestDevice) return 'web';
    if (/iPhone|iPad|iPod/.test(navigator.userAgent) ||
        (/Mac/.test(navigator.platform) && navigator.maxTouchPoints > 1)) return 'ios';
    if (/Mac/.test(navigator.platform)) return 'mac';
    return 'unsupported';
}

// Browser IDs are scoped to this origin. Never use a shared model name as an identity.
export function nickname(driver,id) {
    if (!id) return '';
    try { return localStorage.getItem('labelpress.name.'+driver+'.'+id) || ''; }
    catch { return ''; }
}

export function saveNickname(driver,id,name) {
    if (!id) return false;
    try {
        const key = 'labelpress.name.'+driver+'.'+id;
        if (name) localStorage.setItem(key,name);
        else localStorage.removeItem(key);
        return true;
    } catch { return false; }
}

export function fonts() { return window.labelFonts; }

let source;
let request = 0;
function clearImage() {
    request++;
    source = undefined;
}

function listenImages(update) {
    const editor = () => document.querySelector('.editor');
    const hasFile = e => e.dataTransfer?.types.includes('Files');
    document.addEventListener('dragover', e => {
        if (!hasFile(e)) return;
        e.preventDefault();
        if (!editor()?.hasAttribute('inert')) editor()?.classList.add('dragging');
    });
    document.addEventListener('dragleave',e=>{
        if (!e.relatedTarget) editor()?.classList.remove('dragging');
    });
    document.addEventListener('drop',e=>{
        if (!hasFile(e)) return;
        e.preventDefault();
        editor()?.classList.remove('dragging');
        take(e.dataTransfer.files[0]);
    });
    document.addEventListener('change',e=>{
        if (e.target.id !== 'file') return;
        take(e.target.files[0]);
        e.target.value = '';
    });
    async function take(file) {
        if (!file || editor()?.hasAttribute('inert')) return;
        const token = ++request;
        source = undefined;
        if (!/^image\/(png|jpeg|webp|gif|bmp)$/.test(file.type) || file.size>20*1024*1024) {
            update('', 'Choose a PNG, JPEG, WebP, GIF or BMP under 20 MB.');
            return;
        }
        update('', 'Opening image…');
        const url = URL.createObjectURL(file);
        try {
            const img = new Image();
            img.src = url;
            await img.decode();
            if (token !== request) return;
            if (img.naturalWidth * img.naturalHeight > 50000000) throw Error();
            source = img;
            update(file.name, '');
        } catch {
            if (token === request) update('', 'Couldn’t open this image. Try a smaller PNG or JPEG.');
        } finally { URL.revokeObjectURL(url); }
    }
}

// Composite alpha against paper before diffusion. Keep the original aspect ratio.
export function photo(w,h,dither,darkness) {
    const canvas = document.createElement('canvas');
    canvas.width=w; canvas.height=h;
    const ctx=canvas.getContext('2d',{willReadFrequently:true});
    ctx.fillStyle='white';ctx.fillRect(0,0,w,h);
    if (source) {
        const ratio=Math.min(w/source.naturalWidth,h/source.naturalHeight);
        const width=Math.max(1,Math.round(source.naturalWidth*ratio));
        const height=Math.max(1,Math.round(source.naturalHeight*ratio));
        ctx.imageSmoothingQuality='high';
        ctx.drawImage(source,Math.floor((w-width)/2),Math.floor((h-height)/2),width,height);
    }
    const image=ctx.getImageData(0,0,w,h);
    const pixels=new Uint8Array(w*h);
    const errors=new Float32Array(w*h);
    const gamma=Math.pow(2,(darkness-50)/30);
    for(let i=0;i<pixels.length;i++) {
        const offset=i*4;
        const luminance=(.299*image.data[offset]+.587*image.data[offset+1]+.114*image.data[offset+2])/255;
        const gray=Math.pow(luminance,gamma)+errors[i];
        const white=gray>=.5;
        pixels[i]=white?0:1;
        image.data.fill(white?255:0,offset,offset+3);
        if (!dither) continue;
        // Floyd–Steinberg. Never send error across a row boundary.
        const error=(gray-Number(white))/16;
        const x=i%w;
        if(x+1<w) errors[i+1]+=7*error;
        if(i+w<pixels.length){
            if(x) errors[i+w-1]+=3*error;
            errors[i+w]+=5*error;
            if(x+1<w) errors[i+w+1]+=error;
        }
    }
    ctx.putImageData(image,0,0);
    return [canvas.toDataURL(),pixels];
}

export const images={clear:clearImage, listen:listenImages};
