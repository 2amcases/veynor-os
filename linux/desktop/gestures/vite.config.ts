import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { vey } from '../../../lang/vite.ts';

export default defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  publicDir: false,
  plugins: [vey()],
});
