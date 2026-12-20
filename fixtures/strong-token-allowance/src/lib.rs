#![no_std]

use soroban_sdk::{contract, contractimpl, token, Address, Env};

#[contract]
pub struct AllowanceManager;

#[contractimpl]
impl AllowanceManager {
    pub fn grant(
        env: Env,
        token_id: Address,
        owner: Address,
        spender: Address,
        amount: i128,
        expiration_ledger: u32,
    ) -> i128 {
        owner.require_auth();
        let client = token::Client::new(&env, &token_id);
        client.approve(&owner, &spender, &amount, &expiration_ledger);
        amount
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::{Address as _, Ledger as _};

    #[test]
    fn asserts_allowance_state_and_spendable_balance() {
        let env = Env::default();
        // The approval is a nested token call, so allow non-root authorization.
        env.mock_all_auths_allowing_non_root_auth();
        let issuer = Address::generate(&env);
        let token_id = env.register_stellar_asset_contract_v2(issuer).address();
        let owner = Address::generate(&env);
        let spender = Address::generate(&env);
        let recipient = Address::generate(&env);
        token::StellarAssetClient::new(&env, &token_id).mint(&owner, &100);

        let contract_id = env.register(AllowanceManager, ());
        let client = AllowanceManagerClient::new(&env, &contract_id);
        assert_eq!(client.grant(&token_id, &owner, &spender, &50, &1_000), 50);

        // Strong: the allowance must be owner -> spender, never the reverse.
        let token = token::Client::new(&env, &token_id);
        assert_eq!(token.allowance(&owner, &spender), 50);
        assert_eq!(token.allowance(&spender, &owner), 0);

        // And the spender can actually move the owner's funds.
        token.transfer_from(&spender, &owner, &recipient, &30);
        assert_eq!(token.balance(&owner), 70);
        assert_eq!(token.balance(&recipient), 30);
        assert_eq!(token.allowance(&owner, &spender), 20);
    }

    #[test]
    fn allowance_expires_only_after_the_expiration_ledger() {
        let env = Env::default();
        env.ledger().set_sequence_number(100);
        env.mock_all_auths_allowing_non_root_auth();
        let issuer = Address::generate(&env);
        let token_id = env.register_stellar_asset_contract_v2(issuer).address();
        let owner = Address::generate(&env);
        let spender = Address::generate(&env);
        let recipient = Address::generate(&env);
        token::StellarAssetClient::new(&env, &token_id).mint(&owner, &100);
        let contract_id = env.register(AllowanceManager, ());
        let manager = AllowanceManagerClient::new(&env, &contract_id);
        let token = token::Client::new(&env, &token_id);
        let expires = 110;

        assert_eq!(manager.grant(&token_id, &owner, &spender, &50, &expires), 50);
        assert_eq!(token.allowance(&owner, &spender), 50);

        env.ledger().set_sequence_number(expires - 1);
        token.transfer_from(&spender, &owner, &recipient, &10);
        assert_eq!(token.allowance(&owner, &spender), 40);

        // SDK 25.3.0 treats expiration_ledger < current_ledger as expired:
        // the grant is still spendable at the expiration ledger itself.
        env.ledger().set_sequence_number(expires);
        assert_eq!(token.allowance(&owner, &spender), 40);
        token.transfer_from(&spender, &owner, &recipient, &10);
        assert_eq!(token.allowance(&owner, &spender), 30);
        assert_eq!(token.balance(&owner), 80);
        assert_eq!(token.balance(&recipient), 20);

        env.ledger().set_sequence_number(expires + 1);
        assert_eq!(token.allowance(&owner, &spender), 0);
        assert!(token
            .try_transfer_from(&spender, &owner, &recipient, &1)
            .is_err());
        assert_eq!(token.balance(&owner), 80);
        assert_eq!(token.balance(&recipient), 20);
        assert_eq!(token.allowance(&owner, &spender), 0);

        // A fresh approval restores spending; expiry does not consume balances.
        let renewed_expiration = expires + 10;
        assert_eq!(
            manager.grant(&token_id, &owner, &spender, &15, &renewed_expiration),
            15
        );
        token.transfer_from(&spender, &owner, &recipient, &15);
        assert_eq!(token.allowance(&owner, &spender), 0);
        assert_eq!(token.balance(&owner), 65);
        assert_eq!(token.balance(&recipient), 35);
    }

    #[test]
    fn past_expiration_cannot_create_a_spendable_allowance() {
        let env = Env::default();
        env.ledger().set_sequence_number(100);
        env.mock_all_auths_allowing_non_root_auth();
        let issuer = Address::generate(&env);
        let token_id = env.register_stellar_asset_contract_v2(issuer).address();
        let owner = Address::generate(&env);
        let spender = Address::generate(&env);
        token::StellarAssetClient::new(&env, &token_id).mint(&owner, &100);
        let contract_id = env.register(AllowanceManager, ());
        let manager = AllowanceManagerClient::new(&env, &contract_id);
        let token = token::Client::new(&env, &token_id);

        assert_eq!(manager.grant(&token_id, &owner, &spender, &25, &110), 25);
        assert_eq!(token.allowance(&owner, &spender), 25);
        assert!(manager
            .try_grant(&token_id, &owner, &spender, &50, &99)
            .is_err());
        assert_eq!(token.allowance(&owner, &spender), 25);
        assert_eq!(token.balance(&owner), 100);
    }
}
