/* Writes every library that Nyxara.exe holds, with its licence: assets/THIRD_PARTY_NOTICES.txt for the program, THIRD_PARTY_NOTICES.md to
   read. Run it after a library was added, removed or updated: npm run notices */
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const TARGET = 'x86_64-pc-windows-msvc';
const read = (path) => readFileSync(path, 'utf8').replace(/\r/g, '').trim();
const cargo = (...words) => execFileSync('cargo', words, { encoding: 'utf8', maxBuffer: 1 << 28 });

/* Crates that end up in the program; those that only help to build it do not. */
const used = new Set(
  cargo('tree', '--locked', '--package', 'nyxara', '--edges', 'normal', '--target', TARGET, '--prefix', 'none', '--format', '{p}')
    .split('\n')
    .map((line) => line.trim().replace(/ \(.*/, ''))
    .filter(Boolean),
);
const crates = JSON.parse(cargo('metadata', '--locked', '--format-version', '1', '--filter-platform', TARGET))
  .packages.filter((one) => used.has(`${one.name} v${one.version}`) && !/^(nyxara|webview2-com)/.test(one.name)) // the second one is in notices.txt
  .map((one) => ({
    name: one.name,
    version: one.version,
    licence: one.license || 'see below',
    source: one.repository || `https://crates.io/crates/${one.name}`,
    folder: dirname(one.manifest_path),
  }));

/* What the page holds. Vite and Tailwind CSS build it; of the second, some of its own styles are in the page. */
const page = ['react', 'react-dom', 'scheduler', 'lenis', '@tauri-apps/api', 'tailwindcss'].map((name) => {
  const folder = join('node_modules', name),
    about = JSON.parse(read(join(folder, 'package.json')));
  return {
    name,
    version: about.version,
    licence: about.license,
    source: String((about.repository && about.repository.url) || about.repository || about.homepage).replace(/^git\+|\.git$/g, ''),
    folder,
  };
});

/* Licences in the folder of a library, and in one below it, such as the C++ code that a crate brings. */
const isLicence = (name) =>
  /^(licen[cs]e|copying|copyright|notice|unlicense|third[-_]?party)/i.test(name) && !/\.(rs|py|js|html)$/i.test(name);
const texts = (folder, deep = 0) =>
  readdirSync(folder, { withFileTypes: true }).flatMap((one) => {
    const path = join(folder, one.name);
    if (one.isFile()) return isLicence(one.name) ? [read(path)] : [];
    if (deep > 2 || !one.isDirectory() || /^(tests?|benches|examples|node_modules|target|\.git)$/.test(one.name)) return [];
    return /^licen[cs]es?$/i.test(one.name) && deep === 0 ? readdirSync(path).map((name) => read(join(path, name))) : texts(path, deep + 1);
  });

const own = read('src-tauri/notices.txt').split(/\n(?==== )/);
const groups = new Map(),
  without = [];
for (const one of [...page, ...crates]) {
  let found = [...new Set(texts(one.folder))].filter((text) => text.length > 150);
  /* Of a choice between licences, one is enough; the shorter ones name whom to thank. */
  if (/\bOR\b|\//.test(one.licence) && !/\bAND\b/.test(one.licence)) {
    const short = found.filter((text) => !/Apache License/.test(text));
    if (short.length) found = short;
  }
  if (!found.length) {
    without.push(one);
    continue;
  }
  const key = found.join('\n\n----------\n\n');
  groups.set(key, [...(groups.get(key) || []), one]);
}
const line = (one) => `${one.name} (${one.version})  ${one.licence}\n  ${one.source}`;
const parts = [...groups].map(([text, all]) => ({ all, text })).sort((a, b) => a.all[0].name.localeCompare(b.all[0].name));
if (without.length)
  parts.push({
    all: without,
    text: 'These come without a file for their licence. Its name is above, and its text is in this file, with a library of the same authors, or at the address.',
  });
const bar = '='.repeat(80);
const blocks = [
  ...own.slice(1).map((part) => part.replace(/^=== /, '').trim()),
  ...parts.map((part) => `${part.all.map(line).join('\n')}\n\n${part.text}`),
];
writeFileSync('assets/THIRD_PARTY_NOTICES.txt', [own[0].trim(), ...blocks.map((block) => `${bar}\n${block}`)].join('\n\n') + '\n');

/* The same as a page: the libraries, their addresses and the licence in a box. */
const chapter = (block) => {
  const end = `${block}\n\n`.indexOf('\n\n'),
    lines = block
      .slice(0, end)
      .split('\n')
      .map((one) => one.trim()),
    names = lines.filter((one) => !/^https?:/.test(one)).map((one) => one.replace('  ', ' — ')),
    title = names.length > 1 ? `${names[0].split(' — ')[0]} and ${names.length - 1} more` : names[0],
    text = block.slice(end).replace(/^\n+|\n+$/g, '');
  return [
    `## ${title}`,
    names.length > 1 && names.map((one) => `- ${one}`).join('\n'),
    lines
      .filter((one) => /^https?:/.test(one))
      .map((one) => `<${one}>`)
      .join('\n'),
    text && `\`\`\`\`\`text\n${text}\n\`\`\`\`\``,
  ]
    .filter(Boolean)
    .join('\n\n');
};
const about = own[0]
  .replace('THIRD-PARTY SOFTWARE IN NYXARA', '')
  .replace('This file is written by', 'The program has the same list. Both are written by')
  .trim();
const logo = '<img src="logo.png" width="36" height="36" align="absmiddle" alt="Nyxara Logo" />';
const readable = [`# ${logo} Third Party Software In Nyxara`, about, ...blocks.map(chapter)].join('\n\n') + '\n';
for (const file of ['docs/THIRD_PARTY_NOTICES.md', 'THIRD_PARTY_NOTICES.md']) if (existsSync(file)) writeFileSync(file, readable);
console.log(`${page.length + crates.length} libraries, ${without.length} without a file: ${without.map((one) => one.name).join(', ')}`);
