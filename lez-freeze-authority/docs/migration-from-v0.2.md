# Migrating from spel-freeze-authority v0.2

For a program on [spel-freeze-authority](https://github.com/mmlado/spel-freeze-authority) v0.2.x moving to LEZ 0.4. Nothing migrates in place: programs are redeployed, and a program's state starts empty on the new chain, its frozen accounts included. Read the admin's [migration guide](../../lez-admin-authority/docs/migration-from-v0.2.md) first. It covers what LEZ 0.4 changes underneath, the config struct, the message enum, the handler and the admin, which the freeze builds on. This guide covers what the freeze adds.

## Concept map

| v0.2 | 0.4 | Note |
| --- | --- | --- |
| `#[freeze_authority]` on the module, auto mode | `roles(Admin, Freeze)` on `#[lez_freeze_authority::guard(..)]`, on your handler | every program message is frozen unless exempt ([ADR-0004](adr/0004-every-program-message-is-frozen-unless-exempt.md)) |
| `#[freeze_authority(manual)]` and `#[require_not_frozen]` | gone | there is no manual mode |
| `#[freeze_exempt]` on an instruction | `#[exempt(Freeze)]` on the message | it still needs its holders, so it sits beside `#[only(Admin)]` |
| The `freeze_config` PDA at `(program_id, "freeze_config")`, or `#[freeze_slot]` with an `offset` | `#[slot(Freeze)]` on a `FreezeSlot` field of your config | embedded is the only mode, and Borsh finds the field |
| `FreezeConfig`, 65 bytes: holder, nominee, frozen flag | `FreezeSlot`: an `AuthoritySlot` and the frozen flag | the holder carries its `via` |
| `freeze_initialize`, which made the admin the first freeze authority | none, an `Init` of the freeze role is refused with E137 | the slot is born unset with the admin's `Init`, and the admin nominates the first freeze authority ([ADR-0005](adr/0005-the-freeze-slot-is-born-with-the-config.md)) |
| `freeze_authority_transfer` with `FreezeCandidate` and a co-signer | gone, use nominate and accept | a PDA cannot co-sign |
| `freeze_authority_nominate`, `freeze_authority_accept`, `freeze_authority_renounce` | `freeze_authority_op(Op::Nominate { next })`, `Op::Accept { pda_seed }`, `Op::Renounce` | the freeze authority or the admin nominates and renounces, as before ([ADR-0007](adr/0007-the-freeze-answers-to-the-admin-directly.md)) |
| `freeze_program`, `freeze_program_release` | `freeze_op(FreezeOp::Freeze)`, `freeze_op(FreezeOp::Release)` | from the freeze authority's seat |
| `freeze_account`, `freeze_account_release` with a `target` | `freeze_op(FreezeOp::FreezeAccount { account })`, `FreezeOp::ReleaseAccount { account }` | from the freeze authority's seat |
| The per-account PDA at `(program_id, "frozen", target)`, holding `FrozenAccountState`, 1 byte | the account's marker, `marker_actor(config, account)`, holding `MARK`, 32 bytes, while the account is frozen | a released account's marker is empty |
| Gate accounts injected into every gated instruction | the client names the config actor and the caller's marker | a transaction that leaves one out reverts |
| `FreezeError`, `6000 + code` on the client | `lez-freeze-authority/freeze E<code>` for the freeze's own refusals, `lez-authority/freeze E<code>` for the engine's | numbers kept where the meaning is the same |
| `from_owned_account`, `UnownedSigner`, the `spel` CLI | no counterpart | |

## Side by side

A config with both slots and two admin-only instructions in v0.2, one of them exempt:

```rust
#[account_type]
pub struct ProgramConfig {
    pub value: u64,
    pub padding: [u8; 24],
    #[admin_slot]
    pub admin: AdminConfig,
    #[freeze_slot]
    pub freeze: FreezeConfig,
}

#[lez_program]
#[admin_authority(admin_config = config, offset = 32)]
#[freeze_authority(freeze_config = config, offset = 96)]
mod my_program {
    #[require_admin]
    #[instruction]
    pub fn update_value(
        #[account(mut, pda = literal("program_config"))] mut config: AccountWithMetadata,
        new_value: u64,
    ) -> SpelResult {
        // ...
    }

    #[require_admin]
    #[instruction]
    #[freeze_exempt]
    pub fn withdraw(
        #[account(mut, pda = literal("program_config"))] mut config: AccountWithMetadata,
    ) -> SpelResult {
        // ...
    }
}
```

The same in 0.4:

```rust
#[derive(Debug, Default, BorshSerialize, BorshDeserialize, HasSlot)]
struct Config {
    value: u64,
    #[slot(Admin)]
    admin: AuthoritySlot,
    #[slot(Freeze)]
    freeze: FreezeSlot,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, Gated)]
enum Message {
    #[only(Admin)]
    UpdateValue(u64),
    #[only(Admin)]
    #[exempt(Freeze)]
    Withdraw,
}

#[lez_freeze_authority::guard(roles(Admin, Freeze), config = Config, seed = CONFIG_SEED)]
fn handle_message(input: &ReceiveInput, message: Message) -> Response {
    // ...
}
```

No padding and no offsets. The guard refuses `UpdateValue` while the program is frozen, or while its caller is a frozen account, and runs `Withdraw` through both.

## Error codes

The freeze's own refusals keep v0.2's numbers where the meaning is the same. The others moved to the engine's codes, under `lez-authority/freeze` or, for the config's own state, `lez-authority/admin`. The rest are retired ([ADR-0008](adr/0008-the-freeze-codes-keep-v0-2-s-numbers.md)).

| Code | v0.2 | 0.4 |
| --- | --- | --- |
| 201 | `NotInitialized` | `lez-authority/admin E101` when the config account is empty. Where 201 meant that `freeze_initialize` had not run, a freeze operation before the first freeze authority accepts is `lez-authority/freeze E131`, and program messages run |
| 202 | `AlreadyInitialized`, not raised | retired, there is no `freeze_initialize`, and an `Init` of the freeze role is `lez-authority/freeze E137` |
| 203 | `InvalidCandidate` | retired, there is no candidate |
| 204 | `UndeployedPda` | retired, a PDA proves itself by accepting through its program |
| 205 | `CandidateMismatch` | `lez-authority/freeze E107` |
| 206 | `NotFreezeAuthority` | `lez-authority/freeze E103` |
| 207 | `NotAdmin` | retired, no freeze operation is the admin's alone |
| 208 | `NotAdminOrFreezeAuthority` | `lez-freeze-authority/freeze E208` |
| 209 | `MissingSignature` | `lez-authority/freeze E104` |
| 210 | `Renounced` | `lez-authority/freeze E131`, there is no freeze authority |
| 211 | `AlreadyFrozen`, not raised | `lez-freeze-authority/freeze E211`, raised |
| 212 | `NotFrozen`, not raised | `lez-freeze-authority/freeze E212`, raised |
| 213 | `AccountAlreadyFrozen`, not raised | `lez-freeze-authority/freeze E213`, raised |
| 214 | `AccountNotFrozen` | `lez-freeze-authority/freeze E214` |
| 215 | `EncodingFailed` | retired |
| 216 | `DecodingFailed` | `lez-authority/admin E109`, the config does not decode |
| 217 | `Frozen` | `lez-freeze-authority/freeze E217` |
| 218 | `AccountFrozen` | `lez-freeze-authority/freeze E218` |
| 219 | `AccountDataTooLarge` | retired |
| 220 | `SlotOutOfBounds` | retired, there is no offset |
| 221 | `UnownedSigner` | retired |
| 222 | `NoNomination` | `lez-authority/freeze E113` |
| 223 | `NotNominee` | `lez-authority/freeze E114` |
| 224 | `ConfigNotOwned` | retired, the config account is the program's own actor |
| 225 | | `lez-freeze-authority/freeze E225`, new: a freeze operation names the all-zero id |
| 227 | | `lez-freeze-authority/freeze E227`, new: a program message at a frozen account's marker |
| 228 | | `lez-freeze-authority/freeze E228`, new: a handler writes a state that starts with the mark |

226 is unused. The full tables are in the README's [Errors](../README.md#errors).

## What behaves differently

- A freeze holds at every actor of the program. A message handled away from the config asks the config for clearance in the same transaction ([ADR-0001](adr/0001-a-freeze-reaches-every-actor.md)).
- A frozen account is refused as a message's caller, not as a signer. The caller is the account whose seat sent the message, or the account at whose actor the message runs when the message holds that actor's grant, as the transaction's own message to a signer's actor does. v0.2 injected a signer into every gated instruction, and 0.4 does not. So a message without a caller, such as an open message sent straight to the config, gets the program-wide check alone. A message that must refuse a frozen account comes through that account's seat (the README's [Security notes](../README.md#security-notes)).
- A freeze operation that would change nothing is refused: a freeze of a frozen program or account, or a release of one that is not frozen (E211 to E214). In v0.2 a release of a program that was not frozen and a freeze of a frozen account passed. A freeze of a frozen program was refused with 217 under auto mode, and passed under manual mode.
- The all-zero id cannot be frozen (E225).
- A freeze never stops a management operation: the admin's operations, nominate, accept and renounce on the freeze slot, and the freeze operations. They need no exempt mark. In v0.2 auto mode gated `freeze_program`, so it was refused while the program (217) or the freeze authority's account (218) was frozen.
- Program messages run while the freeze slot is unset. In v0.2's dedicated mode every gated instruction was refused (201) until `freeze_initialize` ran.

## Steps

1. **Follow the admin's steps 1 to 3**: one config struct, one message enum, one plain handler.
2. **Both slots in the config.** Beside the `AuthoritySlot` field marked `#[slot(Admin)]`, a `FreezeSlot` field marked `#[slot(Freeze)]`. The default leaves the freeze slot unset and the program not frozen.
3. **Exempt marks.** Mark each message whose instruction had `#[freeze_exempt]` with `#[exempt(Freeze)]`. Under manual mode an instruction without `#[require_not_frozen]` ran through a freeze. Its message now needs the mark too, or it is frozen.
4. **The entry.** `#[lez_freeze_authority::guard(roles(Admin, Freeze), config = Config, seed = CONFIG_SEED)]` on the handler, with `Admin` first in `roles(..)`, and `lee_core::actor_entrypoint!(handle_message)` as before.
5. **Dependencies.** `lez-freeze-authority` alone, which re-exports the admin and lez-authority, with `borsh` and `lee_core` at the pinned tag. `spel-framework`, `freeze-authority`, `admin-authority` and their macros go.
6. **Build, deploy and send `Init`** as the admin's steps 6 and 7 say.
7. **Appoint the freeze authority.** The admin sends `freeze_authority_op(Op::Nominate { next })` from its seat, and the nominee sends `freeze_authority_op(Op::Accept { pda_seed: None })` from its own, or through its owning program with the seed for a PDA. Where `freeze_initialize` made the admin the freeze authority, the admin nominates itself and accepts.
8. **Clients.** On top of the admin's step 8: every transaction that runs a program message away from the config names the config actor. Every one that runs a freezable message with a caller names the caller's marker. A freeze or release of one account names that account's marker. The README's [Sending messages](../README.md#sending-messages) has each transaction's shape. Read the frozen flag from the config, and an account's freeze from its marker: the account is frozen exactly while the marker's whole state is `MARK`.
9. **Freeze again.** The new chain starts with nothing frozen. Freeze the program or the accounts that should be.

## Not there yet

Freezing an account the message names in its data, a list of frozen accounts, and a client crate, CLI or IDL. See the README's [Not in this release](../README.md#not-in-this-release). Manual mode is not carried over ([ADR-0004](adr/0004-every-program-message-is-frozen-unless-exempt.md)), the freeze slot lives in the program's config only ([ADR-0005](adr/0005-the-freeze-slot-is-born-with-the-config.md)), and there is no one-step transfer, as for the admin.
