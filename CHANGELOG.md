# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Up to 0.2.0 this file covers lez-authority only. From 0.3.0-alpha.1 it covers the three crates of this repository, which share one version, with a section for each crate that changed. lez-admin-authority's releases up to 0.2.0 are in [its own changelog](lez-admin-authority/CHANGELOG.md), and lez-freeze-authority's first release is 0.3.0-alpha.1.

## [0.3.0-alpha.1] - 2026-12-14

lez-admin-authority and lez-freeze-authority live in this repository, beside lez-authority, and the three crates share one version and one tag ([lez-authority ADR-0007](docs/adr/0007-one-repository-at-one-version.md)).

Upgrading from 0.2.0, which ran on LEZ v0.4.0-rc3: this release runs on LEZ v0.4.1, whose handlers read authorization as grants ([lez-authority ADR-0011](docs/adr/0011-authorization-follows-lez-v0-4-1-grants.md)).

- A `ReceiveInput` built by hand, as in a host test, takes `grants`, the actors its delivery holds a grant over, in place of `is_authorized`. `authorized.then_some(receiver).into_iter().collect()` stands for the old flag.
- A program that sends a message on to an actor of a signing account, as a relay or a router does, lends the grant with `SyncMessage::with_lent_grant(input)`. Without it the receiving handler's `is_authorized()` is false, where rc3 set it for every actor of a signing account. A key holder's seat reached that way is refused either way, with E104 without the lend and E120 with it.
- A client names a holder's seat with a mention that authorizes, `AccountIdentity::Public` in the wallet. Named only with `PublicNoSign`, the seat holds no grant and refuses the message (E104).
- A seat reached as an async or mailbox root is never authorized.
- A gated message's handler holds no grant, so a program it calls no longer sees the holder's authority, as it did on rc3 for a key holder.

### lez-authority

#### Added

- `lez-authority-core`, a crate of this workspace in `core/`, which holds what a role is, its slot and holder, the init gate and the refusal table, and depends on borsh and `lee_core` only. lez-authority re-exports each item under the name it had.
- `Role::Slot`, the type of a role's slot, and `Slot`, which a slot that keeps more than its holder implements to hand the guard the `AuthoritySlot` inside it.
- `AuthoritySlot::install`, `nominate`, `accept` and `renounce`, the holder's transitions. The guard calls install, nominate and renounce after the role's policy. It calls accept once the sender came through its seat, and the slot takes it from the pending nominee alone, with the seed proof for a PDA.
- `AuthoritySlot::Offered`, a standing offer of the role on a slot with no holder. Where a role's policy lets someone other than the holder nominate, a nomination on such a slot makes one. The all-zero id cancels it, a later nomination replaces it, an install keeps it, and the nominee's accept makes the slot held. The variant comes last, so the existing encodings keep their bytes.
- `Role::PROSE_NAME`, the role's name in a refusal's sentence, by default its `NAME`.
- `AuthorityError::Role`, a role crate's own code and sentence, printed with that crate's prefix.
- `Policy::BY_NOMINATION_ONLY`, for a role whose holder is only ever appointed by nomination. Its `Init` is refused with E137, whoever sends it.
- `Hooks<C>: Policy<C>`, the trait for what a role adds to the guard beside its policy.
- `Hooks::operate` and `Op::Own`, a role's management operations of its own, as a freeze authority's freeze. A client sends one in the role's own encoding, and the guard runs it at the config like the other operations: through the sender's seat, and never before the root role's `Init`. Its bytes carry no length and run to the end of the message, so an `Op` is always the last thing in one. The guard writes back that role's slot alone, with its holder part as it was before the operation, so the holder moves only through the holder operations.
- `Hooks::REFUSES_MESSAGES` and `Hooks::may_run`, a role's consent to a program message, as a freeze authority refuses every one while the program is frozen. The guard asks it at the config after the holders the message needs and before the handler runs. A program message handled at another actor asks the config for clearance after its handler, with the new `LibraryMessage::Clearance`, which carries a `Clearance`, and the config answers under the role's rules in the same transaction ([lez-authority ADR-0005](docs/adr/0005-a-message-handled-elsewhere-asks-the-config-for-clearance.md)). E136 refuses a request for clearance from outside the program, and E138 one that arrives anywhere but the config.
- `#[exempt(R)]`, `Gated::exempt` and `Gated::EXEMPTED`, for a message that runs where role `R`'s consent would refuse it. The exemption covers that message only, and the message still needs its holders.
- `Hooks::may_run` and `Hooks::operate` return the sync messages the config sends with their answer. A role that sends an actor of its own program anything but its own message, or sends its own message to the config, is refused with E139.
- `Hooks::receive`, `Ctx::own_message`, `own_actor` and `LibraryMessage::Own`, a role's own message. A role's consent or operation returns one for a 32-byte key, and the config sends it to the role's own actor for that key, which `own_actor` derives from the config's account, the key and the role's name. The guard takes it there only at that actor (E141) and only from the config, and hands its bytes to `Hooks::receive` with the actor's state. A handler that sends one to an actor of the program is refused with E140. The bytes of `LibraryMessage::Own` carry no length and run to the end of the message, as those of `Op::Own` do.
- `Hooks::WATCHES_STATE`, `Hooks::may_handle` and `Hooks::may_write`, a role's looks at an actor's state before and after the handler, at every actor of the program, the config included ([lez-authority ADR-0006](docs/adr/0006-roles-extend-the-guard-through-hooks.md)). The guard skips both when none of its roles sets the switch.
- `Ctx::config`, the config's actor.
- `Gated::NAMED`, the roles an enum's `#[only]` and `#[exempt]` attributes name, which the derive fills and a hand-written impl lists.
- Compile-time rules on the guard's roles: distinct names, one role at most that refuses program messages, a first role that is not appointed by nomination only, every role in `Gated::NAMED` among the guard's roles, and every role in `Gated::EXEMPTED` one that refuses program messages. Under the guard attribute a broken rule fails at `cargo check`, and with a guard called by hand at `cargo build`.
- `lez-authority-macro-support`, a crate of this workspace in `macros/support/`, which holds what the macros expand to ([lez-authority ADR-0010](docs/adr/0010-the-macros-expand-in-a-library.md)). It is for this repository's macro crates and outside the versioning promise.
- `lez-authority-world`, a crate of this workspace in `world/`, in which the engine's and the freeze's tests run programs as transactions through LEZ's own executor ([lez-authority ADR-0009](docs/adr/0009-tests-run-programs-through-lez-s-own-executor.md)). It is test support for this repository and outside the versioning promise.

#### Changed

- `lee_core` is pinned to logos-execution-zone `v0.4.1`, by tag, in place of `v0.4.0-rc3`, and `risc0-zkvm` to 3.1.0. A consumer pins the same tag, spelt the same way.
- The guard reads authorization through `ReceiveInput::is_authorized()`, which asks whether the delivery holds the grant over its receiving actor, in place of the `is_authorized` field. A seat runs on its own grant, from a signature, a PDA holder's seed or a lend. The guard attaches no grant to anything it sends, so a holder's grant stops at the seat, and a request for clearance says whether the handler's actor held its own grant ([lez-authority ADR-0011](docs/adr/0011-authorization-follows-lez-v0-4-1-grants.md)).
- A key holder's seat reached through another program is refused at the seat with E104, and at the config with E120 only when that program lends the holder's grant. On rc3 it was E120.
- The README, `docs/routing.md`, the glossary and the doc comments describe grants in place of rc3's flag. They drop the advice that a PDA holder hold no assets and no other role, since neither the handler nor a program it calls holds the holder's authority.
- The README names rzup's r0vm 3.1.0 for the runners, and the targeted update each lock takes when LEZ moves risc0.
- The guard requires `Hooks<C>` of every role. A role that adds nothing to the guard implements it empty, as `impl<C: HasSlot<R>> Hooks<C> for R {}`.
- Every `impl Role` names its slot's type, `type Slot = AuthoritySlot;` for a role that keeps only its holder, and `HasSlot<R>` returns `&R::Slot`. The management operations and the holder checks work on the holder part, so a renounce resets only that part. The guard refuses a handler that changed any part of a slot with E126.
- `AuthorityError::text` and `describe` take the role's prose name beside its name. A refusal keeps the role's name in its prefix and names the holder by the prose name, as in `lez-authority/freeze E103: the signing account is not the freeze authority`. A refusal of a role's operation before it reaches the config names that role, not the root: E104 at the sender's seat, and E122 when the operation was sent straight to the config. A config that is not initialized or does not decode (E101, E109) still names the root.
- `AuthorityError` gains E136 to E141 and `Role`, `AuthoritySlot` gains `Offered`, `Op` gains `Own`, and `LibraryMessage` gains `Clearance` and `Own`, so a `match` that lists every variant of one of them no longer compiles. `Op` is no longer `Copy`, since `Own` holds bytes. `Refusal` gains the field `prose`, the role's prose name, which `Refusal::of` fills. `AuthorityError::ALL` is `[AuthorityError; 26]`, the engine's own refusals, without `Role`.
- E131 reads "there is no" and the role's prose name, as in `there is no freeze authority`. An accept on a slot with no holder and nothing offered is refused with E113, as on a held slot with no nominee, in place of E131.
- E108 also covers an operation that its role does not define, and a role's own message for a role the program does not have. E123 also covers a role's own message that did not come from the config or reached the config.
- The `Gated` derive refuses `#[only]`, `#[from_config]` and `#[exempt]` anywhere but on a variant, and the `HasSlot` derive refuses `#[slot]` anywhere but on a field of the config struct. An `#[only]` or `#[exempt]` names a role, so `#[only(u64)]` no longer compiles. The `Gated` derive compares roles by `Role::NAME`, as the guard does, so a role crate linked twice is one role.
- The guard refuses at compile time two roles of one name, and an `#[only]` naming a role it does not list, both of which compiled in 0.2.0. Such an `#[only]` message ran for anyone.
- `AuthoritySlot::check` takes the account and its via by reference, in place of a `Caller`.
- The engine's code is four modules, `wire`, `policy`, `hooks` and `guard`, each naming only those below it, which a test checks ([lez-authority ADR-0008](docs/adr/0008-the-engine-stands-in-layers-that-import-downward.md)). Every item keeps its path at the crate root.
- The macros find lez-authority through a direct dependency or any dependency named `lez-<role>-authority`, which they read from the program's manifest, in place of a fixed list of role crates. Such a role crate re-exports lez-authority at its root as `lez_authority`, directly or through the role crate it builds on. A build script's macros look in its build-dependencies, and the macros know a build script by the file the package's `build` key names. A manifest that names neither is an error that names the manifest, in place of a fallback to `::lez_authority`. Among several, the macros take required dependencies first, then those for a target, then optional ones, then dev-dependencies, and within each this crate ahead of a role crate. The macros no longer depend on `proc-macro-crate`.
- The macros look for an inherited dependency in the workspace root a manifest names in `package.workspace`, before the manifest's ancestors.
- lez-authority depends on `risc0-zkvm`, at the version `lee_core` uses, for the sha256 the own actor's seed is hashed with.
- Items hidden from the docs are outside the versioning promise, since they serve the guard and its macros and change with them.
- serde_json 1.0.157 and ark-crypto-primitives 0.5.1 in the workspace's lock, for RUSTSEC-2026-0649, 0650, 0659 and 0664.

#### Fixed

- The `Gated` derive binds no local named `role` and names its generic `__LezRole`, so a program item named `role` or an enum generic named `__R` no longer breaks it.

### lez-admin-authority

#### Added

- `Hooks` and `Slot`, re-exported beside `Policy`. `Admin` implements `Hooks` empty, and its slot type is `AuthoritySlot`.
- E140 in the refusal table, from lez-authority: a handler must not send a role's own message to an actor of its program.

#### Changed

- `lee_core` at logos-execution-zone `v0.4.1` and `risc0-zkvm` 3.1.0, with lez-authority. A key admin's seat reached through another program is refused with E104, and with E120 only when that program lends the admin's grant.
- The README and `docs/authority-lifecycle.md` describe grants, and drop the advice that a PDA admin hold no assets and no other role, since neither the handler nor a program it calls holds the admin's authority.
- The crate lives in `lez-admin-authority/` of this repository, and a program depends on it through this repository's URL and tag.
- lez-authority comes in by path, at the same version, in place of its `v0.2.0` tag. The items re-exported from it carry the engine's changes above, among them the new variants of `AuthorityError` and `AuthoritySlot` and the field `prose` of `Refusal`.
- `AdminOp`, which is lez-authority's `Op`, gains `Own` and is no longer `Copy`. The admin defines no operations of its own, so the guard refuses an `AdminOp::Own` for the admin with E108.
- Under the `admin` attribute, an `#[only]` naming a role other than the admin no longer compiles. In 0.2.0 such a message compiled and ran for anyone.
- E131 reads `there is no admin`, in place of `no admin is installed`.
- The `admin` attribute finds lez-admin-authority under the rule the engine's macros use, in place of `proc-macro-crate`. The key every build links wins over a dev-dependency's, a build script looks in its build-dependencies, and a manifest without the crate is an error that names the manifest.
- The sample's packages are `admin-sample`, `admin-sample-core`, `admin-sample-minimal`, `admin-sample-methods` and `admin-sample-runner`. The runner is a workspace of its own, with its own lock and audit policy, and the methods crate's lock is tracked, with an audit policy of its own.
- The runner takes its deploy, send, refusal check and state read from `sample-runner-kit`, which the freeze's runner shares. A refused step reads the state of every actor its transaction names before and after the call and fails on a difference.
- `sample/RUN.md` follows LEZ v0.4.1's README and Justfile: the rzup versions LEZ's image pins, `just run-sequencer-standalone` and `just wallet-import-test-accounts`. It says that the guest's panic prints twice for a refused step, once for each simulation, and that the payer's id goes without the wallet's `Public/` prefix.
- The overhead numbers in `docs/overhead.md` and the README are measured again on 2026-12-14, on LEZ v0.4.1. Against rc3's guest built with the same compiler, the seat hops, which hold a grant, cost about 3,000 cycles more, and the other hops at most 316 more. The gas figures come from a live run on 2026-12-14.
- `docs/overhead.md` and the README say that the wallet refuses a call whose own simulation reverts, and that a call sent anyway declares and pays the wallet's whole gas limit, 10,000,000 by default.
- The README, `docs/authority-lifecycle.md` and `docs/migration-from-v0.2.md` point to lez-freeze-authority, and the guide to the freeze's own migration guide, in place of listing the freeze role as missing, as one that can join later or as the program's own state.
- `docs/requirement-test-matrix.md` says which of its rows name a test, in place of saying every row does, and that its routing rows go beyond RFP-001's requirements, in place of having no v0.2 counterpart. Its live run is run 24 of 2026-12-14 on LEZ v0.4.1, with run 19 of 2026-12-04 kept as the rc3 run, in place of a run of 2026-11-11.
- url 2.5.9 in the runner's lock, for RUSTSEC-2026-0592.
- serde_json 1.0.157 and ark-crypto-primitives 0.5.1 in the sample's locks, for RUSTSEC-2026-0649, 0650, 0659 and 0664.
- The runner's audit policy no longer ignores RUSTSEC-2026-0118, 0119, 0487, 0489, 0490 and 0491. LEZ v0.4.1's wallet stack brings hickory-proto 0.26.4, which none of them affects.
- The runner's audit policy ignores RUSTSEC-2026-0620, a curve25519-dalek advisory that comes through the LEZ wallet stack and covers a backend only a nightly compiler builds.

### lez-freeze-authority

#### Added

- The crate, for LEZ 0.4, in `lez-freeze-authority/` of this repository, built on lez-authority and lez-admin-authority. It carries spel-freeze-authority v0.2 over to actors and messages, see its [migration guide](lez-freeze-authority/docs/migration-from-v0.2.md).
- `Freeze`, the freeze role. Its holder, the freeze authority, is appointed by nomination only: the admin nominates the first one, and the freeze authority or the admin a successor. Either one renounces, which leaves the slot unset.
- `FreezeSlot`, the freeze role's slot: its holder and whether the program is frozen. It sits in the program's config beside the admin's slot, marked `#[slot(Freeze)]`, and the admin's `Init` writes it unset.
- `FreezeOp` and `freeze_op`, the freeze authority's operations: `Freeze` and `Release` for the program, `FreezeAccount` and `ReleaseAccount` for one account. `freeze_authority_op`, the operations on the freeze slot.
- `marker_actor` and `MARK`. An account is frozen while its marker, an actor of the program, holds the mark.
- Every program message is refused while the program is frozen (E217), and while its caller is a frozen account (E218), at the config and at the program's other actors, but for the messages marked `#[exempt(Freeze)]`. Away from the config the caller is the actor's account only when the message holds that actor's grant, so a credit sent to a frozen account without its grant lands, also in a transaction the account signed.
- `FreezeError`, the freeze's own refusals, printed as `lez-freeze-authority/freeze E<code>`: E208, E211 to E214, E217, E218, E225, E227 and E228.
- Re-exports of lez-admin-authority and lez-authority, so a program depends on this crate alone.
- A minimal sample, a token sample with its guest, runner and overhead tests, a consumer fixture, the README, a requirement-test matrix for RFP-002, the overhead page, the migration guide and ADRs 0001 to 0008.

## [0.2.0] - 2026-11-11

### Changed

- `lee_core` is pinned to logos-execution-zone `v0.4.0-rc3`, by tag, in place of `dev` at `7e3f7f7`. A consumer pins the same tag, spelt the same way. The guard, the wire formats and the refusal codes are unchanged.
- The README and `docs/routing.md` describe the rc3 wallet: it runs a transaction before sending it, does not send one that reverts unless the client allows it, and declares the gas it measured.

## [0.1.0] - 2026-11-10

### Added

- The `guard` attribute: on a plain LEZ handler, `fn(&ReceiveInput, Message) -> Response` under `lee_core::actor_entrypoint!`, it puts the guard in front and leaves the program's code as it is. `roles(..)`, `config`, `seed`, and `genesis` for a genesis key.
- `Gated`, which a program's messages declare to the guard: `needs::<R>()` for a message that needs role `R`'s holder, checked before the handler, and `only_from_config()` for one that only the config account may send. `#[derive(Gated)]` with `#[only(R)]`, one role per message, and `#[from_config]`.
- `#[derive(HasSlot)]` with `#[slot(R)]` on the config's field.
- `lez-authority-macros`, a crate of this workspace re-exported here, for the attribute and the derives.
- `Wire`, `LibraryMessage` and `LIBRARY_TAG`: the library's messages travel behind the first byte 255, so the program's enum hosts none of them. `Wire::op::<R>(op)` builds a client's operation.
- `Policy<C>`: who may install, nominate and renounce a role, and what renounce leaves. The defaults are the rules of a role that answers to nobody. A role that answers to another overrides them and reads the other role's slot through the config.
- `Roles`, implemented for `(A,)` and `(A, B)`: a program names its roles as a tuple, and the first one's `Init` creates the config.
- `Refusal`, a refusal with the role it names, and `Ctx::check` for policies.
- E135 `LibrarySend`: wherever the handler runs, its response may not send the config account a library message.
- `examples/owner_by_hand.rs`, the README's program without the macros, `tests/macros.rs`, and ADRs 0003 and 0004.

### Changed

- `guard` and `try_guard` take the program's roles, `(A,)` for one, a `Wire<M>`, and a plain handler. `try_guard` returns a `Refusal`.
- A message that needs no holder runs wherever it is sent, as in a program without the guard. Only operations and messages that need a holder go through the sender's seat.
- The hub is the handler's own response: it sends a `#[from_config]` message to another actor of the program, which runs it only when the config account sent it.
- `Ctx` is what a `Policy` sees: the caller and the init gate.
- E123 covers `#[from_config]` messages, E126 the handler's write, E108 an operation naming a role the program does not have.
- The wire format of the library's messages: they start with 255 and name their role. The program's own messages keep their encoding.

### Removed

- `Hosts`, `Hub`, `guard_with_targets`, `try_guard_with_targets`, and the handler's context: `Ctx::require`, `install`, `nominate`, `accept`, `renounce` and `send`.
- E132 `SendNeedsHolder` and E133 `TargetDoesNotDecode`, retired with them.

## [0.1.0-alpha.1] - 2026-10-27

### Added

- `AuthoritySlot`: unset, held by a `Holder` with its `via` and at most one pending nominee, or renounced for good.
- `Caller`, the sender of a hopped message as the guard saw it. Only the guard builds one.
- `Role` and `HasSlot`, the two traits a program implements to say what a slot is and where it lives.
- `Hosts`, the message enum's hosting of the library's variants: the operations `Op`, the hop `Forwarded`, and the hub `Hub` for programs with targets.
- `Op`: `Init`, `Nominate`, `Accept` with the seed proof for a PDA nominee, and `Renounce`.
- `InitGate`: the deployer, the program's own account, or a genesis key.
- `Ctx`: `caller`, `require`, `install`, `nominate`, `accept`, `renounce`, and `send` to a target after the holder was verified.
- `guard` and `try_guard` for programs whose state lives at the config account, `guard_with_targets` and `try_guard_with_targets` for programs with targets.
- `AuthorityError` with stable codes, `code`, `text` and `describe`.
- `config_account` and the `seed` const fn.
- The README with the model, the refusal table and the security properties, `docs/routing.md` with every hop and its checks, and the README's program as `examples/owner.rs`.

[0.3.0-alpha.1]: https://github.com/mmlado/lez-authority/releases/tag/v0.3.0-alpha.1
[0.2.0]: https://github.com/mmlado/lez-authority/releases/tag/v0.2.0
[0.1.0]: https://github.com/mmlado/lez-authority/releases/tag/v0.1.0
[0.1.0-alpha.1]: https://github.com/mmlado/lez-authority/releases/tag/v0.1.0-alpha.1
