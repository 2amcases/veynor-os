// Vey for VS Code: diagnostics from `vey check --json`, plus Run / Test / Check / Emit commands.
const vscode = require('vscode');
const path = require('path');
const fs = require('fs');
const { execFile } = require('child_process');

function toolchain() {
  const cfg = vscode.workspace.getConfiguration('vey');
  const explicit = cfg.get('toolchainPath');
  const folders = (vscode.workspace.workspaceFolders ?? []).map(f => f.uri.fsPath);
  const candidates = [explicit, ...folders.flatMap(f => [path.join(f, 'lang'), path.join(f, 'node_modules', 'vey', 'lang')])].filter(Boolean);
  for (const c of candidates) if (fs.existsSync(path.join(c, 'cli.ts'))) return path.join(c, 'cli.ts');
  return null;
}
const nodeArgs = (cli, ...rest) => ['--experimental-strip-types', '--no-warnings', cli, ...rest];

function activate(context) {
  const diagnostics = vscode.languages.createDiagnosticCollection('vey');
  context.subscriptions.push(diagnostics);
  const output = vscode.window.createOutputChannel('Vey');

  const check = doc => {
    if (doc.languageId !== 'vey' || !vscode.workspace.getConfiguration('vey').get('checkOnSave')) return;
    const cli = toolchain();
    if (!cli) return;
    const node = vscode.workspace.getConfiguration('vey').get('nodePath') || 'node';
    execFile(node, nodeArgs(cli, 'check', doc.uri.fsPath, '--json'), { cwd: path.dirname(cli) }, (err, stdout) => {
      try {
        const report = JSON.parse(stdout.trim().split('\n').pop());
        diagnostics.set(doc.uri, (report.problems ?? []).map(p => {
          const range = new vscode.Range(p.line - 1, Math.max(0, p.col - 1), p.line - 1, Math.max(0, p.col - 1) + 1);
          return new vscode.Diagnostic(range, p.message, vscode.DiagnosticSeverity.Error);
        }));
      } catch { if (err) output.appendLine(String(err)); }
    });
  };
  context.subscriptions.push(vscode.workspace.onDidOpenTextDocument(check), vscode.workspace.onDidSaveTextDocument(check));
  vscode.workspace.textDocuments.forEach(check);

  const terminalRun = (title, args) => {
    const cli = toolchain();
    if (!cli) { vscode.window.showErrorMessage('Vey toolchain not found. Set "vey.toolchainPath" to the folder containing cli.ts.'); return; }
    const node = vscode.workspace.getConfiguration('vey').get('nodePath') || 'node';
    const term = vscode.window.terminals.find(t => t.name === title) ?? vscode.window.createTerminal(title);
    term.show(true);
    term.sendText(`${JSON.stringify(node)} ${nodeArgs(cli, ...args).map(a => /[\s"]/.test(a) ? JSON.stringify(a) : a).join(' ')}`);
  };
  context.subscriptions.push(
    vscode.commands.registerCommand('vey.run', () => { const doc = vscode.window.activeTextEditor?.document; if (!doc) return; doc.save().then(() => terminalRun('Vey', ['run', doc.uri.fsPath])); }),
    vscode.commands.registerCommand('vey.test', () => { const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? '.'; terminalRun('Vey tests', ['test', folder]); }),
    vscode.commands.registerCommand('vey.check', () => { const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? '.'; terminalRun('Vey', ['check', folder, '--ts']); }),
    vscode.commands.registerCommand('vey.emit', async () => {
      const doc = vscode.window.activeTextEditor?.document; const cli = toolchain();
      if (!doc || !cli) return;
      const node = vscode.workspace.getConfiguration('vey').get('nodePath') || 'node';
      execFile(node, nodeArgs(cli, 'emit', doc.uri.fsPath), async (err, stdout, stderr) => {
        if (err) { vscode.window.showErrorMessage(stderr || String(err)); return; }
        const js = await vscode.workspace.openTextDocument({ language: 'javascript', content: stdout });
        vscode.window.showTextDocument(js, vscode.ViewColumn.Beside, true);
      });
    }),
  );
}
function deactivate() {}
module.exports = { activate, deactivate };
