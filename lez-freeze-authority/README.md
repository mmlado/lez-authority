# lez-freeze-authority

[![CI](https://github.com/mmlado/lez-authority/actions/workflows/ci.yml/badge.svg)](https://github.com/mmlado/lez-authority/actions/workflows/ci.yml)
[![Consumer build](https://github.com/mmlado/lez-authority/actions/workflows/consumer-build.yml/badge.svg)](https://github.com/mmlado/lez-authority/actions/workflows/consumer-build.yml)
[![Audit](https://github.com/mmlado/lez-authority/actions/workflows/audit.yml/badge.svg)](https://github.com/mmlado/lez-authority/actions/workflows/audit.yml)
[![Version](https://img.shields.io/github/v/tag/mmlado/lez-authority?include_prereleases&sort=semver&label=version)](https://github.com/mmlado/lez-authority/releases)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-1.98.1-93450a?logo=rust)](../rust-toolchain.toml)

Freeze authority for LEZ actor programs (LEZ 0.4). The program's admin appoints and revokes a freeze authority, which freezes the whole program or a single account and releases it again. A freeze refuses every program message wherever it runs, but for the messages the program exempts, and never stops the admin's or the freeze authority's own operations. The program stays a plain LEZ program. A pure Rust library with no SPEL dependency: the freeze is a second role of [lez-authority](../README.md), beside the admin of [lez-admin-authority](../lez-admin-authority/README.md), and a program depends on this crate alone.

Status: `v0.3.0-alpha.1`, its first release, with lez-authority and lez-admin-authority. See [Versioning and stability](#versioning-and-stability) for what a release promises. Pinned to logos-execution-zone `v0.4.1` (2026-11-30). The v0.2.4 line lives in [spel-freeze-authority](https://github.com/mmlado/spel-freeze-authority) and stays as it is. Coming from it: [docs/migration-from-v0.2.md](docs/migration-from-v0.2.md).

## What it does

A plain LEZ program keeps its own message enum, its own state, and its own handler under `lee_core::actor_entrypoint!`. With an admin and a freeze authority it adds both roles' slots to its config, marks the admin-only messages and the ones that run through a freeze, and puts the engine's guard attribute on the handler with both roles. The guard in front of the handler runs both roles' operations, checks the admin before every `#[only(Admin)]` message, refuses every other program message while the program or its caller is frozen, and refuses a handler that changed a slot.

```rust
use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::program::{PdaSeed, ReceiveInput, Response};
use lez_freeze_authority::{Admin, AuthoritySlot, Freeze, FreezeSlot, Gated, HasSlot};

const CONFIG_SEED: PdaSeed = lez_freeze_authority::seed(b"lez-freeze-sample-minimal/v1");

#[derive(Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, HasSlot)]
struct Config {
    open_value: u64,
    admin_value: u64,
    exempt_value: u64,
    #[slot(Admin)]
    admin: AuthoritySlot,
    #[slot(Freeze)]
    freeze: FreezeSlot,
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, BorshSerialize, BorshDeserialize, Gated)]
enum Message {
    SetOpenValue(u64),
    #[only(Admin)]
    SetAdminValue(u64),
    #[exempt(Freeze)]
    SetExemptValue(u64),
}

#[lez_freeze_authority::guard(roles(Admin, Freeze), config = Config, seed = CONFIG_SEED)]
fn handle_message(input: &ReceiveInput, message: Message) -> Response {
    let mut config: Config = borsh::from_slice(&input.pre_state).expect("the config decodes");
    match message {
        Message::SetOpenValue(value) => config.open_value = value,
        Message::SetAdminValue(value) => config.admin_value = value,
        Message::SetExemptValue(value) => config.exempt_value = value,
    }
    Response::set_state(borsh::to_vec(&config).expect("the config encodes"))
}

lee_core::actor_entrypoint!(handle_message);
```

That is [`sample-minimal`](sample-minimal/src/main.rs) without its tests, a complete program. Compared with the same program with an admin alone, as in [lez-admin-authority](../lez-admin-authority/README.md#what-it-does), the integrator adds three things:

- the `freeze` field marked `#[slot(Freeze)]`, beside the admin's,
- `#[exempt(Freeze)]` on each message that must run through a freeze,
- the engine's `guard` attribute with `roles(Admin, Freeze)`, in place of the `admin` attribute.

The `admin` attribute names the admin alone, so a program with a freeze uses the engine's: under `admin` a freeze slot is never reached, and an `#[exempt(Freeze)]` does not compile. The freeze's operations, `Freeze`, `Release`, `FreezeAccount` and `ReleaseAccount`, are not in the program's enum, and neither are nominate, accept and renounce on its slot: a client sends them with `freeze_op` and `freeze_authority_op`, and the handler never sees them.

## How a freeze reaches every actor

On LEZ 0.4 a program message runs at any actor of the program, while only the config account holds the freeze slot. So the guard asks the config wherever a program message runs. At the config it asks the freeze role's consent before the handler. At any other actor of the program it adds a request for clearance to the handler's response, and the config answers it under the same rules in the same transaction, so a refusal reverts the handler's effects with it. Each account has a marker, an actor of the program for that account, which holds the mark while the account is frozen. The config asks the marker of the message's caller.

```text
freeze op:      client ──► (authority, P) ──forward──► (config, P)
                           authorized?                 from == freeze authority?
                                                       writes the freeze slot, or
                                                       ──Mark/Unmark──► (marker of A, P)

at the config:  client ──► (sender, P) ──forward──► (config, P)
                                                     program frozen? E217
                                                     then the handler
                                                     ──Check──► (marker of sender, P)
                                                                marked? E218

elsewhere:      client ──► (actor, P)
                           actor marked? E227
                           the handler
                           ──clearance──► (config, P)
                                          program frozen? E217
                                          ──Check──► (marker of caller, P)
                                                     marked? E218
```

The caller is the account whose seat sent the message, or the account at whose actor the message runs when the message holds that actor's grant, as the transaction's own message to a signer's actor does. A message without a caller, such as an open message sent straight to the config, or a credit sent to a recipient's actor without the recipient's grant, asks no marker and gets the program-wide check alone, also when the recipient signed the transaction. No program message runs at a marker while it holds the mark (E227), not even an exempt one, and no handler at any actor writes a state that starts with the mark (E228), so only the freeze authority marks an account. The hop-by-hop protocol, with every check and its code, is in [lez-authority's routing document](../docs/routing.md), and the decision in [ADR-0001](docs/adr/0001-a-freeze-reaches-every-actor.md).

## Layout

| Crate | Purpose |
| --- | --- |
| [`lez-freeze-authority`](lez-freeze-authority/) | The library: the `Freeze` role and its rules, `FreezeSlot`, `FreezeOp`, `freeze_op` and `freeze_authority_op` for clients, `marker_actor`, and the admin and lez-authority re-exported, the guard attribute and the derives among them. |
| [`sample`](sample/) | The token sample: the admin mints to an owner's own actor, an owner transfers from its actor to another's, and the admin posts a notice that runs through a freeze. |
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
lez-freeze-authority = { git = "https://github.com/mmlado/lez-authority", tag = "v0.3.0-alpha.1" }
```

The `lee_core` source must match the one this repo pins, spelt the same way: cargo treats a tag and a rev as different sources even when they point at the same commit, and two copies of `lee_core` do not compile. lez-admin-authority and lez-authority come in transitively, and this crate re-exports what a program needs from both, so the guard attribute finds the engine through it.

The guest builds with the risc0 toolchain, installed through `rzup`, at risc0 3.1.0 and Rust 1.94.1, the versions [`sample/RUN.md`](sample/RUN.md) names. [`ci/consumer-fixture`](ci/consumer-fixture/) is the smallest complete setup: a methods crate with `risc0_build::embed_methods` and a guest crate that depends on this library.

## Integration steps

1. **Put both slots in your config.** One `AuthoritySlot` field marked `#[slot(Admin)]`, one `FreezeSlot` field marked `#[slot(Freeze)]`, and `Default` and `HasSlot` derived on the struct. The admin's `Init` writes the default, with the freeze slot empty and the program not frozen. The config lives on the config account, a PDA of the program id and a seed you choose with `seed(b"..")`, at most 32 bytes.
2. **Mark the messages.** Derive `Gated` on your message enum. Put `#[only(Admin)]` on each admin-only message, as with the admin alone, and `#[exempt(Freeze)]` on each message that must run through a freeze, such as one that lets the admin say why the program is frozen. Every other message is refused while the program, or its caller, is frozen. The two attributes go together on a message that needs the admin and runs through a freeze.
3. **Put the attribute on your handler.** `#[lez_freeze_authority::guard(roles(Admin, Freeze), config = Config, seed = CONFIG_SEED)]` on `fn handle_message(input: &ReceiveInput, message: Message) -> Response`, under `lee_core::actor_entrypoint!(handle_message)` as always. The admin comes first: its `Init` creates the config, and the freeze role's own `Init` is refused (E137). Add `genesis = KEY` for a [genesis key](../lez-admin-authority/README.md#init-gate).
4. **Build and deploy** the guest through a methods crate, as `sample/methods` does, and deploy the program binary with the wallet's program loader, immutable.
5. **Send the admin's `Init`** from the deployer's seat, as `admin_op(Op::Init)`. Until it lands, every message that reaches the config or asks it for clearance is refused (E101), freeze operations included.
6. **Appoint the freeze authority.** The admin sends `freeze_authority_op(Op::Nominate { next })` from its seat, and the nominee sends `freeze_authority_op(Op::Accept { pda_seed: None })` from its own, see [Appointing the freeze authority](#appointing-the-freeze-authority).
7. **Name the actors a freeze asks.** Every transaction that runs a program message away from the config names the config actor, and every transaction that runs a freezable message with a caller names the caller's marker, `marker_actor(config, caller)`. A freeze or release of one account names that account's marker. See [Sending messages](#sending-messages).

## Sending messages

There is no IDL and no CLI for 0.4 yet. A client builds a transaction with the LEZ wallet library, naming the root actor, every actor reached, and the signers. A program message is encoded with Borsh as your enum. A freeze operation is `freeze_op(op)`, an operation on the freeze slot `freeze_authority_op(op)`, and an admin operation `admin_op(op)`, each starting with the byte 255 so it never reads as one of yours. The transaction shapes of the sample, as [the runner](sample/runner/src/main.rs) sends them:

| Step | Root actor | Actors | Signer | Message |
| --- | --- | --- | --- | --- |
| init | the deployer's seat | seat, config | the deployer | `admin_op(Op::Init)` |
| appoint | the admin's seat | seat, config | the admin | `freeze_authority_op(Op::Nominate { next })` |
| accept | the nominee's seat | seat, config | the nominee | `freeze_authority_op(Op::Accept { pda_seed: None })` |
| revoke | the admin's seat | seat, config | the admin | `freeze_authority_op(Op::Renounce)` |
| freeze | the freeze authority's seat | seat, config | the freeze authority | `freeze_op(FreezeOp::Freeze)` |
| release | the freeze authority's seat | seat, config | the freeze authority | `freeze_op(FreezeOp::Release)` |
| freeze one account | the freeze authority's seat | seat, config, the account's marker | the freeze authority | `freeze_op(FreezeOp::FreezeAccount { account })` |
| release one account | the freeze authority's seat | seat, config, the account's marker | the freeze authority | `freeze_op(FreezeOp::ReleaseAccount { account })` |
| mint | the admin's seat | seat, config, the admin's marker, the recipient's actor | the admin | `Mint { to, amount }` |
| transfer | the sender's actor | the sender's actor, config, the recipient's actor, the sender's marker | the sender | `Transfer { to, amount }` |
| notice | the admin's seat | seat, config | the admin | `SetNotice(text)`, exempt, so no marker |

The sample's `Transfer` must be signed by the sender and sent by the transaction straight to the sender's actor. A relayed one is refused, since the transaction's own call holds the grant of every actor the transaction marks as a signer's, and a program it reaches could lend the sender's on. So a balance credited to an account that cannot sign, such as a PDA, never moves.

In wallet terms a seat is `AccountIdentity::Public(account).select_program_actor_state(program)`, the config is `AccountIdentity::PublicPda { program, seed }` on the same program without authorization, and a recipient's actor or a marker is `PublicNoSign` with the program's actor state, the marker at `marker_actor(config, account).account_id`. The runtime runs only the actors a transaction declares, so a transaction that leaves out the config actor or the caller's marker reverts with the runtime's `UndeclaredActor` when the request for clearance or the marker's check reaches it, undoing everything before it, and leaving one out skips no check. The first check of a caller also registers its marker as an empty account.

The wallet runs each transaction before it sends it. A transaction the guard refuses is not sent: the wallet returns `SimulatedRevert` with the refusal text, such as `lez-freeze-authority/freeze E217: the program is frozen`. With `set_allow_revert(true)` the wallet sends it anyway, and it is included, reverted, and charged all the gas it declared, with the text in the sequencer log. Read the config back with `get_account_view` on the config actor and decode your `Config`, and an account's marker on its actor: the account is frozen exactly while the marker's whole state is `MARK`. [`sample/RUN.md`](sample/RUN.md) walks through a run on a local dev sequencer.

## Testing the reject

The attribute's output is an ordinary function of your crate, so a host test reaches the freeze the way a transaction does: it feeds `handle_message` the `ReceiveInput` of each hop. [`sample-minimal`](sample-minimal/src/main.rs) does it with the helpers of [lez-admin-authority's test](../lez-admin-authority/README.md#testing-the-reject) and a few of its own:

```rust
/// The config once the freeze authority froze the program.
fn frozen_program() -> Config {
    send(
        AUTHORITY,
        &config(holder(AUTHORITY)),
        freeze_op(FreezeOp::Freeze),
    )
}

#[test]
#[should_panic(expected = "lez-freeze-authority/freeze E217: the program is frozen")]
fn a_freeze_refuses_the_open_message() {
    straight(&frozen_program(), Message::SetOpenValue(7));
}
```

[The token sample's tests](sample/src/main.rs) follow a request for clearance and a marker's check through each hop, for a transfer, a credit at a frozen account, signed by it or not, and a credit sent to a marker.

## Appointing the freeze authority

The freeze authority is only ever appointed by nomination. The admin's `Init` creates the freeze slot with nobody in it, and the freeze role's own `Init` is refused (E137). The admin nominates the first freeze authority and the nominee accepts, each in its own transaction with one signer, as in the admin's [two-step handover](../lez-admin-authority/README.md#two-step-handover). A PDA nominee accepts through the program that derives it, with its seed, as a PDA admin does.

From then on either the freeze authority or the admin nominates a successor, and either renounces ([ADR-0007](docs/adr/0007-the-freeze-answers-to-the-admin-directly.md)). A renounce leaves the slot empty for the admin to fill again, so the admin replaces the freeze authority by nominating a successor and revokes it by renouncing. A renounce also drops a pending nomination. Neither needs the program released: the admin replaces the freeze authority of a frozen program, and the successor releases it. Anyone else is refused with E208.

Once the admin is renounced, nobody can nominate where the slot holds nobody, so an emptied slot stays empty. An offer standing in an empty slot can still be accepted, and nobody can withdraw it, so the admin withdraws an offer it no longer wants before it renounces. A freeze authority still in place hands its role on, or withdraws its offer with the all-zero id.

A renounce changes only who holds the role. A standing freeze and every frozen account stay until a freeze authority releases them. So once the admin is renounced, the last freeze authority releases everything before it renounces, or the freeze stays for good ([ADR-0005](docs/adr/0005-the-freeze-slot-is-born-with-the-config.md)).

## Freezing

Only the freeze authority freezes and releases, signing at its own seat. The admin's freeze is refused with E103. A freeze operation that would change nothing is refused: a freeze of a frozen program (E211), a release of one that is not frozen (E212), a freeze of a frozen account (E213) and a release of one that is not frozen (E214).

- **The program.** `FreezeOp::Freeze` sets the freeze slot's flag, and from then on every program message is refused (E217), open or gated, at the config and at every other actor of the program, but for the exempt ones. `FreezeOp::Release` clears it.
- **One account.** `FreezeOp::FreezeAccount { account }` writes the mark at the account's marker, whether the program is frozen or not. Every program message with that account as its caller is then refused (E218), but for the exempt ones. While the program is also frozen, it is refused with E217 first. The account still receives: a credit sent to its actor without its grant lands, also in a transaction it signed. `FreezeOp::ReleaseAccount { account }` leaves the marker empty. The all-zero id names no account (E225).
- **What a freeze never stops.** Management operations: the admin's operations, nominate, accept and renounce on the freeze slot, and the freeze operations. A frozen account that holds a role still runs that role's management operations, but its program messages, admin-only ones included, are refused (E218) unless exempt.
- **Exempt messages.** A message marked `#[exempt(Freeze)]` runs through both kinds of freeze. It still needs its holders, so an exempt admin-only message is still refused to a stranger (E103). The exemption covers that message only, not the messages its handler sends, which ask for clearance where they run. An exempt message still never runs at a frozen account's marker (E227).

## Errors

A refusal is a panic with a stable code. The freeze role's own refusals print as `lez-freeze-authority/freeze E<code>: <sentence>`. The wallet returns the text in `SimulatedRevert` before sending, and a transaction sent anyway is included and reverted, with the text in the sequencer log verbatim. Codes are append-only, and they keep v0.2's numbers where the meaning carries over ([ADR-0008](docs/adr/0008-the-freeze-codes-keep-v0-2-s-numbers.md)).

| Code | Text |
| --- | --- |
| 208 | the signing account is neither the freeze authority nor the admin |
| 211 | the program is already frozen |
| 212 | the program is not frozen |
| 213 | the account is already frozen |
| 214 | the account is not frozen |
| 217 | the program is frozen |
| 218 | the signing account is frozen |
| 225 | the all-zero id names no account |
| 227 | the actor is a frozen account's marker |
| 228 | the new state starts with the freeze's mark |

The engine's refusals of the freeze role print as `lez-authority/freeze E<code>`, naming the freeze authority:

| Code | Text |
| --- | --- |
| 103 | the signing account is not the freeze authority |
| 104 | the sender must authorize the change |
| 107 | a nominee reached through a program must prove itself with the seed that derives it under that program |
| 108 | the message does not decode |
| 113 | no freeze authority nominee is pending |
| 114 | the signing account is not the nominated freeze authority |
| 120 | the freeze authority acts at top level, or through the program that made it the freeze authority |
| 122 | a message that needs the freeze authority must go through the sender's own actor |
| 126 | a handler must not change the freeze slot |
| 131 | there is no freeze authority |
| 137 | the freeze authority is appointed by nomination, never installed |

The guard's own refusals name the root role, the admin, as in `lez-authority/admin E101: the config account is not initialized`, and the admin's are in [lez-admin-authority](../lez-admin-authority/README.md#errors). The full table, with each refusal's trigger, is in [lez-authority](../README.md#refusals).

## Overhead

Measured on 2026-12-14 on LEZ v0.4.1, from the token sample's guest under the risc0 executor, per guest execution, with nothing frozen. [`docs/overhead.md`](docs/overhead.md) has the harness, every hop and the transaction sizes.

| Operation | Executions | Cycles |
| --- | ---: | ---: |
| mint | 5 | 87,252 |
| transfer | 5 | 84,565 |
| freeze one account | 3 | 57,237 |
| release one account | 3 | 57,572 |

About two thirds of a transfer is the freeze: a request for clearance from each of the two hops, answered at the config, and the check at the sender's marker, each one more execution. No list of frozen accounts exists, so no count grows with how many accounts are frozen. In transaction size, a transaction that runs a freezable message names the config actor and the marker of each caller the config checks, 65 bytes each. The wallet declares the cycles it measured plus 25 percent: on the live run of 2026-12-14 a transfer declared 105,683, about 1 percent of the wallet's default gas limit of 10,000,000. The wallet refuses a call whose own simulation reverts, and a call sent anyway declares and pays the whole limit.

## Security notes

- **A freeze holds at every actor.** The config refuses at its own actor before the handler, and at any other actor through the request for clearance, in the same transaction. A transaction that leaves out the config or the caller's marker reverts.
- **Revoke a hostile freeze authority before nominating its successor.** While it holds the slot, the freeze authority nominates too, so it can replace or cancel the admin's offer. The admin's renounce empties the slot first, and the admin's nomination then stands alone.
- **A freeze cannot lock the admin out.** Management operations run through a freeze, so the admin replaces or revokes a freeze authority that froze the program, and a successor releases it.
- **The admin does not freeze as the admin.** Only the freeze authority freezes and releases (E103). But the admin appoints the freeze authority and may appoint its own account or another key it holds, so the split separates keys and does not protect against the admin. Who holds the freeze slot can be read from the config.
- **A frozen account is refused as a caller, not as a person.** Identity is the engine's: the seat's account, or the actor's account when the message holds the actor's grant. A message without a caller gets the program-wide check alone. Whoever holds the account's key can still act through another account ([ADR-0001](docs/adr/0001-a-freeze-reaches-every-actor.md)). An account is frozen whichever program reached it, since the via is not compared.
- **A freeze outlives a renounce.** A standing freeze and every frozen account stay until a freeze authority releases them. Once the admin is renounced, a freeze the last freeze authority leaves behind when it renounces stays for good ([ADR-0005](docs/adr/0005-the-freeze-slot-is-born-with-the-config.md)).
- **A caller needs its grant.** Away from the config, the caller is the actor's account only when the message holds that actor's grant: the transaction's own message to a signer's actor, a message its program seeds to that actor, or one whose sender lends the grant. So a frozen account's own transfer is refused, and a credit sent to its actor without its grant lands, also in a transaction it signed ([lez-authority ADR-0011](../docs/adr/0011-authorization-follows-lez-v0-4-1-grants.md)).
- **A message a handler sends to the config has no caller.** An exempt message handled at a frozen account's actor can send a freezable message on to the config. That message has no caller, so it gets the program-wide check alone. A config handler that treats a message from an account's actor as sent by that account lets a frozen account through.
- **Only the freeze authority marks an account.** No handler writes a state that starts with the mark (E228), no program message runs at a marker that holds the mark (E227), and a marker takes the freeze's own messages from the config alone (E123).
- **An exempt message runs through every freeze.** An exempt open message runs for anyone while the program is frozen. Forgetting `#[exempt(Freeze)]` leaves a message frozen with the program, which fails safe. Exempting a message that moves value lets it move value while the program is frozen.
- **Private callers.** A private caller is asked under the id it presents, so a private account is refused only while it presents its real id. A freezable message handled at a private actor asks the config for clearance in a public segment, so the request shows on chain. As for the admin, only public holders are supported.
- **Deploy immutable.** The header key can swap a mutable program's code, which no freeze can see.
- **History is not recorded.** The freeze authority, the pending nominee and whether the program is frozen are readable from the config, and whether an account is frozen from its marker. There is no list of frozen accounts, and past freezes need an indexer.

## Not in this release

- Freezing an account the message names in its data. A frozen account is refused as a message's caller only ([ADR-0001](docs/adr/0001-a-freeze-reaches-every-actor.md)).
- A list of frozen accounts. Each one is read at its marker.
- A client crate or CLI. The runner, with its wallet calls in [`sample-runner-kit`](../sample-runner-kit/), is the reference client.

## Documentation

- [`docs/requirement-test-matrix.md`](docs/requirement-test-matrix.md): each requirement of RFP-002 and the tests and live steps that meet it.
- [`docs/overhead.md`](docs/overhead.md): cycle counts per hop, and the bytes a freeze adds to a transaction.
- [`docs/migration-from-v0.2.md`](docs/migration-from-v0.2.md): from spel-freeze-authority to this.
- [`sample/RUN.md`](sample/RUN.md): the token sample on a local dev sequencer.
- [`CONTEXT.md`](CONTEXT.md): the freeze's language, on top of [lez-authority's](../CONTEXT.md) and [lez-admin-authority's](../lez-admin-authority/CONTEXT.md).
- [`docs/adr/`](docs/adr/): the freeze's decisions.
- [lez-authority's routing document](../docs/routing.md) and [ADRs](../docs/adr/), the request for clearance in lez-authority ADR-0005 and the hooks in lez-authority ADR-0006.

## Development

See the repository's [Development](../README.md#development) section.

## Versioning and stability

lez-freeze-authority shares the repository's version and tags, see [Versioning and stability](../README.md#versioning-and-stability).

## License

See the repository's [License](../README.md#license).
