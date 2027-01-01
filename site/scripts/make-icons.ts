/** Draw the browser and home screen icons from the logo. Run after changing it. */
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import sharp from 'sharp';
import { readViewBox } from '../src/social/view-box.ts';

const siteDirectory = join(import.meta.dirname, '..');
// Keep the drawing but not its size, so it scales to fit the icon.
const logoFile = readFileSync(join(siteDirectory, 'src/assets/logo.svg'), 'utf8');
const logo = logoFile.replace(/^<svg[^>]*>/, '').replace('</svg>', '');
const viewBox = readViewBox(logoFile);

/** The logo sits on the page colour, so it shows on a light or dark tab. */
const createIcon = (cornerRadius: number) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" rx="${cornerRadius}" fill="#11150f"/><svg x="3" y="4" width="26" height="24" viewBox="${viewBox}">${logo}</svg></svg>`;

const drawPng = (size: number, cornerRadius: number) =>
  sharp(Buffer.from(createIcon(cornerRadius)), { density: 72 * (size / 32) })
    .resize(size, size)
    .png();

const writePng = (name: string, size: number, cornerRadius: number) =>
  drawPng(size, cornerRadius).toFile(join(siteDirectory, 'public', name));

/** An .ico file is a list of images, each of which can be a whole PNG. */
async function createIco(sizes: readonly number[]) {
  const images = await Promise.all(sizes.map(size => drawPng(size, size / 5).toBuffer()));
  const headerBytes = 6;
  const entryBytes = 16;
  const header = Buffer.alloc(headerBytes + entryBytes * images.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  let offset = header.length;
  for (const [index, image] of images.entries()) {
    const entry = headerBytes + entryBytes * index;
    const size = sizes[index] ?? 0;
    header.writeUInt8(size, entry);
    header.writeUInt8(size, entry + 1);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(image.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += image.length;
  }
  return Buffer.concat([header, ...images]);
}

writeFileSync(join(siteDirectory, 'public/favicon.svg'), createIcon(6));
// Feed readers and older tools ask for this name without looking for a link.
writeFileSync(join(siteDirectory, 'public/favicon.ico'), await createIco([16, 32, 48]));
await writePng('favicon-96.png', 96, 6);
// iOS rounds the corners itself.
await writePng('apple-touch-icon.png', 180, 0);
