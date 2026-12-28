import { invoke } from '@tauri-apps/api/core';
import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { Guard } from './components/Guard';
import { api } from './lib/api';
import { shell } from './lib/shell';
import './styles/main.css';

/* What goes wrong in the page itself is written to Nyxara's log. */
const complain = (text: string) => void invoke('complain', { text }).catch(() => {});
window.addEventListener('unhandledrejection', (e) => complain(String((e.reason && e.reason.stack) || e.reason)));
window.addEventListener('error', (e) => complain(`${(e.filename || '').split('/').pop()}:${e.lineno}: ${e.message}`));

const root = document.getElementById('root')!;
/* The typeface first, so that no text jumps when it comes; but nobody waits for it longer than a moment. */
const letters = Promise.race([
  Promise.all(['16px Geist', '600 16px Geist', "16px 'Geist Mono'"].map((font) => document.fonts.load(font, 'AñЖő'))).catch(() => {}),
  new Promise((done) => setTimeout(done, 1200)),
]);

Promise.all([api.start().then(() => api('start')), letters]).then(
  ([first]) => {
    flushSync(() =>
      createRoot(root).render(
        <Guard tell={complain}>
          <App first={first} ref={shell} />
        </Guard>,
      ),
    );
    if (first.shop.rows.length) shell.current.on_shop(first.shop);
  },
  (why) => {
    root.textContent = 'Nyxara could not start: ' + why;
  },
);
