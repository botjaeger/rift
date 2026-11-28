import { test } from 'node:test';
import assert from 'node:assert/strict';
import { platformFromUA } from '../src/lib/platform.mjs';

const UA = {
  mac: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15',
  windows: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
  linux: 'Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0',
  wayland: 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
  android: 'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36',
  chromeos: 'Mozilla/5.0 (X11; CrOS x86_64 15917.71.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36',
  iphone: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1',
  ipad: 'Mozilla/5.0 (iPad; CPU OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1',
  ipadDesktop: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15',
};

test('macOS is mac', () => assert.equal(platformFromUA(UA.mac), 'mac'));
test('Windows is win', () => assert.equal(platformFromUA(UA.windows), 'win'));
test('Linux and X11 are linux', () => {
  assert.equal(platformFromUA(UA.linux), 'linux');
  assert.equal(platformFromUA(UA.wayland), 'linux');
});
test('Android falls back to mac (its UA says Linux)', () => assert.equal(platformFromUA(UA.android), 'mac'));
test('ChromeOS is linux', () => assert.equal(platformFromUA(UA.chromeos), 'linux'));
test('iPhone and iPad are mac', () => {
  assert.equal(platformFromUA(UA.iphone), 'mac');
  assert.equal(platformFromUA(UA.ipad), 'mac');
  assert.equal(platformFromUA(UA.ipadDesktop), 'mac');
});
test('an empty or unknown UA is mac', () => {
  assert.equal(platformFromUA(''), 'mac');
  assert.equal(platformFromUA('curl/8.7.1'), 'mac');
});
test('the source is self-contained, so Base.astro can inline it', () => {
  const inlined = new Function(`return (${platformFromUA.toString()})`)();
  assert.equal(inlined(UA.windows), 'win');
  assert.equal(inlined(UA.chromeos), 'linux');
});
