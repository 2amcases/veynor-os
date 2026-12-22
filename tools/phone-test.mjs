// Serves the finished build to a real phone or tablet on the same Wi-Fi, over https.
// The vault needs a secure page, and a plain http address on the network is not one.
// Usage: npm run build, then npm run phone-test. Stop it when you are done testing.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { networkInterfaces } from 'node:os';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { preview } from 'vite';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const port = Number(process.env.PORT) || 5443;
if (!existsSync(path.join(root, 'dist/index.html'))) {
  console.error('No build found. Run: npm run build');
  process.exit(1);
}
const address = Object.values(networkInterfaces()).flat().find(a => a && a.family === 'IPv4' && !a.internal && /^(192\.168|10|172\.(1[6-9]|2\d|3[01]))\./.test(a.address))?.address;
if (!address) {
  console.error('This computer is not on a home network. Join Wi-Fi first.');
  process.exit(1);
}
// A certificate for this address and localhost, kept out of git. The phone shows a warning because nobody vouches for it.
const dir = path.join(root, 'node_modules/.phone-test');
mkdirSync(dir, { recursive: true });
const key = path.join(dir, `${address}.key`), cert = path.join(dir, `${address}.crt`);
const usable = () => {
  try { execFileSync('openssl', ['x509', '-checkend', '86400', '-noout', '-in', cert], { stdio: 'ignore' }); return existsSync(key); } catch { return false; }
};
if (!usable()) {
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '30', '-keyout', key, '-out', cert, '-subj', '/CN=Veynor phone test', '-addext', `subjectAltName=IP:${address},DNS:localhost`, '-addext', 'extendedKeyUsage=serverAuth'], { stdio: 'ignore' });
}
await preview({ root, preview: { host: true, port, strictPort: true, https: { key, cert } } });
console.log(`Open on the phone: https://${address}:${port}/`);
