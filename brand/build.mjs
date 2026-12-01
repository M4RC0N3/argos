// Renders brand/icon.mjs into what the app bundles: `make icons` runs it in the Playwright image,
// and the host's iconutil turns the iconset into icon.icns. Each pixel size is drawn for that size.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { icon } from './icon.mjs';

const repo = process.argv[2];
const iconset = join(repo, 'brand/icon.iconset');
const icons = join(repo, 'src-tauri/icons');
mkdirSync(iconset, { recursive: true });

// The file name macOS asks for, and the size it is seen at.
const SET = [
	['icon_16x16.png', 16, 16],
	['icon_16x16@2x.png', 32, 16],
	['icon_32x32.png', 32, 32],
	['icon_32x32@2x.png', 64, 32],
	['icon_128x128.png', 128, 128],
	['icon_128x128@2x.png', 256, 128],
	['icon_256x256.png', 256, 256],
	['icon_256x256@2x.png', 512, 256],
	['icon_512x512.png', 512, 512],
	['icon_512x512@2x.png', 1024, 512]
];

const browser = await chromium.launch();

async function png(pixels, drawnFor = pixels) {
	const page = await browser.newPage({ viewport: { width: pixels, height: pixels } });
	const shadow = drawnFor >= 32 ? `filter:drop-shadow(0 ${pixels * 0.012}px ${pixels * 0.014}px rgb(0 0 0 / .34));` : '';
	const svg = icon(drawnFor).replace(/width="\d+" height="\d+"/, `width="${pixels}" height="${pixels}"`);
	await page.setContent(`<!doctype html><body style="margin:0;background:transparent"><div style="width:${pixels}px;height:${pixels}px;${shadow}">${svg}</div></body>`);
	const bytes = await page.screenshot({ omitBackground: true });
	await page.close();
	return bytes;
}

for (const [name, pixels, drawnFor] of SET) writeFileSync(join(iconset, name), await png(pixels, drawnFor));
writeFileSync(join(icons, '32x32.png'), await png(32));
writeFileSync(join(icons, '128x128.png'), await png(128));
writeFileSync(join(icons, '128x128@2x.png'), await png(256));
writeFileSync(join(icons, 'icon.png'), await png(512));

// An .ico is a header, one entry and the PNG itself.
const inside = await png(256);
const head = Buffer.alloc(22);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(1, 4);
head.writeUInt16LE(1, 10);
head.writeUInt16LE(32, 12);
head.writeUInt32LE(inside.length, 14);
head.writeUInt32LE(22, 18);
writeFileSync(join(icons, 'icon.ico'), Buffer.concat([head, inside]));

for (const size of [16, 32, 64, 1024]) writeFileSync(join(repo, `brand/argos-${size}.svg`), icon(size));

await browser.close();
process.exit(0);
