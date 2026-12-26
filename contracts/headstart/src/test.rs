extern crate std;
use super::*;
use core::cell::Cell;
use soroban_sdk::{
    testutils::{Address as _, Ledger, MockAuth, MockAuthInvoke},
    token::StellarAssetClient,
    IntoVal,
};

pub const D: i128 = 10_000_000; // one dollar
pub const SILENCE: u64 = 1_000;
pub const WINDOW: u64 = 100;

pub struct World {
    pub env: Env,
    pub c: HeadstartClient<'static>,
    pub usd: TokenClient<'static>,
    pub shop: Address,
    pub funder: Address,
    pub plan: u64,
    last_id: Cell<u64>,
}

impl World {
    /// A shop selling 10 classes at $10, with no funder yet.
    pub fn new() -> World {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(1_000_000);
        let sac = env.register_stellar_asset_contract_v2(Address::generate(&env));
        let id = env.register(Headstart, ());
        let c = HeadstartClient::new(&env, &id);
        let usd = TokenClient::new(&env, &sac.address());
        let shop = Address::generate(&env);
        let funder = Address::generate(&env);
        StellarAssetClient::new(&env, &usd.address).mint(&funder, &(1_000 * D));
        let name = String::from_str(&env, "Piano");
        let plan = 1;
        c.open_plan(
            &plan,
            &shop,
            &usd.address,
            &name,
            &(10 * D),
            &10,
            &SILENCE,
            &WINDOW,
        );
        World {
            env,
            c,
            usd,
            shop,
            funder,
            plan,
            last_id: Cell::new(0),
        }
    }

    /// The funder will be down $60 at most, for a 10% fee.
    pub fn funded() -> World {
        let w = World::new();
        w.c.fund(&w.plan, &w.funder, &(100 * D), &(60 * D), &6_600, &1_000);
        w
    }

    pub fn customer(&self) -> Address {
        let a = Address::generate(&self.env);
        StellarAssetClient::new(&self.env, &self.usd.address).mint(&a, &(100 * D));
        a
    }

    pub fn new_id(&self) -> u64 {
        self.last_id.set(self.last_id.get() + 1);
        self.last_id.get()
    }

    pub fn buy(&self, who: &Address) -> u64 {
        let id = self.new_id();
        self.c.buy(&id, &self.plan, who);
        id
    }

    pub fn wait(&self, secs: u64) {
        let t = self.env.ledger().timestamp();
        self.env.ledger().set_timestamp(t + secs);
    }

    fn draw(&self, dollars: i128) -> Result<(), Error> {
        match self
            .c
            .try_draw(&self.plan, &self.funder, &(dollars * D), &1_000)
        {
            Ok(r) => {
                r.unwrap();
                Ok(())
            }
            Err(e) => Err(e.unwrap()),
        }
    }
}

macro_rules! refused {
    ($call:expr, $err:expr) => {
        assert_eq!($call.err().unwrap().unwrap(), $err)
    };
}

#[test]
fn the_story_shop_closes_after_three_classes() {
    let w = World::funded();
    let ana = w.customer();
    let pass = w.buy(&ana);
    w.draw(60).unwrap();
    assert_eq!(w.usd.balance(&w.shop), 60 * D);
    assert_eq!(w.c.plan(&w.plan).owed, 66 * D);

    for used in 0..3 {
        w.c.check_in(&pass, &used);
    }
    w.c.close(&w.plan);
    // The customer signs nothing here.
    assert_eq!(w.c.send_home(&pass), 70 * D);

    assert_eq!(w.usd.balance(&ana), 70 * D);
    let l = w.c.line(&w.plan, &w.funder);
    assert_eq!(l.advanced - l.repaid, 30 * D); // the funder's loss
    assert_eq!(w.c.plan(&w.plan).earned, 0);
    w.c.withdraw(&w.plan, &w.funder, &l.idle);
    assert_eq!(w.usd.balance(&w.c.address), 0);
}

#[test]
fn a_full_course_pays_everyone() {
    let w = World::funded();
    let ana = w.customer();
    let pass = w.buy(&ana);
    w.draw(60).unwrap();
    for used in 0..10 {
        w.c.check_in(&pass, &used);
    }
    assert_eq!(w.c.collect(&w.plan), 34 * D);
    assert_eq!(w.usd.balance(&w.shop), 94 * D);
    w.c.withdraw(&w.plan, &w.funder, &(106 * D));
    assert_eq!(w.usd.balance(&w.funder), 1_006 * D);
    assert_eq!(w.usd.balance(&w.c.address), 0);
    refused!(w.c.try_quit(&pass), Error::PassOver);
}

#[test]
fn a_fake_customer_cannot_take_more_than_the_limit() {
    let w = World::funded();
    // The shop buys its own pass, draws, quits with a full refund, and repeats.
    for round in 0..5 {
        let fake = w.customer();
        let pass = w.buy(&fake);
        let got = w.draw(60);
        assert_eq!(got.is_ok(), round == 0);
        assert_eq!(w.c.quit(&pass), 100 * D);
    }
    let l = w.c.line(&w.plan, &w.funder);
    assert_eq!(l.advanced - l.repaid, 60 * D);
    assert_eq!(l.idle, 40 * D);
}

#[test]
fn debt_of_a_cancelled_pass_is_repaid_by_other_classes() {
    let w = World::funded();
    let (ana, ben) = (w.customer(), w.customer());
    let a = w.buy(&ana);
    let b = w.buy(&ben);
    w.draw(60).unwrap();
    assert_eq!(w.c.quit(&a), 100 * D);
    for used in 0..7 {
        w.c.check_in(&b, &used);
    }
    let p = w.c.plan(&w.plan);
    assert_eq!((p.owed, p.earned), (0, 4 * D));
}

#[test]
fn draw_refusals() {
    let w = World::funded();
    refused!(
        w.c.try_draw(&w.plan, &w.funder, &D, &1_000),
        Error::OverCover
    );
    w.buy(&w.customer());
    refused!(
        w.c.try_draw(&w.plan, &w.funder, &0, &1_000),
        Error::BadInput
    );
    refused!(
        w.c.try_draw(&w.plan, &w.funder, &D, &999),
        Error::FeeTooHigh
    );
    assert_eq!(w.draw(61), Err(Error::OverLimit));
    assert_eq!(w.draw(101), Err(Error::NotEnoughIdle));
    w.c.fund(&w.plan, &w.funder, &0, &(90 * D), &6_600, &1_000);
    assert_eq!(w.draw(61), Err(Error::OverCover));
    w.draw(60).unwrap();

    let other = w.customer();
    w.c.fund(&w.plan, &other, &(50 * D), &(50 * D), &10_000, &0);
    refused!(
        w.c.try_draw(&w.plan, &other, &D, &0),
        Error::OtherFunderOwed
    );
    w.wait(SILENCE + 1);
    assert_eq!(w.draw(1), Err(Error::ShopSilent));
}

#[test]
fn limit_reopens_as_the_shop_repays() {
    let w = World::funded();
    w.buy(&w.customer());
    w.draw(60).unwrap();
    assert_eq!(w.draw(1), Err(Error::OverLimit));
    w.c.repay(&w.plan, &(20 * D));
    assert_eq!(w.c.plan(&w.plan).owed, 46 * D);
    w.draw(18).unwrap();
    refused!(w.c.try_repay(&w.plan, &(1_000 * D)), Error::BadInput);
}

#[test]
fn new_terms_do_not_touch_old_debt() {
    let w = World::funded();
    w.buy(&w.customer());
    w.draw(60).unwrap();
    w.c.fund(&w.plan, &w.funder, &0, &0, &0, &10_000);
    assert_eq!(w.c.plan(&w.plan).owed, 66 * D);
}

#[test]
fn marked_class_becomes_final_unless_the_customer_objects() {
    let w = World::new();
    let pass = w.buy(&w.customer());
    w.c.mark(&pass, &0);
    refused!(w.c.try_mark(&pass, &0), Error::AlreadyMarked);
    refused!(w.c.try_settle(&pass), Error::TooEarly);
    w.c.object(&pass);
    refused!(w.c.try_settle(&pass), Error::NothingMarked);
    refused!(w.c.try_object(&pass), Error::NothingMarked);

    w.c.mark(&pass, &0);
    w.wait(WINDOW);
    refused!(w.c.try_object(&pass), Error::StaleCount);
    w.c.settle(&pass);
    assert_eq!(w.c.pass(&pass).used, 1);
    assert_eq!(w.c.plan(&w.plan).earned, 10 * D);
}

#[test]
fn a_mark_and_a_check_in_spend_one_class() {
    let w = World::new();
    let pass = w.buy(&w.customer());
    w.c.mark(&pass, &0);
    w.c.check_in(&pass, &0);
    refused!(w.c.try_settle(&pass), Error::NothingMarked);
    refused!(w.c.try_check_in(&pass, &0), Error::StaleCount);
    refused!(w.c.try_mark(&pass, &0), Error::StaleCount);
    assert_eq!(w.c.pass(&pass).used, 1);
}

#[test]
fn quitting_returns_a_disputable_class_but_not_a_final_one() {
    let w = World::new();
    let a = w.buy(&w.customer());
    let b = w.buy(&w.customer());
    w.c.mark(&a, &0);
    assert_eq!(w.c.quit(&a), 100 * D);
    w.c.mark(&b, &0);
    w.wait(WINDOW);
    assert_eq!(w.c.quit(&b), 90 * D);
    assert_eq!(w.c.collect(&w.plan), 10 * D);
}

#[test]
fn silence_is_enough_to_send_money_home() {
    let w = World::new();
    let ana = w.customer();
    let pass = w.buy(&ana);
    w.wait(SILENCE);
    refused!(w.c.try_send_home(&pass), Error::ShopActive);
    w.c.still_open(&w.plan);
    w.wait(SILENCE);
    refused!(w.c.try_send_home(&pass), Error::ShopActive);
    w.wait(1);
    refused!(
        w.c.try_buy(&w.new_id(), &w.plan, &w.customer()),
        Error::ShopSilent
    );
    refused!(w.c.try_mark(&pass, &0), Error::ShopSilent);
    assert_eq!(w.c.send_home(&pass), 100 * D);
    assert_eq!(w.usd.balance(&ana), 100 * D);
    refused!(w.c.try_send_home(&pass), Error::PassOver);
}

#[test]
fn a_closed_plan_stays_closed() {
    let w = World::funded();
    let pass = w.buy(&w.customer());
    w.c.close(&w.plan);
    refused!(w.c.try_close(&w.plan), Error::PlanClosed);
    refused!(w.c.try_still_open(&w.plan), Error::PlanClosed);
    refused!(
        w.c.try_buy(&w.new_id(), &w.plan, &w.customer()),
        Error::PlanClosed
    );
    refused!(w.c.try_check_in(&pass, &0), Error::PlanClosed);
    assert_eq!(w.draw(1), Err(Error::PlanClosed));
}

#[test]
fn bad_plans_and_offers_are_refused() {
    let w = World::new();
    let n = String::from_str(&w.env, "x");
    let t = &w.usd.address;
    for (price, classes, silence, window) in [
        (0, 1, 1, 1),
        (-1, 1, 1, 1),
        (MAX_PRICE + 1, 1, 1, 1),
        (1, 0, 1, 1),
        (1, MAX_CLASSES + 1, 1, 1),
        (1, 1, 0, 1),
        (1, 1, MAX_WAIT + 1, 1),
        (1, 1, 1, 0),
    ] {
        refused!(
            w.c.try_open_plan(&2, &w.shop, t, &n, &price, &classes, &silence, &window),
            Error::BadInput
        );
    }
    for (deposit, limit, cover, fee) in [(-1, 1, 1, 1), (1, -1, 1, 1), (1, 1, 10_001, 1)] {
        refused!(
            w.c.try_fund(&w.plan, &w.funder, &deposit, &limit, &cover, &fee),
            Error::BadInput
        );
    }
    refused!(w.c.try_withdraw(&w.plan, &w.funder, &1), Error::NotFound);
    refused!(w.c.try_collect(&w.plan), Error::NothingToCollect);
    refused!(w.c.try_plan(&99), Error::NotFound);
    refused!(w.c.try_pass(&99), Error::NotFound);
}

#[test]
fn withdraw_only_reaches_idle_money() {
    let w = World::funded();
    w.buy(&w.customer());
    w.draw(60).unwrap();
    refused!(
        w.c.try_withdraw(&w.plan, &w.funder, &(40 * D + 1)),
        Error::NotEnoughIdle
    );
    refused!(w.c.try_withdraw(&w.plan, &w.funder, &-1), Error::BadInput);
    w.c.withdraw(&w.plan, &w.funder, &(40 * D));
}

#[test]
fn every_role_must_sign_for_itself() {
    let w = World::funded();
    let ana = w.customer();
    let pass = w.buy(&ana);
    let thief = Address::generate(&w.env);
    // From here on, only the thief's signature exists.
    w.env.set_auths(&[]);
    assert!(w.c.try_check_in(&pass, &0).is_err());
    assert!(w.c.try_quit(&pass).is_err());
    assert!(w.c.try_mark(&pass, &0).is_err());
    assert!(w.c.try_close(&w.plan).is_err());
    assert!(w.c.try_still_open(&w.plan).is_err());
    assert!(w.c.try_draw(&w.plan, &w.funder, &D, &1_000).is_err());
    assert!(w.c.try_withdraw(&w.plan, &w.funder, &D).is_err());
    assert!(w.c.try_fund(&w.plan, &w.funder, &0, &0, &0, &0).is_err());
    assert!(w.c.try_buy(&w.new_id(), &w.plan, &ana).is_err());
    let signed_by_thief = MockAuth {
        address: &thief,
        invoke: &MockAuthInvoke {
            contract: &w.c.address,
            fn_name: "check_in",
            args: (pass, 0u32).into_val(&w.env),
            sub_invokes: &[],
        },
    };
    assert!(w
        .c
        .mock_auths(&[signed_by_thief])
        .try_check_in(&pass, &0)
        .is_err());
    // The owner's own signature works.
    let signed_by_ana = MockAuth {
        address: &ana,
        invoke: &MockAuthInvoke {
            contract: &w.c.address,
            fn_name: "check_in",
            args: (pass, 0u32).into_val(&w.env),
            sub_invokes: &[],
        },
    };
    w.c.mock_auths(&[signed_by_ana]).check_in(&pass, &0);
    assert_eq!(w.c.pass(&pass).used, 1);
}

#[test]
fn an_id_can_only_be_used_once() {
    let w = World::new();
    let ana = w.customer();
    let pass = w.buy(&ana);
    refused!(w.c.try_buy(&pass, &w.plan, &w.customer()), Error::IdTaken);
    assert_eq!(w.c.pass(&pass).owner, ana);
    let n = String::from_str(&w.env, "x");
    refused!(
        w.c.try_open_plan(&w.plan, &w.shop, &w.usd.address, &n, &1, &1, &1, &1),
        Error::IdTaken
    );
}
