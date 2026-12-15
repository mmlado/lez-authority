# lez-admin-authority

[![CI](https://github.com/mmlado/lez-authority/actions/workflows/ci.yml/badge.svg)](https://github.com/mmlado/lez-authority/actions/workflows/ci.yml)
[![Consumer build](https://github.com/mmlado/lez-authority/actions/workflows/consumer-build.yml/badge.svg)](https://github.com/mmlado/lez-authority/actions/workflows/consumer-build.yml)
[![Audit](https://github.com/mmlado/lez-authority/actions/workflows/audit.yml/badge.svg)](https://github.com/mmlado/lez-authority/actions/workflows/audit.yml)
[![Version](https://img.shields.io/github/v/tag/mmlado/lez-authority?include_prereleases&sort=semver&label=version)](https://github.com/mmlado/lez-authority/releases)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-1.98.1-93450a?logo=rust)](../rust-toolchain.toml)


Single-admin authority for LEZ actor programs (LEZ 0.4): one admin per program, installed by the deployer, handed over by nominate and accept, renounceable, and checked before the handler for every message marked `#[only(Admin)]`, the way `onlyOwner` marks a Solidity function. The program stays a plain LEZ program. A pure Rust library with no SPEL dependency, built on [lez-authority](../README.md), which owns the guard, the routing and the slot. The admin is one role of lez-authority's role sets, and [lez-freeze-authority](../lez-freeze-authority/README.md) adds a second, a freeze authority, without changing the admin. A SPEL shim (level 3) is planned.

Status: `v0.3.0-alpha.1`. See [Versioning and stability](#versioning-and-stability) for what a release promises. Pinned to logos-execution-zone `v0.4.1` (2026-11-30), with lez-authority of the same release. The v0.2.4 line lives in [spel-admin-authority](https://github.com/mmlado/spel-admin-authority) and stays as it is. Coming from it: [docs/migration-from-v0.2.md](docs/migration-from-v0.2.md).

## What it does

A plain LEZ program keeps its own message enum, its own state, and its own handler under `lee_core::actor_entrypoint!`. With the admin it adds a slot field to its config, marks the admin-only messages, and puts one attribute on the handler. The guard in front of the handler runs the admin's operations, checks the admin before every `#[only(Admin)]` message, and refuses a handler that changed the slot.

```rust
use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::program::{PdaSeed, ReceiveInput, Response};
use lez_admin_authority::{Admin, AuthoritySlot, Gated, HasSlot};

const CONFIG_SEED: PdaSeed = lez_admin_authority::seed(b"lez-admin-sample-minimal/v1");

#[derive(Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, HasSlot)]
struct Config {
    open_value: u64,
    admin_value: u64,
    #[slot(Admin)]
    admin: AuthoritySlot,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, Gated)]
enum Message {
    SetOpenValue(u64),
    #[only(Admin)]
    SetAdminValue(u64),
}

#[lez_admin_authority::admin(config = Config, seed = CONFIG_SEED)]
fn handle_message(input: &ReceiveInput, message: Message) -> Response {
    let mut config: Config = borsh::from_slice(&input.pre_state).expect("the config decodes");
    match message {
        Message::SetOpenValue(value) => config.open_value = value,
        Message::SetAdminValue(value) => config.admin_value = value,
    }
    Response::set_state(borsh::to_vec(&config).expect("the config encodes"))
}

lee_core::actor_entrypoint!(handle_message);
```

That is [`sample-minimal`](sample-minimal/src/main.rs) without its tests, a complete program. Compared with the same program without an admin, the integrator adds three things:

- the `admin` field marked `#[slot(Admin)]`, with `HasSlot` derived,
- `Gated` derived on the message enum, and `#[only(Admin)]` on each admin-only message,
- the `admin` attribute on the handler.

The handler, its signature and the entry point are what they would be without the library. `#[only(Admin)]` is what `#[require_admin]` was in v0.2, and `#[slot(Admin)]` is what `#[admin_slot]` was. The admin's operations, `Init`, `Nominate`, `Accept` and `Renounce`, are not in the program's enum: a client sends them with `admin_op`, and the handler never sees them. The admin defines no operations of its own, so `AdminOp::Own` is refused (E108). Without the macros a program writes what they write, as lez-authority's [`examples/owner_by_hand.rs`](../examples/owner_by_hand.rs) shows for a role named `Owner`.

## How a message travels

LEZ 0.4 hands a handler the grants its delivery holds, and the admin's grant shows on every path only at the admin's own actor. So an admin operation, or a message that needs the admin, goes to the sender's own actor under the program first, the seat, which forwards it to the config account naming the program that reached it. Any other message runs where it is sent, as it would without the library.

```text
open:        client ──► wherever it is sent, the config for config state

admin-only:  client ──► (admin, P) ──forward──► (config, P)
                        authorized?             forward from an actor of P?
                                                from == admin, via matches?
                                                then the handler

to another   client ──► (admin, P) ──forward──► (config, P) ──send──► (target, P)
account:                                        admin checked,        from == (config, P) exactly?
                                                the handler sends     then the handler
```

Identity comes from the engine's `from` at every hop, never from a field in the message. The admin is an account together with the program it acts through: none for a key signing at top level, the owning program for a PDA. Both must match. The hop-by-hop protocol, with every check and its code, is in [lez-authority's routing document](../docs/routing.md).

## Layout

| Crate | Purpose |
| --- | --- |
| [`lez-admin-authority`](lez-admin-authority/) | The library: the `Admin` role and its rules, `AdminOp` and `admin_op` for clients, the `admin` attribute, and what a program needs from lez-authority, the derives among it. |
| [`lez-admin-authority-macros`](lez-admin-authority-macros/) | The `admin` attribute: lez-authority's `guard` with the admin as the role. |
| [`fixtures/renamed-admin`](fixtures/renamed-admin/) | A program that names this crate under another key and uses the attribute, compiled with the workspace's tests. |
| [`sample`](sample/) | The reference program: an open setter, an admin-only setter, and a per-account value the admin sets on another account of the program. |
| [`sample/core`](sample/core/) | The sample's types without guest code, so the runner and the tests share them. |
| [`sample/methods`](sample/methods/) | Builds the sample into the program binary the loader deploys, and measures its [overhead](docs/overhead.md). A standalone workspace, needs the risc0 toolchain. |
| [`sample/runner`](sample/runner/) | Drives the sample on a local dev sequencer through the LEZ wallet library: the reference client, with its wallet calls in [`sample-runner-kit`](../sample-runner-kit/). A standalone workspace with its own lock, since it links the LEZ wallet stack. |
| [`sample-minimal`](sample-minimal/) | The program above: one file, one account. |
| [`ci/consumer-fixture`](ci/consumer-fixture/) | A downstream program on the published library, checked in CI and built as a guest weekly. |

## Adding as a dependency

```toml
[dependencies]
borsh = { version = "1", features = ["derive"] }
lee_core = { git = "https://github.com/logos-blockchain/logos-execution-zone", tag = "v0.4.1" }
lez-admin-authority = { git = "https://github.com/mmlado/lez-authority", tag = "v0.3.0-alpha.1" }
```

The `lee_core` source must match the one this repo pins, spelt the same way: cargo treats a tag and a rev as different sources even when they point at the same commit, and two copies of `lee_core` do not compile. `lez-authority` comes in transitively.

The guest builds with the risc0 toolchain, installed through `rzup`, at risc0 3.1.0 and Rust 1.94.1, the versions [`sample/RUN.md`](sample/RUN.md) names. [`ci/consumer-fixture`](ci/consumer-fixture/) is the smallest complete setup: a methods crate with `risc0_build::embed_methods` and a guest crate that depends on this library.

## Integration steps

1. **Put the slot in your config.** One `AuthoritySlot` field marked `#[slot(Admin)]`, and `Default` and `HasSlot` derived on the struct. Make the default a safe state: `Init` writes it, and your settings follow as admin-only messages. The config lives on the config account, a PDA of the program id and a seed you choose with `seed(b"..")`, at most 32 bytes.
2. **Mark the admin-only messages.** Derive `Gated` on your message enum and put `#[only(Admin)]` on each admin-only message. A message the program sends from the config to another of its accounts gets `#[from_config]`, so nobody else can send it. Each message is checked by its variant, before your handler runs, so a rule that depends on the message's data or the program's state splits into an open variant and an admin-only one. Your enum keeps its variants and their order, and stays below 255 variants.
3. **Put the attribute on your handler.** `#[lez_admin_authority::admin(config = Config, seed = CONFIG_SEED)]` on `fn handle_message(input: &ReceiveInput, message: Message) -> Response`, under `lee_core::actor_entrypoint!(handle_message)` as always. Add `genesis = KEY` for a [genesis key](#init-gate).
4. **Build and deploy** the guest through a methods crate, as `sample/methods` does, and deploy the program binary with the wallet's program loader, immutable. The header account becomes the program id, and the key that deployed it is the deployer's.
5. **Send `Init`** from the deployer's seat, as `admin_op(AdminOp::Init)`. Until it lands the config account is empty and every message there is refused, so there is no window for anyone else. The deployer is the first admin.
6. **Hand over or renounce** with `Nominate`, `Accept` and `Renounce`, see [Two-step handover](#two-step-handover).

[`docs/authority-lifecycle.md`](docs/authority-lifecycle.md) covers the states, the transitions with their checks, and the PDA admin.

## Sending messages

There is no IDL and no CLI for 0.4 yet. A client builds a transaction with the LEZ wallet library, naming the root actor, every actor reached, and the signers. A program message is encoded with Borsh as your enum. An admin operation is `admin_op(op)`, which starts with the byte 255 so it never reads as one of yours. The transaction shapes of the sample, as [the runner](sample/runner/src/main.rs) sends them:

| Step | Root actor | Actors | Signer | Message |
| --- | --- | --- | --- | --- |
| init | the deployer's seat | seat, config | the deployer | `admin_op(Init)` |
| open setter | the config | config | nobody, the payer pays | `SetOpenValue(7)` |
| admin setter | the admin's seat | seat, config | the admin | `SetAdminValue(9)` |
| target setter | the admin's seat | seat, config, target | the admin | `SetTargetValue { target, value }` |
| nominate | the admin's seat | seat, config | the admin | `admin_op(Nominate { next })` |
| accept | the nominee's seat | seat, config | the nominee | `admin_op(Accept { pda_seed: None })` |
| renounce | the admin's seat | seat, config | the admin | `admin_op(Renounce)` |

In wallet terms a seat is `AccountIdentity::Public(account).select_program_actor_state(program)`, the config is `AccountIdentity::PublicPda { program, seed }` on the same program without authorization, and a target the wallet holds the key for is `PublicNoSign`. The wallet supplies the config account's PDA evidence from the mention. A client crate that builds these for any program is [issue #1](https://github.com/mmlado/lez-admin-authority/issues/1).

The wallet runs each transaction before it sends it. A transaction the guard refuses is not sent: the wallet returns `SimulatedRevert` with the refusal text, such as `lez-authority/admin E103: the signing account is not the admin`. With `set_allow_revert(true)` the wallet sends it anyway, and it is included, reverted, and charged all the gas it declared, with the text in the sequencer log. Read the config back with `get_account_view` on the config actor and decode your `Config`. The runner checks each refused step both ways, through [`sample-runner-kit`](../sample-runner-kit/src/lib.rs), which holds the wallet calls of both samples' runners. [`sample/RUN.md`](sample/RUN.md) walks through a run on a local dev sequencer.

## Testing the reject

The attribute's output is an ordinary function of your crate, so a host test reaches the admin check the way a transaction does: it feeds `handle_message` the `ReceiveInput` of each hop. [`sample-minimal`](sample-minimal/src/main.rs) does it with two helpers and a test that `cargo test --workspace` runs:

```rust
fn run(
    receiver: Actor,
    from: Option<Actor>,
    authorized: bool,
    pre: Vec<u8>,
    message: Wire<Message>,
) -> Transition {
    let input = ReceiveInput {
        receiver,
        from,
        grants: authorized.then_some(receiver).into_iter().collect(),
        pre_state: ActorState::from(pre),
        message: borsh::to_vec(&message).unwrap(),
    };
    handle_message(&input, message).into_transition(input)
}

/// The sender's own actor forwards, then the config handles what it forwarded.
fn through_seat(sender: AccountId, pre: Vec<u8>, message: Wire<Message>) -> Transition {
    let hop = run(Actor::new(sender, PROGRAM), None, true, Vec::new(), message);
    let [SyncMessage { message, .. }] =
        <[SyncMessage; 1]>::try_from(hop.response.sync_messages).unwrap();
    run(
        config_actor(),
        Some(Actor::new(sender, PROGRAM)),
        false,
        pre,
        borsh::from_slice(&message).unwrap(),
    )
}

#[test]
#[should_panic(expected = "E103: the signing account is not the admin")]
fn a_stranger_is_refused() {
    let _transition = through_seat(
        STRANGER,
        borsh::to_vec(&initialized()).unwrap(),
        Message::SetAdminValue(1).into(),
    );
}
```

A program that writes the guard call by hand, as lez-authority's [`examples/owner_by_hand.rs`](../examples/owner_by_hand.rs) does, can call `try_guard` with its own handler and get the refusal as a value instead of a panic.

## Init gate

By default only the program's own account installs the first admin, through its seat at top level. On LEZ 0.4 the program id is the loader header account, and the deployer holds its key, so the race between deployment and the first `Init` that v0.2 had does not exist: a stranger's `Init` is refused with E117 and the config account stays empty. A program deployed with a mutable header keeps a super-admin in that key, because the header's holder can swap the code. Deploy immutable.

`genesis = KEY` on the attribute is for a program whose header account is not a key. The key is written into the program, so it is part of the program id, and only that key installs itself as the first admin. There is no environment variable: the gate is code, and two builds with different keys are two programs.

Both gates refuse an account reached through a program. The first admin is always a key at top level. A PDA becomes admin by accepting a nomination.

## Two-step handover

The admin nominates, the nominee accepts, each in its own transaction with one signer. Nothing moves until the accept, so a mistyped id only costs a second nomination. A later nomination replaces an earlier one, the all-zero id cancels, and renounce drops a pending nomination.

A PDA nominee accepts through the program that derives it: that program sends `admin_op(Accept { pda_seed: Some(seed) })` to the nominee's seat by a sync call with the seed as a grant, and the config checks that the seed derives the nominee under that program. From then on the PDA acts only through that program. A multisig vault is the expected case, with the vault account as the admin.

There is no one-step transfer. A PDA cannot co-sign a transaction, nothing on 0.4 exports a message for offline co-signing, and one shape serves keys and PDAs alike.

## Other accounts

A program whose admin writes to accounts other than the config sends to them from the handler, as any LEZ program does: the handler of an admin-only message returns a response that sends a message to the target's actor under the program. Mark that message `#[from_config]`. The target then runs it only when the config account itself sent it, by exact actor, so no client and no other actor of the program can. That is three hops, each one guest execution.

## Errors

A refusal is a panic with a stable code: `lez-authority/admin E103: the signing account is not the admin`. The wallet returns the text in `SimulatedRevert` before sending, and a transaction sent anyway is included and reverted, with the text in the sequencer log verbatim. Codes are append-only. The full table, with each refusal's trigger, is in [lez-authority](../README.md#refusals).

| Code | Text |
| --- | --- |
| 101 | the config account is not initialized |
| 102 | the admin is renounced |
| 103 | the signing account is not the admin |
| 104 | the sender must authorize the change |
| 107 | a nominee reached through a program must prove itself with the seed that derives it under that program |
| 108 | the message does not decode |
| 109 | the config account does not decode |
| 113 | no admin nominee is pending |
| 114 | the signing account is not the nominated admin |
| 115 | only the genesis key installs the first admin, through its seat at top level |
| 117 | only the deployer installs the first admin: the program's own account, through its seat at top level |
| 118 | the admin is already installed |
| 119 | a forwarded message only comes from this program's own actor |
| 120 | the admin acts at top level, or through the program that made it the admin |
| 121 | forwarded messages are only handled at the config account |
| 122 | a message that needs the admin must go through the sender's own actor |
| 123 | this message comes only from the config account |
| 126 | a handler must not change the admin slot |
| 131 | there is no admin |
| 135 | a handler must not send a library message to the config account |
| 140 | a handler must not send a role's own message to an actor of its program |

## Overhead

Measured on 2026-12-14 on LEZ v0.4.1, from the sample's guest under the risc0 executor, per guest execution. [`docs/overhead.md`](docs/overhead.md) has the harness and every hop.

| Operation | Hops | Cycles |
| --- | --- | ---: |
| open setter | 1 | 16,948 |
| init | 2 | 27,594 |
| admin setter | 2 | 33,276 |
| nominate | 2 | 29,893 |
| target setter | 3 | 42,860 |

The cheapest execution here, the target hop, costs about 11,300 cycles, the admin check about 2,800 over an open write, and each hop is one execution. At the config the guard decodes the config before the handler and decodes what the handler wrote after it, on top of the handler's own decode. Those reads grow with the config's size, so keep large data on other actors of the program, not in the config. The wallet runs each call before sending it and declares the cycles it measured plus 25 percent: on the live run of 2026-12-14 the admin setter declared 41,595 and the target setter 54,554, under 0.6 percent of the wallet's default gas limit of 10,000,000. The wallet refuses a call whose own simulation reverts, and a call sent anyway declares and pays the whole limit. In transaction size, a gated message adds the sender's seat to the actor list, 65 bytes with its authority mark, and the sender's signature. The program's messages keep their encoding.

## Security notes

- **Identity is the engine's.** The config takes the sender from `from`, the seat from `is_authorized()`. A message cannot name its sender.
- **The admin's `via` is part of the admin.** A key admin acts at top level only, so a program that reaches the admin's seat cannot act as the admin: it is refused at the seat without the admin's grant (E104), and at the config with the grant lent to it (E120). A PDA admin acts through its owning program only.
- **The guard runs before your code.** A forward from outside the program (E119), an admin operation or admin-only message sent straight to the config (E122), a `#[from_config]` message from anyone but the config (E123), and any message on an empty config other than `Init` (E101) are refused before the handler runs.
- **The handler cannot touch the slot.** The guard decodes what the handler wrote and refuses a changed slot (E126).
- **The admin's grant stops at the seat.** The hop carries none, so neither the handler nor any program it calls holds the admin's authority, a key's or a PDA's. A program lent the grant cannot act as the admin here: it reaches the admin's seat with itself as via (E120).
- **The handler cannot forge a hop.** The config takes a forwarded message from any actor of the program, and an unmarked message runs at any actor without the actor's grant. So wherever the handler runs, the guard refuses a response that sends the config a library message (E135).
- **An unmarked message needs nobody.** A message without `#[only(Admin)]` runs for anyone, wherever it is sent, as in a program without the library. Forgetting `#[only(Admin)]` leaves a message open, as forgetting `onlyOwner` does.
- **Init is gated, re-init refused.** The deployer or the genesis key, at top level, on an empty config. A second `Init` is E118, and after renounce E102.
- **Renounce is terminal.** No recovery path, by design. An admin that loses its key leaves the program in the same state.
- **Deploy immutable.** The header key can swap a mutable program's code, which no admin check can see.
- **Public admins only.** A private actor may present a blinded alias as `from`, so the check fails closed.
- **History is not recorded.** The current admin and the pending nominee are readable from the config. Past handovers need an indexer.

## Not in this release

- A one-step transfer. Nominate and accept is the one handover.
- A check inside a handler arm, or one that depends on the message's data or the program's state. The guard checks each message by its variant, before the handler.
- `Init` with the program's own settings. `Init` writes `Config::default()` with the admin installed, and the settings follow as admin-only messages.
- A client crate or CLI: [issue #1](https://github.com/mmlado/lez-admin-authority/issues/1). The runner, with its wallet calls in [`sample-runner-kit`](../sample-runner-kit/), is the reference client.
- The level 3 SPEL shim.

## Documentation

- [`docs/authority-lifecycle.md`](docs/authority-lifecycle.md): states, transitions, checks, the PDA admin.
- [`docs/requirement-test-matrix.md`](docs/requirement-test-matrix.md): RFP-001 requirements traced to tests and runs.
- [`docs/migration-from-v0.2.md`](docs/migration-from-v0.2.md): from spel-admin-authority to this.
- [`docs/overhead.md`](docs/overhead.md): cycle counts per hop.
- [`sample/RUN.md`](sample/RUN.md): the sample on a local dev sequencer.
- [`CONTEXT.md`](CONTEXT.md): the admin's language, on top of [lez-authority's](../CONTEXT.md).
- [lez-authority's routing document](../docs/routing.md) and [ADRs](../docs/adr/), the plain handler in lez-authority ADR-0004.

## Development

See the repository's [Development](../README.md#development) section.

## Versioning and stability

lez-admin-authority shares the repository's version and tags, see [Versioning and stability](../README.md#versioning-and-stability).

## License

See the repository's [License](../README.md#license).
