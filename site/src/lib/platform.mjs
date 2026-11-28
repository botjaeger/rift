// The visitor's platform from a user-agent string: which download the site offers first, and which
// shortcuts the docs' key tables show. Plain JavaScript so the tests (scripts/platform.test.mjs) can
// import it; Base.astro inlines its source into the first-paint script, so it must stay
// self-contained (no imports, no outer variables).
//
// Windows → 'win'; Android → 'mac' (no Android build: the default); ChromeOS and other Linux / X11
// → 'linux'; iPhone, iPad, Mac and anything unknown → 'mac'.

/** @param {string} ua @returns {'mac' | 'linux' | 'win'} */
export function platformFromUA(ua) {
  if (/Windows/i.test(ua)) return 'win';
  if (/Android/i.test(ua)) return 'mac';
  if (/CrOS|Linux|X11/i.test(ua)) return 'linux';
  return 'mac';
}
