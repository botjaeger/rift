import { defineConfig } from 'astro/config';
import { base, site } from './base.mjs';

// base.mjs says where the site is served (a custom domain from public/CNAME, else
// https://botjaeger.github.io/rift/). Internal links go through src/lib/url.ts.
export default defineConfig({
  site,
  base: base || '/',
  output: 'static',
  trailingSlash: 'ignore',
  build: { format: 'directory' },
  // The code colours are the terminal's, set as --astro-code-* in src/layouts/Docs.astro.
  markdown: { shikiConfig: { theme: 'css-variables' } },
});
