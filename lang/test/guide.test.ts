import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { promisify } from 'node:util';
import { execFile } from 'node:child_process';
import { compile } from '../compile.ts';

const exec = promisify(execFile);
test('every Vey code block in the programming guide compiles', () => {
  const guide = readFileSync('VEY_GUIDE.md', 'utf8');
  const blocks = [...guide.matchAll(/```vey\n([\s\S]*?)```/g)];
  assert.ok(blocks.length >= 6);
  for (const [index, block] of blocks.entries()) {
    const result = compile(block[1], { file: `guide-block-${index + 1}.vey` });
    assert.equal(result.ok, true, result.ok ? undefined : JSON.stringify(result.diagnostics));
  }
});

test('concurrent type checks isolate scratch output and check the guide types', async () => {
  const check = () => exec(process.execPath, ['--experimental-strip-types', '--no-warnings', 'lang/cli.ts', 'check', 'examples/guide', '--ts'], { timeout: 60000 });
  const results = await Promise.all([check(), check()]);
  for (const result of results) assert.match(result.stdout, /types check out/);
});
