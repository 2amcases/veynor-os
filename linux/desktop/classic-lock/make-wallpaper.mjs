// Draws aurora.png, the classic lock screen background, from nothing but the numbers below.
// They are the colours of the "aurora" wallpaper in src/shell/wallpapers.vey, plus the red Veynor line.
// Usage: node make-wallpaper.mjs [width height out.png]
import { deflateSync } from 'node:zlib';
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const [w, h] = [Number(process.argv[2]) || 1920, Number(process.argv[3]) || 1080];
const out = process.argv[4] ?? fileURLToPath(new URL('./aurora.png', import.meta.url));
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);

// A soft glow that reaches the farthest corner, like a CSS radial-gradient.
function glow(cx, cy, colour, alpha, end) {
  const dx = Math.max(cx, w - cx), dy = Math.max(cy, h - cy);
  const rx = dx * Math.SQRT2, ry = dy * Math.SQRT2;
  return (x, y) => ({ colour, alpha: alpha * Math.max(0, 1 - Math.hypot((x - cx) / rx, (y - cy) / ry) / end) });
}
const glows = [glow(w * 0.05, h * 0.95, [0x25, 0x23, 0x38], 0x55 / 255, 0.65), glow(w * 0.85, h * 0.05, [0x55, 0x23, 0x29], 0x55 / 255, 0.6)];
const angle = (145 * Math.PI) / 180, ax = Math.sin(angle), ay = -Math.cos(angle);
const length = Math.abs(w * ax) + Math.abs(h * ay);

// Repeatable noise under one step of colour, so the dark blends do not show bands.
let seed = 2;
const tile = Array.from({ length: 64 * 64 }, () => (seed = (seed * 48271) % 2147483647) / 2147483647 - 0.5);
const noise = (x, y) => tile[(y & 63) * 64 + (x & 63)];

const line = { x: w * 0.476, y: h * 0.2204, w: w * 0.049, h: h * 0.0074 };
const rows = Buffer.alloc((w * 3 + 1) * h);
for (let y = 0; y < h; y++) {
  for (let x = 0; x < w; x++) {
    const px = x + 0.5, py = y + 0.5;
    let c = mix([0x10, 0x10, 0x15], [0x09, 0x09, 0x0c], ((px - w / 2) * ax + (py - h / 2) * ay) / length + 0.5);
    for (const g of glows) { const { colour, alpha } = g(px, py); c = mix(c, colour, alpha); }
    if (px >= line.x && px < line.x + line.w && py >= line.y && py < line.y + line.h) c = [0xa0, 0x45, 0x4f];
    for (let i = 0; i < 3; i++) rows[y * (w * 3 + 1) + 1 + x * 3 + i] = Math.max(0, Math.min(255, Math.round(c[i] + noise(x, y))));
  }
}

const table = Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n >>> 0; });
const crc = data => { let c = 0xffffffff; for (const b of data) c = table[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data]), size = Buffer.alloc(4), sum = Buffer.alloc(4);
  size.writeUInt32BE(data.length); sum.writeUInt32BE(crc(body));
  return Buffer.concat([size, body, sum]);
}
const head = Buffer.alloc(13);
head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
writeFileSync(out, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(rows, { level: 9 })), chunk('IEND', Buffer.alloc(0))]));
console.log(`${out} ${w}x${h}`);
