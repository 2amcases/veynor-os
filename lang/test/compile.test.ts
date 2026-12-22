import assert from 'node:assert/strict';
import { test } from 'node:test';
import { compile, compileOrThrow } from '../compile.ts';
import * as rt from '../runtime.ts';

// Compiles a snippet and runs it with the runtime helpers in scope, returning what it exports or prints.
async function run(src: string): Promise<{ out: unknown[]; mod: Record<string, unknown> }> {
  const r = compile(src, { file: 'test.vey' });
  if (!r.ok) throw new Error(r.diagnostics.map(d => `${d.line}:${d.col} ${d.message}`).join('\n'));
  const out: unknown[] = [];
  const code = r.code.replace(/^import \{ ([^}]+) \} from "vey\/runtime";/m, (_m, names: string) => `const { ${names} } = __rt;`)
    .replace(/^import \{ createElement as __h, Fragment as __F \} from "react";/m, 'const __h = (t, p, ...c) => ({ t, p, c }); const __F = "F";')
    .replace(/^export (const|let|function|class) /gm, '$1 ').replace(/^export default /m, '__mod.default = ');
  const exported = [...r.code.matchAll(/^export (?:const|let|function|class)\*? ([A-Za-z_$][\w$]*)/gm)].map(m => m[1]);
  const fn = new Function('__rt', '__mod', `${code}\n${exported.map(n => `__mod[${JSON.stringify(n)}] = ${n};`).join('\n')}`);
  const mod: Record<string, unknown> = {};
  fn({ ...rt, print: (...a: unknown[]) => out.push(a.length === 1 ? a[0] : a) }, mod);
  return { out, mod };
}

test('functions, elif, and/or/not, == is strict', async () => {
  const { out } = await run(`
fn grade(n) {
  if n >= 90 { return "A" } elif n >= 80 { return "B" } else { return "C" }
}
print(grade(95), grade(85), grade(10))
print(1 == "1", 1 != "1", not false and true or false)
`);
  assert.deepEqual(out, [['A', 'B', 'C'], [false, true, true]]);
});

test('ranges, for-in, pairs, comprehensions, in operator, f-strings', async () => {
  const { out } = await run(`
let total = 0
for i in 1..=4 { total += i }
print(total)
for i, x in enumerate(["a", "b"]) { print(f"{i}:{x}") }
for k, v in { p: 1 } { print(f"{k}={v}") }
for [a, b] in [[1, 2]] { print(a + b) }
print(len("abc"), sorted([3, 1, 2]), sum(1..=3), str(null), int("42px"))
print([x * x for x in 0..5 if x % 2 == 0])
print({ k: v * 2 for k, v in [["a", 1], ["b", 2]] })
print("ell" in "hello", 3 in [1, 2], "a" in { a: 1 }, 9 not in [9])
print(0..10 step 3)
const name = "Vey"
print(f"hi {name}, {1 + 1} {{braces}}")
`);
  assert.deepEqual(out, [10, '0:a', '1:b', 'p=1', 3, [3, [1, 2, 3], 6, '', 42], [0, 4, 16], { a: 2, b: 4 }, [true, false, true, false], [0, 3, 6, 9], 'hi Vey, 2 {braces}']);
});

test('match statements and expressions, struct, enum, pipe', async () => {
  const { out } = await run(`
enum Color { Red, Green = "g" }
struct Point { x: number, y: number = 0 }
fn describe(v) {
  match v {
    case 1 | 2: return "small"
    case 3..10: return "medium"
    case "x" if v.length == 1: return "letter"
    else: return "other"
  }
}
print(describe(2), describe(5), describe("x"), describe(null))
const kind = match 7 { case 7 => "seven", else => "nope" }
print(kind)
const p = Point(1)
const q = p.with({ y: 2 })
print(p.x, p.y, q.y, p.equals(Point(1, 0)), String(q), Point({ x: 5, y: 6 }).x)
print(Color.Red, Color.Green)
fn double(n) { return n * 2 }
print(5 |> double |> double, 3 |> Math.max(10))
`);
  assert.deepEqual(out, [['small', 'medium', 'letter', 'other'], 'seven', [1, 0, 2, true, 'Point(x=1, y=2)', 5], ['Red', 'g'], [20, 10]]);
});

test('classes with init, getters, static, inheritance, private fields', async () => {
  const { out } = await run(`
class Animal {
  static count = 0
  private secret = 42
  init(name) { this.name = name; Animal.count += 1 }
  get label() { return f"animal:{this.name}" }
  speak() { return "..." }
  reveal() { return this.secret }
}
class Dog extends Animal {
  speak() { return "woof" }
}
const d = Dog("rex")
print(d.label, d.speak(), Animal.count, d.reveal(), d instanceof Animal)
`.replace('Dog("rex")', 'new Dog("rex")'));
  assert.deepEqual(out, [['animal:rex', 'woof', 1, 42, true]]);
});

test('views compile to createElement with class → className and whitespace rules', async () => {
  const { out } = await run(`
const items = ["a", "b"]
const v = <ul class="list" data-n={items.length}>
  {items.map(i => <li key={i}>{i}</li>)}
  <li>  text &amp; more  </li>
  <>
    <b />
  </>
</ul>
print(v)
`);
  const v = out[0] as { t: string; p: Record<string, unknown>; c: unknown[] };
  assert.equal(v.t, 'ul');
  assert.deepEqual(v.p, { className: 'list', 'data-n': 2 });
  assert.equal(v.c.length, 3);
  assert.deepEqual(v.c[1], { t: 'li', p: null, c: ['  text & more  '] }, 'same-line whitespace is kept, like JSX');
  assert.deepEqual(v.c[2], { t: 'F', p: null, c: [{ t: 'b', p: null, c: [] }] });
});

test('style blocks inject CSS once and types are erased in JS but kept in TS output', async () => {
  const src = `
import type { Foo } from "./foo"
import { type Bar, baz } from "./bar"
interface Shape { area(): number }
export type Id = string | number
export fn area<T extends Shape>(s: T, scale: number = 1): number { return s.area() * scale as number }
export const id: Id = "x"
style "card" { .card { color: red } }
`;
  const js = compileOrThrow(src, { file: 'a.vey' });
  assert.ok(!js.includes('./foo'), 'type-only import dropped');
  assert.ok(js.includes('import { baz } from "./bar";'));
  assert.ok(!js.includes('interface') && !js.includes('type Id'));
  assert.ok(js.includes('function area(s, scale = 1) {'));
  assert.ok(js.includes('__css(".card { color: red }", "card")'));
  const ts = compileOrThrow(src, { file: 'a.vey', target: 'ts' });
  assert.ok(ts.includes('import type { Foo } from "./foo";'));
  assert.ok(ts.includes('function area<T extends Shape>(s: T, scale: number = 1): number {'));
  assert.ok(ts.includes('interface Shape { area(): number }'));
  assert.ok(ts.includes('export type Id = string | number;'));
  assert.ok(ts.includes('(s.area() * scale as number)') || ts.includes('s.area() * (scale as number)'));
});

test('JavaScript-compatible forms still work: switch, classic for, try, async/await, optional chaining, regex, template literals', async () => {
  const { out } = await run(`
const list = []
for (let i = 0; i < 3; i++) list.push(i)
switch (list.length) { case 3: print("three"); break; default: print("other") }
try { throw new Error("boom") } catch (e) { print(e.message) } finally { print("done") }
const o = { a: { b: null } }
print(o?.a?.b?.c ?? "fallback", /ab+/.test("abbb"), \`n=\${list.length}\`)
label: for (const x of list) { if (x == 1) { break label } }
print(typeof list, void 0, "a" in o, list.at(-1))
`);
  assert.deepEqual(out, ['three', 'boom', 'done', ['fallback', true, 'n=3'], ['object', undefined, true, 2]]);
});

test('syntax errors come back as diagnostics with positions', () => {
  const r = compile('fn broken( {\n  return 1\n}', { file: 'bad.vey' });
  assert.equal(r.ok, false);
  if (!r.ok) { assert.ok(r.diagnostics[0].line >= 1); assert.match(r.diagnostics[0].message, /Expected/); assert.equal(r.diagnostics[0].file, 'bad.vey'); }
  const r2 = compile('const x = [1, 2', { file: 'bad.vey' });
  assert.equal(r2.ok, false);
});

test('ranges reject invalid inputs in both expressions and counting loops', async () => {
  for (const [from, to, step] of [[3, 0, 0], [0, Infinity, 1], [NaN, 3, 1], [0, 3, NaN], [0, 3, Infinity]]) {
    assert.throws(() => rt.range(from, to, step), RangeError);
    await assert.rejects(run(`for i in ${from}..${to} step ${step} { pass }`), RangeError);
  }
  assert.throws(() => rt.range(1e20, 1e21, 1), /too small/);
  await assert.rejects(run('for i in 1e20..1e21 { pass }'), /too small/);
});

test('safe ranges preserve descending, fractional, empty and single-evaluation loops', async () => {
  assert.deepEqual(rt.range(3, 0, -1, true), [3, 2, 1, 0]);
  assert.deepEqual(rt.range(0, 1, 0.25), [0, 0.25, 0.5, 0.75]);
  assert.deepEqual(rt.range(0, 3, -1), []);
  const { out } = await run(`
let calls = 0
fn bound(n) { calls += 1; return n }
for i in bound(3)..=bound(0) step bound(-1) { print(i) }
print(calls)
`);
  assert.deepEqual(out, [3, 2, 1, 0, 3]);
});

test('chunk rejects sizes that could hang or silently mis-split data', () => {
  for (const size of [0, -1, 0.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
    assert.throws(() => rt.chunk([1, 2], size), RangeError);
    assert.throws(() => rt.chunk([], size), RangeError);
  }
  assert.deepEqual(rt.chunk([1, 2, 3], 2), [[1, 2], [3]]);
  assert.deepEqual(rt.chunk([], 2), []);
});
