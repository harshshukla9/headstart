#![no_std]
//! Testnet only. Admin of the demo dollar: hands anyone a fixed amount of play money.
use soroban_sdk::{contract, contractimpl, contracttype, token::StellarAssetClient, Address, Env};

/// 1,000 demo dollars (7 decimals).
pub const DRIP: i128 = 1_000 * 10_000_000;

#[contracttype]
enum Key {
    Token,
}

#[contract]
pub struct Faucet;

#[contractimpl]
impl Faucet {
    pub fn __constructor(env: Env, token: Address) {
        env.storage().instance().set(&Key::Token, &token);
    }

    pub fn drip(env: Env, to: Address) {
        env.storage().instance().extend_ttl(100_000, 500_000);
        let token: Address = env.storage().instance().get(&Key::Token).unwrap();
        StellarAssetClient::new(&env, &token).mint(&to, &DRIP);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::{testutils::Address as _, token::TokenClient};

    #[test]
    fn drips_a_fixed_amount() {
        let env = Env::default();
        env.mock_all_auths();
        let sac = env.register_stellar_asset_contract_v2(Address::generate(&env));
        let id = env.register(Faucet, (sac.address(),));
        StellarAssetClient::new(&env, &sac.address()).set_admin(&id);
        let user = Address::generate(&env);
        FaucetClient::new(&env, &id).drip(&user);
        assert_eq!(TokenClient::new(&env, &sac.address()).balance(&user), DRIP);
    }
}
