# Headstart

**The shop gets cash today. The customer still gets their money back if it closes.**

People pay up front for classes, gyms and coaching, and lose the money when the place shuts. In India, the Enforcement Directorate says the coaching chain FIITJEE [collected about ₹250 crore](https://scroll.in/latest/1081732/scroll_in) for future sessions, and that its closures [left more than 14,000 students without coaching](https://news.careers360.com/fiitjee-money-laundering-case-ed-seeks-conviction-of-directors/amp).

Locking the customer's money in a contract fixes that, but creates a new problem: the shop sold the pass because it needs cash now. Headstart adds a third person, a **funder**, who gives the shop cash today and is repaid as classes happen. If the shop closes, the funder takes the loss. The customer does not.

![The demo after three classes](docs/demo.png)

## Try it

**[Play the demo](https://harshshukla9.github.io/headstart/)** on Stellar's test network. It takes about three minutes and needs no wallet and no sign-up.

To run it yourself, you need [Node](https://nodejs.org) 22.12 or newer. No wallet, keys or Rust.

```sh
cd web
npm install
npm run dev
```

Then open the address it prints.

## How the money moves

For a $100 pass of 10 classes, with a funder who charges 10%:

| | Customer | Shop | Funder |
|---|---|---|---|
| Customer buys the pass | −$100, locked | | |
| Shop takes an advance | | +$60 | −$60 |
| 3 classes happen | uses $30 | | +$30 |
| **Shop closes** | **gets $70 back** | keeps $60 | **is down $30** |
| *or all 10 happen* | uses $100 | gets $34 more | gets $66 in total |

## Two promises

**1. The customer's money for unused classes never leaves the contract, except back to them.** The shop and the funder have no call that touches it. If the shop closes, or is silent for longer than it promised, anyone can send the money home, and only the owner of the pass can receive it.

**2. The funder can never be down more than the limit they set, even if every customer is fake.** This is the obvious attack: a shop buys its own pass, takes the advance, then quits for a full refund. The contract cannot tell who is fake, so it doesn't try. It refuses any advance that would make `advanced − repaid` larger than the funder's limit. A funder chooses which shop to trust and with how much.

There is no admin, no upgrade and no pause.

## Check it yourself

| What | How | Time |
|---|---|---|
| The rules hold | `cargo test` runs 16 scenarios, and 7,200 random steps that compare every balance after each step | about 1 min with the first build |
| It works on the real network | `npm run proof` in `web/` plays three stories with new accounts and stops at the first wrong balance | about 1 min |
| The page works | `npm run build && npm run e2e` in `web/` plays two games at once in Chrome | about 2 min |

| On testnet | Address |
|---|---|
| Headstart | [`CCCEO4PPMLDDXBSZ5Z6TUDDHHDQ4AAH6ETVXGUUTXTVFZNQMV7JL2TSU`](https://stellar.expert/explorer/testnet/contract/CCCEO4PPMLDDXBSZ5Z6TUDDHHDQ4AAH6ETVXGUUTXTVFZNQMV7JL2TSU) |
| Play money | [`CBSUHSMGYBYBNDQGLT7ZBLQP6MCQTGASXEBCKO67OIIKGDBL5AHAPHLD`](https://stellar.expert/explorer/testnet/contract/CBSUHSMGYBYBNDQGLT7ZBLQP6MCQTGASXEBCKO67OIIKGDBL5AHAPHLD) |
| Play money faucet | [`CBMNA4K5QRC3OS7FTWOOSPJGKTT73QWVAZ7Z4RYE7G46EXMTAC7RQKSF`](https://stellar.expert/explorer/testnet/contract/CBMNA4K5QRC3OS7FTWOOSPJGKTT73QWVAZ7Z4RYE7G46EXMTAC7RQKSF) |

Transactions from one proof run, also in [`docs/proof.json`](docs/proof.json). A refusal has no transaction, because the contract says no before anything is sent.

**Shop closes**

| Step | Result |
|---|---|
| The shop lists 10 classes for $100 | [ac7dc69f](https://stellar.expert/explorer/testnet/tx/ac7dc69f49e0332518e582dbbabbd6afe1dc8f17357ec2065175633c6cf1dcd1) |
| The funder offers cash, down $60 at most | [48d6705d](https://stellar.expert/explorer/testnet/tx/48d6705dc7a02bdaa6cb5c2e777fe60723711e4b199d4dbd8b0dc8df9fdf54d7) |
| Ana pays $100, which the contract keeps | [2b417013](https://stellar.expert/explorer/testnet/tx/2b4170133b54cee7da799f77e5ae90b53793d06774dab916da92ddbde5964c1b) |
| The shop takes $60 today | [fbc5908a](https://stellar.expert/explorer/testnet/tx/fbc5908ad5b561fb204e2ae83e727f0b0918e034fa0d9e51adca34e8dfe6ac49) |
| Checked: the shop has $60 | matches |
| The shop asks for $1 more | refused: `OverLimit` |
| A stranger tries to end the pass while the shop is open | refused: `ShopActive` |
| Ana takes class 1 | [998490c1](https://stellar.expert/explorer/testnet/tx/998490c19fbcea21375bb6d8e9aa4b750e4d7470b6d9a0bb96b8ff3380dd5e99) |
| Ana takes class 2 | [4e74abda](https://stellar.expert/explorer/testnet/tx/4e74abda8366fceb4555f8b6a007c184134032adaf57624487770b9abe4c0dfe) |
| Ana takes class 3 | [0166faa2](https://stellar.expert/explorer/testnet/tx/0166faa2c64bd263124bce303fe9f7a50b67390a78a433203643cbd5a63ee9fe) |
| Class 3 is counted twice | refused: `StaleCount` |
| The shop closes | [0f5dce27](https://stellar.expert/explorer/testnet/tx/0f5dce27eb070bdf1b3096ad64942c29b6e51f5f0e776a982ec5355dbd718b1a) |
| A stranger sends the unused $70 home to Ana | [d20650af](https://stellar.expert/explorer/testnet/tx/d20650af165a922e27082c324bd557d661089b5b6d55e81e302be717b54dde84) |
| Checked: Ana has $970 | matches |
| The funder takes back what is left | [b916244d](https://stellar.expert/explorer/testnet/tx/b916244df4868606287176f6ce4754153f3ead15bad3e024db732d35a78bece1) |
| Checked: the funder (who lost $30) has $970 | matches |
| Checked: the shop has $60 | matches |

**Fake customer**

| Step | Result |
|---|---|
| A dishonest shop lists a pass | [3a0bec5b](https://stellar.expert/explorer/testnet/tx/3a0bec5b05540a357ad4c2f6694f43fa4528c4bbd9136de8888affaac357bda5) |
| The funder offers cash, down $60 at most | [80c4b0dc](https://stellar.expert/explorer/testnet/tx/80c4b0dc7532835f8b99b798969470fa2d3b3be8c1bc3abee8d1ed0d7ec279d3) |
| The shop buys its own pass through a puppet | [299f1dd8](https://stellar.expert/explorer/testnet/tx/299f1dd814df3516a07c510bfc9e9ce9003f6ca5f4dbf8ad7adb387c9762b6a4) |
| It takes the $60 | [0407eb60](https://stellar.expert/explorer/testnet/tx/0407eb60c78eb0ee09e67d593f0e2c78bd2ca51acb010642542d24891cfda980) |
| The puppet quits with a full refund | [37ecd41d](https://stellar.expert/explorer/testnet/tx/37ecd41d850204d89a13f154fb0c00886699bbf7089a2b653c532cf009bff963) |
| The puppet buys again | [ab639724](https://stellar.expert/explorer/testnet/tx/ab63972430ba181d3ac67967b88cf843271fdc7126e7f3d849db77c49f8cddbf) |
| The shop tries to take money a second time | refused: `OverLimit` |
| Checked: the funder is down $60, the limit they chose, and $40 is untouched | matches |

**Shop goes silent**

| Step | Result |
|---|---|
| The shop lists a pass and promises never to be silent for 20 seconds | [c99d3d53](https://stellar.expert/explorer/testnet/tx/c99d3d53d65e93818a1995a8a530d5901ca995c9720315eab9e2bb9d762bc524) |
| Ben pays $100 | [98a1a530](https://stellar.expert/explorer/testnet/tx/98a1a53026896c32577e0f55326bbf7a861894e0e2376b4b8807b1ccbb33d56c) |
| The shop marks a class | [da1af833](https://stellar.expert/explorer/testnet/tx/da1af83372b41675ba75b0271083c77e98dc59c5b5fb51753df395b0e07799ed) |
| Nobody objected, and the shop is gone. A stranger sends $90 home | [a8cd37c9](https://stellar.expert/explorer/testnet/tx/a8cd37c9c7f11a05b82c2ad9a67ab23ecc114e1b500fee841d33a8622bf37c08) |
| Checked: Ben has $990 | matches |
| The shop can still collect the $10 it earned | [362d7c01](https://stellar.expert/explorer/testnet/tx/362d7c019a6dd1654ee65032a26433248ed6652b8ea456576c3d39f1c8817072) |
| Checked: the shop has $10 | matches |

## How a class gets counted

- The customer confirms it, and it counts at once.
- Or the shop marks it. The customer has a set time to object, and after that anyone can make it final. Only one class per pass can be waiting, so a dishonest shop cannot mark ten at once.

Each class pays the funder first until the advance and fee are repaid, then the shop. An advance belongs to the whole plan, so if one customer quits, other customers' classes still repay it.

## Why Stellar

A class costs a few dollars and settles one at a time, so fees have to be tiny and payments quick. Prices also need to be in a currency people already think in, and the contract accepts any Stellar asset, such as USDC. The code is in [`contracts/headstart/src/lib.rs`](contracts/headstart/src/lib.rs).

## Limits

- It runs on testnet only and has not been audited.
- The customer is protected from the shop closing, not from bad classes. They can object to a class or quit at any time.
- A customer could object to a class that did happen. The shop can lose that one class, and can stop teaching them.
- A dishonest shop can still cost a funder up to their limit. Choosing shops is the funder's job.
- The shop can close and open a new plan without repaying. The loss still stays within the limit.
- The demo keeps its keys in the page, so reloading starts a new game. A real version needs wallets or passkeys.

## Similar projects

[Rollcall](https://github.com/NishaadG/rollcall) and [Unused](https://github.com/jejuolledev/unused) also hold prepaid class money on Stellar. In both, the shop waits for most or all of its money. [Restock](https://github.com/gopanihitansh5-collab/stellar-orbit) advances cash to merchants based on past sales. Headstart joins the two ideas: the advance is made against locked passes, and the customer's refund always comes first.

## Deploy your own

`./scripts/deploy.sh` builds and deploys to testnet. It needs the [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30 or newer.

Built with the help of Claude Code. [MIT licence](LICENSE).
