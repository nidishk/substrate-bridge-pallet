//! Substrate Bridge Pallet
//!
//! Cross-chain bridge implementation with deposits, withdrawals, and relayers

use std::collections::HashMap;
use std::sync::RwLock;

pub type AccountId = u64;
pub type Balance = u128;
pub type ChainId = u32;
pub type Nonce = u64;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    InsufficientBalance,
    InvalidProof,
    AlreadyProcessed,
    NotRelayer,
    ChainNotSupported,
    InvalidSignature,
}

#[derive(Debug, Clone)]
pub struct BridgeMessage {
    pub source_chain: ChainId,
    pub dest_chain: ChainId,
    pub sender: AccountId,
    pub recipient: AccountId,
    pub amount: Balance,
    pub nonce: Nonce,
}

#[derive(Debug, Clone)]
pub struct Deposit {
    pub id: u64,
    pub chain_id: ChainId,
    pub sender: AccountId,
    pub recipient: AccountId,
    pub amount: Balance,
    pub processed: bool,
}

pub struct BridgePallet {
    deposits: RwLock<HashMap<u64, Deposit>>,
    processed_nonces: RwLock<HashMap<(ChainId, Nonce), bool>>,
    relayers: RwLock<HashMap<AccountId, bool>>,
    supported_chains: RwLock<HashMap<ChainId, bool>>,
    balances: RwLock<HashMap<AccountId, Balance>>,
    next_deposit_id: RwLock<u64>,
    this_chain_id: ChainId,
}

impl BridgePallet {
    pub fn new(chain_id: ChainId) -> Self {
        Self {
            deposits: RwLock::new(HashMap::new()),
            processed_nonces: RwLock::new(HashMap::new()),
            relayers: RwLock::new(HashMap::new()),
            supported_chains: RwLock::new(HashMap::new()),
            balances: RwLock::new(HashMap::new()),
            next_deposit_id: RwLock::new(1),
            this_chain_id: chain_id,
        }
    }

    pub fn add_relayer(&self, relayer: AccountId) {
        self.relayers.write().unwrap().insert(relayer, true);
    }

    pub fn add_supported_chain(&self, chain: ChainId) {
        self.supported_chains.write().unwrap().insert(chain, true);
    }

    pub fn set_balance(&self, account: AccountId, balance: Balance) {
        self.balances.write().unwrap().insert(account, balance);
    }

    pub fn lock_for_bridge(&self, sender: AccountId, dest_chain: ChainId, recipient: AccountId, amount: Balance) -> Result<u64, Error> {
        if !self.supported_chains.read().unwrap().contains_key(&dest_chain) {
            return Err(Error::ChainNotSupported);
        }

        let mut balances = self.balances.write().unwrap();
        let balance = balances.get(&sender).copied().unwrap_or(0);
        
        if balance < amount {
            return Err(Error::InsufficientBalance);
        }
        
        balances.insert(sender, balance - amount);
        
        let mut next_id = self.next_deposit_id.write().unwrap();
        let id = *next_id;
        *next_id += 1;
        
        self.deposits.write().unwrap().insert(id, Deposit {
            id,
            chain_id: dest_chain,
            sender,
            recipient,
            amount,
            processed: false,
        });
        
        Ok(id)
    }

    pub fn process_incoming(&self, relayer: AccountId, message: BridgeMessage) -> Result<(), Error> {
        if !self.relayers.read().unwrap().contains_key(&relayer) {
            return Err(Error::NotRelayer);
        }

        if message.dest_chain != self.this_chain_id {
            return Err(Error::ChainNotSupported);
        }

        let key = (message.source_chain, message.nonce);
        if self.processed_nonces.read().unwrap().contains_key(&key) {
            return Err(Error::AlreadyProcessed);
        }
        
        self.processed_nonces.write().unwrap().insert(key, true);
        
        let mut balances = self.balances.write().unwrap();
        let balance = balances.get(&message.recipient).copied().unwrap_or(0);
        balances.insert(message.recipient, balance + message.amount);
        
        Ok(())
    }

    pub fn get_balance(&self, account: AccountId) -> Balance {
        self.balances.read().unwrap().get(&account).copied().unwrap_or(0)
    }

    pub fn get_deposit(&self, id: u64) -> Option<Deposit> {
        self.deposits.read().unwrap().get(&id).cloned()
    }

    pub fn is_nonce_processed(&self, chain: ChainId, nonce: Nonce) -> bool {
        self.processed_nonces.read().unwrap().contains_key(&(chain, nonce))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> BridgePallet {
        let pallet = BridgePallet::new(1);
        pallet.add_supported_chain(2);
        pallet.add_relayer(100);
        pallet.set_balance(1, 10000);
        pallet
    }

    #[test]
    fn test_lock_for_bridge() {
        let pallet = setup();
        let id = pallet.lock_for_bridge(1, 2, 2, 500).unwrap();
        
        assert_eq!(pallet.get_balance(1), 9500);
        let deposit = pallet.get_deposit(id).unwrap();
        assert_eq!(deposit.amount, 500);
    }

    #[test]
    fn test_lock_insufficient() {
        let pallet = setup();
        let result = pallet.lock_for_bridge(1, 2, 2, 50000);
        assert_eq!(result, Err(Error::InsufficientBalance));
    }

    #[test]
    fn test_process_incoming() {
        let pallet = setup();
        let message = BridgeMessage {
            source_chain: 2,
            dest_chain: 1,
            sender: 10,
            recipient: 20,
            amount: 1000,
            nonce: 1,
        };
        
        pallet.process_incoming(100, message).unwrap();
        assert_eq!(pallet.get_balance(20), 1000);
    }

    #[test]
    fn test_double_process() {
        let pallet = setup();
        let message = BridgeMessage {
            source_chain: 2,
            dest_chain: 1,
            sender: 10,
            recipient: 20,
            amount: 1000,
            nonce: 1,
        };
        
        pallet.process_incoming(100, message.clone()).unwrap();
        let result = pallet.process_incoming(100, message);
        assert_eq!(result, Err(Error::AlreadyProcessed));
    }

    #[test]
    fn test_not_relayer() {
        let pallet = setup();
        let message = BridgeMessage {
            source_chain: 2,
            dest_chain: 1,
            sender: 10,
            recipient: 20,
            amount: 1000,
            nonce: 1,
        };
        
        let result = pallet.process_incoming(999, message);
        assert_eq!(result, Err(Error::NotRelayer));
    }
}
