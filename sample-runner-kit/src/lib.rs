//! What both sample runners share: a deployed program on a local sequencer, driven through the
//! LEZ wallet library.

use std::{fmt::Debug, marker::PhantomData};

use anyhow::{Context, Result, anyhow};
use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::{
    account::{AccountId, Actor},
    program::PdaSeed,
};
use sequencer_service_rpc::SequencerClient;
use wallet::{
    AccountIdentity, DeclaredFee, DryRunReport, ExecutionFailureKind, WalletCore,
    program_facades::program_loader::ProgramLoader,
};

pub use wallet::AccountMention;

/// A program deployed by this run, and the wallet that drives it with messages of type `M`.
pub struct Runner<M> {
    wallet: WalletCore<SequencerClient>,
    payer: AccountId,
    program: AccountId,
    message: PhantomData<fn(M)>,
}

impl<M: BorshSerialize> Runner<M> {
    /// Deploys the program binary named by the first argument, paid by the account named by the
    /// second. The wallet comes from the environment.
    pub async fn deploy(usage: &str) -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let bin = args.next().context(usage.to_owned())?;
        let payer: AccountId = args
            .next()
            .context(usage.to_owned())?
            .parse()
            .map_err(|error| anyhow!("payer account id: {error:?}"))?;
        let mut wallet = WalletCore::from_env()?;

        let bytecode = std::fs::read(&bin).with_context(|| format!("reading {bin}"))?;
        let user_elf_len = risc0_binfmt::ProgramBinary::decode(&bytecode)
            .map_err(|error| anyhow!("not a program binary: {error:?}"))?
            .user_elf
            .len();
        let segment_count = user_elf_len.div_ceil(program_loader_core::MAX_SEGMENT_DATA_LEN);
        let header = wallet.create_new_account_public(None).0;
        let segments: Vec<AccountId> =
            std::iter::repeat_with(|| wallet.create_new_account_public(None).0)
                .take(segment_count)
                .collect();
        wallet.store_persistent_data()?;
        let program = ProgramLoader(&wallet)
            .deploy(header, &segments, bytecode, true, Some(payer))
            .await?;
        let runner = Self {
            wallet,
            payer,
            program,
            message: PhantomData,
        };
        println!(
            "program {program:?}, header declared gas {}",
            runner.declared_gas()
        );
        Ok(runner)
    }

    /// The deployed program.
    pub fn program(&self) -> Program {
        Program(self.program)
    }

    /// A new public account whose key the wallet holds.
    pub fn new_account(&mut self) -> Result<AccountId> {
        let account = self.wallet.create_new_account_public(None).0;
        self.wallet.store_persistent_data()?;
        Ok(account)
    }

    /// Sends one root call over `accounts` and waits for inclusion.
    pub async fn call(&self, accounts: Vec<AccountMention>, message: &M, what: &str) -> Result<()> {
        let bytes = borsh::to_vec(message)?;
        let hash = self
            .wallet
            .send_pub_tx_paid_by(accounts, 0, bytes, Some(self.payer))
            .await
            .map_err(|error| anyhow!("{what}: {error:?}"))?;
        let (_tx, block) = self.wallet.poll_transaction(hash).await?;
        println!(
            "{what}: included in block {block:?}, declared gas {}",
            self.declared_gas()
        );
        Ok(())
    }

    /// Sends a call that must be refused with a text containing `needle`: the wallet's
    /// simulation has to report it, then the call goes on chain, is reverted there and leaves
    /// the state of every actor in `accounts` as it was.
    pub async fn refused(
        &mut self,
        accounts: Vec<AccountMention>,
        message: &M,
        needle: &str,
        what: &str,
    ) -> Result<()> {
        let bytes = borsh::to_vec(message)?;
        match self
            .wallet
            .send_pub_tx_paid_by(accounts.clone(), 0, bytes, Some(self.payer))
            .await
        {
            Err(ExecutionFailureKind::SimulatedRevert(reason)) if reason.contains(needle) => {
                println!("{what}: refused in simulation with {needle}");
            }
            other => {
                return Err(anyhow!(
                    "{what}: expected a simulated refusal with {needle}, got {other:?}"
                ));
            }
        }
        let actors: Vec<Actor> = accounts.iter().map(AccountMention::actor).collect();
        let before = self.states(&actors).await?;
        // Sent anyway, so the sequencer refuses it as well, not only the wallet.
        self.wallet.set_allow_revert(true);
        let sent = self.call(accounts, message, what).await;
        self.wallet.set_allow_revert(false);
        sent?;
        let after = self.states(&actors).await?;
        for ((actor, before), after) in actors.iter().zip(&before).zip(&after) {
            if before != after {
                return Err(anyhow!(
                    "{what}: the refused call changed the state of {:?}",
                    actor.account_id
                ));
            }
        }
        println!("{what}: nothing changed in {} actors", actors.len());
        Ok(())
    }

    /// Simulates a call without sending it and prints what the wallet measured: the cycles, or
    /// for a revert the whole budget it is charged, the transaction's wire size and its fee at
    /// the head. `reverts` is the text it must revert with.
    pub async fn measure(
        &mut self,
        accounts: Vec<AccountMention>,
        message: &M,
        reverts: Option<&str>,
        what: &str,
    ) -> Result<()> {
        let bytes = borsh::to_vec(message)?;
        self.wallet.set_dry_run(true);
        let sent = self
            .wallet
            .send_pub_tx_paid_by(accounts, 0, bytes, Some(self.payer))
            .await;
        self.wallet.set_dry_run(false);
        let Err(ExecutionFailureKind::DryRun(report)) = sent else {
            return Err(anyhow!("{what}: expected a dry run, got {sent:?}"));
        };
        let DryRunReport::Public {
            cycles,
            wire_bytes,
            fee_at_head,
            revert_reason,
            ..
        } = *report
        else {
            return Err(anyhow!("{what}: expected a public dry run, got {report:?}"));
        };
        match (reverts, &revert_reason) {
            (None, None) => {}
            (Some(needle), Some(reason)) if reason.contains(needle) => {}
            _ => {
                return Err(anyhow!(
                    "{what}: expected a revert with {reverts:?}, got {revert_reason:?}"
                ));
            }
        }
        if reverts.is_some() {
            println!(
                "{what}: reverts, charged the whole budget of {cycles}, {wire_bytes} wire bytes, fee at head {fee_at_head}"
            );
        } else {
            println!("{what}: {cycles} cycles, {wire_bytes} wire bytes, fee at head {fee_at_head}");
        }
        Ok(())
    }

    /// The bytes of the program's actor state on `account`, empty if it holds none.
    pub async fn raw_state(&self, account: AccountId) -> Result<Vec<u8>> {
        let actor = Actor::new(account, self.program);
        Ok(match self.wallet.get_account_view(actor).await? {
            None => Vec::new(),
            Some(view) => view.data.actor_state(self.program).to_vec(),
        })
    }

    /// The program's actor state on `account`, if it holds any.
    pub async fn state<T: BorshDeserialize>(&self, account: AccountId) -> Result<Option<T>> {
        let bytes = self.raw_state(account).await?;
        if bytes.is_empty() {
            return Ok(None);
        }
        borsh::from_slice(&bytes)
            .map(Some)
            .with_context(|| format!("the state of {account:?} does not decode"))
    }

    /// Reads the state on `account` back and compares it with what the step should have left.
    pub async fn expect<T: BorshDeserialize + Debug + PartialEq>(
        &self,
        account: AccountId,
        expected: Option<&T>,
        when: &str,
    ) -> Result<()> {
        let found: Option<T> = self.state(account).await?;
        println!("{when}: {found:?}");
        if found.as_ref() != expected {
            return Err(anyhow!("{when}: expected {expected:?}"));
        }
        Ok(())
    }

    async fn states(&self, actors: &[Actor]) -> Result<Vec<Vec<u8>>> {
        let mut states = Vec::with_capacity(actors.len());
        for actor in actors {
            states.push(self.raw_state(actor.account_id).await?);
        }
        Ok(states)
    }

    /// The gas the wallet measured and declared for its last send.
    fn declared_gas(&self) -> String {
        match self.wallet.take_declared_fee() {
            Some(DeclaredFee::Public(fee)) => format!("{:?}", fee.gas_limit),
            _ => "none".to_owned(),
        }
    }
}

/// A deployed program, for naming its actors in a transaction.
#[derive(Clone, Copy)]
pub struct Program(AccountId);

impl Program {
    /// The program's id. Its key is the deployer's, so the deployer signs as this account.
    pub fn id(self) -> AccountId {
        self.0
    }

    /// The program's actor on `account`, which signs.
    pub fn seat(self, account: AccountId) -> AccountMention {
        AccountIdentity::Public(account).select_program_actor_state(self.0)
    }

    /// The program's actor on `account`, which does not sign.
    pub fn unsigned(self, account: AccountId) -> AccountMention {
        AccountIdentity::PublicNoSign(account).select_program_actor_state(self.0)
    }

    /// The program's actor on its own account at `seed`.
    pub fn pda(self, seed: PdaSeed) -> AccountMention {
        AccountIdentity::PublicPda {
            program: self.0,
            seed,
        }
        .select_program_actor_state(self.0)
        .without_authorization()
    }
}
