// Writes the licence texts of everything inside the Veynor OS download into one file.
//   node linux/install/collect-licenses.mjs <cargo-metadata.json> <output.txt>
// Covers the npm packages the web build can include and the Rust crates in vhand / vhand-send.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const [metaFile, out] = process.argv.slice(2);
if (!metaFile || !out) { console.error('usage: collect-licenses.mjs <cargo-metadata.json> <output.txt>'); process.exit(2); }

const isLicence = (f) => /^(licen[cs]e|copying|unlicense|notice)/i.test(f);
const textsIn = (dir) => readdirSync(dir, { withFileTypes: true })
  .filter((f) => f.isFile() && isLicence(f.name)).map((f) => readFileSync(join(dir, f.name), 'utf8').trim());

// Node-only image and AI libraries: npm installs them on the build computer, never in the web build.
const NOT_SHIPPED = /^(@img\/|sharp$|onnxruntime-node$)/;
const APACHE = readFileSync(join(root, 'node_modules/@huggingface/transformers/LICENSE'), 'utf8').trim();
const MIT = readFileSync(join(root, 'node_modules/react/LICENSE'), 'utf8').replace(/^[\s\S]*?(?=Permission is hereby granted)/, '').trim();
const ISC = readFileSync(join(root, 'node_modules/semver/LICENSE'), 'utf8').replace(/^[\s\S]*?(?=Permission to use)/, '').trim();
const FALLBACK = { 'Apache-2.0': APACHE, MIT, ISC };

const items = [];
const npm = execFileSync('npm', ['ls', '--omit=dev', '--all', '--parseable'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 26 });
for (const dir of npm.trim().split('\n').slice(1)) {
  if (!existsSync(join(dir, 'package.json'))) continue;
  const p = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
  if (NOT_SHIPPED.test(p.name)) continue;
  let texts = textsIn(dir);
  if (!texts.length) {
    if (!FALLBACK[p.license]) throw new Error(`${p.name}: no licence text (${p.license})`);
    const who = (typeof p.author === 'string' ? p.author : p.author?.name)?.replace(/^\S+@\S+$/, '');
    texts = [`Copyright ${who || `the ${p.name} authors`}\n\n${FALLBACK[p.license]}`];
  }
  items.push({ name: `${p.name} ${p.version}`, licence: p.license, texts });
}

const meta = JSON.parse(readFileSync(metaFile, 'utf8'));
const byId = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const seen = new Set();
const visit = (id) => {
  if (seen.has(id)) return;
  seen.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind !== 'dev')) visit(d.pkg);
};
meta.packages.filter((p) => p.name === 'vhand' || p.name === 'vhand-send').forEach((p) => visit(p.id));
for (const id of seen) {
  const p = byId.get(id);
  if (!p.source) continue; // our own code: see LICENSE
  const texts = textsIn(dirname(p.manifest_path));
  if (!p.license || !texts.length) throw new Error(`${p.name}: no licence text (${p.license})`);
  items.push({ name: `${p.name} ${p.version} (Rust)`, licence: p.license, texts });
}

// Same text once, with every package that uses it above it.
const groups = new Map();
for (const i of items) for (const t of i.texts) groups.set(t, [...(groups.get(t) ?? []), `${i.name} - ${i.licence}`]);
const line = '='.repeat(78);
writeFileSync(out, `Veynor OS includes these free and open-source parts. Thank you to everyone who made them.
Veynor OS itself is GPL-3.0 (see LICENSE). More notes: THIRD_PARTY_LICENSES.md.
${items.length} packages.
${[...groups].map(([t, who]) => `\n${line}\n${[...new Set(who)].sort().join('\n')}\n${line}\n\n${t}\n`).join('')}`);
console.log(`${items.length} packages, ${groups.size} licence texts`);
