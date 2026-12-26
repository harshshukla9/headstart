// Everything that talks to Stellar. Used by the web app and by `npm run proof`.
import {
  Asset,
  BASE_FEE,
  Keypair,
  Networks,
  Operation,
  TransactionBuilder,
  contract,
  rpc,
} from '@stellar/stellar-sdk';
import deployment from './deployment.json' with { type: 'json' };

export { deployment };
export const RPC_URL = 'https://soroban-testnet.stellar.org';
const FRIENDBOT = 'https://friendbot.stellar.org';
const PASSPHRASE = Networks.TESTNET;
const PLAY = new Asset('PLAY', deployment.issuer);
const server = new rpc.Server(RPC_URL);

/** One play dollar in the token's smallest unit. */
export const DOLLAR = 10_000_000n;
export const dollars = (n: number) => BigInt(Math.round(n * 1e7));

export type Plan = {
  shop: string;
  class_price: bigint;
  classes: number;
  silence: bigint;
  object_window: bigint;
  last_active: bigint;
  closed: boolean;
  locked: bigint;
  earned: bigint;
  owed: bigint;
  funder?: string;
};
export type Pass = {
  plan: bigint;
  owner: string;
  used: number;
  bought_at: bigint;
  marked_until: bigint;
  over: boolean;
};
export type Line = {
  idle: bigint;
  limit: bigint;
  cover_bps: number;
  fee_bps: number;
  advanced: bigint;
  repaid: bigint;
};

/** Same order and numbers as `Error` in contracts/headstart/src/lib.rs. */
const REFUSALS: Record<number, [name: string, plain: string]> = {
  1: ['NotFound', 'There is no such pass, plan or offer.'],
  2: ['BadInput', 'That amount or setting is not allowed.'],
  3: ['PlanClosed', 'The shop has closed for good.'],
  4: ['ShopSilent', 'The shop has been silent too long. Money can only go home now.'],
  5: ['PassOver', 'This pass is finished. It has no money left in it.'],
  6: ['StaleCount', 'That class was already counted.'],
  7: ['AlreadyMarked', 'A class is already waiting for the customer.'],
  8: ['NothingMarked', 'No class is waiting.'],
  9: ['TooEarly', 'The customer can still object.'],
  10: ['ShopActive', 'The shop is open, so only the customer can end this pass.'],
  11: ['OverLimit', 'This would put the funder further down than the limit they set.'],
  12: ['OverCover', 'There are not enough unused classes to cover this advance.'],
  13: ['NotEnoughIdle', 'The funder has not put in that much.'],
  14: ['FeeTooHigh', 'The fee is higher than the shop agreed to.'],
  15: ['OtherFunderOwed', 'Another funder has to be paid back first.'],
  16: ['NothingToCollect', 'Nothing has been earned yet.'],
  17: ['IdTaken', 'That number was just taken. Please try again.'],
};

/** The contract said no. No transaction is sent in that case. */
export class Refused extends Error {
  code: string;
  constructor(n: number) {
    const [code, plain] = REFUSALS[n] ?? [`Error ${n}`, 'The contract refused.'];
    super(plain);
    this.code = code;
  }
}

function refusalIn(text: string): Refused | undefined {
  const m = /Error\(Contract, #(\d+)\)/.exec(text);
  return m ? new Refused(Number(m[1])) : undefined;
}

type Tx = contract.AssembledTransaction<unknown>;
const specs = new Map<string, Promise<contract.Spec>>();

async function assemble(id: string, method: string, args: object, who?: Keypair): Promise<Tx> {
  if (!specs.has(id)) {
    const load = contract.Client.from({
      contractId: id,
      networkPassphrase: PASSPHRASE,
      rpcUrl: RPC_URL,
    }).then((c) => c.spec);
    load.catch(() => specs.delete(id)); // let the next call try again
    specs.set(id, load);
  }
  const client = new contract.Client(await specs.get(id)!, {
    contractId: id,
    networkPassphrase: PASSPHRASE,
    rpcUrl: RPC_URL,
    ...(who && { publicKey: who.publicKey(), ...contract.basicNodeSigner(who, PASSPHRASE) }),
  });
  const call = (client as unknown as Record<string, (a?: object) => Promise<Tx>>)[method];
  // The SDK reads the first argument as options when a method takes none.
  return Object.keys(args).length ? call(args) : call();
}

function value<T>(tx: Tx): T {
  let r: unknown;
  try {
    r = tx.result;
  } catch (e) {
    throw refusalIn(String(e)) ?? e;
  }
  const res = r as { isErr?: () => boolean; unwrapErr(): { message: string }; unwrap(): T };
  if (typeof res?.isErr !== 'function') return r as T;
  if (!res.isErr()) return res.unwrap();
  const sim = tx.simulation as { error?: string } | undefined;
  throw refusalIn(sim?.error ?? '') ?? new Error(res.unwrapErr().message);
}

/** Read from the contract. Free, and needs no account. */
export async function read<T>(method: string, args: object): Promise<T> {
  return value<T>(await assemble(deployment.app, method, args));
}

export type Sent<T> = { value: T; hash: string };

/** Sign and send. Throws `Refused`, without sending, if the contract says no. */
export async function send<T = void>(
  who: Keypair,
  method: string,
  args: object,
  id = deployment.app,
): Promise<Sent<T>> {
  const tx = await assemble(id, method, args, who);
  value(tx);
  const sent = await tx.signAndSend();
  const done = sent.getTransactionResponse;
  if (done?.status !== 'SUCCESS') throw new Error(`${method} did not go through. Please try again.`);
  const r = sent.result as { unwrap?: () => T };
  return {
    value: typeof r?.unwrap === 'function' ? r.unwrap() : (r as T),
    hash: sent.sendTransactionResponse!.hash,
  };
}

export async function balance(who: string): Promise<bigint> {
  const r = await server.getAssetBalance(who, PLAY, PASSPHRASE);
  return BigInt(r.balanceEntry?.amount ?? 0);
}

/** A new testnet account that can hold play money, with $1,000 if asked. */
export async function newAccount(withMoney: boolean): Promise<Keypair> {
  const who = Keypair.random();
  const res = await fetch(`${FRIENDBOT}?addr=${who.publicKey()}`);
  if (!res.ok) throw new Error('The testnet faucet is busy. Please try again in a minute.');
  const tx = new TransactionBuilder(await server.getAccount(who.publicKey()), {
    fee: String(Number(BASE_FEE) * 100),
    networkPassphrase: PASSPHRASE,
  })
    .addOperation(Operation.changeTrust({ asset: PLAY }))
    .setTimeout(60)
    .build();
  tx.sign(who);
  const sent = await server.sendTransaction(tx);
  const done = await server.pollTransaction(sent.hash, { attempts: 30 });
  if (done.status !== 'SUCCESS') throw new Error('Could not prepare a test account.');
  if (withMoney) await send(who, 'drip', { to: who.publicKey() }, deployment.faucet);
  return who;
}

/** Callers pick ids, so purchases made at the same moment never collide. */
const newId = () => crypto.getRandomValues(new BigUint64Array(1))[0];

export async function openPlan(shop: Keypair, name: string, silence: number, window: number): Promise<Sent<bigint>> {
  const id = newId();
  const { hash } = await send(shop, 'open_plan', {
    id,
    shop: shop.publicKey(),
    token: deployment.token,
    name,
    class_price: 10n * DOLLAR,
    classes: 10,
    silence: BigInt(silence),
    object_window: BigInt(window),
  });
  return { value: id, hash };
}

export async function buy(who: Keypair, plan: bigint): Promise<Sent<bigint>> {
  const id = newId();
  const { hash } = await send(who, 'buy', { id, plan, owner: who.publicKey() });
  return { value: id, hash };
}

/** The offer used everywhere in the demo: down $60 at most, for a 10% fee. */
export const offer = (funder: Keypair, plan: bigint) =>
  send(funder, 'fund', {
    plan,
    funder: funder.publicKey(),
    deposit: 100n * DOLLAR,
    limit: 60n * DOLLAR,
    cover_bps: 6_600,
    fee_bps: 1_000,
  });

export const draw = (shop: Keypair, plan: bigint, funder: string, amount: bigint) =>
  send(shop, 'draw', { plan, funder, amount, max_fee_bps: 1_000 });

export const txUrl = (hash: string) => `https://stellar.expert/explorer/testnet/tx/${hash}`;
export const contractUrl = (id: string) => `https://stellar.expert/explorer/testnet/contract/${id}`;
