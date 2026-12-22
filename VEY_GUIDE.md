# 77. Vey Programming Language — Practical Developer Guide

Vey is Veynor’s own programming language. You write .vey files; the compiler turns them into JavaScript modules. Vey combines functions, types, HTML-shaped views, and CSS blocks. The current Veynor application uses React to render those views in the browser.

This guide teaches the implementation in this repository. It is a practical starting point, not a promise that every TypeScript feature or every JavaScript package is supported. LANGUAGE.md is the longer syntax reference; lang/ contains the compiler and runtime.

## 1. Start here

Open a terminal in the-universal-veynor-os. Use Node with registerHooks support (Node 22.15 or later); this checkout was tested using Node 25.3.0. Install the repository’s locked dependencies with npm ci if they are not already installed.

```sh
npm ci
npm run vey -- run examples/guide/basics.vey
npm run vey -- test examples/guide
npm run vey -- check examples/guide --ts
npm run dev -- --host 127.0.0.1
```

Open the local URL printed by Vite. If another server occupies its preferred port, use the URL it actually prints. The browser starts at src/bootstrap.js, which imports src/main.vey. This tiny JavaScript bridge lets Vite recognize Vey imports as modules during development. The OS itself remains written in Vey.

The examples/guide folder contains the exact beginner program, reusable function, test, and React component used below. Run Node examples with vey run. A component is imported into a browser app; running it in Node does not open a screen.

## 2. Read and write your first program

Save this as hello.vey:

```vey
const name: string = "Veynor"
let lessons = 1
lessons += 1
print(f"Hello {name}: {lessons} lessons")
```

Run npm run vey -- run hello.vey. It prints “Hello Veynor: 2 lessons”. const prevents reassignment of a binding; it does not deeply freeze an object. let allows reassignment. A type after a colon describes the value expected by the checker. An f-string inserts expressions between braces.

Use # or // for line comments and /* ... */ for block comments. Statements normally end at a newline; semicolons also work. Blocks use braces. Names are case-sensitive. Strings can use single or double quotes. Use === or Vey’s == for strict comparison: 1 == "1" is false.

## 3. Build a useful data model

This program is saved as examples/guide/basics.vey:

```vey
struct Task { title: string, minutes: number = 25 }
fn describe(task: Task): string {
  if task.minutes >= 45 { return f"Deep work: {task.title}" }
  elif task.minutes > 0 { return f"Focus: {task.title}" }
  else { return "Choose a duration" }
}
const tasks = [Task("Learn Vey"), Task("Build an app", 50)]
const total = sum([t.minutes for t in tasks])
for i, task in enumerate(tasks) { print(f"{i + 1}. {describe(task)}") }
print(f"Total: {total} minutes")
assert(total == 75)
assert("Vey" in tasks[0].title)
const label = match total {
  case 0 => "Rest",
  case 1..=90 => "Balanced",
  else => "Take breaks"
}
print(label)
```

It prints two descriptions, “Total: 75 minutes”, then “Balanced”. fn declares a function. A struct is a small class callable without new, with positional or object-style arguments. Task({ title: "Read" }) uses the default 25 minutes. task.with({ minutes: 50 }) creates a patched instance; it does not change the original. Generated equals uses shallow field equality.

The comprehension maps tasks to their durations. enumerate produces index/value pairs. in checks membership; for item in items iterates values. match expressions return a value; include else for a predictable fallback. Statement-style match uses case value: followed by statements instead of arrows.

## 4. Loops, collections, and operators

```vey
for i in 0..3 { print(i) }
for i in 3..=0 step -1 { print(i) }
const evens = [x * 2 for x in 0..4]
const labels = { a: "Read", b: "Build" }
for key, value in labels { print(key, value) }
const ready = true and not false
print(ready, evens, "a" in labels)
```

0..3 excludes 3; 3..=0 includes 0. Descending ranges need a negative step. Ranges require finite bounds and a finite nonzero step; invalid input throws RangeError. A step too small to change a floating-point value also throws. A range used as a value allocates an array; use a counting loop for large sequences. Finite does not mean cheap: enormous arrays can still exhaust memory.

Use and, or, not (or JavaScript &&, ||, !). Use ?? for null/undefined fallback, ?. for optional access, and ** for powers. Parenthesize combinations of ?? with and/or. The pipe x |> f(y) means f(x, y). Arrays are zero-indexed. Objects hold named properties; Map and Set are also available.

Useful built-ins include len, sum, sorted, unique, zip, enumerate, chunk, clamp, and sleep. chunk(list, size) requires a positive safe integer. int("42px") returns 42 and invalid conversions can become 0; validate user input explicitly rather than treating conversion as validation. bool([]) is false, but if [] uses JavaScript truthiness and is true. Use len(items) > 0 when checking whether a list has entries.

## 5. Types, classes, and modules

Types are optional and erased from JavaScript output. Running a program does not type-check it automatically. Use check --ts to ask TypeScript to check the emitted code. Check one source tree per invocation; the current CLI only sends the first supplied path to its type-checking stage.

You can describe arrays with number[], alternatives with string | number, objects with { title: string }, and reusable shapes with interface or type. Use unknown for untrusted input and validate it. Avoid any when you want meaningful checking. enum produces a frozen object; members without explicit values use their own names.

Classes support init constructors, methods, getters, inheritance, and typed private fields. Instantiate ordinary classes with new. private is a checker rule, not encrypted storage or a runtime secrecy boundary. JavaScript #private fields are unavailable because # begins a Vey comment.

Save reusable logic in its own module. This is examples/guide/math.vey:

```vey
export fn minutesToSeconds(minutes: number): number {
  if not Number.isFinite(minutes) or minutes < 0 {
    throw new RangeError("Use a finite, nonnegative duration")
  }
  return minutes * 60
}
```

Import it with import { minutesToSeconds } from "./math". Relative extensionless imports resolve through the Vey toolchain. Use export default for a module’s main React component. import type is erased from executable output. npm dependencies must be compatible with the environment: Node filesystem APIs do not work in browsers.

## 6. Async work and errors

Declare asynchronous functions with async fn and wait using await. read_file and write_file are asynchronous Node-only helpers; browser files must come from browser APIs or Veynor’s file service. sleep returns a Promise.

```vey
async fn loadJson(url: string) {
  const response = await fetch(url)
  if not response.ok { throw new Error(f"HTTP {response.status}") }
  return await response.json()
}
```

Use try { ... } catch e { ... } finally { ... } to handle failure and cleanup. Network calls can fail, return an error status, or return unexpected data. Validate the response and use cancellation when a screen closes. Do not put passwords or provider API secrets in frontend source. A .vey extension does not hide compiled code or bypass browser permissions.

## 7. Build a React view in Vey

This complete component is saved as examples/guide/FocusCard.vey:

```vey
import { useState } from "react"
import { minutesToSeconds } from "./math"
style "guide-focus" {
  .guide-focus { padding: 16px; font-family: system-ui }
  .guide-focus button { padding: 8px 12px }
}
export default fn FocusCard() {
  const [minutes, setMinutes] = useState(25)
  return <section class="guide-focus">
    <h1>My work block</h1>
    <p>{minutes} minutes = {minutesToSeconds(minutes)} seconds</p>
    <button onClick={() => setMinutes(n => n + 5)}>Add 5 minutes</button>
    <button onClick={() => setMinutes(25)}>Reset</button>
  </section>
}
```

HTML-shaped views compile to React createElement calls. Lowercase tags are DOM elements; uppercase names are components. Braces embed expressions. class becomes className. Functions passed to onClick run when clicked, not while rendering. useState causes React to rerender; assigning a normal local variable does not.

Keep hooks at the top level of a component. Use effects for subscriptions and return cleanup functions. Give mapped children stable keys and label interactive controls accessibly. A style block injects global CSS once per name/content; choose distinctive class and style names. Named styles are not isolated CSS modules. Refresh the page if an already-injected named style does not update during development.

This example edits a duration; it is not a timer or a work-block enforcement engine. Connect it to existing Clock/Planner services when building that behavior.

## 8. Integrate a Veynor app or embedded tool

Look at src/apps/registry.vey and src/kernel/system.vey first. Apps have stable IDs, names, icons, tint colors, and React components. Put the component in src/apps with a default export, lazy-load it in registry.vey, and add an AppDef entry. Reuse src/apps/ui.vey for standard app presentation.

Prefer adding related functionality inside an existing workspace. Workspace.vey keeps visited sections mounted; embeddedIn in the registry hides a utility from the launcher while preserving its identity. Add the section to its parent workspace as well; embeddedIn alone does not create the parent’s UI. Media contains listening tools, Translate contains live translation, Settings contains Accessibility, Planner contains routines, and Journal contains voice entries.

Use kernel commands for navigation so legacy shortcuts and embedded targets reach their parent app. Keep IDs stable to retain saved data. Declare relevant permissions and request access through the existing OS permission flow; the browser may still ask separately. Use the kernel’s encrypted storage for private persistent data and its vault lifecycle hooks to clear or reload state on lock/unlock. Review src/kernel/fitness.vey as a current example. Encryption depends on the actual storage integration, not on Vey syntax.

Release microphones, timers, listeners, workers, and object URLs when an app closes or the vault locks. Keep long-running or CPU-heavy work out of the render path; the language also compiles .vey workers through Vite.

## 9. Test before you trust it

This test is saved as examples/guide/math.test.vey:

```vey
import assert from "node:assert/strict"
import { test } from "node:test"
import { minutesToSeconds } from "./math"
test("converts a work block", () => {
  assert.equal(minutesToSeconds(25), 1500)
  assert.equal(minutesToSeconds(0), 0)
  assert.throws(() => minutesToSeconds(-1), RangeError)
})
```

Run npm run vey -- test examples/guide to test the example. npm test runs the OS, compiler/toolchain regressions, and the guide’s test. npm run build checks and bundles the OS; npm run lint checks lint rules. Tests should cover incorrect input, edge cases, cleanup, and the intended user outcome.

Use npm run vey -- emit examples/guide/math.vey to see generated JavaScript. Add --ts to inspect TypeScript output. This helps distinguish a syntax issue from a runtime or type error. CLI build emits a source tree, but it does not make a standalone deployment package: runtime imports and other assets still require resolution/bundling. Use npm run build for the Veynor browser application.

## 10. What was improved for feature 77

The development entry now uses a JavaScript bootstrap that imports Vey, avoiding raw .vey source as the browser’s entry script. The Vite plugin uses ESM filesystem imports for resolution, recognizes query-bearing module IDs, and preserves raw/URL asset imports.

Range expressions and emitted counting loops now share input validation and reject non-advancing numeric steps. chunk rejects invalid sizes rather than hanging or silently producing incorrect slices. Type-check runs now use isolated temporary directories and clean them afterward; concurrent checks cannot delete each other’s generated files. Missing TypeScript now fails an explicitly requested type check. Pair iteration now preserves element types, so the guide’s enumerate example passes static checking.

Regression tests cover these changes. The guide examples are checked against the real compiler, and the sample test is included in npm test. This is a hardening pass, not a claim of a finished or formally verified language.

## 11. Current boundaries and next work

Vey currently targets JavaScript and React/DOM. It is not a native kernel language, a hardware driver framework, or a sandbox for untrusted programs. It has garbage collection rather than manual memory management, pointers, or operator overloading. Calling existing backend APIs is possible; native device features still need real platform integration.

The toolchain is young. Debugging support still needs source maps; the Vite plugin currently returns no source map. Type-check diagnostics often refer to generated files under node_modules/.vey-check-* (temporary files are removed after checking). Match is not a full destructuring/exhaustiveness system. The CLI’s multiple-path type-check limitation and standalone build packaging deserve follow-up. Broader parser edge-case testing, live style replacement, and editor tooling are useful next milestones.

When something fails, first check the filename and braces, then run emit and check --ts on its source directory. If a browser page fails, confirm the correct Vite URL and that bootstrap.js imports main.vey. If the build passes but a feature still fails, inspect runtime errors and test the actual user interaction. Build success alone does not prove a microphone, backend, or hardware feature works.
