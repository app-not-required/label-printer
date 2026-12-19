require('node:fs').mkdirSync('.build',{recursive:true});
const {chromium,webkit,devices}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
for (const [engine,iphone,ble] of [[chromium,false,true],[webkit,false,false],[webkit,true,false],[webkit,true,true]]) {
const chrome=engine===chromium;
const browser=await engine.launch(chrome?{channel:'chrome'}:{});
try {
const p=await browser.newPage(iphone ? devices['iPhone 13'] : {viewport:{width:1280,height:820}});
const scenario=iphone ? (ble?'iphone-ble':'iphone-setup') : engine.name();
const pageErrors=[];p.on('pageerror',e=>pageErrors.push(e));
p.setDefaultTimeout(4000);
p.on('pageerror',console.error);
p.on('console',m=>{if(m.type()==='error')console.log(m.text())});
if(ble)await p.addInitScript(()=>{
 window.writes=[];
 const input=new EventTarget();
 input.startNotifications=async()=>{};
 function status(bits){
   input.value=new DataView(Uint8Array.from([100,255,1,8,0,0,0,bits,16,9,3,25,80,0,0,0,0,155]).buffer);
   input.dispatchEvent(new Event('characteristicvaluechanged'));
 }
 const out={async writeValueWithResponse(data){
   window.writes.push([...data]);
   if(data[0]===100 && data[1]===16)status(3);
   if(data[0]===100 && data[1]===3 && [2,18].includes(data[5]))status(11);
   if(data[0]===100 && data[1]===3 && data[5]===1)status(3);
   if(data[0]===100 && data[1]===2 && data[5]===8)status(3);
 }};
 const device=new EventTarget();
 device.name='HP6-C';
 device.id='test-device-A458';
 window.printer=device;
 device.gatt={disconnect(){},async connect(){return {async getPrimaryService(uuid){if(uuid===0x180a && window.hasInfo) return {
   async getCharacteristic(id){return {async readValue(){return new DataView(new TextEncoder().encode(({0x2a29:"Example maker",0x2a24:"Demo model",0x2a25:"SAMPLE-001"})[id]).buffer)}}}
 };if(uuid!==0xff00)throw Error();return {async getCharacteristic(id){return id===0xff01?input:out}}}}}};
 Object.defineProperty(navigator,'bluetooth',{value:{requestDevice:async()=>device}});
});
if(iphone) {
    // Fulfill from disk in the browser test. No web server or real domain required.
    await p.route('https://static.test/labelpress/',r=>r.fulfill({path:path.resolve('dist/index.html'),contentType:'text/html'}));
    await p.goto('https://static.test/labelpress/');
} else await p.goto(require('node:url').pathToFileURL(path.resolve('dist/index.html')).href);
await p.locator('#text').waitFor();
assert.equal(await p.locator('#size').inputValue(), '4');
await p.screenshot({path:'.build/'+scenario+'.png'});
await p.locator('#text').fill('Mac test');
await p.getByText('Continuous',{exact:true}).click();
await p.locator('#size').selectOption('4');
await p.getByText('480 × 88 dots').waitFor();
await p.getByText('Die-cut',{exact:true}).click();
await p.locator('#size').selectOption('0');
await p.getByText('144 × 88 dots').waitFor();
if(ble){
 await p.locator('.connect').click();
 await p.getByText(/80%/).waitFor();
 assert.equal(await p.locator('#size').inputValue(), '0'); // Keep the user's HP-6 size.
 await p.locator('.print').click();
 await p.getByText('Label printed.').waitFor();
 const all = await p.evaluate(()=>writes);
 assert.equal(all.length,97);
 const helper = '.build/Labelpress Helper.app/Contents/MacOS/LabelpressHelper';
 if(require('node:fs').existsSync(helper)){
   const pixels = await p.evaluate(()=>{
     const img=document.querySelector('.paper img');
     const c=document.createElement('canvas');
     c.width=img.naturalWidth; c.height=img.naturalHeight;
     const ctx=c.getContext('2d');ctx.drawImage(img,0,0);
     return Array.from(ctx.getImageData(0,0,c.width,c.height).data).filter((_,i)=>!(i%4)).map(v=>+(v===0));
   });
   global.location={};
   const {macAction}=await import('../web/hp6.js');
   macAction('22x14',Uint8Array.from(pixels));
   const native=require('node:child_process').execFileSync(helper,['--validate',location.href]).toString().trim();
   assert.equal(native,Buffer.from(all.slice(2).flat()).toString('hex'));
   console.log('Safari bitmap produces identical native and web printer packets');
 }
 await p.getByText('Continuous',{exact:true}).click();
 await p.locator('#size').selectOption('6');
 await p.locator('.print').click();
 await p.getByText('Label printed.').waitFor();
 const last=await p.evaluate(()=>writes.at(-1));
 assert.equal(last[1],2);
 assert.equal(last[5],8);
 await p.getByText('Identify or rename').click();
 await p.getByText('Browser ID ending').waitFor();
 await p.locator('#alias').fill('Workshop');
 await p.getByText('Save',{exact:true}).click();
 await p.getByText('Workshop',{exact:true}).waitFor();
 await p.getByText('Preview test label').click();
 await p.getByText('Print one test label').waitFor();
 await p.getByText('Back to design').click();
 assert.equal(await p.locator('#text').inputValue(),'Mac test');
 await p.locator('.connect').click();
 await p.evaluate(()=>{window.printer.id='example-second-device';window.hasInfo=true;});
 await p.locator('.connect').click();
 await p.getByText('Identify or rename').click();
 await p.getByText('Example maker',{exact:true}).waitFor();
 await p.getByText('SAMPLE-001').waitFor();
 assert.equal(await p.locator('#alias').inputValue(),'');
 await p.locator('.connect').click();
 await p.evaluate(()=>{window.printer.id='test-device-A458';window.hasInfo=false;});
 await p.locator('.connect').click();
 await p.getByText('Workshop',{exact:true}).waitFor();
 await p.locator('#text').fill('  ');
 assert(await p.locator('.print').isDisabled());
} else if (iphone) {
 assert(await p.locator('.print').isDisabled());
 assert.equal(await p.locator('.connect').getAttribute('href'),'https://beacio.com/setup');
} else {
 assert.equal(await p.locator('.print').innerText(),'Print with Mac helper');
}
await p.getByText('Reset',{exact:true}).click();
await p.emulateMedia({colorScheme:'dark',reducedMotion:'reduce'});
await p.setViewportSize({width:390,height:900});
await p.screenshot({path:'.build/'+scenario+'-small.png', fullPage:true});
assert(await p.evaluate(()=>document.documentElement.scrollWidth<=390));
assert.equal(pageErrors.length,0);console.log('PASS',scenario);
}finally{await browser.close()}
}
})().catch(e=>{console.error(e);process.exitCode=1});
