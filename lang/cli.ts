#!/usr/bin/env node
// The `vey` command: run, test, check and build Vey programs.
//   vey run file.vey            compile and run with Node
//   vey test [dir|files]        run *.test.vey files with node:test
//   vey check [dir|files]       syntax-check every .vey file (and type-check with TypeScript when available)
//   vey build <src> <out> [--ts] compile a tree of .vey files to .js (or .ts)
//   vey emit file.vey [--ts]    print the compiled output
import { readdirSync, readFileSync, statSync, mkdirSync, mkdtempSync, writeFileSync, existsSync, rmSync } from 'node:fs';
import { dirname, extname, join, relative, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { compile } from './compile.ts';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const cmd = args.shift();
const flag = (name: string) => { const i = args.indexOf(name); if (i >= 0) { args.splice(i, 1); return true; } return false; };
const wantTs = flag('--ts');
const asJson = flag('--json');

function listVey(paths: string[]): string[] {
  const out: string[] = [];
  const walk = (p: string) => {
    const st = statSync(p);
    if (st.isDirectory()) { for (const name of readdirSync(p)) if (name !== 'node_modules' && !name.startsWith('.')) walk(join(p, name)); }
    else if (p.endsWith('.vey')) out.push(p);
  };
  for (const p of paths.length ? paths : ['.']) walk(resolve(p));
  return out.sort();
}

const NODE_FLAGS = ['--experimental-strip-types', '--no-warnings', '--import', join(here, 'register.ts')];

function check(paths: string[]): number {
  const files = listVey(paths);
  const problems: { file: string; line: number; col: number; message: string }[] = [];
  for (const file of files) {
    const r = compile(readFileSync(file, 'utf8'), { file, target: 'js' });
    if (!r.ok) problems.push(...r.diagnostics.map(d => ({ file, line: d.line, col: d.col, message: d.message })));
  }
  if (asJson) { console.log(JSON.stringify({ files: files.length, problems })); return problems.length ? 1 : 0; }
  for (const p of problems) console.error(`${relative(process.cwd(), p.file)}:${p.line}:${p.col}: ${p.message}`);
  if (!problems.length) console.log(`✓ ${files.length} file${files.length === 1 ? '' : 's'} parse cleanly.`);
  return problems.length ? 1 : 0;
}

function build(src: string, out: string, ts: boolean): number {
  const files = listVey([src]);
  let failed = 0;
  for (const file of files) {
    const rel = relative(resolve(src), file);
    const r = compile(readFileSync(file, 'utf8'), { file, target: ts ? 'ts' : 'js' });
    if (!r.ok) { failed++; for (const d of r.diagnostics) console.error(`${rel}:${d.line}:${d.col}: ${d.message}`); continue; }
    const ext = ts ? '.tsx' : '.js';
    const target = join(out, rel.replace(/\.vey$/, ext));
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, r.code);
  }
  console.log(`${failed ? '✗' : '✓'} compiled ${files.length - failed}/${files.length} file${files.length === 1 ? '' : 's'} to ${out}`);
  return failed ? 1 : 0;
}

function typeCheck(src: string): number {
  // Emit TypeScript into a scratch tree and let tsc judge it. Needs the typescript package nearby.
  const tmp = mkdtempSync(join(process.cwd(), 'node_modules', '.vey-check-'));
  try {
    const code = build(src, join(tmp, 'src'), true);
    if (code) return code;
    // Imports of './x' inside the emitted tree resolve to the emitted .ts files; the runtime resolves to lang/runtime.ts.
    writeFileSync(join(tmp, 'tsconfig.json'), JSON.stringify({
      compilerOptions: { target: 'es2023', lib: ['ES2023', 'DOM'], module: 'esnext', moduleResolution: 'bundler', jsx: 'react-jsx', skipLibCheck: true, strict: true, noEmit: true, allowImportingTsExtensions: true, verbatimModuleSyntax: true, types: ['node', 'vite/client'], paths: { 'vey/runtime': [relative(tmp, join(here, 'runtime.ts'))] } },
      include: ['src'],
    }, null, 2));
    const tsc = join(process.cwd(), 'node_modules', '.bin', 'tsc');
    if (!existsSync(tsc)) { console.error('TypeScript is not installed here, so only syntax was checked. Run `npm install typescript` for type checking.'); return 1; }
    const r = spawnSync(tsc, ['-p', join(tmp, 'tsconfig.json')], { stdio: 'inherit' });
    if (r.status === 0) console.log('✓ types check out.');
    return r.status ?? 1;
  } finally { rmSync(tmp, { recursive: true, force: true }); }
}

switch (cmd) {
  case 'run': {
    const file = args[0]; if (!file) { console.error('vey run <file.vey>'); process.exit(2); }
    const r = spawnSync(process.execPath, [...NODE_FLAGS, resolve(file), ...args.slice(1)], { stdio: 'inherit' });
    process.exit(r.status ?? 1);
  }
  // falls through
  case 'test': {
    const files = listVey(args.length ? args : ['.']).filter(f => f.endsWith('.test.vey'));
    if (!files.length) { console.error('No *.test.vey files found.'); process.exit(1); }
    const r = spawnSync(process.execPath, [...NODE_FLAGS, '--test', ...files], { stdio: 'inherit' });
    process.exit(r.status ?? 1);
  }
  // falls through
  case 'check': {
    const code = check(args);
    if (code) process.exit(code);
    if (wantTs) process.exit(typeCheck(args[0] ?? '.'));
    process.exit(0);
  }
  // falls through
  case 'build': {
    const [src, out] = args; if (!src || !out) { console.error('vey build <srcDir> <outDir> [--ts]'); process.exit(2); }
    process.exit(build(src, out, wantTs));
  }
  // falls through
  case 'emit': {
    const file = args[0]; if (!file) { console.error('vey emit <file.vey> [--ts]'); process.exit(2); }
    const r = compile(readFileSync(file, 'utf8'), { file, target: wantTs ? 'ts' : 'js' });
    if (!r.ok) { for (const d of r.diagnostics) console.error(`${file}:${d.line}:${d.col}: ${d.message}`); process.exit(1); }
    process.stdout.write(r.code);
    process.exit(0);
  }
  // falls through
  default:
    console.log(`vey — the Vey language toolchain\n\n  vey run <file.vey> [args]      compile and run\n  vey test [paths]               run *.test.vey with node:test\n  vey check [paths] [--ts]       parse every .vey file; --ts also type-checks with TypeScript\n  vey build <src> <out> [--ts]   compile a tree to JavaScript (or TypeScript)\n  vey emit <file.vey> [--ts]     print compiled output\n\nFiles: ${extname('x.vey')} modules, ${'*.test.vey'} tests.`);
    process.exit(cmd ? 2 : 0);
}
