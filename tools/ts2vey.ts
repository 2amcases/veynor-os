// Converts TypeScript / TSX sources to Vey. Used once to move Veynor OS over,
// and handy for any other project: node --experimental-strip-types tools/ts2vey.ts <files or dirs> [--out dir] [--delete]
import ts from 'typescript';
import { readFileSync, writeFileSync, statSync, readdirSync, mkdirSync, unlinkSync } from 'node:fs';
import { join, dirname, resolve, relative } from 'node:path';

const args = process.argv.slice(2);
const flag = (n: string) => { const i = args.indexOf(n); if (i >= 0) { args.splice(i, 1); return true; } return false; };
const del = flag('--delete');
const outIdx = args.indexOf('--out');
const outDir = outIdx >= 0 ? args.splice(outIdx, 2)[1] : null;

function listTs(paths: string[]): string[] {
  const out: string[] = [];
  const walk = (p: string) => {
    const st = statSync(p);
    if (st.isDirectory()) { for (const n of readdirSync(p)) if (n !== 'node_modules' && !n.startsWith('.')) walk(join(p, n)); }
    else if (/\.(ts|tsx)$/.test(p) && !p.endsWith('.d.ts')) out.push(p);
  };
  for (const p of paths) walk(resolve(p));
  return out;
}

class Converter {
  private out: string[] = [];
  private indent = 0;
  private src: ts.SourceFile;
  private text: string;
  private emittedComments = new Set<number>();
  constructor(file: string) {
    this.text = readFileSync(file, 'utf8');
    this.src = ts.createSourceFile(file, this.text, ts.ScriptTarget.Latest, true, file.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  }
  convert(): string {
    for (const s of this.src.statements) this.stmt(s);
    this.trailingComments(this.text.length);
    return this.out.join('\n').replace(/\n{3,}/g, '\n\n') + '\n';
  }
  private line(s: string) { this.out.push(s ? '  '.repeat(this.indent) + s : ''); }
  private fail(node: ts.Node, what: string): never { const { line, character } = this.src.getLineAndCharacterOfPosition(node.getStart()); throw new Error(`${this.src.fileName}:${line + 1}:${character + 1}: cannot convert ${what} (${ts.SyntaxKind[node.kind]})`); }

  // ── comments ────────────────────────────────────────────────────────────
  private comment(raw: string): string[] {
    if (raw.startsWith('//')) return ['# ' + raw.slice(2).replace(/^\s/, '')];
    return raw.split('\n').map((l, i) => i === 0 ? l : l.replace(/^\s+/, ' '));
  }
  private leadingComments(node: ts.Node) {
    const ranges = ts.getLeadingCommentRanges(this.text, node.getFullStart()) ?? [];
    for (const r of ranges) {
      if (this.emittedComments.has(r.pos)) continue;
      this.emittedComments.add(r.pos);
      const before = this.text.slice(0, r.pos);
      if (/\n\s*\n\s*$/.test(before) && this.out.length && this.out[this.out.length - 1] !== '') this.line('');
      for (const l of this.comment(this.text.slice(r.pos, r.end))) this.line(l);
    }
  }
  private trailingComment(node: ts.Node): string {
    const ranges = ts.getTrailingCommentRanges(this.text, node.getEnd()) ?? [];
    const parts: string[] = [];
    for (const r of ranges) { if (this.emittedComments.has(r.pos)) continue; this.emittedComments.add(r.pos); parts.push(this.comment(this.text.slice(r.pos, r.end)).join(' ')); }
    return parts.length ? '  ' + parts.join(' ') : '';
  }
  private trailingComments(end: number) {
    // comments at the very end of a block/file
    const ranges = ts.getLeadingCommentRanges(this.text, end) ?? [];
    for (const r of ranges) { if (this.emittedComments.has(r.pos)) continue; this.emittedComments.add(r.pos); for (const l of this.comment(this.text.slice(r.pos, r.end))) this.line(l); }
  }
  private blankLineBefore(node: ts.Node) {
    const before = this.text.slice(0, node.getFullStart() + 1);
    const m = before.match(/\n[ \t]*\n[ \t]*$/);
    if (m && this.out.length && this.out[this.out.length - 1] !== '') this.line('');
  }

  // ── statements ──────────────────────────────────────────────────────────
  private block(stmts: readonly ts.Statement[], endPos?: number) {
    this.indent++;
    for (const s of stmts) this.stmt(s);
    if (endPos !== undefined) this.trailingCommentsInside(endPos);
    this.indent--;
  }
  private trailingCommentsInside(closeBracePos: number) {
    const ranges = ts.getLeadingCommentRanges(this.text, closeBracePos) ?? [];
    for (const r of ranges) { if (this.emittedComments.has(r.pos)) continue; this.emittedComments.add(r.pos); for (const l of this.comment(this.text.slice(r.pos, r.end))) this.line(l); }
  }
  private blockOf(node: ts.Statement): void {
    if (ts.isBlock(node)) { this.block(node.statements, node.getEnd() - 1); return; }
    this.indent++; this.stmt(node); this.indent--;
  }
  private mods(node: ts.Node): string {
    const m = ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : [];
    const has = (k: ts.SyntaxKind) => m.some(x => x.kind === k);
    return `${has(ts.SyntaxKind.ExportKeyword) ? 'export ' : ''}${has(ts.SyntaxKind.DefaultKeyword) ? 'default ' : ''}${has(ts.SyntaxKind.DeclareKeyword) ? 'declare ' : ''}${has(ts.SyntaxKind.AsyncKeyword) ? 'async ' : ''}`;
  }
  stmt(s: ts.Statement) {
    this.blankLineBefore(s);
    this.leadingComments(s);
    const tail = () => this.trailingComment(s);
    if (ts.isImportDeclaration(s) || ts.isExportDeclaration(s) || ts.isTypeAliasDeclaration(s) || ts.isInterfaceDeclaration(s) || ts.isModuleDeclaration(s) || ts.isEnumDeclaration(s)) {
      // Types, imports and declarations are written the same way in Vey.
      let text = s.getText(this.src).replace(/;\s*$/, '');
      if (ts.isImportDeclaration(s) || ts.isExportDeclaration(s)) text = text.replace(/(['"])(\.[^'"]*)\.tsx?\1/g, '$1$2.vey$1');
      this.line(text + tail());
      return;
    }
    if (ts.isVariableStatement(s)) {
      const decl = s.declarationList;
      const kw = decl.flags & ts.NodeFlags.Const ? 'const' : decl.flags & ts.NodeFlags.Let ? 'let' : 'var';
      const items = decl.declarations.map(d => `${this.pattern(d.name)}${d.exclamationToken ? '!' : ''}${d.type ? `: ${this.type(d.type)}` : ''}${d.initializer ? ` = ${this.expr(d.initializer)}` : ''}`);
      this.line(`${this.mods(s)}${kw} ${items.join(', ')}${tail()}`);
      return;
    }
    if (ts.isFunctionDeclaration(s)) {
      if (!s.body) { this.line(`${this.mods(s)}declare fn ${s.name?.text ?? ''}${this.typeParams(s)}(${this.params(s.parameters)})${s.type ? `: ${this.type(s.type)}` : ''}`); return; }
      this.line(`${this.mods(s)}fn ${s.asteriskToken ? '*' : ''}${s.name?.text ?? ''}${this.typeParams(s)}(${this.params(s.parameters)})${s.type ? `: ${this.type(s.type)}` : ''} {${tail()}`);
      this.block(s.body.statements, s.body.getEnd() - 1); this.line('}');
      return;
    }
    if (ts.isClassDeclaration(s)) { this.classDecl(s, this.mods(s)); return; }
    if (ts.isExportAssignment(s)) { this.line(`export ${s.isExportEquals ? '= ' : 'default '}${this.expr(s.expression)}${tail()}`); return; }
    if (ts.isExpressionStatement(s)) { let e = this.expr(s.expression); if (/^[{(]/.test(e) && ts.isObjectLiteralExpression(s.expression)) e = `(${e})`; this.line(`${e}${tail()}`); return; }
    if (ts.isReturnStatement(s)) { this.line(`return${s.expression ? ` ${this.expr(s.expression)}` : ''}${tail()}`); return; }
    if (ts.isThrowStatement(s)) { this.line(`throw ${this.expr(s.expression)}${tail()}`); return; }
    if (ts.isBreakStatement(s)) { this.line(`break${s.label ? ` ${s.label.text}` : ''}${tail()}`); return; }
    if (ts.isContinueStatement(s)) { this.line(`continue${s.label ? ` ${s.label.text}` : ''}${tail()}`); return; }
    if (ts.isEmptyStatement(s)) return;
    if (ts.isBlock(s)) { this.line('{'); this.block(s.statements, s.getEnd() - 1); this.line('}'); return; }
    if (ts.isLabeledStatement(s)) { this.line(`${s.label.text}:`); this.stmt(s.statement); return; }
    if (ts.isIfStatement(s)) {
      let node: ts.IfStatement | undefined = s; let first = true;
      while (node) {
        this.line(`${first ? 'if' : '} elif'} ${this.cond(node.expression)} {${first ? tail() : ''}`);
        this.blockOf(node.thenStatement);
        first = false;
        if (node.elseStatement && ts.isIfStatement(node.elseStatement)) { node = node.elseStatement; continue; }
        if (node.elseStatement) { this.line('} else {'); this.blockOf(node.elseStatement); }
        node = undefined;
      }
      this.line('}');
      return;
    }
    if (ts.isForOfStatement(s)) {
      const decl = s.initializer;
      const name = ts.isVariableDeclarationList(decl) ? this.pattern(decl.declarations[0].name) : this.expr(decl as ts.Expression);
      const kw = ts.isVariableDeclarationList(decl) && decl.flags & ts.NodeFlags.Let ? 'let ' : '';
      this.line(`for${s.awaitModifier ? ' await' : ''} ${kw}${name} in ${this.cond(s.expression)} {${tail()}`);
      this.blockOf(s.statement); this.line('}');
      return;
    }
    if (ts.isForInStatement(s)) {
      const decl = s.initializer;
      const name = ts.isVariableDeclarationList(decl) ? `${decl.flags & ts.NodeFlags.Const ? 'const' : 'let'} ${this.pattern(decl.declarations[0].name)}` : this.expr(decl as ts.Expression);
      this.line(`for (${name} in ${this.expr(s.expression)}) {${tail()}`);
      this.blockOf(s.statement); this.line('}');
      return;
    }
    if (ts.isForStatement(s)) {
      let init = '';
      if (s.initializer) {
        if (ts.isVariableDeclarationList(s.initializer)) { const kw = s.initializer.flags & ts.NodeFlags.Const ? 'const' : 'let'; init = `${kw} ${s.initializer.declarations.map(d => `${this.pattern(d.name)}${d.type ? `: ${this.type(d.type)}` : ''}${d.initializer ? ` = ${this.expr(d.initializer)}` : ''}`).join(', ')}`; }
        else init = this.expr(s.initializer);
      }
      this.line(`for (${init}; ${s.condition ? this.expr(s.condition) : ''}; ${s.incrementor ? this.expr(s.incrementor) : ''}) {${tail()}`);
      this.blockOf(s.statement); this.line('}');
      return;
    }
    if (ts.isWhileStatement(s)) { this.line(`while ${this.cond(s.expression)} {${tail()}`); this.blockOf(s.statement); this.line('}'); return; }
    if (ts.isDoStatement(s)) { this.line(`do {${tail()}`); this.blockOf(s.statement); this.line(`} while ${this.cond(s.expression)}`); return; }
    if (ts.isSwitchStatement(s)) {
      this.line(`switch ${this.cond(s.expression)} {${tail()}`);
      this.indent++;
      for (const c of s.caseBlock.clauses) {
        this.leadingComments(c);
        this.line(ts.isCaseClause(c) ? `case ${this.expr(c.expression)}:${this.trailingComment(c.expression)}` : 'default:');
        this.block(c.statements);
      }
      this.indent--;
      this.line('}');
      return;
    }
    if (ts.isTryStatement(s)) {
      this.line(`try {${tail()}`); this.block(s.tryBlock.statements, s.tryBlock.getEnd() - 1);
      if (s.catchClause) { this.line(`} catch${s.catchClause.variableDeclaration ? ` (${this.pattern(s.catchClause.variableDeclaration.name)}${s.catchClause.variableDeclaration.type ? `: ${this.type(s.catchClause.variableDeclaration.type)}` : ''})` : ''} {`); this.block(s.catchClause.block.statements, s.catchClause.block.getEnd() - 1); }
      if (s.finallyBlock) { this.line('} finally {'); this.block(s.finallyBlock.statements, s.finallyBlock.getEnd() - 1); }
      this.line('}');
      return;
    }
    this.fail(s, 'statement');
  }
  private classDecl(c: ts.ClassDeclaration | ts.ClassExpression, prefix: string, inline = false): string | void {
    const heritage = (c.heritageClauses ?? []).map(h => `${h.token === ts.SyntaxKind.ExtendsKeyword ? 'extends' : 'implements'} ${h.types.map(t => t.getText(this.src)).join(', ')}`).join(' ');
    const head = `${prefix}class${c.name ? ` ${c.name.text}` : ''}${c.typeParameters ? `<${c.typeParameters.map(t => t.getText(this.src)).join(', ')}>` : ''}${heritage ? ` ${heritage}` : ''} {`;
    const saved = this.out; if (inline) this.out = [];
    this.line(head);
    this.indent++;
    for (const m of c.members) {
      this.leadingComments(m);
      const mm = ts.canHaveModifiers(m) ? (ts.getModifiers(m) ?? []).map(x => x.getText(this.src)).filter(x => x !== 'declare').join(' ') : '';
      const pre = mm ? mm + ' ' : '';
      if (ts.isPropertyDeclaration(m)) { this.line(`${pre}${this.propName(m.name)}${m.questionToken ? '?' : ''}${m.exclamationToken ? '!' : ''}${m.type ? `: ${this.type(m.type)}` : ''}${m.initializer ? ` = ${this.expr(m.initializer)}` : ''}`); continue; }
      if (ts.isConstructorDeclaration(m)) { this.line(`${pre}init(${this.params(m.parameters)}) {`); if (m.body) this.block(m.body.statements, m.body.getEnd() - 1); this.line('}'); continue; }
      if (ts.isMethodDeclaration(m) || ts.isGetAccessor(m) || ts.isSetAccessor(m)) {
        const kind = ts.isGetAccessor(m) ? 'get ' : ts.isSetAccessor(m) ? 'set ' : '';
        this.line(`${pre}${kind}${m.asteriskToken ? '*' : ''}${this.propName(m.name)}${this.typeParams(m)}(${this.params(m.parameters)})${m.type ? `: ${this.type(m.type)}` : ''}${m.body ? ' {' : ''}`);
        if (m.body) { this.block(m.body.statements, m.body.getEnd() - 1); this.line('}'); }
        continue;
      }
      if (ts.isClassStaticBlockDeclaration(m)) { this.line('static {'); this.block(m.body.statements); this.line('}'); continue; }
      if (ts.isIndexSignatureDeclaration(m)) { this.line(m.getText(this.src)); continue; }
      this.fail(m, 'class member');
    }
    this.indent--;
    this.line('}');
    if (inline) { const lines = this.out; this.out = saved; return lines.join('\n'); }
  }

  // ── pieces ──────────────────────────────────────────────────────────────
  private type(t: ts.TypeNode): string { return t.getText(this.src).replace(/\s*\n\s*/g, ' '); }
  private typeParams(n: { typeParameters?: ts.NodeArray<ts.TypeParameterDeclaration> }): string { return n.typeParameters ? `<${n.typeParameters.map(t => t.getText(this.src)).join(', ')}>` : ''; }
  private params(ps: ts.NodeArray<ts.ParameterDeclaration>): string {
    return ps.map(p => `${(ts.getModifiers(p) ?? []).map(m => m.getText(this.src) + ' ').join('')}${p.dotDotDotToken ? '...' : ''}${this.pattern(p.name)}${p.questionToken ? '?' : ''}${p.type ? `: ${this.type(p.type)}` : ''}${p.initializer ? ` = ${this.expr(p.initializer)}` : ''}`).join(', ');
  }
  private propName(n: ts.PropertyName): string {
    if (ts.isComputedPropertyName(n)) return `[${this.expr(n.expression)}]`;
    if (ts.isPrivateIdentifier(n)) return n.text.slice(1);
    return n.getText(this.src);
  }
  private pattern(n: ts.BindingName): string {
    if (ts.isIdentifier(n)) return n.text;
    if (ts.isObjectBindingPattern(n)) return `{ ${n.elements.map(e => `${e.dotDotDotToken ? '...' : ''}${e.propertyName ? `${this.propName(e.propertyName)}: ` : ''}${this.pattern(e.name)}${e.initializer ? ` = ${this.expr(e.initializer)}` : ''}`).join(', ')} }`;
    return `[${n.elements.map(e => ts.isOmittedExpression(e) ? '' : `${e.dotDotDotToken ? '...' : ''}${e.propertyName ? `${this.propName(e.propertyName)}: ` : ''}${this.pattern(e.name)}${e.initializer ? ` = ${this.expr(e.initializer)}` : ''}`).join(', ')}]`;
  }
  /** Conditions: an object literal at the start would read as a block, so wrap it. */
  private cond(e: ts.Expression): string { const t = this.expr(e); return ts.isObjectLiteralExpression(e) ? `(${t})` : t; }

  // ── expressions ─────────────────────────────────────────────────────────
  private fnBody(body: ts.ConciseBody): string {
    if (ts.isBlock(body)) {
      const saved = this.out; this.out = [];
      const indent = this.indent; this.indent++;
      for (const s of body.statements) this.stmt(s);
      this.trailingCommentsInside(body.getEnd() - 1);
      this.indent = indent;
      const lines = this.out; this.out = saved;
      return `{\n${lines.join('\n')}\n${'  '.repeat(indent)}}`;
    }
    const t = this.expr(body);
    return ts.isObjectLiteralExpression(body) ? `(${t})` : t;
  }
  expr(e: ts.Expression): string {
    if (ts.isStringLiteral(e)) return e.getText(this.src).replace(/^(['"])(\.[^'"]*)\.tsx?\1$/, '$1$2.vey$1');
    if (ts.isNumericLiteral(e) || ts.isNoSubstitutionTemplateLiteral(e) || ts.isRegularExpressionLiteral(e) || ts.isBigIntLiteral(e)) return e.getText(this.src);
    if (ts.isIdentifier(e)) return e.text;
    if (ts.isPrivateIdentifier(e)) return e.text.slice(1);
    if (e.kind === ts.SyntaxKind.ThisKeyword) return 'this';
    if (e.kind === ts.SyntaxKind.SuperKeyword) return 'super';
    if (e.kind === ts.SyntaxKind.NullKeyword) return 'null';
    if (e.kind === ts.SyntaxKind.TrueKeyword) return 'true';
    if (e.kind === ts.SyntaxKind.FalseKeyword) return 'false';
    if (ts.isTemplateExpression(e)) return `\`${e.head.text.replace(/\\/g, '\\\\').replace(/`/g, '\\`').replace(/\$\{/g, '\\${')}${e.templateSpans.map(s => `\${${this.expr(s.expression)}}${s.literal.text.replace(/\\/g, '\\\\').replace(/`/g, '\\`').replace(/\$\{/g, '\\${')}`).join('')}\``;
    if (ts.isTaggedTemplateExpression(e)) return `${this.expr(e.tag)}${this.expr(e.template as ts.Expression)}`;
    if (ts.isParenthesizedExpression(e)) return `(${this.expr(e.expression)})`;
    if (ts.isArrayLiteralExpression(e)) return `[${e.elements.map(x => ts.isOmittedExpression(x) ? '' : this.expr(x)).join(', ')}]`;
    if (ts.isObjectLiteralExpression(e)) {
      if (!e.properties.length) return '{}';
      const multi = e.getText(this.src).includes('\n') && e.properties.length > 1;
      if (multi) this.indent++;
      const props = e.properties.map(p => {
        if (ts.isPropertyAssignment(p)) return `${this.propName(p.name)}: ${this.expr(p.initializer)}`;
        if (ts.isShorthandPropertyAssignment(p)) return p.name.text;
        if (ts.isSpreadAssignment(p)) return `...${this.expr(p.expression)}`;
        if (ts.isMethodDeclaration(p) || ts.isGetAccessor(p) || ts.isSetAccessor(p)) {
          const kind = ts.isGetAccessor(p) ? 'get ' : ts.isSetAccessor(p) ? 'set ' : '';
          const mods = (ts.getModifiers(p) ?? []).some(m => m.kind === ts.SyntaxKind.AsyncKeyword) ? 'async ' : '';
          return `${mods}${kind}${p.asteriskToken ? '*' : ''}${this.propName(p.name)}${this.typeParams(p)}(${this.params(p.parameters)})${p.type ? `: ${this.type(p.type)}` : ''} ${this.fnBody(p.body!)}`;
        }
        return this.fail(p, 'object property');
      });
      if (multi) { const pad = '  '.repeat(this.indent); this.indent--; return `{\n${props.map(x => pad + x).join(',\n')},\n${'  '.repeat(this.indent)}}`; }
      return `{ ${props.join(', ')} }`;
    }
    if (ts.isArrowFunction(e)) {
      const isAsync = (ts.getModifiers(e) ?? []).some(m => m.kind === ts.SyntaxKind.AsyncKeyword);
      const simple = e.parameters.length === 1 && ts.isIdentifier(e.parameters[0].name) && !e.parameters[0].type && !e.parameters[0].initializer && !e.parameters[0].dotDotDotToken && !e.typeParameters && !e.type;
      if (e.typeParameters) return `${isAsync ? 'async ' : ''}fn${this.typeParams(e)}(${this.params(e.parameters)})${e.type ? `: ${this.type(e.type)}` : ''} => ${this.fnBody(e.body)}`;
      return `${isAsync ? 'async ' : ''}${simple ? (e.parameters[0].name as ts.Identifier).text : `(${this.params(e.parameters)})${e.type ? `: ${this.type(e.type)}` : ''}`} => ${this.fnBody(e.body)}`;
    }
    if (ts.isFunctionExpression(e)) {
      const isAsync = (ts.getModifiers(e) ?? []).some(m => m.kind === ts.SyntaxKind.AsyncKeyword);
      return `${isAsync ? 'async ' : ''}fn ${e.asteriskToken ? '*' : ''}${e.name?.text ?? ''}${this.typeParams(e)}(${this.params(e.parameters)})${e.type ? `: ${this.type(e.type)}` : ''} ${this.fnBody(e.body)}`;
    }
    if (ts.isClassExpression(e)) return this.classDecl(e, '', true) as string;
    if (ts.isPrefixUnaryExpression(e)) {
      const op = ts.tokenToString(e.operator)!;
      const arg = this.expr(e.operand);
      if (op === '!') return ts.isPrefixUnaryExpression(e.operand) && e.operand.operator === ts.SyntaxKind.ExclamationToken ? `!!${this.expr(e.operand.operand)}` : `not ${arg}`;
      return `${op}${arg}`;
    }
    if (ts.isPostfixUnaryExpression(e)) return `${this.expr(e.operand)}${ts.tokenToString(e.operator)}`;
    if (ts.isTypeOfExpression(e)) return `typeof ${this.expr(e.expression)}`;
    if (ts.isVoidExpression(e)) return `void ${this.expr(e.expression)}`;
    if (ts.isDeleteExpression(e)) return `delete ${this.expr(e.expression)}`;
    if (ts.isAwaitExpression(e)) return `await ${this.expr(e.expression)}`;
    if (ts.isYieldExpression(e)) return `yield${e.asteriskToken ? '*' : ''}${e.expression ? ` ${this.expr(e.expression)}` : ''}`;
    if (ts.isSpreadElement(e)) return `...${this.expr(e.expression)}`;
    if (ts.isBinaryExpression(e)) {
      const op = e.operatorToken.getText(this.src);
      const l = this.expr(e.left), r = this.expr(e.right);
      const isNullish = (x: ts.Expression) => x.kind === ts.SyntaxKind.NullKeyword || (ts.isIdentifier(x) && x.text === 'undefined');
      if (op === '==' && (isNullish(e.right) || isNullish(e.left))) { const v = isNullish(e.right) ? l : r; return `(${v} == null or ${v} == undefined)`; }
      if (op === '!=' && (isNullish(e.right) || isNullish(e.left))) { const v = isNullish(e.right) ? l : r; return `(${v} != null and ${v} != undefined)`; }
      if (op === '==' || op === '!=') return `${l} ${op} ${r}`; // loose equality on non-null values: Vey == is strict
      const map: Record<string, string> = { '===': '==', '!==': '!=', '&&': 'and', '||': 'or' };
      if (op === ',') return `${l}, ${r}`;
      return `${l} ${map[op] ?? op} ${r}`;
    }
    if (ts.isConditionalExpression(e)) return `${this.expr(e.condition)} ? ${this.expr(e.whenTrue)} : ${this.expr(e.whenFalse)}`;
    if (ts.isCallExpression(e)) {
      const typeArgs = e.typeArguments ? `<${e.typeArguments.map(t => this.type(t)).join(', ')}>` : '';
      return `${this.expr(e.expression)}${e.questionDotToken ? '?.' : ''}${typeArgs}(${e.arguments.map(a => this.expr(a)).join(', ')})`;
    }
    if (ts.isNewExpression(e)) { const typeArgs = e.typeArguments ? `<${e.typeArguments.map(t => this.type(t)).join(', ')}>` : ''; return `new ${this.expr(e.expression)}${typeArgs}(${(e.arguments ?? []).map(a => this.expr(a)).join(', ')})`; }
    if (ts.isPropertyAccessExpression(e)) return `${this.expr(e.expression)}${e.questionDotToken ? '?.' : '.'}${e.name.text}`;
    if (ts.isElementAccessExpression(e)) return `${this.expr(e.expression)}${e.questionDotToken ? '?.' : ''}[${this.expr(e.argumentExpression)}]`;
    if (ts.isNonNullExpression(e)) return `${this.expr(e.expression)}!`;
    if (ts.isAsExpression(e)) return `${this.expr(e.expression)} as ${this.type(e.type)}`;
    if (ts.isSatisfiesExpression(e)) return `${this.expr(e.expression)} satisfies ${this.type(e.type)}`;
    if (ts.isTypeAssertionExpression(e)) return `${this.expr(e.expression)} as ${this.type(e.type)}`;
    if (ts.isMetaProperty(e)) return `${ts.tokenToString(e.keywordToken)}.${e.name.text}`;
    if (ts.isCommaListExpression(e)) return e.elements.map(x => this.expr(x)).join(', ');
    if (ts.isOmittedExpression(e)) return '';
    if (ts.isJsxElement(e) || ts.isJsxSelfClosingElement(e) || ts.isJsxFragment(e)) return this.jsx(e);
    if (e.kind === ts.SyntaxKind.ImportKeyword) return 'import';
    this.fail(e, 'expression');
  }
  private jsxAttrs(attrs: ts.JsxAttributes): string {
    return attrs.properties.map(a => {
      if (ts.isJsxSpreadAttribute(a)) return ` {...${this.expr(a.expression)}}`;
      const name = a.name.getText(this.src);
      if (!a.initializer) return ` ${name}`;
      if (ts.isStringLiteral(a.initializer)) return ` ${name}=${a.initializer.getText(this.src)}`;
      if (ts.isJsxExpression(a.initializer)) return ` ${name}={${a.initializer.expression ? this.expr(a.initializer.expression) : ''}}`;
      return ` ${name}=${this.jsx(a.initializer)}`;
    }).join('');
  }
  private jsx(e: ts.JsxElement | ts.JsxSelfClosingElement | ts.JsxFragment): string {
    if (ts.isJsxSelfClosingElement(e)) return `<${e.tagName.getText(this.src)}${this.jsxAttrs(e.attributes)} />`;
    const open = ts.isJsxFragment(e) ? '<>' : `<${e.openingElement.tagName.getText(this.src)}${this.jsxAttrs(e.openingElement.attributes)}>`;
    const close = ts.isJsxFragment(e) ? '</>' : `</${e.closingElement.tagName.getText(this.src)}>`;
    // Views that spanned several lines in the source keep one child per line.
    const multi = e.getText(this.src).includes('\n') && e.children.filter(c => !(ts.isJsxText(c) && c.containsOnlyTriviaWhiteSpaces)).length > 1;
    if (multi) this.indent++;
    const children = e.children.map(c => {
      if (ts.isJsxText(c)) { const t = c.getText(this.src); return multi ? t.split('\n').map(l => l.trim()).filter(Boolean).join(' ') : t; }
      if (ts.isJsxExpression(c)) { const comments = ts.getLeadingCommentRanges(this.text, c.getStart() + 1) ?? []; const cm = comments.map(r => this.text.slice(r.pos, r.end)).join(' '); return `{${cm}${c.dotDotDotToken ? '...' : ''}${c.expression ? this.expr(c.expression) : ''}}`; }
      return this.jsx(c as ts.JsxElement);
    }).filter(x => x !== '');
    if (!multi) return `${open}${children.join('')}${close}`;
    const pad = '  '.repeat(this.indent); this.indent--;
    return `${open}\n${children.map(x => pad + x).join('\n')}\n${'  '.repeat(this.indent)}${close}`;
  }
}

const files = listTs(args);
let failed = 0;
for (const file of files) {
  try {
    const vey = new Converter(file).convert();
    const target = (outDir ? join(outDir, relative(process.cwd(), file)) : file).replace(/\.tsx?$/, '.vey');
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, vey);
    if (del) unlinkSync(file);
  } catch (err) { failed++; console.error((err as Error).message); }
}
console.log(`${failed ? '✗' : '✓'} converted ${files.length - failed}/${files.length} files${outDir ? ` into ${outDir}` : ''}`);
process.exit(failed ? 1 : 0);
