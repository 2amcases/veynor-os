import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createServer } from 'vite';
import { resolve } from 'node:path';
import { vey } from '../vite.ts';

test('Vite compiles the browser entry, queries, and extensionless Vey imports', async () => {
  const server = await createServer({ configFile: false, plugins: [vey()], server: { middlewareMode: true, watch: null }, appType: 'custom' });
  try {
    const entry = await server.transformRequest('/src/bootstrap.js');
    assert.match(entry?.code ?? '', /main\.vey\?import/);
    const main = await server.transformRequest('/src/main.vey?import');
    assert.ok(main?.code.includes('createElement'));
    const module = await server.pluginContainer.resolveId('./math', resolve('examples/hello.vey'));
    assert.equal(module?.id, resolve('examples/math.vey'));
    const queried = await server.transformRequest('/examples/math.vey?custom=1');
    assert.match(queried?.code ?? '', /function/);
    const raw = await server.transformRequest('/examples/math.vey?raw');
    assert.match(raw?.code ?? '', /export default/);
  } finally { await server.close(); }
});
