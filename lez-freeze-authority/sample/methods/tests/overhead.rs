//! Cycle counts per hop, from the real guest under the risc0 executor, the way the sequencer
//! runs it, and the bytes a private sender's request for clearance adds. Prints tables, so run
//! it with `--nocapture`.

use std::collections::{BTreeMap, BTreeSet};

use freeze_sample_core::{Balance, Config, Message, NOTICE_MAX, config_account};
use lee::program::Program;
use lee_core::account::{AccountId, Actor, ActorState};
use lee_core::execution_state::{Authority, BoundaryStep, Delivery, PublicExecutionContext};
use lee_core::program::{MessageEnvelope, ReceiveInput};
use lez_freeze_authority::lez_authority::{Clearance, Forwarded, LibraryMessage};
use lez_freeze_authority::{
    AuthoritySlot, FreezeOp, Holder, MARK, Slot, Wire, freeze_op, marker_actor,
};
use risc0_zkvm::{ExecutorEnv, default_executor};

const PROGRAM: AccountId = AccountId::new([0xA0; 32]);
const DEPLOYER: AccountId = PROGRAM;
const AUTHORITY: AccountId = AccountId::new([1; 32]);
const OWNER: AccountId = AccountId::new([2; 32]);
const RECIPIENT: AccountId = AccountId::new([3; 32]);
const BUDGET: u64 = 32 * 1024 * 1024;

fn actor(account: AccountId) -> Actor {
    Actor::new(account, PROGRAM)
}

fn config_actor() -> Actor {
    actor(config_account(PROGRAM))
}

/// `authorized`: the delivery holds the receiver's own grant, at a root its signature, at a
/// marker the config's seed.
fn input(
    receiver: Actor,
    from: Option<Actor>,
    authorized: bool,
    pre: Vec<u8>,
    message: &Wire<Message>,
) -> ReceiveInput {
    ReceiveInput {
        receiver,
        from,
        grants: authorized.then_some(receiver).into_iter().collect(),
        pre_state: ActorState::from(pre),
        message: borsh::to_vec(message).unwrap(),
    }
}

fn run(input: &ReceiveInput) -> u64 {
    let mut builder = ExecutorEnv::builder();
    builder.session_limit(Some(BUDGET));
    Program::write_receive_input(input, &mut builder).unwrap();
    let env = builder.build().unwrap();
    let info = default_executor()
        .execute(env, freeze_sample_methods::FREEZE_SAMPLE_ELF)
        .expect("the guest runs");
    info.cycles()
}

fn forwarded(message: &Wire<Message>) -> Wire<Message> {
    Wire::Library(LibraryMessage::Forwarded(Forwarded {
        via: None,
        inner: borsh::to_vec(message).unwrap(),
    }))
}

fn clearance(authorized: bool) -> Wire<Message> {
    Wire::Library(LibraryMessage::Clearance(Clearance { authorized }))
}

/// The freeze role's own message to the marker of `account`. The library keeps its type
/// private, so `variant` is a byte: 0 `Mark`, 1 `Unmark`, 2 `Check`.
fn to_marker(account: AccountId, variant: u8) -> Wire<Message> {
    Wire::Library(LibraryMessage::Own {
        role: "freeze".into(),
        key: *account.value(),
        message: vec![variant],
    })
}

fn marker(account: AccountId) -> Actor {
    marker_actor(config_actor(), account)
}

fn held(account: AccountId) -> AuthoritySlot {
    AuthoritySlot::held(Holder { account, via: None })
}

/// The config as the live run leaves it before the freeze: the deployer the admin, the
/// authority the freeze authority, not frozen.
fn appointed() -> Vec<u8> {
    with_notice("")
}

/// [`appointed`] with `notice` posted.
fn with_notice(notice: &str) -> Vec<u8> {
    let mut config = Config {
        admin: held(DEPLOYER),
        notice: notice.to_owned(),
        ..Config::default()
    };
    *config.freeze.authority_slot_mut() = held(AUTHORITY);
    borsh::to_vec(&config).unwrap()
}

fn balance(amount: u64) -> Vec<u8> {
    borsh::to_vec(&Balance { amount }).unwrap()
}

#[test]
fn cycles_per_hop() {
    let mint: Wire<Message> = Message::Mint {
        to: OWNER,
        amount: 5,
    }
    .into();
    let transfer: Wire<Message> = Message::Transfer {
        to: RECIPIENT,
        amount: 3,
    }
    .into();
    let freeze_account: Wire<Message> = freeze_op(FreezeOp::FreezeAccount { account: OWNER });
    let release_account: Wire<Message> = freeze_op(FreezeOp::ReleaseAccount { account: OWNER });
    let rows: Vec<(&str, ReceiveInput)> = vec![
        (
            "seat hop, Mint",
            input(actor(DEPLOYER), None, true, vec![], &mint),
        ),
        (
            "config hop, Mint, asks the admin's marker, sends the credit",
            input(
                config_actor(),
                Some(actor(DEPLOYER)),
                false,
                appointed(),
                &forwarded(&mint),
            ),
        ),
        (
            "owner hop, Credit from the config, asks for clearance",
            input(
                actor(OWNER),
                Some(config_actor()),
                false,
                vec![],
                &Message::Credit(5).into(),
            ),
        ),
        (
            "sender hop, Transfer, sends the credit, asks for clearance",
            input(actor(OWNER), None, true, balance(5), &transfer),
        ),
        (
            "recipient hop, Credit from the sender, asks for clearance",
            input(
                actor(RECIPIENT),
                Some(actor(OWNER)),
                false,
                vec![],
                &Message::Credit(3).into(),
            ),
        ),
        (
            "config, clearance for an account that did not sign",
            input(
                config_actor(),
                Some(actor(RECIPIENT)),
                false,
                appointed(),
                &clearance(false),
            ),
        ),
        (
            "config, clearance for an account that signed, asks the marker",
            input(
                config_actor(),
                Some(actor(OWNER)),
                false,
                appointed(),
                &clearance(true),
            ),
        ),
        (
            "config, clearance for an account that signed, asks the marker, the longest notice posted",
            input(
                config_actor(),
                Some(actor(OWNER)),
                false,
                with_notice(&"n".repeat(NOTICE_MAX)),
                &clearance(true),
            ),
        ),
        (
            "a caller's marker, Check, not frozen",
            input(
                marker(OWNER),
                Some(config_actor()),
                true,
                vec![],
                &to_marker(OWNER, 2),
            ),
        ),
        (
            "seat hop, FreezeAccount",
            input(actor(AUTHORITY), None, true, vec![], &freeze_account),
        ),
        (
            "config hop, FreezeAccount, sends Mark to the marker",
            input(
                config_actor(),
                Some(actor(AUTHORITY)),
                false,
                appointed(),
                &forwarded(&freeze_account),
            ),
        ),
        (
            "marker, Mark",
            input(
                marker(OWNER),
                Some(config_actor()),
                true,
                vec![],
                &to_marker(OWNER, 0),
            ),
        ),
        (
            "seat hop, ReleaseAccount",
            input(actor(AUTHORITY), None, true, vec![], &release_account),
        ),
        (
            "config hop, ReleaseAccount, sends Unmark to the marker",
            input(
                config_actor(),
                Some(actor(AUTHORITY)),
                false,
                appointed(),
                &forwarded(&release_account),
            ),
        ),
        (
            "marker, Unmark",
            input(
                marker(OWNER),
                Some(config_actor()),
                true,
                MARK.to_vec(),
                &to_marker(OWNER, 1),
            ),
        ),
    ];
    println!("\n| Hop | Cycles |\n| --- | ---: |");
    let mut by_name = BTreeMap::new();
    for (name, input) in &rows {
        let cycles = run(input);
        println!("| {name} | {cycles} |");
        by_name.insert(*name, cycles);
    }
    let unsigned = by_name["config, clearance for an account that did not sign"];
    let signed = by_name["config, clearance for an account that signed, asks the marker"];
    let check = by_name["a caller's marker, Check, not frozen"];
    let mint_cycles = by_name["seat hop, Mint"]
        + by_name["config hop, Mint, asks the admin's marker, sends the credit"]
        + by_name["owner hop, Credit from the config, asks for clearance"]
        + unsigned
        + check;
    let transfer_cycles = by_name["sender hop, Transfer, sends the credit, asks for clearance"]
        + by_name["recipient hop, Credit from the sender, asks for clearance"]
        + unsigned
        + signed
        + check;
    let freeze_cycles = by_name["seat hop, FreezeAccount"]
        + by_name["config hop, FreezeAccount, sends Mark to the marker"]
        + by_name["marker, Mark"];
    let release_cycles = by_name["seat hop, ReleaseAccount"]
        + by_name["config hop, ReleaseAccount, sends Unmark to the marker"]
        + by_name["marker, Unmark"];
    println!(
        "\n| Operation | Executions | Of them clearances | Of them at a marker | Cycles | Of them clearances | Of them at a marker |\n| --- | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    println!("| mint | 5 | 1 | 1 | {mint_cycles} | {unsigned} | {check} |");
    println!(
        "| transfer | 5 | 2 | 1 | {transfer_cycles} | {} | {check} |",
        unsigned + signed
    );
    println!(
        "| freeze one account | 3 | 0 | 1 | {freeze_cycles} | 0 | {} |",
        by_name["marker, Mark"]
    );
    println!(
        "| release one account | 3 | 0 | 1 | {release_cycles} | 0 | {} |",
        by_name["marker, Unmark"]
    );
    println!(
        "\nasking the marker at the config, a signed clearance less an unsigned one: {} cycles",
        signed - unsigned
    );
    println!(
        "\nprogram binary: {} bytes",
        freeze_sample_methods::FREEZE_SAMPLE_ELF.len()
    );
    for cycles in by_name.values() {
        assert!(*cycles > 0 && *cycles < BUDGET);
    }
}

#[test]
fn bytes_of_a_private_sender_s_request() {
    let declared = borsh::to_vec(&PublicExecutionContext::new(
        [(config_actor(), Authority::None)],
        Vec::<AccountId>::new(),
    ))
    .unwrap()
    .len()
        - borsh::to_vec(&PublicExecutionContext::default())
            .unwrap()
            .len();
    assert_eq!(declared, 65);
    let with_marker = borsh::to_vec(&PublicExecutionContext::new(
        [
            (config_actor(), Authority::None),
            (marker(OWNER), Authority::None),
        ],
        Vec::<AccountId>::new(),
    ))
    .unwrap()
    .len()
        - borsh::to_vec(&PublicExecutionContext::default())
            .unwrap()
            .len();
    assert_eq!(with_marker, 130);
    for authorized in [false, true] {
        let request = BoundaryStep::PrivateToPublic(Delivery {
            envelope: MessageEnvelope {
                from: actor(OWNER),
                to: config_actor(),
                message: borsh::to_vec(&clearance(authorized)).unwrap(),
            },
            grants: BTreeSet::new(),
            pda_seeds: BTreeSet::new(),
        });
        let bytes = borsh::to_vec(&request).unwrap().len()
            + borsh::to_vec(&BoundaryStep::EndPublicSubtree)
                .unwrap()
                .len();
        println!(
            "a private sender's request, authorized {authorized}: a {bytes}-byte boundary, plus 64 per grant"
        );
        assert_eq!(bytes, 145);
    }
    let marker = with_marker - declared;
    assert_eq!(with_marker + 145, 275);
    println!(
        "the config actor declared once per transaction: {declared} bytes, and the marker of each account that signed a request: {marker} bytes"
    );
    println!(
        "so one request an account did not sign {}, one it signed {}, and a signed and an unsigned one {}",
        declared + 145,
        with_marker + 145,
        with_marker + 2 * 145
    );
}
