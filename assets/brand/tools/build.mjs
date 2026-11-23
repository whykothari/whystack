import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import crypto from 'node:crypto';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(import.meta.url);
const sharp = process.env.WHYSTACK_SHARP_PATH
  ? require(process.env.WHYSTACK_SHARP_PATH)
  : (await import('sharp')).default;
const readJson = async file => JSON.parse(await fs.readFile(path.join(root, file), 'utf8'));
const [palette, geometry, wordmark] = await Promise.all([
  readJson('source/palette.json'), readJson('source/mark-paths.json'), readJson('source/wordmark-paths.json')
]);
const master = await fs.readFile(path.join(root, 'source/whystack-connected-master.png'));
const metadata = await sharp(master).metadata();
const transparent = { r: 0, g: 0, b: 0, alpha: 0 };
const referenceSize = 1024;

async function write(file, data) {
  const destination = path.join(root, file);
  await fs.mkdir(path.dirname(destination), { recursive: true });
  await fs.writeFile(destination, data);
}
function svg(width, height, body, background) {
  const backdrop = background ? `<rect width="${width}" height="${height}" fill="${background}"/>` : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">${backdrop}${body}</svg>`;
}
function image(buffer, x, y, width, height) {
  return `<image x="${x}" y="${y}" width="${width}" height="${height}" href="data:image/png;base64,${buffer.toString('base64')}"/>`;
}
function word(x, y, width, color) {
  return `<path fill="${color}" d="${wordmark.path}" transform="translate(${x} ${y}) scale(${width / wordmark.width})"/>`;
}
function mixColor(color, target, amount) {
  const channels = [1,3,5].map(offset => {
    const start = parseInt(color.slice(offset,offset+2),16);
    const end = parseInt(target.slice(offset,offset+2),16);
    return Math.round(start+(end-start)*amount).toString(16).padStart(2,'0');
  });
  return '#'+channels.join('');
}
function symbol(style = 'dimensional', color = 'currentColor', prefix = 'mark') {
  const shaded = style === 'dimensional';
  const gradients = [];
  const paths = [];
  for (const [region, contour] of Object.entries(geometry.paperPaths)) {
    const graphite = region === 'graphite';
    const base = style === 'flat-on-dark' && graphite ? palette.graphiteOnDark : palette[region];
    let fill = style === 'mono' ? color : base;
    if (shaded) {
      const id = `${prefix}-${region}`;
      const highlight = mixColor(base, '#FAF9F6', graphite ? .17 : .34);
      const shadow = mixColor(base, '#19232D', graphite ? .48 : .42);
      gradients.push(`<radialGradient id="${id}" cx="34%" cy="22%" r="88%" fx="32%" fy="18%"><stop stop-color="${highlight}"/><stop offset=".48" stop-color="${base}"/><stop offset="1" stop-color="${shadow}"/></radialGradient>`);
      fill = `url(#${id})`;
    }
    const className = style === 'flat-adaptive' && graphite ? ' class="graphite"' : '';
    paths.push(`<path${className} fill="${fill}" d="${contour}"/>`);
  }
  const defs = gradients.length ? `<defs>${gradients.join('')}</defs>` : '';
  return `${defs}<g transform="${geometry.paperTransform}">${paths.join('')}</g>`;
}
function placedSymbol(x, y, size, style = 'dimensional', color = 'currentColor', prefix = 'placed') {
  return `<g transform="translate(${x} ${y}) scale(${size / 640})">${symbol(style, color, prefix)}</g>`;
}
async function rasterize(content, width) {
  return sharp(Buffer.from(content), { limitInputPixels: false }).resize(width).png().toBuffer();
}
async function vector(file, content) {
  await write(file, content);
}
async function shadowLayer(size, bottom, width, opacity = .2) {
  const blur = size * .013;
  return Buffer.from(svg(size, size, `<defs><filter id="contact" x="-50%" y="-200%" width="200%" height="500%"><feGaussianBlur stdDeviation="${blur}"/></filter></defs><ellipse cx="${size / 2}" cy="${bottom}" rx="${width * .42}" ry="${size * .013}" fill="#121315" opacity="${opacity}" filter="url(#contact)"/>`));
}
async function canvas(size, coverage = .86, background, shadow = false) {
  const width = Math.round(size * coverage);
  const height = Math.round(width * metadata.height / metadata.width);
  const left = Math.round((size - width) / 2);
  const top = Math.round((size - height) / 2);
  const layers = [];
  if (shadow) layers.push({ input: await shadowLayer(size, top + height - size * .006, width) });
  layers.push({ input: await sharp(master).resize(width, height).png().toBuffer(), left, top });
  return sharp({ create: { width: size, height: size, channels: 4, background: background || transparent } }).composite(layers).png().toBuffer();
}
async function resize(buffer, size) {
  return sharp(buffer).resize(size, size).png().toBuffer();
}
async function makeIco(file, buffers, sizes) {
  const header = Buffer.alloc(6 + 16 * buffers.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(buffers.length, 4);
  let offset = header.length;
  buffers.forEach((buffer, index) => {
    const entry = 6 + index * 16;
    header[entry] = sizes[index] === 256 ? 0 : sizes[index];
    header[entry + 1] = header[entry];
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(buffer.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += buffer.length;
  });
  await write(file, Buffer.concat([header, ...buffers]));
}
async function makeIcns(file, icon) {
  const representations = [['icp4',16],['icp5',32],['icp6',64],['ic07',128],['ic08',256],['ic09',512],['ic10',1024],['ic11',32],['ic12',64],['ic13',256],['ic14',512]];
  const chunks = [];
  for (const [type, size] of representations) {
    const png = await resize(icon, size);
    const header = Buffer.alloc(8);
    header.write(type);
    header.writeUInt32BE(png.length + 8, 4);
    chunks.push(Buffer.concat([header, png]));
  }
  const header = Buffer.alloc(8);
  header.write('icns');
  header.writeUInt32BE(chunks.reduce((sum, chunk) => sum + chunk.length, 8), 4);
  await write(file, Buffer.concat([header, ...chunks]));
}

// Main logos preserve the material of the approved raster master. SVG
// companions use editable Bezier shapes, with optional broad gradient shading.
const mark = await canvas(referenceSize);
const markShadow = await canvas(referenceSize, .86, undefined, true);
await write('logo/whystack-mark.png', mark);
await write('logo/whystack-mark-shadow.png', markShadow);
await write('logo/whystack-mark.webp', await sharp(mark).webp({ lossless: true }).toBuffer());
await vector('logo/whystack-mark.svg', svg(640, 640, symbol()));
const flatLogo = svg(640, 640, symbol('flat'));
await vector('logo/whystack-mark-flat.svg', flatLogo);
await vector('logo/whystack-mark-flat-on-dark.svg', svg(640, 640, symbol('flat-on-dark')));
const flatPng = await rasterize(flatLogo, 1024);
await write('logo/whystack-mark-flat.png', flatPng);
await write('logo/whystack-mark-flat.webp', await sharp(flatPng).webp({ lossless: true }).toBuffer());
for (const size of [16,24,32,48,64,128,256,512]) {
  await write(`icons/flat/whystack-flat-${size}.png`, await rasterize(flatLogo,size));
}
await vector('logo/whystack-mark-shadow.svg', svg(1024, 1024, image(markShadow, 0, 0, 1024, 1024)));
for (const [name, color] of [['dark', palette.graphite], ['light', palette.paper], ['current', 'currentColor']]) {
  const content = svg(640, 640, symbol('mono', color));
  await vector(`logo/whystack-mark-mono-${name}.svg`, content);
  if (name !== 'current') await write(`logo/whystack-mark-mono-${name}.png`, await rasterize(content, 1024));
}
for (const [name, background] of [['light', palette.paper], ['dark', palette.dark]]) {
  await write(`logo/whystack-mark-${name}.png`, await canvas(1024, .8, background, true));
}
const markLockup = await canvas(512, .94);
for (const [name, color] of [['dark', palette.graphite], ['light', palette.paper]]) {
  const wordWidth = 1400;
  const wordHeight = wordWidth * wordmark.height / wordmark.width;
  const standalone = svg(1440, 360, word(20, (360 - wordHeight) / 2, wordWidth, color));
  await vector(`wordmark/whystack-wordmark-${name}.svg`, standalone);
  await write(`wordmark/whystack-wordmark-${name}.png`, await rasterize(standalone, 1440));
  const horizontalText = word(555, (500 - 1390 * wordmark.height / wordmark.width) / 2, 1390, color);
  const stackedText = word(125, 800, 950, color);
  const flatStyle = name === 'light' ? 'flat-on-dark' : 'flat';
  for (const [layout, width, height, placed, raster, lettering] of [
    ['horizontal',2000,500,placedSymbol(28,25,450),image(markLockup,28,25,450,450),horizontalText],
    ['stacked',1200,1100,placedSymbol(240,25,720),image(markLockup,240,25,720,720),stackedText]
  ]) {
    await vector(`lockups/whystack-${layout}-${name}.svg`, svg(width,height,placed + lettering));
    await write(`lockups/whystack-${layout}-${name}.png`, await rasterize(svg(width,height,raster + lettering),width));
    const flatPlaced = layout === 'horizontal'
      ? placedSymbol(28,25,450,flatStyle)
      : placedSymbol(240,25,720,flatStyle);
    const flatLockup = svg(width,height,flatPlaced + lettering);
    await vector(`lockups/whystack-${layout}-flat-${name}.svg`,flatLockup);
    await write(`lockups/whystack-${layout}-flat-${name}.png`,await rasterize(flatLockup,width));
    const monoPlaced = layout === 'horizontal'
      ? placedSymbol(28,25,450,'mono',color)
      : placedSymbol(240,25,720,'mono',color);
    const monoLockup = svg(width,height,monoPlaced + lettering);
    await vector(`lockups/whystack-${layout}-mono-${name}.svg`, monoLockup);
    await write(`lockups/whystack-${layout}-mono-${name}.png`, await rasterize(monoLockup,width));
  }
}

// Square icon masters allow web and packaging tools to apply a platform mask.
const appLight = await canvas(1024,.79,palette.paper,true);
const appDark = await canvas(1024,.79,palette.dark,true);
await write('icons/whystack-app-icon.png',appLight);
await write('icons/whystack-app-icon-dark.png',appDark);
for (const size of [16,20,24,32,40,48,64,96,128,256,512,1024]) {
  await write(`icons/png/whystack-${size}.png`,await resize(appLight,size));
  await write(`icons/png/whystack-dark-${size}.png`,await resize(appDark,size));
}

// ICNS images carry their own rounded tile and transparent outer padding.
const tileMask = Buffer.from(svg(1024,1024,'<rect x="64" y="64" width="896" height="896" rx="202" fill="white"/>'));
const macLight = await sharp(appLight).composite([{input:tileMask,blend:'dest-in'}]).png().toBuffer();
const macDark = await sharp(appDark).composite([{input:tileMask,blend:'dest-in'}]).png().toBuffer();
await write('icons/macos/whystack-macos.png',macLight);
await write('icons/macos/whystack-macos-dark.png',macDark);
await makeIcns('icons/macos/whystack.icns',macLight);
await makeIcns('icons/macos/whystack-dark.icns',macDark);
const catalog = [];
for (const size of [16,32,128,256,512]) {
  for (const scale of [1,2]) {
    const name = `icon_${size}x${size}${scale===2?'@2x':''}.png`;
    const png = await resize(macLight,size*scale);
    await write(`icons/macos/Whystack.iconset/${name}`,png);
    await write(`icons/macos/Assets.xcassets/AppIcon.appiconset/${name}`,png);
    catalog.push({filename:name,idiom:'mac',size:`${size}x${size}`,scale:`${scale}x`});
  }
}
await write('icons/macos/Assets.xcassets/AppIcon.appiconset/Contents.json',JSON.stringify({images:catalog,info:{author:'xcode',version:1}},null,2)+'\n');
await write('icons/macos/Assets.xcassets/Contents.json',JSON.stringify({info:{author:'xcode',version:1}},null,2)+'\n');
const icoSizes = [16,20,24,32,40,48,64,96,128,256];
const windowsBuffers = [];
for (const size of icoSizes) {
  const png = await canvas(size,.91);
  await write(`icons/windows/png/whystack-${size}.png`,png);
  windowsBuffers.push(png);
}
await makeIco('icons/windows/whystack.ico',windowsBuffers,icoSizes);
await makeIco('icons/windows/whystack-tile.ico',await Promise.all(icoSizes.map(size=>resize(appLight,size))),icoSizes);

// Linux application names match the desktop entry's Icon field.
for (const size of [16,22,24,32,48,64,96,128,256,512,1024]) {
  await write(`icons/linux/hicolor/${size}x${size}/apps/whystack.png`,await canvas(size,.91));
}
await vector('icons/linux/hicolor/scalable/apps/whystack.svg',svg(640,640,symbol()));
await vector('icons/linux/hicolor/symbolic/apps/whystack-symbolic.svg',svg(640,640,symbol('mono','currentColor')));
await write('icons/linux/whystack.desktop','[Desktop Entry]\nType=Application\nName=whystack\nComment=Manage agents, skills and tools\nExec=whystack ui\nIcon=whystack\nTerminal=false\nCategories=Development;Utility;\nStartupNotify=true\n');

// Single-color template assets retain separation between the three modules.
for (const [name,color] of [['dark','#000000'],['light','#FFFFFF']]) {
  await vector(`tray/whystack-tray-${name}.svg`,svg(640,640,symbol('mono',color)));
  const buffers = [];
  const sizes = [16,20,24,32,40,48,64];
  for (const size of sizes) {
    const png = await rasterize(svg(640,640,symbol('mono',color)),size);
    await write(`tray/${name}/whystack-${size}.png`,png);
    buffers.push(png);
  }
  await makeIco(`tray/whystack-tray-${name}.ico`,buffers,sizes);
}
for (const [name,size] of [['whystackTemplate.png',18],['whystackTemplate@2x.png',36],['whystack16Template.png',16],['whystack16Template@2x.png',32]]) {
  await write(`tray/macos/${name}`,await rasterize(svg(640,640,symbol('mono','#000000')),size));
}

// Tiny SVG marks use flat fills to keep the seams readable.
const faviconStyle = `<style>@media (prefers-color-scheme: dark){.graphite{fill:${palette.graphiteOnDark}}}</style>`;
const faviconSvg = svg(640,640,faviconStyle + symbol('flat-adaptive'));
await vector('web/favicon.svg',faviconSvg);
const faviconSizes = [16,32,48];
const faviconBuffers = [];
for (const size of faviconSizes) {
  const png = await rasterize(flatLogo,size);
  await write(`web/favicon-${size}.png`,png);
  faviconBuffers.push(png);
}
await makeIco('web/favicon.ico',faviconBuffers,faviconSizes);
await vector('web/safari-pinned-tab.svg',svg(640,640,symbol('mono','#000000')));
await write('web/apple-touch-icon.png',await resize(appLight,180));
for (const size of [192,512]) {
  await write(`web/icon-${size}.png`,await resize(appLight,size));
  await write(`web/maskable-${size}.png`,await canvas(size,.64,palette.paper));
}
await write('web/site.webmanifest',JSON.stringify({
  name:'whystack',short_name:'whystack',start_url:'./',scope:'./',display:'standalone',
  theme_color:palette.paper,background_color:palette.paper,
  icons:[192,512].flatMap(size=>[
    {src:`icon-${size}.png`,sizes:`${size}x${size}`,type:'image/png',purpose:'any'},
    {src:`maskable-${size}.png`,sizes:`${size}x${size}`,type:'image/png',purpose:'maskable'}
  ])
},null,2)+'\n');

await write('colors/palette.json',JSON.stringify({name:'Sky & Mineral',colors:palette},null,2)+'\n');
await write('colors/whystack.css',`:root {\n  --whystack-sky: ${palette.sky};\n  --whystack-mineral: ${palette.mineral};\n  --whystack-graphite: ${palette.graphite};\n  --whystack-graphite-on-dark: ${palette.graphiteOnDark};\n  --whystack-paper: ${palette.paper};\n  --whystack-dark: ${palette.dark};\n}\n`);
const paletteEntries = Object.entries(palette);
const gpl = ['GIMP Palette','Name: whystack Sky and Mineral',`Columns: ${paletteEntries.length}`,'#'];
for (const [name,hex] of paletteEntries) {
  const values=[1,3,5].map(offset=>parseInt(hex.slice(offset,offset+2),16));
  gpl.push(values.map(value=>String(value).padStart(3,' ')).join(' ')+' '+name);
}
await write('colors/whystack.gpl',gpl.join('\n')+'\n');
let swatches='';
const swatchSize = 200;
for (const [index,[,hex]] of paletteEntries.entries()) {
  swatches+=`<rect x="${index * swatchSize}" width="${swatchSize}" height="${swatchSize}" fill="${hex}"/>`;
}
await vector('colors/swatches.svg',svg(paletteEntries.length * swatchSize,swatchSize,swatches));

// Repository and social artwork use outlined lettering, and work offline.
function social(width,height,theme) {
  const background = theme==='dark'?palette.dark:palette.paper;
  const color = theme==='dark'?palette.paper:palette.graphite;
  const size = height*.65;
  const textWidth = width*.47;
  const textHeight = textWidth*wordmark.height/wordmark.width;
  const x = width*.46;
  const y = (height-textHeight)/2;
  return svg(width,height,image(markShadow,width*.055,(height-size)/2,size,size)+word(x,y,textWidth,color),background);
}
for (const theme of ['light','dark']) {
  await write(`repository/github-social-${theme}-1280x640.png`,await rasterize(social(1280,640,theme),1280));
  await write(`repository/open-graph-${theme}-1200x630.png`,await rasterize(social(1200,630,theme),1200));
  const color=theme==='dark'?palette.paper:palette.graphite;
  const header=svg(1600,480,placedSymbol(270,25,430)+word(755,170,610,color));
  await vector(`repository/readme-header-${theme}.svg`,header);
  const rasterHeader=svg(1600,480,image(mark,270,25,430,430)+word(755,170,610,color));
  await write(`repository/readme-header-${theme}.png`,await rasterize(rasterHeader,1600));
}
await write('repository/avatar-512.png',await canvas(512,.66,palette.paper,true));
await write('repository/avatar-dark-512.png',await canvas(512,.66,palette.dark,true));

// Overview of the actual files, including vector fallbacks and template icons.
function text(value,x,y,size=20,color='#655E58') {
  return `<text x="${x}" y="${y}" font-family="Arial,sans-serif" font-size="${size}" fill="${color}">${value}</text>`;
}
let board=text('whystack distribution assets',60,75,40,palette.graphite)+text('Sky &amp; Mineral · Paper-cut flat + matte 3D · Inter SemiBold',60,116,20);
board+='<rect x="45" y="150" width="700" height="530" rx="20" fill="#FAF9F6"/>';
board+=image(markShadow,165,170,450,450)+text('Dimensional primary mark',70,650);
board+='<rect x="770" y="150" width="785" height="250" rx="20" fill="#FAF9F6"/>';
board+=image(await fs.readFile(path.join(root,'lockups/whystack-horizontal-dark.png')),810,190,700,175);
board+='<rect x="770" y="425" width="785" height="255" rx="20" fill="#19232D"/>';
board+=image(await fs.readFile(path.join(root,'lockups/whystack-horizontal-light.png')),810,465,700,175);
for (const [x,title,body] of [
  [45,'Vector companion',placedSymbol(130,730,260)],
  [430,'Paper-cut flat',placedSymbol(515,730,260,'flat',undefined,'flat-preview')],
  [815,'Monochrome',placedSymbol(900,730,260,'mono',palette.graphite,'mono-preview')],
  [1200,'macOS icon',image(macLight,1280,730,260,260)]
]) {
  board+=`<rect x="${x}" y="710" width="355" height="340" rx="18" fill="#FAF9F6"/>`+body+text(title,x+25,1020,18);
}
board+='<rect x="45" y="1080" width="1510" height="240" rx="18" fill="#FAF9F6"/>';
board+=text('Small-size / tray checks',70,1115,18);
for (let index=0;index<4;index++) {
  const size=[16,24,32,48][index];
  board+=image(await fs.readFile(path.join(root,`tray/dark/whystack-${size}.png`)),85+index*92,1155,size,size)+text(String(size),85+index*92,1250,15);
}
board+=image(await fs.readFile(path.join(root,'repository/github-social-light-1280x640.png')),570,1100,380,190);
board+=image(await fs.readFile(path.join(root,'repository/github-social-dark-1280x640.png')),1090,1100,380,190);
await write('whystack-brand-preview.png',await rasterize(svg(1600,1370,board,'#EFF2F1'),1600));
let flatBoard = text('whystack · Sky &amp; Mineral',55,70,36,palette.graphite);
for (const [x, title, background, lettering, artwork] of [
  [40, 'Paper-cut / light surface', palette.paper, palette.graphite, placedSymbol(72,165,360,'flat')],
  [487, 'Paper-cut / dark surface', palette.dark, palette.paper, placedSymbol(519,165,360,'flat-on-dark')],
  [934, 'Monochrome', palette.dark, palette.paper, placedSymbol(967,165,360,'mono',palette.paper)]
]) {
  flatBoard += `<rect x="${x}" y="110" width="426" height="505" rx="20" fill="${background}"/>`;
  flatBoard += artwork + text(title,x+25,583,20,lettering);
}
flatBoard += '<rect x="40" y="640" width="1320" height="230" rx="20" fill="#FAF9F6"/>';
flatBoard += placedSymbol(65,665,160,'flat',undefined,'flat-small');
flatBoard += word(250,710,535,palette.graphite);
flatBoard += text('Small-size exports',915,690,17);
for (let index=0;index<4;index++) {
  const size=[16,24,32,48][index];
  const flatIcon=await fs.readFile(path.join(root,`icons/flat/whystack-flat-${size}.png`));
  flatBoard += image(flatIcon,920+index*95,730,size,size) + text(String(size),920+index*95,820,14);
}
await write('whystack-flat-preview.png',await rasterize(svg(1400,910,flatBoard,'#EFF2F1'),1400));


async function list(directory='') {
  const entries=await fs.readdir(path.join(root,directory),{withFileTypes:true});
  const files=[];
  for (const entry of entries.sort((a,b)=>a.name.localeCompare(b.name))) {
    const relative=path.posix.join(directory,entry.name);
    if (entry.name==='node_modules' || entry.name.startsWith('.')) continue;
    if (entry.isDirectory()) files.push(...await list(relative));
    else if (!['manifest.json','SHA256SUMS','package-lock.json'].includes(relative)) files.push(relative);
  }
  return files;
}
const records=[];
for (const file of await list()) {
  const bytes=await fs.readFile(path.join(root,file));
  const entry={file,bytes:bytes.length,sha256:crypto.createHash('sha256').update(bytes).digest('hex')};
  if (/\.(png|webp)$/.test(file)) {
    const info=await sharp(bytes).metadata();
    entry.width=info.width;
    entry.height=info.height;
  }
  records.push(entry);
}
await write('manifest.json',JSON.stringify({
  app_name:'whystack',selected_concept:'02 Connected',colorway:'Sky & Mineral',flat_style:'Paper cut / 03 rounded modules',
  primary_master:'source/whystack-connected-master.png',
  raster_dimensions:[metadata.width,metadata.height],
  vector_source:'source/mark-paths.json',
  vector_note:'Editable paper-cut vector companion; the 3D texture is retained in the raster master',
  wordmark:{family:'Inter',weight:'SemiBold',case:'lowercase',svg:'outlined paths'},
  platforms:['macOS','Windows','Linux','Web','GitHub'],palette,
  files:records
},null,2)+'\n');
const manifestBytes=await fs.readFile(path.join(root,'manifest.json'));
const sums=records.map(item=>`${item.sha256}  ${item.file}`);
sums.push(`${crypto.createHash('sha256').update(manifestBytes).digest('hex')}  manifest.json`);
await write('SHA256SUMS',sums.join('\n')+'\n');
console.log(`Built ${records.length+2} distribution files in ${root}`);
