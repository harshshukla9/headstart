#![no_std]
//! Headstart: prepaid passes where the shop gets cash today and the customer
//! still gets every unused class back if the shop closes.
//!
//! Two promises hold whatever the shop does:
//!
//! 1. Customer: the price of every unused class stays in this contract. It can
//!    only become earned (the owner agreed, or did not object in time) or go
//!    back to the owner.
//! 2. Funder: `advanced - repaid` never rises above the limit the funder set,
//!    even if every customer is the shop in disguise.
//!
//! There is no admin, no upgrade and no pause.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token::TokenClient,
    Address, Env, String,
};

const BPS: i128 = 10_000;
const MAX_CLASSES: u32 = 1_000;
const MAX_PRICE: i128 = 1_000_000_000_000_000_000;
const MAX_NAME: u32 = 64;
const MAX_WAIT: u64 = 90 * 24 * 60 * 60;
const TTL_MIN: u32 = 30 * 17_280;
const TTL_MAX: u32 = 120 * 17_280;

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    NotFound = 1,
    BadInput = 2,
    PlanClosed = 3,
    /// The shop has been quiet too long, so money can only go home.
    ShopSilent = 4,
    PassOver = 5,
    /// The caller's view of the pass is out of date (for example a double tap).
    StaleCount = 6,
    AlreadyMarked = 7,
    NothingMarked = 8,
    /// The customer can still object.
    TooEarly = 9,
    /// The shop is open and active, so only the owner can end the pass.
    ShopActive = 10,
    OverLimit = 11,
    OverCover = 12,
    NotEnoughIdle = 13,
    FeeTooHigh = 14,
    OtherFunderOwed = 15,
    NothingToCollect = 16,
    /// Someone already used this id. Pick another.
    IdTaken = 17,
}

/// What a shop sells: a number of classes at a fixed price.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub shop: Address,
    pub token: Address,
    pub name: String,
    pub class_price: i128,
    pub classes: u32,
    /// Seconds of shop silence after which anyone may send money home.
    pub silence: u64,
    /// Seconds a customer has to object to a class the shop marked.
    pub object_window: u64,
    pub last_active: u64,
    pub closed: bool,
    /// Value of all unused classes on live passes.
    pub locked: i128,
    /// Earned by the shop and not collected yet.
    pub earned: i128,
    /// Still to be paid to `funder` out of future classes.
    pub owed: i128,
    pub funder: Option<Address>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pass {
    pub plan: u64,
    pub owner: Address,
    pub used: u32,
    pub bought_at: u64,
    /// When a class marked by the shop becomes final. 0 means none is marked.
    pub marked_until: u64,
    pub over: bool,
}

/// One funder's offer to one plan.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    /// Funder's money in the contract, free to advance or withdraw.
    pub idle: i128,
    /// The most the funder can ever be down: `advanced - repaid <= limit`
    /// is required for every new advance.
    pub limit: i128,
    /// Debt may not exceed this share of the plan's locked money.
    pub cover_bps: u32,
    pub fee_bps: u32,
    pub advanced: i128,
    pub repaid: i128,
}

#[contracttype]
enum Key {
    Plan(u64),
    Pass(u64),
    Line(u64, Address),
}

#[contractevent]
pub struct PlanOpened {
    #[topic]
    pub plan: u64,
    #[topic]
    pub shop: Address,
}

#[contractevent]
pub struct PlanEnded {
    #[topic]
    pub plan: u64,
}

#[contractevent]
pub struct Bought {
    #[topic]
    pub plan: u64,
    #[topic]
    pub owner: Address,
    pub pass: u64,
    pub paid: i128,
}

#[contractevent]
pub struct Marked {
    #[topic]
    pub pass: u64,
    pub until: u64,
}

#[contractevent]
pub struct Objected {
    #[topic]
    pub pass: u64,
}

#[contractevent]
pub struct Delivered {
    #[topic]
    pub plan: u64,
    #[topic]
    pub pass: u64,
    pub used: u32,
    pub to_funder: i128,
    pub to_shop: i128,
}

#[contractevent]
pub struct Refunded {
    #[topic]
    pub plan: u64,
    #[topic]
    pub pass: u64,
    pub owner: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Advanced {
    #[topic]
    pub plan: u64,
    #[topic]
    pub funder: Address,
    pub amount: i128,
    pub owed: i128,
}

#[contractevent]
pub struct Repaid {
    #[topic]
    pub plan: u64,
    #[topic]
    pub funder: Address,
    pub amount: i128,
}

#[contract]
pub struct Headstart;

#[contractimpl]
impl Headstart {
    // ---------------------------------------------------------------- shop

    /// List a pass. The terms can never be changed afterwards.
    ///
    /// The caller picks a random `id`. A shared counter would make purchases
    /// that land in the same ledger fail, because each would expect to write
    /// the same next number.
    #[allow(clippy::too_many_arguments)]
    pub fn open_plan(
        env: Env,
        id: u64,
        shop: Address,
        token: Address,
        name: String,
        class_price: i128,
        classes: u32,
        silence: u64,
        object_window: u64,
    ) -> Result<(), Error> {
        shop.require_auth();
        let ok = (1..=MAX_PRICE).contains(&class_price)
            && (1..=MAX_CLASSES).contains(&classes)
            && (1..=MAX_WAIT).contains(&silence)
            && (1..=MAX_WAIT).contains(&object_window)
            && name.len() <= MAX_NAME;
        if !ok {
            return Err(Error::BadInput);
        }
        require_free(&env, &Key::Plan(id))?;
        let plan = Plan {
            shop: shop.clone(),
            token,
            name,
            class_price,
            classes,
            silence,
            object_window,
            last_active: now(&env),
            closed: false,
            locked: 0,
            earned: 0,
            owed: 0,
            funder: None,
        };
        save_plan(&env, id, &plan);
        PlanOpened { plan: id, shop }.publish(&env);
        Ok(())
    }

    /// "We are still open."
    pub fn still_open(env: Env, plan: u64) -> Result<(), Error> {
        let mut p = load_plan(&env, plan)?;
        p.shop.require_auth();
        require_open(&p)?;
        p.last_active = now(&env);
        save_plan(&env, plan, &p);
        Ok(())
    }

    /// Say a class happened. It becomes final if the customer does not object
    /// within the plan's window. Only one class per pass can be waiting.
    pub fn mark(env: Env, pass: u64, used: u32) -> Result<(), Error> {
        let (mut s, mut p) = load_live(&env, pass)?;
        p.shop.require_auth();
        require_active(&env, &p)?;
        if s.used != used {
            return Err(Error::StaleCount);
        }
        if s.marked_until != 0 {
            return Err(Error::AlreadyMarked);
        }
        s.marked_until = now(&env) + p.object_window;
        p.last_active = now(&env);
        save_plan(&env, s.plan, &p);
        save_pass(&env, pass, &s);
        Marked {
            pass,
            until: s.marked_until,
        }
        .publish(&env);
        Ok(())
    }

    /// Take cash now against classes already sold.
    pub fn draw(
        env: Env,
        plan: u64,
        funder: Address,
        amount: i128,
        max_fee_bps: u32,
    ) -> Result<(), Error> {
        let mut p = load_plan(&env, plan)?;
        p.shop.require_auth();
        require_active(&env, &p)?;
        if amount <= 0 {
            return Err(Error::BadInput);
        }
        if p.owed > 0 && p.funder.as_ref() != Some(&funder) {
            return Err(Error::OtherFunderOwed);
        }
        let mut l = load_line(&env, plan, &funder)?;
        if l.fee_bps > max_fee_bps {
            return Err(Error::FeeTooHigh);
        }
        if amount > l.idle {
            return Err(Error::NotEnoughIdle);
        }
        // Compared by subtraction so a huge `amount` cannot overflow.
        if amount > l.limit - (l.advanced - l.repaid) {
            return Err(Error::OverLimit);
        }
        let owed = p.owed + amount + ceil_bps(amount, l.fee_bps);
        if owed > p.locked * l.cover_bps as i128 / BPS {
            return Err(Error::OverCover);
        }
        l.idle -= amount;
        l.advanced += amount;
        p.owed = owed;
        p.funder = Some(funder.clone());
        p.last_active = now(&env);
        save_line(&env, plan, &funder, &l);
        save_plan(&env, plan, &p);
        pay_out(&env, &p.token, &p.shop, amount);
        Advanced {
            plan,
            funder,
            amount,
            owed,
        }
        .publish(&env);
        Ok(())
    }

    /// Pay an advance back early.
    pub fn repay(env: Env, plan: u64, amount: i128) -> Result<(), Error> {
        let mut p = load_plan(&env, plan)?;
        p.shop.require_auth();
        if amount <= 0 || amount > p.owed {
            return Err(Error::BadInput);
        }
        credit_funder(&env, plan, &mut p, amount)?;
        save_plan(&env, plan, &p);
        pay_in(&env, &p.token, &p.shop, amount);
        Ok(())
    }

    /// Move earned money to the shop.
    pub fn collect(env: Env, plan: u64) -> Result<i128, Error> {
        let mut p = load_plan(&env, plan)?;
        p.shop.require_auth();
        let amount = p.earned;
        if amount == 0 {
            return Err(Error::NothingToCollect);
        }
        p.earned = 0;
        save_plan(&env, plan, &p);
        pay_out(&env, &p.token, &p.shop, amount);
        Ok(amount)
    }

    /// Close for good. Every unused class can then be sent home by anyone.
    pub fn close(env: Env, plan: u64) -> Result<(), Error> {
        let mut p = load_plan(&env, plan)?;
        p.shop.require_auth();
        require_open(&p)?;
        p.closed = true;
        save_plan(&env, plan, &p);
        PlanEnded { plan }.publish(&env);
        Ok(())
    }

    // ------------------------------------------------------------ customer

    /// Pay for a whole pass. The money stays in this contract. The caller picks
    /// a random `id`, as in `open_plan`.
    pub fn buy(env: Env, id: u64, plan: u64, owner: Address) -> Result<(), Error> {
        owner.require_auth();
        require_free(&env, &Key::Pass(id))?;
        let mut p = load_plan(&env, plan)?;
        require_active(&env, &p)?;
        let paid = p.class_price * p.classes as i128;
        p.locked += paid;
        let s = Pass {
            plan,
            owner: owner.clone(),
            used: 0,
            bought_at: now(&env),
            marked_until: 0,
            over: false,
        };
        save_plan(&env, plan, &p);
        save_pass(&env, id, &s);
        pay_in(&env, &p.token, &owner, paid);
        Bought {
            plan,
            owner,
            pass: id,
            paid,
        }
        .publish(&env);
        Ok(())
    }

    /// The customer confirms one class. `used` is the count they saw, so a
    /// double tap cannot spend two classes.
    pub fn check_in(env: Env, pass: u64, used: u32) -> Result<(), Error> {
        let (mut s, mut p) = load_live(&env, pass)?;
        s.owner.require_auth();
        require_active(&env, &p)?;
        if s.used != used {
            return Err(Error::StaleCount);
        }
        p.last_active = now(&env);
        deliver(&env, pass, &mut s, &mut p)
    }

    /// The customer says a marked class did not happen.
    pub fn object(env: Env, pass: u64) -> Result<(), Error> {
        let (mut s, _) = load_live(&env, pass)?;
        s.owner.require_auth();
        if s.marked_until == 0 {
            return Err(Error::NothingMarked);
        }
        if now(&env) >= s.marked_until {
            return Err(Error::StaleCount);
        }
        s.marked_until = 0;
        save_pass(&env, pass, &s);
        Objected { pass }.publish(&env);
        Ok(())
    }

    /// The customer leaves with every unused class, whenever they like.
    pub fn quit(env: Env, pass: u64) -> Result<i128, Error> {
        let (s, p) = load_live(&env, pass)?;
        s.owner.require_auth();
        refund(&env, pass, s, p)
    }

    // -------------------------------------------------------------- funder

    /// Offer cash to one plan, or change the offer. `deposit` is added to the
    /// idle balance. New terms never affect money already advanced.
    pub fn fund(
        env: Env,
        plan: u64,
        funder: Address,
        deposit: i128,
        limit: i128,
        cover_bps: u32,
        fee_bps: u32,
    ) -> Result<(), Error> {
        funder.require_auth();
        let p = load_plan(&env, plan)?;
        let ok = (0..=MAX_PRICE).contains(&deposit)
            && (0..=MAX_PRICE).contains(&limit)
            && cover_bps as i128 <= BPS
            && fee_bps as i128 <= BPS;
        if !ok {
            return Err(Error::BadInput);
        }
        let mut l = load_line(&env, plan, &funder).unwrap_or(Line {
            idle: 0,
            limit: 0,
            cover_bps: 0,
            fee_bps: 0,
            advanced: 0,
            repaid: 0,
        });
        l.idle += deposit;
        l.limit = limit;
        l.cover_bps = cover_bps;
        l.fee_bps = fee_bps;
        save_line(&env, plan, &funder, &l);
        if deposit > 0 {
            pay_in(&env, &p.token, &funder, deposit);
        }
        Ok(())
    }

    /// Take back idle money, including repayments.
    pub fn withdraw(env: Env, plan: u64, funder: Address, amount: i128) -> Result<(), Error> {
        funder.require_auth();
        let p = load_plan(&env, plan)?;
        let mut l = load_line(&env, plan, &funder)?;
        if amount <= 0 {
            return Err(Error::BadInput);
        }
        if amount > l.idle {
            return Err(Error::NotEnoughIdle);
        }
        l.idle -= amount;
        save_line(&env, plan, &funder, &l);
        pay_out(&env, &p.token, &funder, amount);
        Ok(())
    }

    // -------------------------------------------------------------- anyone

    /// Make a marked class final once the time to object has passed.
    pub fn settle(env: Env, pass: u64) -> Result<(), Error> {
        let (mut s, mut p) = load_live(&env, pass)?;
        if s.marked_until == 0 {
            return Err(Error::NothingMarked);
        }
        if now(&env) < s.marked_until {
            return Err(Error::TooEarly);
        }
        deliver(&env, pass, &mut s, &mut p)
    }

    /// If the shop closed or went silent, return a pass's unused money to its
    /// owner. Anyone can call this, and only the owner can be paid.
    pub fn send_home(env: Env, pass: u64) -> Result<i128, Error> {
        let (s, p) = load_live(&env, pass)?;
        let quiet_since = p.last_active.max(s.bought_at);
        if !p.closed && now(&env) <= quiet_since + p.silence {
            return Err(Error::ShopActive);
        }
        refund(&env, pass, s, p)
    }

    // --------------------------------------------------------------- views

    pub fn plan(env: Env, plan: u64) -> Result<Plan, Error> {
        load_plan(&env, plan)
    }

    pub fn pass(env: Env, pass: u64) -> Result<Pass, Error> {
        get(&env, &Key::Pass(pass))
    }

    pub fn line(env: Env, plan: u64, funder: Address) -> Result<Line, Error> {
        load_line(&env, plan, &funder)
    }
}

// ------------------------------------------------------------------- rules

/// Turn one locked class into earned money: funder first, then shop.
fn deliver(env: &Env, id: u64, s: &mut Pass, p: &mut Plan) -> Result<(), Error> {
    s.used += 1;
    s.marked_until = 0;
    s.over = s.used == p.classes;
    p.locked -= p.class_price;
    let to_funder = p.class_price.min(p.owed);
    let to_shop = p.class_price - to_funder;
    if to_funder > 0 {
        credit_funder(env, s.plan, p, to_funder)?;
    }
    p.earned += to_shop;
    save_plan(env, s.plan, p);
    save_pass(env, id, s);
    Delivered {
        plan: s.plan,
        pass: id,
        used: s.used,
        to_funder,
        to_shop,
    }
    .publish(env);
    Ok(())
}

fn credit_funder(env: &Env, plan: u64, p: &mut Plan, amount: i128) -> Result<(), Error> {
    let funder = p.funder.clone().ok_or(Error::NotFound)?;
    let mut l = load_line(env, plan, &funder)?;
    p.owed -= amount;
    l.repaid += amount;
    l.idle += amount;
    save_line(env, plan, &funder, &l);
    Repaid {
        plan,
        funder,
        amount,
    }
    .publish(env);
    Ok(())
}

/// End a pass and return its unused money. A marked class whose objection
/// window has passed is already the shop's, so it is delivered first.
fn refund(env: &Env, id: u64, mut s: Pass, mut p: Plan) -> Result<i128, Error> {
    if s.marked_until != 0 && now(env) >= s.marked_until {
        deliver(env, id, &mut s, &mut p)?;
    }
    let amount = p.class_price * (p.classes - s.used) as i128;
    s.over = true;
    s.marked_until = 0;
    p.locked -= amount;
    save_plan(env, s.plan, &p);
    save_pass(env, id, &s);
    if amount > 0 {
        pay_out(env, &p.token, &s.owner, amount);
    }
    Refunded {
        plan: s.plan,
        pass: id,
        owner: s.owner,
        amount,
    }
    .publish(env);
    Ok(amount)
}

fn require_open(p: &Plan) -> Result<(), Error> {
    if p.closed {
        return Err(Error::PlanClosed);
    }
    Ok(())
}

fn require_active(env: &Env, p: &Plan) -> Result<(), Error> {
    require_open(p)?;
    if now(env) > p.last_active + p.silence {
        return Err(Error::ShopSilent);
    }
    Ok(())
}

/// Fees round up, so an advance is never free by rounding.
fn ceil_bps(amount: i128, bps: u32) -> i128 {
    (amount * bps as i128 + BPS - 1) / BPS
}

// ----------------------------------------------------------------- storage

fn now(env: &Env) -> u64 {
    env.ledger().timestamp()
}

fn pay_in(env: &Env, token: &Address, from: &Address, amount: i128) {
    TokenClient::new(env, token).transfer(from, env.current_contract_address(), &amount);
}

fn pay_out(env: &Env, token: &Address, to: &Address, amount: i128) {
    TokenClient::new(env, token).transfer(&env.current_contract_address(), to, &amount);
}

fn require_free(env: &Env, key: &Key) -> Result<(), Error> {
    if env.storage().persistent().has(key) {
        return Err(Error::IdTaken);
    }
    Ok(())
}

fn get<T: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &Key,
) -> Result<T, Error> {
    env.storage().persistent().get(key).ok_or(Error::NotFound)
}

fn put<T: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(env: &Env, key: &Key, value: &T) {
    let store = env.storage().persistent();
    store.set(key, value);
    store.extend_ttl(key, TTL_MIN, TTL_MAX);
    env.storage().instance().extend_ttl(TTL_MIN, TTL_MAX);
}

fn load_plan(env: &Env, id: u64) -> Result<Plan, Error> {
    get(env, &Key::Plan(id))
}

fn save_plan(env: &Env, id: u64, p: &Plan) {
    put(env, &Key::Plan(id), p);
}

fn save_pass(env: &Env, id: u64, s: &Pass) {
    put(env, &Key::Pass(id), s);
}

fn load_line(env: &Env, plan: u64, funder: &Address) -> Result<Line, Error> {
    get(env, &Key::Line(plan, funder.clone()))
}

fn save_line(env: &Env, plan: u64, funder: &Address, l: &Line) {
    put(env, &Key::Line(plan, funder.clone()), l);
}

/// A pass that still has money in it, with its plan.
fn load_live(env: &Env, id: u64) -> Result<(Pass, Plan), Error> {
    let s: Pass = get(env, &Key::Pass(id))?;
    if s.over {
        return Err(Error::PassOver);
    }
    let p = load_plan(env, s.plan)?;
    Ok((s, p))
}

#[cfg(test)]
mod test;
#[cfg(test)]
mod test_random;
