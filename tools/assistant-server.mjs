#!/usr/bin/env node
// Veynor Assistant server (#76). Runs Claude behind a tiny streaming endpoint
// so the browser never holds an API key. Point Settings → Assistant at it.
//
//   ANTHROPIC_API_KEY=sk-ant-… TOKEN=some-secret npm run assistant
//
// Protocol: POST / with { messages: [{role, content}], context } → server-sent
// events, one `data: {"t": "<text>"}` per token. The model may answer with a
// line "/run <command>", which Veynor executes through its own offline brain,
// so it can never do more than a typed command could. Refusal fallbacks are
// on by default (`fallbacks: "default"`): if the safety classifier declines
// a request, the API re-runs it on a fallback model inside the same call.
import { createServer } from 'node:http';
import Anthropic from '@anthropic-ai/sdk';

const PORT = Number(process.env.PORT || 8788);
const TOKEN = process.env.TOKEN || '';
const MODEL = process.env.MODEL || 'claude-opus-5-5';
const client = new Anthropic();

const SYSTEM = `You are Veynor, the assistant built into Veynor OS. Be fast and brief: one or two sentences unless the user asks for more. Plain text, no markdown headings.
You can act on the device by writing a line that starts with "/run " followed by a command the OS understands, for example:
/run open notes
/run close others
/run remind me to call mom tomorrow at 9
/run low power on
/run performance profile battery saver
/run lock
Commands: open/close <app>, close others, close everything, reopen, remind me to <thing> <when>, my reminders, low power on/off, e-ink on/off, reduce motion on/off, performance profile <battery saver|balanced|performance>, bottleneck check, check for driver updates, sync now, handoff on/off, lock, home, wallpaper <aurora|ember|tide|midnight>, note: <text>, optimize, storage, run <routine name>.
Put /run lines after your sentence, one per line, only when the user clearly wants that action. Never invent app content; you only know what the context says.`;

const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'authorization, content-type, accept', 'access-control-allow-methods': 'POST, HEAD, OPTIONS' };
const read = req => new Promise((ok, fail) => { let t = ''; req.on('data', c => { t += c; if (t.length > 256 * 1024) fail(new Error('too large')); }); req.on('end', () => { try { ok(t ? JSON.parse(t) : null); } catch (e) { fail(e); } }); });

createServer(async (req, res) => {
  if (req.method === 'OPTIONS' || req.method === 'HEAD') { res.writeHead(204, cors); return res.end(); }
  if (TOKEN && req.headers.authorization !== `Bearer ${TOKEN}`) { res.writeHead(401, { ...cors, 'content-type': 'application/json' }); return res.end('{"error":"bad token"}'); }
  if (req.method !== 'POST') { res.writeHead(404, cors); return res.end(); }
  let body;
  try { body = await read(req); } catch (e) { res.writeHead(400, { ...cors, 'content-type': 'application/json' }); return res.end(JSON.stringify({ error: e.message })); }
  const messages = (Array.isArray(body?.messages) ? body.messages : [])
    .filter(m => m && (m.role === 'user' || m.role === 'assistant') && typeof m.content === 'string' && m.content.trim())
    .slice(-12).map(m => ({ role: m.role, content: m.content.slice(0, 2000) }));
  if (!messages.length || messages[messages.length - 1].role !== 'user') { res.writeHead(400, { ...cors, 'content-type': 'application/json' }); return res.end('{"error":"last message must be from the user"}'); }
  const context = typeof body.context === 'string' ? body.context.slice(0, 2000) : '';

  res.writeHead(200, { ...cors, 'content-type': 'text/event-stream', 'cache-control': 'no-store', connection: 'keep-alive' });
  const send = t => res.write(`data: ${JSON.stringify({ t })}\n\n`);
  try {
    const stream = client.beta.messages.stream({
      model: MODEL,
      max_tokens: 1024, // short answers are the point of a snappy assistant
      betas: ['server-side-fallback-2026-07-01'],
      fallbacks: 'default',
      output_config: { effort: 'low' },
      system: [{ type: 'text', text: SYSTEM, cache_control: { type: 'ephemeral' } }],
      messages: context ? [{ role: 'user', content: `Device context (not from the user):\n${context}` }, { role: 'assistant', content: 'Noted.' }, ...messages] : messages,
    });
    for await (const event of stream) {
      if (event.type === 'content_block_delta' && event.delta.type === 'text_delta') send(event.delta.text);
    }
    const final = await stream.finalMessage();
    if (final.stop_reason === 'refusal') send('I can\'t help with that one.');
    else if (final.stop_reason === 'max_tokens') send(' …');
  } catch (err) {
    const message = err instanceof Anthropic.AuthenticationError ? 'The server\'s API key was rejected.'
      : err instanceof Anthropic.RateLimitError ? 'The model is busy, try again in a moment.'
      : err instanceof Anthropic.APIError ? `Model error ${err.status}.`
      : 'The model could not be reached.';
    res.write(`data: ${JSON.stringify({ error: message })}\n\n`);
    console.error('[assistant]', err?.message ?? err);
  }
  res.write('data: [DONE]\n\n');
  res.end();
}).listen(PORT, () => console.log(`Veynor Assistant on http://localhost:${PORT} (${MODEL}${TOKEN ? ', token required' : ', no token set'})`));
