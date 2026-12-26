// Plays three stories on testnet with new accounts and checks every balance.
// Stops with an error at the first mismatch. Writes docs/proof.json.
import { writeFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import type { Keypair } from '@stellar/stellar-sdk';
import {
  DOLLAR, Refused, balance, buy, deployment, draw, dollars, newAccount, offer, openPlan, read, send, txUrl,
  type Line, type Sent,
} from '../src/chain.ts';

type Step = { what: string; tx?: string; refusedWith?: string };

async function story(title: string, run: (t: Teller) => Promise<void>) {
  const t = new Teller(title);
  await run(t);
  return { title, steps: t.steps };
}

class Teller {
  steps: Step[] = [];
  title: string;
  constructor(title: string) {
    this.title = title;
  }
  async did<T>(what: string, p: Promise<Sent<T>>): Promise<T> {
    const { value, hash } = await p;
    this.steps.push({ what, tx: hash });
    console.log(`[${this.title}] ${what}\n    ${txUrl(hash)}`);
    return value;
  }
  async refused(what: string, code: string, p: Promise<unknown>) {
    const e = await p.then(() => undefined, (e) => e);
    assert(e instanceof Refused, `${what}: expected a refusal, got ${e}`);
    assert.equal(e.code, code, what);
    this.steps.push({ what, refusedWith: code });
    console.log(`[${this.title}] REFUSED (${code}): ${what}`);
  }
  async holds(what: string, who: Keypair | string, want: number) {
    const got = await balance(typeof who === 'string' ? who : who.publicKey());
    assert.equal(got, dollars(want), `${this.title}: ${what} has ${Number(got) / 1e7}, not ${want}`);
    this.steps.push({ what: `Checked: ${what} has $${want}` });
  }
}

const people = () =>
  Promise.all([newAccount(false), newAccount(true), newAccount(true), newAccount(false)]);

const closes = story('Shop closes', async (t) => {
  const [shop, ana, funder, stranger] = await people();
  const plan = await t.did('The shop lists 10 classes for $100', openPlan(shop, 'Piano', 3600, 600));
  await t.did('The funder offers cash, down $60 at most', offer(funder, plan));
  const pass = await t.did('Ana pays $100, which the contract keeps', buy(ana, plan));
  await t.did('The shop takes $60 today', draw(shop, plan, funder.publicKey(), 60n * DOLLAR));
  await t.holds('the shop', shop, 60);
  await t.refused('The shop asks for $1 more', 'OverLimit', draw(shop, plan, funder.publicKey(), DOLLAR));
  await t.refused('A stranger tries to end the pass while the shop is open', 'ShopActive', send(stranger, 'send_home', { pass }));
  for (const used of [0, 1, 2]) await t.did(`Ana takes class ${used + 1}`, send(ana, 'check_in', { pass, used }));
  await t.refused('Class 3 is counted twice', 'StaleCount', send(ana, 'check_in', { pass, used: 2 }));
  await t.did('The shop closes', send(shop, 'close', { plan }));
  await t.did('A stranger sends the unused $70 home to Ana', send(stranger, 'send_home', { pass }));
  await t.holds('Ana', ana, 970);
  await t.did('The funder takes back what is left', send(funder, 'withdraw', { plan, funder: funder.publicKey(), amount: 70n * DOLLAR }));
  await t.holds('the funder (who lost $30)', funder, 970);
  await t.holds('the shop', shop, 60);
});

const fake = story('Fake customer', async (t) => {
  const [shop, puppet, funder] = await people();
  const plan = await t.did('A dishonest shop lists a pass', openPlan(shop, 'Fake', 3600, 600));
  await t.did('The funder offers cash, down $60 at most', offer(funder, plan));
  const first = await t.did('The shop buys its own pass through a puppet', buy(puppet, plan));
  await t.did('It takes the $60', draw(shop, plan, funder.publicKey(), 60n * DOLLAR));
  await t.did('The puppet quits with a full refund', send(puppet, 'quit', { pass: first }));
  await t.did('The puppet buys again', buy(puppet, plan));
  await t.refused('The shop tries to take money a second time', 'OverLimit', draw(shop, plan, funder.publicKey(), DOLLAR));
  const l = await read<Line>('line', { plan, funder: funder.publicKey() });
  assert.equal(l.advanced - l.repaid, 60n * DOLLAR);
  assert.equal(l.idle, 40n * DOLLAR);
  t.steps.push({ what: 'Checked: the funder is down $60, the limit they chose, and $40 is untouched' });
});

const silent = story('Shop goes silent', async (t) => {
  const [shop, ben, , stranger] = await people();
  const plan = await t.did('The shop lists a pass and promises never to be silent for 20 seconds', openPlan(shop, 'Swim', 20, 5));
  const pass = await t.did('Ben pays $100', buy(ben, plan));
  await t.did('The shop marks a class', send(shop, 'mark', { pass, used: 0 }));
  await new Promise((r) => setTimeout(r, 32_000)); // silence, plus ledger time
  await t.did('Nobody objected, and the shop is gone. A stranger sends $90 home', send(stranger, 'send_home', { pass }));
  await t.holds('Ben', ben, 990);
  await t.did('The shop can still collect the $10 it earned', send(shop, 'collect', { plan }));
  await t.holds('the shop', shop, 10);
});

const stories = await Promise.all([closes, fake, silent]);
const out = { at: new Date().toISOString(), contract: deployment.app, stories };
writeFileSync(new URL('../../docs/proof.json', import.meta.url), JSON.stringify(out, null, 2) + '\n');
const n = stories.flatMap((s) => s.steps);
console.log(`\nAll balances match. ${n.filter((s) => s.tx).length} transactions, ${n.filter((s) => s.refusedWith).length} refusals. Saved to docs/proof.json`);
