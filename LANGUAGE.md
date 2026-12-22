# The Vey Language

Vey is the language Veynor OS is written in. One language for the whole stack:
program logic (Python's readability, Java's structure, the typed discipline of
TypeScript), user interfaces (HTML-style views), and styling (CSS blocks), all
in `.vey` files. Vey compiles to JavaScript, so it runs anywhere JavaScript
does: browsers, Node.js, Electron, phones. The toolchain lives in `lang/`.

```
vey run hello.vey            # compile and run
vey test                     # run every *.test.vey with node:test
vey check [--ts]             # parse every file; --ts also type-checks with TypeScript
vey build src out [--ts]     # compile a tree to JavaScript (or TypeScript)
vey emit file.vey            # print the compiled output
```

(`npm run vey -- <command>` in this repo, or `node --experimental-strip-types lang/cli.ts <command>`. Node 22.15+ (the Node loader uses `registerHooks`); this checkout is tested with Node 25.3.0.)

A first program:

```vey
# hello.vey
struct Person { name: string, age: number = 0 }

fn greet(p: Person): string {
  return f"Hello {p.name}, you are {p.age}"
}

let people = [Person("Ada", 36), Person({ name: "Linus" })]
for p in people {
  print(greet(p))
}
print([p.name for p in people if p.age > 0])
```

---

## 1. Lexical rules

| Rule | Detail |
|---|---|
| Files | UTF-8, extension `.vey`. Each file is a module. |
| Comments | `# line comment`, `// line comment`, `/* block */`. |
| Statements | End at a newline. A statement continues onto the next line when a bracket is open or the next line starts with an operator or `.`. Semicolons are allowed as separators but never required. A `(` or `[` at the start of a line never continues the previous statement. |
| Blocks | Braces: `if x { … }`. Conditions need no parentheses. An object literal as the whole condition must be parenthesized: `if ({a: 1}.a) {}`. |
| Names | Letters, digits, `_`, `$`, Unicode letters. Case-sensitive. |
| Keywords | `fn let const var if elif else for in of while do break continue return class struct interface enum type import export from as default new this super null undefined true false and or not is match case try catch finally throw async await static extends implements get set typeof instanceof delete void satisfies keyof readonly declare global style switch yield init private public protected abstract override print assert pass step`. Most of the softer ones (`type`, `get`, `set`, `from`, `as`, `match`, `fn`, `style`, …) may still be used as ordinary names where there is no ambiguity. |
| Numbers | `42`, `3.14`, `1_000_000`, `0xFF`, `0b1010`, `0o17`, `1e-9`, `9007199254740993n` (BigInt). |
| Strings | `"double"`, `'single'`, `"""multi-line raw"""`, template `` `a ${b}` ``, f-strings `f"a {b} {{literal braces}}"`. Escapes: `\n \t \r \\ \" \' \0 \xFF ￿ \u{1F600}`. |
| Regular expressions | `/pattern/flags`, as in JavaScript. |

## 2. Variables

```vey
let count = 0            # mutable
const limit = 10         # immutable binding
var legacy = 1           # function-scoped (rarely needed)
let name: string = "x"   # with a type
let [a, b] = [1, 2]      # destructuring
const { x, y = 0, ...rest } = point
```

Assignment operators: `= += -= *= /= %= **= <<= >>= >>>= &= |= ^= ??= ||= &&=`.

## 3. Operators (highest binding first)

| Group | Operators | Notes |
|---|---|---|
| Member / call | `a.b` `a?.b` `a[i]` `a?.[i]` `f(x)` `f?.(x)` `new T(x)` `a!` | `a!` asserts non-null (type level). |
| Unary | `-x` `+x` `!x` `not x` `~x` `typeof x` `void x` `delete a.b` `await p` `++x` `x++` | |
| Power | `**` | right-associative |
| Multiplicative | `* / %` | |
| Additive | `+ -` | |
| Shift | `<< >> >>>` | |
| Relational | `< <= > >=` `instanceof` `in` `not in` `is` `as T` `satisfies T` | `x in c` is membership: strings, arrays, Sets, Maps, objects (keys). `a is b` is identity (`===`). |
| Equality | `== !=` | **Always strict** (compiled to `===`/`!==`). There is no loose equality. |
| Bitwise | `&` `^` `\|` | |
| Logical | `and` / `&&`, `or` / `\|\|`, `??` | `??` cannot be mixed with `and`/`or` without parentheses. |
| Conditional | `cond ? a : b` | |
| Range | `a..b` `a..=b` `a..b step n` | Exclusive / inclusive end. A value in expression position (an array); in `for` it is a counting loop. |
| Pipe | `x \|> f` `x \|> f(y)` | `f(x)`, `f(x, y)`. |
| Arrow | `(a, b) => a + b` | |
| Assignment | see above | |
| Comma | `a, b` | only inside parentheses and `for (;;)` |

## 4. Control flow

```vey
if n > 90 { grade = "A" } elif n > 80 { grade = "B" } else { grade = "C" }

while running { tick() }
do { step() } while (not done)

for item in items { }                  # any iterable
for i in 0..10 { }                     # 0 … 9
for i in 10..=0 step -2 { }            # counting down
for [index, item] in items.entries() { }
for key, value in object { }           # pairs: plain objects give [key, value], Maps give entries, iterables give their elements destructured
for k, v in enumerate(list) { }        # index, item
for (let i = 0; i < n; i++) { }        # the JavaScript forms are also valid
for (const k in obj) { }
label: for a in xs { for b in ys { if a == b { break label } } }
break   continue   return x   throw new Error("…")
pass                                   # an empty statement, for stub bodies
```

`match` compares with strict equality, ranges, type names and `typeof`; `|` joins alternatives; `if` adds a guard; `else` (or `_`) catches the rest. As a statement arms end with `:`; as an expression arms use `=>`.

```vey
match status {
  case 200 | 201: show("ok")
  case 400..500: show("client error")
  case Error: show(status.message)        # instanceof
  case typeof "string" if status.length: show(status)
  else: show("?")
}
const label = match n { case 0 => "none", case 1 => "one", else => "many" }
```

`switch` works as in JavaScript. `try { } catch e { } finally { }` (parentheses around `e` optional).

## 5. Functions

```vey
fn add(a: number, b: number = 2): number { return a + b }
fn log(...args: unknown[]) { print(...args) }
async fn load(url: string) { return await fetch(url) }
fn* ids() { yield 1; yield 2 }                      # generator
export fn public() {}                                # exported from the module
const square = x => x * x                            # arrow function (lexical this)
const typed = (x: number): number => x * 2
const generic = fn<T>(x: T): T => x                  # generic arrow
const named = fn helper(n) { return n }              # function expression (own this)
```

Parameters may be destructured and typed; optional parameters use `?`.

## 6. Data

```vey
let list = [1, 2, 3]
let obj = { name: "x", [key]: value, method() { return 1 }, get size() { return 2 }, ...spread }
let copy = { ...obj, name: "y" }
let squares = [x * x for x in list if x % 2 == 1]            # list comprehension (nested `for` allowed)
let byId = { item.id: item for item in items }               # dict comprehension
let text = f"{obj.name} has {len(list)} items"
```

### struct

A struct is a small class you can call without `new`, positionally or by name. It gets `with(patch)`, `equals(other)`, `toString()`, and a `fields` list.

```vey
struct Point {
  x: number
  y: number = 0
  fn length() { return Math.hypot(this.x, this.y) }
}
const p = Point(3, 4)                    # or Point({ x: 3, y: 4 })
p.with({ y: 0 }).equals(Point(3))        # true
```

### class

```vey
class Animal {
  static count = 0
  private secret = 42                     # `private`/`protected`/`public`/`readonly` are checked by the type checker
  name: string
  init(name: string) { this.name = name; Animal.count += 1 }   # constructor
  get label() { return f"animal:{this.name}" }
  speak() { return "…" }
  static create(name: string) { return new Animal(name) }
}
class Dog extends Animal implements Speaker {
  speak() { return "woof" }
}
abstract class Shape { abstract area(): number }
```

### enum, interface, type

```vey
enum Color { Red, Green, Blue = "b" }    # frozen object; Color.Red == "Red"
interface Shape { area(): number; name?: string }
type Id = string | number
type Handler<T> = (value: T) => void
```

## 7. Types

Vey uses TypeScript's type language: primitives (`number string boolean bigint symbol null undefined void never unknown any object`), unions `A | B`, intersections `A & B`, arrays `T[]`, tuples `[A, B?, ...C[]]`, object types `{ a: T; b?: U; readonly c: V; [k: string]: W }`, function types `(a: T) => R`, generics `Map<K, V>`, `keyof T`, `typeof x`, indexed `T[K]`, conditional `A extends B ? C : D`, literal types, template literal types, type predicates `x is T`, `as const`, `satisfies`.

Types are optional and erased when compiling to JavaScript. `vey check --ts` compiles to TypeScript instead and runs the TypeScript compiler, so a typed program is checked with the same rigor as TypeScript. `declare global { … }` and `declare const …` are kept for the checker.

## 8. Modules

```vey
import React, { useState, type FC } from "react"
import * as fs from "node:fs"
import type { Thing } from "./types"
import "./styles.vey"
export const x = 1
export fn f() {}
export default fn main() {}
export { a as b, type T } from "./other"
export * from "./all"
const mod = await import("./lazy")        # dynamic import
import.meta.url
```

Relative imports may omit the extension; `.vey`, `.ts` and `.js` are tried.

## 9. Views (HTML)

Views are HTML-shaped expressions that compile to React elements (`createElement`); any library with that signature can be plugged in (`jsxImport` option).

```vey
fn Hello({ name, items }) {
  return <section class="card" data-count={items.length}>
    <h1>Hello, {name}</h1>
    {items.length == 0 and <p>Nothing yet.</p>}
    <ul>{items.map(i => <li key={i.id}>{i.title}</li>)}</ul>
    <Button onClick={() => save(name)} disabled>Save</Button>
    <>fragment children</>
  </section>
}
```

Rules: lower-case tags are HTML, capitalized or dotted tags are components; `class` and `for` may be written as in HTML (or as `className`/`htmlFor`); attribute values are strings or `{expressions}`; `{...props}` spreads; children are text, `{expressions}` or nested views; `{/* comments */}` are allowed; HTML entities (`&amp;`, `&nbsp;`, `&#169;`) are decoded; line-leading and line-trailing whitespace in text is dropped like JSX.

## 10. Styles (CSS)

```vey
export style "card" {
  .card { padding: 12px; border-radius: 12px }
  .card h1 { font-size: 18px }
  @media (max-width: 640px) { .card { padding: 8px } }
}
```

A `style` block holds plain CSS. It is injected into the document once (keyed by its name, or by content when unnamed) and, when named, also exported as a string constant `card_css`. Veynor's whole stylesheet is one style block in `src/styles.vey`.

## 11. Built-in functions

Available in every file without an import (a file that declares its own `len`, say, keeps its own):

| Function | Does |
|---|---|
| `print(...values)` | console output |
| `assert(cond, message?)` | throws when false |
| `len(x)` | length of a string, array, Map, Set, or an object's key count |
| `str(x)` `int(x)` `float(x)` `bool(x)` | conversions (`int("42px")` is 42, `bool([])` is false) |
| `type_of(x)` | `"null" "array" "date" "regex" "map" "set"` or `typeof` |
| `keys(o)` `values(o)` `entries(o)` | Object helpers |
| `range(a, b, step?, inclusive?)` | the array behind `a..b` |
| `enumerate(it)` `zip(a, b)` `reversed(it)` `sorted(it, key?, reverse?)` `unique(it)` `chunk(list, n)` | sequence helpers |
| `sum(it)` `min(it)` `max(it)` `clamp(n, lo, hi)` | numbers |
| `sleep(ms)` | `await sleep(500)` |
| `input(prompt)` | reads a line (browser prompt or terminal) |
| `read_file(path)` `write_file(path, text)` | files (Node only) |
| `json.parse(s)` `json.stringify(v, pretty?)` | JSON |

Everything in the JavaScript standard library (`Math`, `Date`, `Promise`, `Map`, `fetch`, `document`, …) is available directly.

## 12. Testing

Test files end in `.test.vey` and use Node's test runner:

```vey
import assert from "node:assert/strict"
import { test } from "node:test"
import { add } from "./math"

test("adds", () => { assert.equal(add(2, 3), 5) })
```

`vey test` finds and runs them. The Veynor OS suite (`test/*.test.vey`) and the compiler's own tests run with `npm test`.

## 13. Interop and limits

- Vey compiles to standard JavaScript modules; any npm package works unchanged.
- `==` is strict. Convert with `str()`/`int()` or compare `x == null or x == undefined`.
- `#` starts a comment, so JavaScript's `#private` fields are not available; use `private`, which the type checker enforces.
- Vey is a managed, garbage-collected language. It gives you structs, enums, classes, pattern matching and static types in the spirit of C++ and Java, but not manual memory, pointers or operator overloading; where you need raw speed, call into WebAssembly as you would from JavaScript.
- Views and styles target the DOM and React. Other renderers can be configured through the compiler's `jsxImport` option.

## 14. Grammar summary

```
program     := statement*
statement   := import | export | declaration | control | expression
declaration := ('let'|'const'|'var') binding (',' binding)*
             | 'async'? 'fn' '*'? NAME typeParams? '(' params ')' (':' type)? block
             | 'abstract'? 'class' NAME typeParams? ('extends' expr)? ('implements' types)? classBody
             | 'struct' NAME typeParams? '{' (field | member)* '}'
             | 'enum' NAME '{' (NAME ('=' expr)?)* '}'
             | 'type' NAME typeParams? '=' type
             | 'interface' NAME … '{' … '}'
             | 'style' STRING? '{' css '}'
control     := 'if' expr block ('elif' expr block)* ('else' block)?
             | 'for' pattern (',' pattern)? 'in' expr block | 'for' '(' … ')' block
             | 'while' expr block | 'do' block 'while' expr
             | 'match' expr '{' ('case' pattern ('|' pattern)* ('if' expr)? ':' statement* | 'else' ':' statement*)* '}'
             | 'switch' expr '{' … '}' | 'try' block ('catch' pattern? block)? ('finally' block)?
             | 'return' expr? | 'throw' expr | 'break' NAME? | 'continue' NAME? | NAME ':' statement | 'pass'
expression  := JavaScript expressions + 'and' 'or' 'not' 'in' 'not in' 'is' ranges pipes comprehensions f-strings match-expressions views
```

## 15. Runtime safety and development

Ranges require finite numeric bounds and a finite nonzero step. Both range values
and counting loops throw `RangeError` for invalid inputs or a step too small to
advance at the current number's magnitude. Range values allocate an array; use a
counting loop for large sequences. `chunk(list, size)` requires a positive safe
integer and throws `RangeError` otherwise.

The browser entry is `src/bootstrap.js`, which imports `main.vey`. Keep this small
JavaScript bridge: Vite recognizes its imported Vey files as modules in development.
The Vey plugin resolves extensionless Vey modules using native ESM file imports,
compiles query-bearing module IDs, and leaves `?raw`/`?url` asset requests alone.

Feature 77's practical learning guide is in `VEY_GUIDE.md`; its runnable examples
live in `examples/guide/`. The language is still evolving; compiling to JavaScript
does not grant native device access or sandbox untrusted code.
