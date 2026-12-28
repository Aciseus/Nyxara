import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { cpSync } from 'node:fs';
import { defineConfig, type Plugin } from 'vite';

/* What the page shows of the assets folder. It has the same address in the built page: assets/icons/folder.png. The rest of that folder is
   for the program itself. */
const SHOWN = ['art', 'fonts', 'icons', 'logo.png', 'discord.png', 'github.png'];
const assets: Plugin = {
  name: 'nyxara-assets',
  writeBundle: ({ dir }) => SHOWN.forEach((name) => cpSync(`assets/${name}`, `${dir}/assets/${name}`, { recursive: true })),
};

export default defineConfig({
  plugins: [react(), tailwindcss(), assets],
  publicDir: false,
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/crates/**'] } },
  build: {
    target: 'chrome120',
    chunkSizeWarningLimit: 1200,
    rollupOptions: {
      output: {
        assetFileNames: ({ originalFileNames: [from] }) => (from?.startsWith('assets/') ? from : 'assets/[name]-[hash][extname]'),
      },
    },
  },
});
