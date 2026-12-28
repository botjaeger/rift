// Fails the build when a built page links to a root-relative path outside the site's base path
// (an href or src written as '/docs/' instead of through src/lib/url.ts): under the project site
// https://botjaeger.github.io/rift/ such a link is a 404. Also fails on an internal link to a page
// or file the build did not produce, or to a #heading its page does not have.
import { fileURLToPath } from 'node:url';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { base } from '../base.mjs';

const dist = fileURLToPath(new URL('../dist/', import.meta.url));

const pages = [];
const walk = (dir) => {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p);
    else if (name.endsWith('.html')) pages.push(p);
  }
};
walk(dist);

const bad = [];
const ids = new Map();
const hasId = (file, id) => {
  if (!ids.has(file)) ids.set(file, new Set([...readFileSync(file, 'utf8').matchAll(/\sid="([^"]+)"/g)].map((m) => m[1])));
  return ids.get(file).has(id);
};
for (const page of pages) {
  const html = readFileSync(page, 'utf8');
  for (const [, attr, value] of html.matchAll(/\s(href|src|srcset|action)="((?:\/|#)[^"]*)"/g)) {
    if (value.startsWith('//')) continue;
    const hash = decodeURIComponent(value.split('#')[1] ?? '').split(':~:')[0];
    if (value.startsWith('#')) {
      if (hash && !hasId(page, hash)) bad.push(`${page.slice(dist.length)}: ${attr}="${value}" has no such heading`);
      continue;
    }
    const where = `${page.slice(dist.length)}: ${attr}="${value}"`;
    if (base && value !== base && !value.startsWith(`${base}/`)) {
      bad.push(`${where} is outside ${base}/`);
      continue;
    }
    const path = decodeURI(value.slice(base.length).split(/[?#]/)[0]) || '/';
    const file = join(dist, path);
    const found = path.endsWith('/') ? existsSync(join(file, 'index.html')) : existsSync(file) || existsSync(join(file, 'index.html'));
    if (!found) bad.push(`${where} points at nothing in the build`);
    else if (hash && !hasId(path.endsWith('/') ? join(file, 'index.html') : file, hash)) bad.push(`${where} has no such heading`);
  }
}

if (bad.length) {
  console.error(`check-links: ${bad.length} broken link(s)\n  ${bad.join('\n  ')}`);
  process.exit(1);
}
console.log(`check-links: ${pages.length} pages, every internal link resolves under ${base || '/'}`);
