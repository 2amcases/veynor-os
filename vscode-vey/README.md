# Vey for VS Code

Syntax highlighting, inline syntax errors, and Run / Test / Check / Emit commands for `.vey` files.

## Install (from this repository)

```bash
cd vscode-vey
npx @vscode/vsce package          # makes vey-language-0.1.0.vsix
code --install-extension vey-language-0.1.0.vsix
```

Or, without packaging: copy or symlink this folder to `~/.vscode/extensions/vey-language` and reload VS Code.
To develop the extension itself, open this folder in VS Code and press F5.

## Needs

- Node.js 22.6 or newer (it runs the Vey compiler with Node's TypeScript support).
- The Vey toolchain: the `lang/` folder of this repository. The extension finds `lang/cli.ts` in the
  workspace automatically; set `vey.toolchainPath` if it lives elsewhere.

## Commands

| Command | What it does |
|---|---|
| Vey: Run File (Ctrl/Cmd+Alt+N, or the ▶ in the editor title) | `vey run <file>` in a terminal |
| Vey: Run Tests | `vey test` over the workspace (`*.test.vey`) |
| Vey: Check Workspace | `vey check --ts`: every file parsed, then type-checked with TypeScript |
| Vey: Show Compiled JavaScript | opens the compiled output beside the file |

Syntax errors appear as you open and save files (`vey.checkOnSave`).
