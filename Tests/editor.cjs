const {chromium,webkit} = require("playwright");
const {strict:assert}=require("node:assert");
const {pathToFileURL}=require("node:url");
const path=require("node:path");

(async()=>{
for(const engine of [chromium,webkit]){
    const browser=await engine.launch(engine===chromium?{channel:"chrome"}:{});
    try{
        const page=await browser.newPage({viewport:{width:1250,height:800}});
        page.setDefaultTimeout(5000);
        const errors=[];
        page.on("pageerror",e=>errors.push(String(e)));
        await page.goto(pathToFileURL(path.resolve('dist/index.html')).href);
        const source=()=>page.locator('.paper img').getAttribute('src');
        await page.locator('#text').fill('Zażółć gęślą');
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
            await page.getByText('Image',{exact:true}).click();
            await page.locator('#file').setInputFiles({name:'gradient.png',mimeType:'image/png',buffer:Buffer.from(data,'base64')});
        }
        await page.getByText('gradient.png').waitFor();
        const dither=await source();
        await page.screenshot({path:'.build/image-'+engine.name()+'.png'});
        const check=await page.evaluate(async()=>{
            const img=document.querySelector('.paper img');await img.decode();
            const c=document.createElement('canvas');
            c.width=img.naturalWidth;c.height=img.naturalHeight;
            const ctx=c.getContext('2d');ctx.drawImage(img,0,0);
            const bytes=ctx.getImageData(0,0,c.width,c.height).data;
            return [c.width,c.height,bytes.every(x=>x===255||x===0),bytes[0]];
        });
        assert.deepEqual(check,[280,88,true,255]);
        await page.locator('#conversion').selectOption('threshold');
        const solid=await source();
        assert.notEqual(dither,solid);
        await page.locator('#darkness').press('ArrowRight');
        assert.notEqual(await source(),solid);
        await page.getByText('Text',{exact:true}).click();
        assert.equal(await page.locator('#text').inputValue(),'Zażółć gęślą');
        await page.getByText('Image',{exact:true}).click();
        await page.getByText('Remove image').click();
        assert(await page.locator('.print').isDisabled());
        assert.deepEqual(errors,[]);
        console.log('PASS',engine.name(),'fonts, diacritics, image input, fit, diffusion, threshold, darkness, mode switching');
    }finally{await browser.close();}
}
})().catch(e=>{console.error(e);process.exitCode=1;});
