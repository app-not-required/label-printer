import {build} from 'esbuild';
import {readFileSync, writeFileSync} from 'node:fs';

// Embed both Latin subsets, all license notices and the exact installed family names.
const read = file => readFileSync(file, 'utf8');
const families = [], styles = [], notices = [];
for (const name of Object.keys(JSON.parse(read('package.json')).devDependencies).filter(n=>n.startsWith('@fontsource/'))) {
    const dir = 'node_modules/'+name;
    const {family} = JSON.parse(read(dir+'/metadata.json'));
    families.push(family);
    notices.push(family+'\n'+read(dir+'/LICENSE'));
    for (const weight of [400,700]) {
        const faces = read(dir+'/'+weight+'.css').match(/@font-face\s*\{[^}]+\}/g);
        const latin = faces.filter(rule=>/-latin(-ext)?-\d+-normal\.woff2/.test(rule));
        if (latin.length !== 2) throw Error('Missing Latin subsets for '+family);
        for (const rule of latin) {
            styles.push(rule.replace(/src: url\(\.\/(.+?\.woff2)\)[^;]+;/,
                (_,file)=>"src: url(data:font/woff2;base64,"+readFileSync(dir+'/'+file).toString('base64')+") format('woff2');"));
        }
    }
}

const binary = readFileSync('.build/pkg/labelpress_bg.wasm');
if ([process.env.HOME,process.cwd(),'/Users/'].some(dir=>dir && dir.length>1 && binary.includes(dir))) {
    throw Error('A local build path remains in the WebAssembly output.');
}

// Embedding the wasm also lets the editor launch from a local file URL.
const {outputFiles} = await build({
    stdin: {
        contents: `import init from './.build/pkg/labelpress.js';
          import wasm from './.build/pkg/labelpress_bg.wasm';
          window.labelFonts = ${JSON.stringify(families)};
          Promise.all([...document.fonts].map(face=>face.load()))
            .then(()=>init({module_or_path: wasm})).catch(error => {
            document.querySelector('#main').textContent = "Couldn’t load Label Printer. Reopen this file in a current browser.";
            console.error(error);
          });`,
        resolveDir: process.cwd(),
    },
    loader: {'.wasm':'binary'}, bundle:true, format:'esm', minify:true, write:false,
});
const html = readFileSync('web/index.html','utf8')
    .replace('/* style */', () => read('web/style.css')+styles.join('\n'))
    .replace('/* script */', () => outputFiles[0].text);
writeFileSync('dist/index.html',html+'\n<!-- Font licenses\n'+notices.join('\n').replaceAll('--','- -')+'\n-->');
