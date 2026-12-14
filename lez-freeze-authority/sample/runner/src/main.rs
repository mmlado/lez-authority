//! Drives the token sample on a local sequencer and reads the state back after each step: the
//! admin's `Init`, a mint, the freeze authority appointed, replaced and revoked, a freeze with
//! no freeze authority refused, a second mint, the freeze authority appointed again, and a mint
//! by the admin to itself. Every mint and transfer names the marker of the account that sends
//! it. Then a transfer between two owners, the wallet's measure of a transfer of 1 between the
//! same owners with and without the config actor and without the sender's marker, and a transfer
//! without the config actor, without the sender's marker or without the sender's signature, all
//! three refused. Then the freeze: the freeze authority freezes the program, a mint and a
//! transfer are refused, the admin's notice runs through the freeze, the admin replaces the
//! freeze authority while frozen, the successor releases, the admin clears the notice and mints
//! again, and a transfer lands. Then one account frozen: the freeze authority freezes an owner,
//! a second freeze of it is refused, its transfer is refused, a transfer to it lands, also one it
//! co-signs, and after its release its transfer lands again.
//!
//! Usage: freeze-sample-runner <freeze-sample.bin> <payer account id>

use anyhow::{Result, anyhow};
use freeze_sample_core::{Balance, CONFIG_SEED, Config, Message, config_account};
use lee_core::account::{AccountId, Actor};
use lez_freeze_authority::{
    AuthoritySlot, FreezeOp, Holder, MARK, Op, Slot, Wire, admin_op, freeze_authority_op,
    freeze_op, marker_actor,
};
use sample_runner_kit::Runner;

const NOTICE: &str = "frozen for review";
const UNDECLARED: &str = "which is neither a declared public actor nor private";

#[tokio::main]
async fn main() -> Result<()> {
    let mut runner: Runner<Wire<Message>> =
        Runner::deploy("usage: freeze-sample-runner <freeze-sample.bin> <payer account id>")
            .await?;
    let program = runner.program();
    // The header account is the program's id, and its key is the deployer's.
    let deployer = program.id();
    let config_id = config_account(deployer);
    let authority = runner.new_account()?;
    let successor = runner.new_account()?;
    let stranger = runner.new_account()?;
    println!("config    {config_id:?}");
    println!("authority {authority:?}");
    println!("successor {successor:?}");
    println!("stranger  {stranger:?}");

    let config = || program.pda(CONFIG_SEED);
    let seat = |account: AccountId| program.seat(account);
    let owner = |account: AccountId| program.unsigned(account);
    let marker = |account: AccountId| {
        owner(marker_actor(Actor::new(config_id, deployer), account).account_id)
    };
    let send = |sender: AccountId| vec![seat(sender), config()];
    let mint = |to: AccountId, amount: u64| Message::Mint { to, amount }.into();
    let nominate = |next: AccountId| freeze_authority_op(Op::Nominate { next });
    let accept = || freeze_authority_op(Op::Accept { pda_seed: None });
    let freeze = || freeze_op(FreezeOp::Freeze);
    let release = || freeze_op(FreezeOp::Release);
    let notice = |text: &str| -> Wire<Message> { Message::SetNotice(text.to_owned()).into() };
    let transfer =
        |to: AccountId, amount: u64| -> Wire<Message> { Message::Transfer { to, amount }.into() };
    let freeze_account = |account| freeze_op(FreezeOp::FreezeAccount { account });
    let release_account = |account| freeze_op(FreezeOp::ReleaseAccount { account });
    // Both actors ask the config, which asks the sender's marker, so all four are named.
    let between =
        |from: AccountId, to: AccountId| vec![seat(from), config(), owner(to), marker(from)];
    let over =
        |sender: AccountId, account: AccountId| vec![seat(sender), config(), marker(account)];

    // The deployer is the program's own account, so the admin's gate lets it through.
    runner
        .call(send(deployer), &admin_op(Op::Init), "init")
        .await?;
    let expected = with_freeze(deployer, AuthoritySlot::Unset);
    runner
        .expect(
            config_id,
            Some(&expected),
            "after init, the freeze slot unset",
        )
        .await?;

    let to_owner = |sender: AccountId, to: AccountId| {
        let mut accounts = vec![seat(sender), config(), marker(sender)];
        if to != sender {
            accounts.push(owner(to));
        }
        accounts
    };
    runner
        .call(to_owner(deployer, authority), &mint(authority, 5), "mint")
        .await?;
    check_balance(&runner, authority, 5, "after the mint").await?;
    runner
        .refused(
            to_owner(stranger, authority),
            &mint(authority, 5),
            "lez-authority/admin E103:",
            "a stranger's mint",
        )
        .await?;

    runner
        .refused(
            send(deployer),
            &freeze_authority_op(Op::Init),
            "lez-authority/freeze E137:",
            "the freeze role's init",
        )
        .await?;
    runner
        .refused(
            send(stranger),
            &nominate(stranger),
            "lez-freeze-authority/freeze E208:",
            "a stranger's nomination",
        )
        .await?;

    runner
        .call(send(deployer), &nominate(authority), "appoint")
        .await?;
    let expected = with_freeze(deployer, AuthoritySlot::Offered { nominee: authority });
    runner
        .expect(config_id, Some(&expected), "after the admin's offer")
        .await?;

    runner
        .refused(
            send(stranger),
            &accept(),
            "lez-authority/freeze E114:",
            "a stranger's accept",
        )
        .await?;
    runner.call(send(authority), &accept(), "accept").await?;
    let expected = with_freeze(deployer, held(authority));
    runner
        .expect(config_id, Some(&expected), "after the first appointment")
        .await?;

    runner
        .call(send(deployer), &nominate(successor), "replace")
        .await?;
    let offered = AuthoritySlot::Held {
        holder: Holder {
            account: authority,
            via: None,
        },
        nominee: Some(successor),
    };
    let expected = with_freeze(deployer, offered.clone());
    runner
        .expect(
            config_id,
            Some(&expected),
            "after the admin's offer, the authority still holds",
        )
        .await?;
    runner
        .call(send(successor), &accept(), "the successor's accept")
        .await?;
    let expected = with_freeze(deployer, held(successor));
    runner
        .expect(config_id, Some(&expected), "after the replacement")
        .await?;
    runner
        .refused(
            send(authority),
            &nominate(stranger),
            "lez-freeze-authority/freeze E208:",
            "the replaced freeze authority's nomination",
        )
        .await?;

    let renounce = freeze_authority_op(Op::Renounce);
    runner.call(send(deployer), &renounce, "revoke").await?;
    let expected = with_freeze(deployer, AuthoritySlot::Unset);
    runner
        .expect(config_id, Some(&expected), "after the revoke")
        .await?;
    runner
        .refused(
            send(successor),
            &nominate(stranger),
            "lez-freeze-authority/freeze E208:",
            "the revoked freeze authority's nomination",
        )
        .await?;
    runner
        .refused(
            send(successor),
            &freeze(),
            "lez-authority/freeze E131:",
            "a freeze with no freeze authority",
        )
        .await?;

    // The config is the first mint's again, so the gas difference is the balance alone.
    runner
        .call(
            to_owner(deployer, authority),
            &mint(authority, 3),
            "second mint",
        )
        .await?;
    check_balance(&runner, authority, 8, "after the second mint").await?;

    runner
        .call(send(deployer), &nominate(authority), "appoint again")
        .await?;
    runner
        .call(send(authority), &accept(), "the second accept")
        .await?;
    let expected = with_freeze(deployer, held(authority));
    runner
        .expect(config_id, Some(&expected), "after appointing again")
        .await?;

    runner
        .call(
            to_owner(deployer, deployer),
            &mint(deployer, 2),
            "the admin's mint to itself",
        )
        .await?;
    check_balance(&runner, deployer, 2, "after the admin's mint to itself").await?;

    runner
        .call(
            between(authority, successor),
            &transfer(successor, 3),
            "a transfer",
        )
        .await?;
    check_balance(&runner, authority, 5, "after it, the sender").await?;
    check_balance(&runner, successor, 3, "after it, the recipient").await?;
    runner
        .measure(
            between(authority, successor),
            &transfer(successor, 1),
            None,
            "measure a transfer",
        )
        .await?;
    runner
        .measure(
            vec![seat(authority), owner(successor), marker(authority)],
            &transfer(successor, 1),
            Some(UNDECLARED),
            "measure it without the config actor",
        )
        .await?;
    runner
        .measure(
            vec![seat(authority), config(), owner(successor)],
            &transfer(successor, 1),
            Some(UNDECLARED),
            "measure it without the sender's marker",
        )
        .await?;
    runner
        .refused(
            vec![seat(authority), owner(successor), marker(authority)],
            &transfer(successor, 3),
            UNDECLARED,
            "a transfer without the config actor",
        )
        .await?;
    runner
        .refused(
            vec![seat(authority), config(), owner(successor)],
            &transfer(successor, 3),
            UNDECLARED,
            "a transfer without the sender's marker",
        )
        .await?;
    runner
        .refused(
            vec![
                owner(authority),
                config(),
                owner(successor),
                marker(authority),
            ],
            &transfer(successor, 3),
            "the sender must sign the transfer",
            "an unsigned transfer",
        )
        .await?;

    runner
        .refused(
            send(deployer),
            &freeze(),
            "lez-authority/freeze E103:",
            "the admin's freeze",
        )
        .await?;
    runner.call(send(authority), &freeze(), "freeze").await?;
    check_frozen(&runner, &expected, "after the freeze").await?;
    runner
        .refused(
            to_owner(deployer, authority),
            &mint(authority, 1),
            "lez-freeze-authority/freeze E217:",
            "a mint while frozen",
        )
        .await?;
    runner
        .refused(
            between(authority, successor),
            &transfer(successor, 1),
            "lez-freeze-authority/freeze E217:",
            "a transfer while frozen",
        )
        .await?;
    runner
        .refused(
            send(stranger),
            &notice(NOTICE),
            "lez-authority/admin E103:",
            "a stranger's notice while frozen",
        )
        .await?;
    runner
        .call(
            send(deployer),
            &notice(NOTICE),
            "the admin's notice while frozen",
        )
        .await?;
    let expected = Config {
        notice: NOTICE.to_owned(),
        ..expected
    };
    check_frozen(&runner, &expected, "after the notice").await?;

    runner
        .call(send(deployer), &nominate(successor), "replace while frozen")
        .await?;
    let expected = Config {
        notice: NOTICE.to_owned(),
        ..with_freeze(deployer, offered)
    };
    check_frozen(&runner, &expected, "after the admin's offer while frozen").await?;
    runner
        .call(
            send(successor),
            &accept(),
            "the successor's accept while frozen",
        )
        .await?;
    let expected = Config {
        notice: NOTICE.to_owned(),
        ..with_freeze(deployer, held(successor))
    };
    check_frozen(&runner, &expected, "after the replacement while frozen").await?;
    runner
        .refused(
            send(authority),
            &release(),
            "lez-authority/freeze E103:",
            "the replaced freeze authority's release",
        )
        .await?;
    runner.call(send(successor), &release(), "release").await?;
    runner
        .expect(config_id, Some(&expected), "after the release")
        .await?;
    runner
        .call(send(deployer), &notice(""), "the admin clears the notice")
        .await?;
    let expected = with_freeze(deployer, held(successor));
    runner
        .expect(config_id, Some(&expected), "after the notice is cleared")
        .await?;
    runner
        .call(
            to_owner(deployer, authority),
            &mint(authority, 1),
            "a mint after the release",
        )
        .await?;
    check_balance(&runner, authority, 6, "after the mint after the release").await?;
    runner
        .call(
            between(successor, authority),
            &transfer(authority, 1),
            "a transfer after the release",
        )
        .await?;
    check_balance(&runner, successor, 2, "after it, the sender").await?;
    check_balance(&runner, authority, 7, "after it, the recipient").await?;

    check_marker(&runner, authority, false, "before the account's freeze").await?;
    runner
        .call(
            over(successor, authority),
            &freeze_account(authority),
            "freeze one account",
        )
        .await?;
    runner
        .expect(config_id, Some(&expected), "after it, the config unchanged")
        .await?;
    check_marker(&runner, authority, true, "after it").await?;
    runner
        .refused(
            over(successor, authority),
            &freeze_account(authority),
            "lez-freeze-authority/freeze E213:",
            "a second freeze of the account",
        )
        .await?;
    runner
        .refused(
            between(authority, successor),
            &transfer(successor, 1),
            "lez-freeze-authority/freeze E218:",
            "a frozen account's transfer",
        )
        .await?;
    runner
        .call(
            between(successor, authority),
            &transfer(authority, 1),
            "a transfer to the frozen account",
        )
        .await?;
    check_balance(&runner, successor, 1, "after it, the sender").await?;
    check_balance(&runner, authority, 8, "after it, the recipient").await?;
    // No marker for the recipient: its credit carries no grant, signed or not.
    runner
        .call(
            vec![
                seat(successor),
                config(),
                seat(authority),
                marker(successor),
            ],
            &transfer(authority, 1),
            "a transfer to the frozen account, which co-signs it",
        )
        .await?;
    check_balance(&runner, successor, 0, "after it, the sender").await?;
    check_balance(&runner, authority, 9, "after it, the recipient").await?;
    runner
        .call(
            over(successor, authority),
            &release_account(authority),
            "release the account",
        )
        .await?;
    check_marker(&runner, authority, false, "after it").await?;
    runner
        .call(
            between(authority, successor),
            &transfer(successor, 2),
            "the released account's transfer",
        )
        .await?;
    check_balance(&runner, authority, 7, "after it, the sender").await?;
    check_balance(&runner, successor, 2, "after it, the recipient").await?;

    println!(
        "all steps behaved. Each refused call was refused in the wallet's simulation, then included on chain, and changed nothing."
    );
    Ok(())
}

fn held(account: AccountId) -> AuthoritySlot {
    AuthoritySlot::held(Holder { account, via: None })
}

/// The config with `admin` as the admin and `freeze` as the freeze slot's holder part.
fn with_freeze(admin: AccountId, freeze: AuthoritySlot) -> Config {
    let mut config = Config {
        admin: held(admin),
        ..Config::default()
    };
    *config.freeze.authority_slot_mut() = freeze;
    config
}

/// Reads an owner's balance back and compares it with what the step should have left.
async fn check_balance(
    runner: &Runner<Wire<Message>>,
    account: AccountId,
    expected: u64,
    when: &str,
) -> Result<()> {
    let found: Balance = runner.state(account).await?.unwrap_or_default();
    println!("{when}: {found:?}");
    if found.amount != expected {
        return Err(anyhow!("{when}: expected {expected}"));
    }
    Ok(())
}

/// Reads the config of a frozen program back. A client reads the freeze flag but cannot set it,
/// so the freeze slot is compared part by part.
async fn check_frozen(runner: &Runner<Wire<Message>>, expected: &Config, when: &str) -> Result<()> {
    let config = config_account(runner.program().id());
    let found: Option<Config> = runner.state(config).await?;
    println!("{when}: {found:?}");
    let matches = found.as_ref().is_some_and(|found| {
        found.freeze.is_frozen()
            && found.freeze.authority_slot() == expected.freeze.authority_slot()
            && Config {
                freeze: expected.freeze.clone(),
                ..found.clone()
            } == *expected
    });
    if !matches {
        return Err(anyhow!("{when}: expected {expected:?}, frozen"));
    }
    Ok(())
}

/// Reads the marker of `account` back: the freeze's mark when `frozen`, else no state.
async fn check_marker(
    runner: &Runner<Wire<Message>>,
    account: AccountId,
    frozen: bool,
    when: &str,
) -> Result<()> {
    let program = runner.program().id();
    let marker = marker_actor(Actor::new(config_account(program), program), account);
    let found = runner.raw_state(marker.account_id).await?;
    println!("{when}: the marker holds {} bytes", found.len());
    let expected: &[u8] = if frozen { &MARK } else { &[] };
    if found != expected {
        return Err(anyhow!("{when}: expected the marker frozen: {frozen}"));
    }
    Ok(())
}
