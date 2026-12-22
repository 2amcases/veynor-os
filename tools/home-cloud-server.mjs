#!/usr/bin/env node
// Veynor Home Cloud server (#72). Zero dependencies. Run it on any computer or
// Raspberry Pi at home, then point Settings → Home cloud sync at it.
//
//   TOKEN=some-secret node tools/home-cloud-server.mjs
//
// It stores one encrypted snapshot (which it cannot read: every device
// encrypts with the user's passphrase before uploading) and a list of devices
// for Ecosystem handoff. Set TOKEN so only your devices can talk to it. Use a
// `.local` hostname or https in front of it (Caddy, Tailscale) so Veynor's
// production Content Security Policy allows the connection.
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

const PORT = Number(process.env.PORT || 8787);
const TOKEN = process.env.TOKEN || '';
const FILE = resolve(process.env.FILE || './home-cloud-data.json');

let data = { snapshot: null, devices: {} };
try { data = JSON.parse(readFileSync(FILE, 'utf8')); } catch { /* first run */ }
const save = () => { mkdirSync(dirname(FILE), { recursive: true }); writeFileSync(FILE, JSON.stringify(data)); };

const send = (res, status, body) => {
  res.writeHead(status, { 'content-type': 'application/json', 'access-control-allow-origin': '*', 'access-control-allow-headers': 'authorization, content-type', 'access-control-allow-methods': 'GET, PUT, DELETE, OPTIONS' });
  res.end(body === undefined ? '' : JSON.stringify(body));
};
const read = req => new Promise((ok, fail) => {
  let text = '';
  req.on('data', chunk => { text += chunk; if (text.length > 64 * 1024 * 1024) fail(new Error('too large')); });
  req.on('end', () => { try { ok(text ? JSON.parse(text) : null); } catch (e) { fail(e); } });
});

createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost');
  if (req.method === 'OPTIONS') return send(res, 204);
  if (TOKEN && req.headers.authorization !== `Bearer ${TOKEN}`) return send(res, 401, { error: 'bad token' });
  try {
    if (url.pathname === '/v1/snapshot') {
      if (req.method === 'GET') return data.snapshot ? send(res, 200, data.snapshot) : send(res, 404, { error: 'no snapshot yet' });
      if (req.method === 'PUT') {
        const body = await read(req);
        if (!body || typeof body.updatedAt !== 'number' || !body.envelope) return send(res, 400, { error: 'expected { updatedAt, device, envelope }' });
        data.snapshot = { updatedAt: body.updatedAt, device: String(body.device || 'device').slice(0, 40), envelope: body.envelope };
        save();
        return send(res, 200, { ok: true });
      }
      if (req.method === 'DELETE') { data.snapshot = null; save(); return send(res, 200, { ok: true }); }
    }
    if (url.pathname === '/v1/devices' && req.method === 'GET') {
      const cutoff = Date.now() - 30 * 24 * 3600_000;
      data.devices = Object.fromEntries(Object.entries(data.devices).filter(([, d]) => d.seenAt > cutoff));
      return send(res, 200, { devices: Object.values(data.devices) });
    }
    const m = url.pathname.match(/^\/v1\/devices\/([\w-]{1,64})$/);
    if (m && req.method === 'PUT') {
      const body = await read(req);
      if (!body || typeof body.name !== 'string') return send(res, 400, { error: 'expected { name, platform, formFactor, handoff }' });
      data.devices[m[1]] = { id: m[1], name: body.name.slice(0, 40), platform: String(body.platform || '').slice(0, 20), formFactor: String(body.formFactor || '').slice(0, 10), seenAt: Date.now(), handoff: body.handoff && typeof body.handoff === 'object' ? { appId: String(body.handoff.appId || '').slice(0, 40), appName: String(body.handoff.appName || '').slice(0, 40), targetId: body.handoff.targetId ? String(body.handoff.targetId).slice(0, 120) : undefined, at: Number(body.handoff.at) || Date.now() } : null };
      save();
      return send(res, 200, { ok: true });
    }
    if (m && req.method === 'DELETE') { delete data.devices[m[1]]; save(); return send(res, 200, { ok: true }); }
    send(res, 404, { error: 'unknown route' });
  } catch (e) {
    send(res, 400, { error: e.message });
  }
}).listen(PORT, () => console.log(`Veynor Home Cloud listening on http://localhost:${PORT} (${TOKEN ? 'token required' : 'no token set, anyone on the network can use it'})`));
