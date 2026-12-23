//! The rules of the ledger, with no networking or storage.
//!
//! There are no blocks and no global order. Each account numbers its own
//! payments; a payment is final once validators holding more than two thirds
//! of the stake have voted for it. Two different payments with the same
//! number can never both reach that threshold, because any two such groups
//! of validators share an honest member, and an honest validator votes for
//! only one payment per account and number.

pub mod agree;
pub mod attendance;
pub mod close;
pub mod delegation;
pub mod genesis;
pub mod release;
pub mod state;
pub mod types;
pub mod versions;
pub mod work;

pub use delegation::{Delegations, Operator};
pub use genesis::{Allocation, BitcoinBlock, Committee, Fees, Genesis, RandomXFrom, SeatAddresses, Work, Member, ValidatorInfo, VerifyError};
pub use state::{
    Accepted, Account, Applied, CancelError, Checked, Credit, Escrow, Escrows, FEES, FORFEITED, Income, LocksProof, MINT, REWARDS, Proofs, Reject, Revealed, Sale, Sales, Signer,
    State, account_root, delegations_root,
    authorized,
};
pub use types::{
    AccountId, Certificate, Confirmation, Kind, Order, Receipt, COIN, SPARE_HEIGHT, Signature, SignedBy,
    SignedOrder, STAKE_PROOF_LEAF, Validator, Vote, address, coins, lock_hash, LOCK_EPOCHS, SALE_DEPTH, SALE_EPOCHS, SALE_SECRETS, secrets_root, confirmation_item, parse_coins, sign_stake_proof, stake_proof_item,
};
