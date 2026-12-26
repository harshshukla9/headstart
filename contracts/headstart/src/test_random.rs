//! Random play. After every step, whether it worked or was refused:
//!   - the contract holds exactly what it owes to customers, shop and funders
//!   - `locked` is the price of every unused class
//!   - no funder is down more than the highest limit they ever set
//!
//! At the end the shop vanishes and strangers send every pass home. Each
//! customer must have paid for exactly the classes they used.
extern crate std;
use super::test::{World, D, SILENCE};
use super::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::token::StellarAssetClient;
use std::vec::Vec;

const RUNS: u64 = 12;
const STEPS: u32 = 150;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }
}

struct Funder {
    who: Address,
    top_limit: i128,
}

fn check(w: &World, passes: &[(u64, Address)], funders: &[Funder]) {
    let p = w.c.plan(&w.plan);
    let mut unused = 0;
    for (id, _) in passes {
        let s = w.c.pass(id);
        if !s.over {
            unused += p.class_price * (p.classes - s.used) as i128;
        }
    }
    assert_eq!(p.locked, unused);
    let mut idle = 0;
    for f in funders {
        if let Ok(Ok(l)) = w.c.try_line(&w.plan, &f.who) {
            assert!(l.advanced - l.repaid <= f.top_limit);
            assert!(l.idle >= 0);
            idle += l.idle;
        }
    }
    assert!(p.owed >= 0 && p.earned >= 0);
    assert_eq!(w.usd.balance(&w.c.address), p.locked + p.earned + idle);
}

fn play(seed: u64) -> u32 {
    let mut r = Rng(seed);
    let w = World::new();
    w.env.cost_estimate().budget().reset_unlimited();
    let mint = StellarAssetClient::new(&w.env, &w.usd.address);
    mint.mint(&w.shop, &(100 * D));
    let mut funders: Vec<Funder> = Vec::new();
    for _ in 0..2 {
        let who = Address::generate(&w.env);
        mint.mint(&who, &(100_000 * D));
        funders.push(Funder { who, top_limit: 0 });
    }
    let mut passes: Vec<(u64, Address)> = Vec::new();
    let mut worked = 0;

    for _ in 0..STEPS {
        let f = r.below(2) as usize;
        let who = funders[f].who.clone();
        let amount = r.below(120 * D as u64) as i128;
        let pass = if passes.is_empty() {
            1
        } else {
            passes[r.below(passes.len() as u64) as usize].0
        };
        let seen = match w.c.try_pass(&pass) {
            Ok(Ok(s)) => s.used,
            _ => 0,
        };
        let ok = match r.below(16) {
            0 | 1 => {
                let a = w.customer();
                let id = w.new_id();
                match w.c.try_buy(&id, &w.plan, &a) {
                    Ok(_) => {
                        passes.push((id, a));
                        true
                    }
                    Err(_) => false,
                }
            }
            2..=4 => w.c.try_check_in(&pass, &seen).is_ok(),
            5 | 6 => w.c.try_mark(&pass, &seen).is_ok(),
            7 => w.c.try_object(&pass).is_ok(),
            8 => w.c.try_settle(&pass).is_ok(),
            9 => r.below(3) == 0 && w.c.try_quit(&pass).is_ok(),
            10 => {
                let limit = r.below(200 * D as u64) as i128;
                let cover = r.below(10_001) as u32;
                let fee = r.below(2_001) as u32;
                let ok =
                    w.c.try_fund(&w.plan, &who, &amount, &limit, &cover, &fee)
                        .is_ok();
                funders[f].top_limit = funders[f].top_limit.max(limit);
                ok
            }
            11 | 12 => w.c.try_draw(&w.plan, &who, &amount, &2_000).is_ok(),
            13 => w.c.try_withdraw(&w.plan, &who, &amount).is_ok(),
            14 => match r.below(3) {
                0 => w.c.try_collect(&w.plan).is_ok(),
                1 => w.c.try_repay(&w.plan, &amount).is_ok(),
                _ => w.c.try_still_open(&w.plan).is_ok(),
            },
            _ => {
                w.wait(r.below(150));
                w.c.try_send_home(&pass).is_ok()
            }
        };
        worked += ok as u32;
        check(&w, &passes, &funders);
    }

    w.wait(SILENCE + 1);
    for (id, owner) in &passes {
        if !w.c.pass(id).over {
            w.c.send_home(id);
        }
        let used = w.c.pass(id).used as i128;
        assert_eq!(w.usd.balance(owner), 100 * D - used * 10 * D);
    }
    check(&w, &passes, &funders);
    assert_eq!(w.c.plan(&w.plan).locked, 0);
    worked
}

fn batch(n: u64) {
    let worked: u32 = (0..RUNS).map(|i| play(n * 1_000 + i)).sum();
    // Guards against a test that only ever exercises refusals.
    assert!(
        worked > RUNS as u32 * STEPS / 4,
        "only {worked} steps worked"
    );
}

// Separate tests so cargo runs them on separate cores.
#[test]
fn random_play_1() {
    batch(1);
}
#[test]
fn random_play_2() {
    batch(2);
}
#[test]
fn random_play_3() {
    batch(3);
}
#[test]
fn random_play_4() {
    batch(4);
}
