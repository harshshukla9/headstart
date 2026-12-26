import type { Keypair } from '@stellar/stellar-sdk';
import {
  DOLLAR, Refused, balance, buy, contractUrl, deployment, draw, newAccount, offer, openPlan, read, send, txUrl,
  type Line, type Pass, type Plan, type Sent,
} from './chain.ts';

type Role = 'customer' | 'shop' | 'funder' | 'stranger';
type Entry = { text: string; hash?: string; refused?: string };
type Game = {
  who: Record<Role, Keypair>;
  planId: bigint;
  passId?: bigint;
  plan: Plan;
  pass?: Pass;
  line?: Line;
  money: Record<'customer' | 'shop' | 'funder', bigint>;
  /** The player made the shop vanish, so the app stops saying "still open". */
  vanished: boolean;
};

const SILENCE = 45;
const WINDOW = 15;
const LEDGER_LAG = 6; // ledger time runs a few seconds behind the wall clock
const START = 1_000n * DOLLAR;

let game: Game | undefined;
let busy = '';
let problem = '';
const log: Entry[] = [];
const app = document.querySelector<HTMLElement>('#app')!;

const usd = (v: bigint) => {
  const n = Number(v) / 1e7;
  return `$${n.toLocaleString('en-US', { maximumFractionDigits: 2 })}`;
};
const delta = (v: bigint) => (v > 0n ? `+${usd(v)}` : v < 0n ? `−${usd(-v)}` : '$0');
const clock = () => Math.floor(Date.now() / 1000) - LEDGER_LAG;
const secondsLeft = (until: number) => Math.max(0, until - clock());

// ----------------------------------------------------------------- actions

async function refresh(g: Game) {
  const key = (r: Role) => g.who[r].publicKey();
  const [plan, pass, line, customer, shop, funder] = await Promise.all([
    read<Plan>('plan', { plan: g.planId }),
    g.passId === undefined ? undefined : read<Pass>('pass', { pass: g.passId }),
    g.line || log.some((e) => e.text.startsWith('The funder offered'))
      ? read<Line>('line', { plan: g.planId, funder: key('funder') })
      : undefined,
    balance(key('customer')),
    balance(key('shop')),
    balance(key('funder')),
  ]);
  Object.assign(g, { plan, pass, line, money: { customer, shop, funder } });
}

async function run(label: string, work: () => Promise<void>) {
  if (busy) return;
  busy = label;
  problem = '';
  render();
  try {
    await work();
  } catch (e) {
    if (e instanceof Refused) log.unshift({ text: `${label}: ${e.message}`, refused: e.code });
    else {
      console.error(e);
      problem = e instanceof Error ? e.message : String(e);
    }
  }
  try {
    if (game) await refresh(game);
  } catch (e) {
    console.error(e);
    problem ||= 'Could not read from testnet. Please try again.';
  }
  busy = '';
  render();
}

const did = async <T>(text: string, p: Promise<Sent<T>>) => {
  const r = await p;
  log.unshift({ text, hash: r.hash });
  return r.value;
};

const start = () =>
  run('Making four test accounts', async () => {
    const [shop, customer, funder, stranger] = await Promise.all([
      newAccount(false), newAccount(true), newAccount(true), newAccount(false),
    ]);
    const planId = await did('The shop listed 10 piano classes for $100', openPlan(shop, 'Piano classes', SILENCE, WINDOW));
    game = {
      who: { shop, customer, funder, stranger },
      planId,
      plan: await read<Plan>('plan', { plan: planId }),
      money: { customer: START, shop: 0n, funder: START },
      vanished: false,
    };
  });

/** Reading the page takes longer than the promised silence, so the app says
 *  "still open" for the shop, unless the player made it vanish. */
async function keepOpen(g: Game) {
  if (g.vanished || g.plan.closed) return;
  if (secondsLeft(Number(g.plan.last_active) + SILENCE) < 20)
    await did('The shop said "we are still open"', send(g.who.shop, 'still_open', { plan: g.planId }));
}

const actions: Record<string, () => void> = {
  start,
  restart: () => {
    game = undefined;
    log.length = 0;
    start();
  },
  offer: () => act('Offering cash', async (g) => void (await did('The funder offered cash, down $60 at most', offer(g.who.funder, g.planId)))),
  buy: () => act('Buying the pass', async (g) => {
    g.passId = await did('The customer paid $100. The contract keeps it', buy(g.who.customer, g.planId));
  }),
  draw: () => act('Taking $60', async (g) => void (await did('The shop took $60 today', draw(g.who.shop, g.planId, g.who.funder.publicKey(), 60n * DOLLAR)))),
  checkin: () => act('Confirming a class', async (g) => {
    const used = g.pass!.used;
    await did(`The customer confirmed class ${used + 1}`, send(g.who.customer, 'check_in', { pass: g.passId, used }));
  }),
  mark: () => act('Marking a class', async (g) => {
    const used = g.pass!.used;
    await did(`The shop says class ${used + 1} happened`, send(g.who.shop, 'mark', { pass: g.passId, used }));
  }),
  object: () => act('Objecting', async (g) => void (await did('The customer objected. The class does not count', send(g.who.customer, 'object', { pass: g.passId }))), false),
  settle: () => act('Making the class final', async (g) => void (await did('Nobody objected, so the class counts', send(g.who.stranger, 'settle', { pass: g.passId }))), false),
  quit: () => act('Quitting', async (g) => void (await did(`The customer quit and got ${usd(g.plan.locked)} back`, send(g.who.customer, 'quit', { pass: g.passId }))), false),
  collect: () => act('Collecting', async (g) => void (await did(`The shop collected ${usd(g.plan.earned)}`, send(g.who.shop, 'collect', { plan: g.planId }))), false),
  close: () => act('Closing the shop', async (g) => void (await did('The shop closed for good', send(g.who.shop, 'close', { plan: g.planId })))),
  vanish: () => {
    if (!game || busy) return;
    game.vanished = true;
    log.unshift({ text: 'The shop locked its doors and told nobody' });
    render();
  },
  home: () => act('Sending the money home', async (g) => {
    const { value, hash } = await send<bigint>(g.who.stranger, 'send_home', { pass: g.passId });
    log.unshift({ text: `A stranger sent ${usd(value)} home to the customer`, hash });
  }, false),
  withdraw: () => act('Withdrawing', async (g) => {
    const amount = g.line!.idle;
    await did(`The funder took back ${usd(amount)}`, send(g.who.funder, 'withdraw', { plan: g.planId, funder: g.who.funder.publicKey(), amount }));
  }, false),
  // Things the contract should refuse.
  cheatDraw: () => act('Shop takes another $1', async (g) => void (await did('The shop took another $1', draw(g.who.shop, g.planId, g.who.funder.publicKey(), DOLLAR)))),
  cheatHome: () => act('Stranger ends the pass while the shop is open', async (g) => void (await did('A stranger ended the pass', send(g.who.stranger, 'send_home', { pass: g.passId })))),
  cheatTwice: () => act('Shop counts the last class twice', async (g) => {
    await did('The shop counted a class twice', send(g.who.shop, 'mark', { pass: g.passId, used: g.pass!.used - 1 }));
  }),
};

function act(label: string, work: (g: Game) => Promise<void>, needsOpen = true) {
  const g = game;
  if (g) run(label, async () => {
    if (needsOpen) await keepOpen(g);
    await work(g);
  });
}

// ------------------------------------------------------------------- views

function button(id: string, text: string, on: boolean, kind = '') {
  return `<button data-do="${id}" class="${kind}" ${on && !busy ? '' : 'disabled'}>${text}</button>`;
}

function card(g: Game) {
  const used = g.pass?.used ?? 0;
  const { over, marked_until } = g.pass ?? {};
  const cells = Array.from({ length: g.plan.classes }, (_, i) => {
    const state = !g.pass ? 'empty' : i < used ? 'used' : over ? 'home' : i === used && marked_until ? 'marked' : 'safe';
    const words = { empty: 'not bought', used: 'taken', home: 'sent back', marked: 'waiting', safe: 'safe' }[state];
    return `<li class="${state}"><b>${i + 1}</b><span>${words}</span></li>`;
  });
  const label = !g.pass
    ? 'No pass sold yet'
    : over
      ? used === g.plan.classes ? 'Every class was taken' : `${g.plan.classes - used} unused classes went back to the customer`
      : `${usd(g.plan.locked)} is locked for the customer`;
  return `<section class="pass" aria-label="The pass"><div class="pass-top"><h2>Piano classes</h2><p>${label}</p></div><ol>${cells.join('')}</ol></section>`;
}

function hint(g: Game): string {
  const { plan, pass, line } = g;
  if (!line) return 'Start with the <b>funder</b>: offer the shop some cash.';
  if (!pass) return 'Now be the <b>customer</b>: buy the pass.';
  if (pass.over)
    return pass.used === plan.classes
      ? 'Every class was taken, so everyone was paid. Let the funder and shop take their money, or play again.'
      : `The customer paid for ${pass.used} ${pass.used === 1 ? 'class' : 'classes'} and got the rest back. ${line.advanced === 0n ? 'Nothing had been borrowed, so nobody lost anything.' : plan.owed > 0n ? 'The funder took the loss.' : 'The funder had already been paid.'} Play again to try another ending.`;
  if (plan.closed) return 'The shop has closed. Be the <b>stranger</b>: send the money home.';
  if (g.vanished) return 'The shop is gone and nobody will answer. When its promised silence runs out, anyone can send the money home.';
  if (line.advanced === 0n) return 'Be the <b>shop</b>: take $60 today, even though the customer’s $100 stays locked.';
  if (pass.used < 3) return 'Let the customer take a few classes. Watch who gets paid first.';
  return 'Now the big test: make the shop <b>close</b> or <b>vanish</b>.';
}

function roles(g: Game) {
  const { plan, pass, line } = g;
  const live = !!pass && !pass.over;
  const open = !plan.closed && !g.vanished;
  const waiting = live && pass.marked_until > 0n;
  const objectLeft = waiting ? secondsLeft(Number(pass.marked_until)) : 0;
  const quietLeft = secondsLeft(Number(plan.last_active) + SILENCE + 1);
  const canSendHome = live && (plan.closed || (g.vanished && quietLeft === 0));
  const down = line ? line.advanced - line.repaid : 0n;
  return `<section class="roles">
    <article class="customer"><h3>Customer</h3><p class="cash">${usd(g.money.customer)} <small>${delta(g.money.customer - START)}</small></p>
      <p>${!pass ? 'Wants 10 classes, but has heard of shops closing.' : live ? `Can leave today with ${usd(plan.locked)}.` : 'Finished with this pass.'}</p>
      <div>${button('buy', 'Buy the pass for $100', !pass && open)}
      ${button('checkin', 'I took a class', live && open)}
      ${waiting && objectLeft ? button('object', `That class didn’t happen (${objectLeft}s)`, true) : ''}
      ${button('quit', 'Quit and get my money', live, 'quiet')}</div></article>
    <article class="shop"><h3>Shop</h3><p class="cash">${usd(g.money.shop)} <small>${plan.earned ? `${usd(plan.earned)} to collect` : ''}</small></p>
      <p>${plan.closed ? 'Closed for good.' : g.vanished ? 'Doors locked. Phone off.' : plan.owed ? `Owes the funder ${usd(plan.owed)}, paid out of future classes.` : 'Rent is due today, not in ten classes.'}</p>
      <div>${button('draw', 'Take $60 today', live && open && !!line && line.advanced === 0n)}
      ${button('mark', 'Say a class happened', live && open && !waiting)}
      ${button('collect', 'Collect earnings', plan.earned > 0n)}
      ${button('close', 'Close the shop', open && live, 'danger')}
      ${button('vanish', 'Vanish', open && live, 'danger')}</div></article>
    <article class="funder"><h3>Funder</h3><p class="cash">${usd(g.money.funder)} <small>${line ? `${usd(line.idle)} in the contract` : ''}</small></p>
      <p>${!line ? 'Knows this shop, and will bet on it for a 10% fee.' : down > 0n ? `Down ${usd(down)}. Can never be down more than ${usd(line.limit)}.` : down < 0n ? `Up ${usd(-down)}.` : `Will never be down more than ${usd(line.limit)}.`}</p>
      <div>${button('offer', 'Offer up to $60', !line && open)}
      ${button('withdraw', 'Take back free money', !!line && line.idle > 0n && (!!pass?.over || plan.closed), 'quiet')}</div></article>
    <article class="stranger"><h3>Any stranger</h3><p class="cash">No special rights</p>
      <p>${canSendHome ? 'Can send the money home. Only the customer can receive it.' : live && g.vanished ? `Must wait ${quietLeft}s for the shop’s promised silence to pass.` : 'Can finish things when others won’t.'}</p>
      <div>${button('home', 'Send the money home', canSendHome)}
      ${waiting && !objectLeft ? button('settle', 'Nobody objected: count the class', true) : ''}</div></article>
  </section>`;
}

function cheats(g: Game) {
  const live = !!g.pass && !g.pass.over && !g.plan.closed && !g.vanished;
  return `<section class="cheats"><h2>Try to cheat</h2><p>Each of these asks the real contract, and it should say no.</p><div>
    ${button('cheatDraw', 'Shop: take another $1', live && !!g.line && g.line.advanced > 0n, 'quiet')}
    ${button('cheatTwice', 'Shop: count the last class twice', live && g.pass!.used > 0, 'quiet')}
    ${button('cheatHome', 'Stranger: end the pass now', live, 'quiet')}</div></section>`;
}

function history() {
  if (!log.length) return '';
  const rows = log.map((e) => `<li class="${e.refused ? 'refused' : ''}">${e.refused ? '<b>Refused.</b> ' : ''}${e.text}${e.hash ? ` <a href="${txUrl(e.hash)}" target="_blank" rel="noreferrer">see it on Stellar</a>` : ''}</li>`);
  return `<section class="log"><h2>What happened</h2><ol reversed>${rows.join('')}</ol></section>`;
}

const intro = `<header><p class="brand">Headstart</p>
  <h1>The shop gets cash today. You still get your money back if it closes.</h1>
  <p>People pay up front for classes, gyms and coaching, and lose the money when the place shuts. Keeping that money locked protects them, but then the shop can’t pay its rent.</p>
  <p>With Headstart the customer’s money stays locked in a Stellar contract, and a funder gives the shop cash now. The funder is repaid as classes happen. If the shop closes, the funder takes the loss and the customer does not.</p></header>`;

function render() {
  const focused = (document.activeElement as HTMLElement | null)?.dataset.do;
  const status = `<p class="status" role="status">${busy ? `<i></i>${busy}…` : problem ? `<b>${problem}</b>` : game ? `<span>${hint(game)}</span>` : ''}</p>`;
  const body = game
    ? `${status}${card(game)}${roles(game)}${cheats(game)}${history()}<p>${button('restart', 'Play again with new accounts', true, 'quiet')}</p>`
    : `<p>${button('start', 'Play all the parts', true, 'big')}</p>${status}<p class="note">Takes about three minutes. It uses play money on Stellar’s test network, and needs no wallet and no sign-up.</p>`;
  app.innerHTML = `${intro}${body}<footer>Testnet only, and not audited. <a href="${contractUrl(deployment.app)}" target="_blank" rel="noreferrer">See the contract</a></footer>`;
  if (focused) app.querySelector<HTMLElement>(`[data-do="${focused}"]:not(:disabled)`)?.focus();
}

app.addEventListener('click', (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>('button[data-do]');
  if (b && !b.disabled) actions[b.dataset.do!]();
});

// Countdowns are the only thing that changes without a click.
setInterval(() => {
  const p = game?.pass;
  if (!busy && p && !p.over && (game!.vanished || p.marked_until > 0n)) render();
}, 1000);

render();
