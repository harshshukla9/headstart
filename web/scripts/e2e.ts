// Plays the demo page in Chrome against testnet: two players at the same time,
// one shop that closes and one that vanishes. Needs `npm run build` first.
// Screenshots go to the folder given as the first argument. Give a web address
// as the second to test a published copy instead of the local build.
import assert from 'node:assert/strict';
import { mkdirSync } from 'node:fs';
import { chromium, type Page } from 'playwright-core';
import { preview } from 'vite';

const shots = process.argv[2] ?? 'dist-shots';
mkdirSync(shots, { recursive: true });
const url = process.argv[3] ?? 'http://localhost:4173';
const server = process.argv[3] ? undefined : await preview({ preview: { port: 4173, strictPort: true } });
const browser = await chromium.launch({ channel: 'chrome' });

async function player(name: string, width: number, play: (t: Player) => Promise<void>) {
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  const t = new Player(name, page);
  page.on('pageerror', (e) => t.errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && t.errors.push(m.text()));
  await page.goto(url);
  await t.shot('0-start');
  try {
    await t.press('start');
    await play(t);
    const spill = await page.evaluate(() => [...document.querySelectorAll('.pass li, .roles article')].some((e) => e.getBoundingClientRect().right > e.parentElement!.getBoundingClientRect().right + 1));
    assert(!spill, `${name}: something sticks out of its box`);
    assert.deepEqual(t.errors, []);
  } catch (e) {
    await t.shot('failed');
    throw e;
  }
}

class Player {
  errors: string[] = [];
  name: string;
  page: Page;
  constructor(name: string, page: Page) {
    this.name = name;
    this.page = page;
  }
  shot(n: string) {
    return this.page.screenshot({ path: `${shots}/${this.name}-${n}.png`, fullPage: true });
  }
  async press(id: string, wait = 40_000) {
    const t0 = Date.now();
    await this.page.locator(`[data-do=${id}]:enabled`).click({ timeout: wait });
    await this.page.waitForFunction(() => !document.querySelector('.status i'), undefined, { timeout: 60_000 });
    console.log(`${this.name}: ${id} ${((Date.now() - t0) / 1000).toFixed(1)}s`);
  }
  async sees(selector: string, text: string) {
    const got = await this.page.locator(selector).first().innerText();
    assert(got.includes(text), `${this.name}: "${text}" not in "${got}"`);
  }
}

const results = await Promise.allSettled([
  player('closes', 1280, async (t) => {
    await t.press('offer');
    await t.press('buy');
    await t.press('draw');
    await t.sees('.shop .cash', '$60');
    await t.press('cheatDraw');
    await t.sees('.log li', 'Refused.');
    for (let i = 0; i < 3; i++) await t.press('checkin');
    await t.press('cheatTwice');
    await t.sees('.log li', 'Refused.');
    await t.shot('1-middle');
    await t.press('close');
    await t.press('home');
    await t.sees('.customer .cash', '$970');
    await t.press('withdraw');
    await t.sees('.funder .cash', '$970');
    await t.shot('2-end');
  }),
  player('vanishes', 390, async (t) => {
    await t.press('offer');
    await t.press('buy');
    await t.press('cheatHome');
    await t.sees('.log li', 'Refused.');
    await t.press('mark');
    await t.press('object');
    await t.sees('.log li', 'objected');
    await t.press('checkin');
    await t.press('vanish');
    await t.press('home', 80_000);
    await t.sees('.customer .cash', '$990');
    await t.shot('1-end');
  }),
]);
await browser.close();
await server?.close();
for (const r of results) if (r.status === 'rejected') console.error(r.reason);
process.exit(results.some((r) => r.status === 'rejected') ? 1 : 0);
