const {chromium,webkit} = require("playwright");
const {strict:assert}=require("node:assert");
const {pathToFileURL}=require("node:url");
const path=require("node:path");

async function inkBounds(page) {
    return page.evaluate(async () => {
        const img = document.querySelector('.paper img');
        await img.decode();
        const c = document.createElement('canvas');
        c.width = img.naturalWidth;
        c.height = img.naturalHeight;
        const ctx = c.getContext('2d');
        ctx.drawImage(img, 0, 0);
        const d = ctx.getImageData(0, 0, c.width, c.height).data;
        let minX = c.width, minY = c.height, maxX = -1, maxY = -1, ink = 0;
        let mono = true;
        for (let y = 0; y < c.height; y++) {
            for (let x = 0; x < c.width; x++) {
                const v = d[(y * c.width + x) * 4];
                if (v !== 0 && v !== 255) mono = false;
                if (v === 0) {
                    ink++;
                    if (x < minX) minX = x;
                    if (x > maxX) maxX = x;
                    if (y < minY) minY = y;
                    if (y > maxY) maxY = y;
                }
            }
        }
        return {
            w: c.width,
            h: c.height,
            mono,
            topLeft: d[0],
            ink,
            spanW: maxX >= minX ? maxX - minX + 1 : 0,
            spanH: maxY >= minY ? maxY - minY + 1 : 0,
        };
    });
}

(async()=>{
for(const engine of [chromium,webkit]){
    const browser=await engine.launch(engine===chromium?{channel:"chrome"}:{});
    try{
        const page=await browser.newPage({viewport:{width:1250,height:860}});
        page.setDefaultTimeout(5000);
        const errors=[];
        page.on("pageerror",e=>errors.push(String(e)));
        await page.goto(pathToFileURL(path.resolve('dist/index.html')).href);
        const source=()=>page.locator('.paper img').getAttribute('src');

        // 1. Optical edge-to-edge fit check: uppercase/digits should use nearly full 88-dot height.
        await page.locator('#text').fill('2026');
        const fullBounds = await inkBounds(page);
        assert.equal(fullBounds.w, 280);
        assert.equal(fullBounds.h, 88);
        assert.equal(fullBounds.mono, true);
        assert(fullBounds.spanH >= 78, `Expected edge-to-edge height >= 78, got ${fullBounds.spanH}`);

        // 2. Margin slider shrinks optical span smoothly.
        await page.locator('#padding').fill('10');
        const paddedBounds = await inkBounds(page);
        assert(paddedBounds.spanH <= 70, `Expected padded height <= 70, got ${paddedBounds.spanH}`);
        await page.locator('#padding').fill('0');

        // 3. Multi-line text with diacritics + all 10 bundled fonts.
        await page.locator('#text').fill('Zażółć\ngęślą');
        const options=await page.locator('#family option').allTextContents();
        assert.equal(options.length,10);
        assert.equal(await page.locator('#family').inputValue(),'Roboto');
        const previews=new Set();
        for(const family of options){
            await page.locator('#family').selectOption(family);
            previews.add(await source());
        }
        assert.equal(previews.size,10);
        assert.equal(await page.evaluate(()=>[...document.fonts].filter(f=>f.status==='loaded').length),40);

        // 4. Invert & 90° Rotate on text element.
        await page.getByRole('button', { name: 'Invert colors' }).click();
        const inv = await inkBounds(page);
        assert.equal(inv.topLeft, 0);
        await page.getByRole('button', { name: 'Invert colors' }).click();
        const beforeRot = await source();
        await page.getByRole('button', { name: 'Rotate 90°' }).click();
        assert.notEqual(await source(), beforeRot);
        for (let i = 0; i < 3; i++) await page.getByRole('button', { name: 'Rotate 90°' }).click();

        // 5. Image upload (drag-drop in Chrome, + Image + file picker in WebKit) with smart split placement.
        const data=await page.evaluate(()=>{
            const canvas=document.createElement('canvas');
            canvas.width=300;canvas.height=120;
            const ctx=canvas.getContext('2d');
            const gradient=ctx.createLinearGradient(0,0,300,0);
            gradient.addColorStop(0,"#000");
            gradient.addColorStop(1,"#fff");
            ctx.fillStyle=gradient;ctx.fillRect(0,0,300,120);
            ctx.clearRect(0,0,16,120);
            return canvas.toDataURL().split(',')[1];
        });
        if(engine===chromium){
            await page.evaluate(b64=>{
                const dt=new DataTransfer();
                dt.items.add(new File([Uint8Array.from(atob(b64),c=>c.charCodeAt(0))],'gradient.png',{type:'image/png'}));
                document.querySelector('.stage').dispatchEvent(new DragEvent('drop',{bubbles:true,dataTransfer:dt}));
            },data);
        }else{
            await page.locator('.add-bar').getByRole('button', { name: 'Image' }).click();
            await page.locator('#file').setInputFiles({name:'gradient.png',mimeType:'image/png',buffer:Buffer.from(data,'base64')});
        }
        await page.getByText('gradient.png').first().waitFor();
        assert.equal(await page.locator('.el-box').count(), 2);

        // Verify Fill (crop) vs Fit (whole), Zoom, Pan, Dither/Threshold, Darkness.
        const fillShot = await source();
        await page.locator('#fit').selectOption('fit');
        const fitShot = await source();
        assert.notEqual(fillShot, fitShot);
        await page.locator('#fit').selectOption('fill');

        await page.locator('#zoom').fill('160');
        const zoomed = await source();
        assert.notEqual(zoomed, fillShot);
        await page.locator('#pan-x').fill('50');
        assert.notEqual(await source(), zoomed);
        await page.locator('#pan-x').fill('0');
        await page.locator('#zoom').fill('100');

        await page.locator('#conversion').selectOption('threshold');
        const solid=await source();
        await page.locator('#darkness').press('ArrowRight');
        assert.notEqual(await source(),solid);

        // 6. Drag resize handle on interactive canvas overlay.
        const handle = page.locator('.el-box.selected .handle.h-e');
        const hb = await handle.boundingBox();
        const widthBefore = await page.locator('.el-box.selected').evaluate(el => parseFloat(el.style.width));
        await page.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2);
        await page.mouse.down();
        await page.mouse.move(hb.x + hb.width / 2 + 40, hb.y + hb.height / 2, { steps: 6 });
        await page.mouse.up();
        const widthAfter = await page.locator('.el-box.selected').evaluate(el => parseFloat(el.style.width));
        assert(widthAfter > widthBefore + 2, `Expected box width to grow: ${widthBefore} -> ${widthAfter}`);

        // 7. Add QR code alongside Text + Image and verify clean monochrome output.
        await page.locator('.add-bar').getByRole('button', { name: 'QR' }).click();
        assert.equal(await page.locator('.el-box').count(), 3);
        await page.locator('#qr-text').fill('https://example.com');
        const qrBounds = await inkBounds(page);
        assert.equal(qrBounds.mono, true);
        assert(qrBounds.ink > 500, 'Expected QR + Text + Image ink');
        await page.screenshot({path:'.build/studio-'+engine.name()+'.png'});

        // 8. Select original Text chip and verify multi-line content is preserved.
        await page.locator('.chip-main').first().click();
        assert.equal(await page.locator('#text').inputValue(),'Zażółć\ngęślą');

        // 9. Remove image and verify clean state.
        await page.locator('.chip-main').nth(1).click();
        await page.getByText('Remove image').click();
        assert.deepEqual(errors,[]);
        console.log('PASS',engine.name(),'optical fit, multi-line, margins, invert, rotate, image fill/fit/zoom/pan, drag-resize, QR, multi-element');
    }finally{await browser.close();}
}
})().catch(e=>{console.error(e);process.exitCode=1});
