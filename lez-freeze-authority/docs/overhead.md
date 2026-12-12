# Overhead

Cycle counts of the token sample's guest, measured 2026-12-12 with [`sample/methods/tests/overhead.rs`](../sample/methods/tests/overhead.rs): each hop's `ReceiveInput` fed to the real `freeze-sample.bin` under the risc0 executor, the way the sequencer runs it, with the freeze authority appointed and nothing frozen. LEZ at `v0.4.0-rc3`, lez-authority at `main` `563a7cd` with ark-crypto-primitives 0.5.1, risc0 3.0.5, program binary 421,788 bytes. The wire bytes and the gas come from the live run of 2026-12-04 described in [`sample/RUN.md`](../sample/RUN.md), on an earlier `main`.

From the root of the repository:

```sh
RISC0_DEV_MODE=1 cargo test --locked --manifest-path lez-freeze-authority/sample/methods/Cargo.toml --test overhead -- --nocapture
```

## Per hop

| Hop | Cycles |
| --- | ---: |
| seat hop, `Mint` | 10,977 |
| config hop, `Mint`, asks the admin's marker, sends the credit | 26,004 |
| owner hop, `Credit` from the config, asks for clearance | 13,071 |
| sender hop, `Transfer`, sends the credit, asks for clearance | 13,259 |
| recipient hop, `Credit` from the sender, asks for clearance | 12,618 |
| config, clearance for an account that did not sign | 15,397 |
| config, clearance for an account that signed, asks the marker | 21,620 |
| the same with the longest notice, 64 bytes, posted | 22,224 |
| a caller's marker, `Check`, not frozen | 14,707 |
| seat hop, `FreezeAccount` | 11,209 |
| config hop, `FreezeAccount`, sends `Mark` to the marker | 25,445 |
| marker, `Mark` | 14,892 |
| seat hop, `ReleaseAccount` | 11,209 |
| config hop, `ReleaseAccount`, sends `Unmark` to the marker | 25,426 |
| marker, `Unmark` | 15,293 |

## Per operation

| Operation | Executions | Of them clearances | Of them at a marker | Cycles | Of them clearances | Of them at a marker |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mint | 5 | 1 | 1 | 80,156 | 15,397 | 14,707 |
| transfer | 5 | 2 | 1 | 77,601 | 37,017 | 14,707 |
| freeze one account | 3 | 0 | 1 | 51,546 | 0 | 14,892 |
| release one account | 3 | 0 | 1 | 51,928 | 0 | 15,293 |

A mint is the seat hop, the config hop, the owner's hop, the clearance for the owner's credit and the check at the admin's marker. A transfer is the sender's hop, the recipient's hop, a clearance for each and the check at the sender's marker.

## Transaction size

The live run's dry runs of a transfer of 1:

| Transfer | Wire bytes |
| --- | ---: |
| the config actor and the sender's marker named | 807 |
| without the config actor | 743 |
| without the sender's marker | 743 |

Each declared actor is 64 bytes, a pair of 32-byte ids. A transaction that runs a freezable message names the config actor once and the marker of each caller the config checks. The program's messages keep their encoding. At the head's base fees of 8 per byte and 8 per cycle, an actor's 64 bytes cost 512, the price of 64 cycles.

A private sender's request for clearance crosses into a public segment at the config: a 146-byte boundary, `PrivateToPublic` and `EndPublicSubtree`, plus 32 per inherited authorization. Its transaction also declares the config actor once, and the marker of a sender that signed. So one request a sender did not sign adds 210 bytes, and one it signed adds 274. A transfer between two private accounts one wallet holds sends one of each. That transfer declares the config actor once, so the two add 420 bytes. `bytes_of_a_private_sender_s_request` computes these from lee_core's own types. No live run has sent one.

## Reading the numbers

- The seat hops, 10,977 to 11,209 cycles, are about the floor of any execution of this guest: decoding the input frame, the Borsh message, encoding the response.
- The freeze's share of a transfer is about 54,800 of its 77,601 cycles: 37,017 for the two clearances, 14,707 for the check at the sender's marker, and 1,477 and 1,568 for the requests in the sender's and the recipient's hops. Those last two come from the same test against a copy of the guard that sends no request. The other hops moved by at most 232 cycles in that copy, from the changed binary. Without the freeze a transfer would be two executions, about 22,800 cycles in all.
- The freeze's share of a mint is about 37,900 of its 80,156: 15,397 for its clearance, 14,707 for the check at the admin's marker, 1,568 for the owner's request, and about 6,200 for asking the marker in the config hop, which is what a signed clearance costs over an unsigned one.
- No list of frozen accounts exists. Each account's mark sits at its own marker, so no count here grows with how many accounts are frozen. The price is fixed instead: for every caller the config checks, frozen or not, one more execution at the marker, about 14,700 cycles, and about 6,200 at the config to ask it.
- Every read of the config grows with its size. The longest notice, 64 bytes, adds 604 cycles to a signed clearance. Every clearance reads the config, so a program keeps large data on its other actors, not in the config.
- Each message an actor receives is one execution, so a transfer is five: the sender's hop, the recipient's hop, two clearances and the check at the sender's marker. The transaction is still one, atomic, and these counts do not include the fee program's own executions around it, which the sequencer runs for every charged transaction.
- Against the budgets: the wallet runs each call before sending it and declares the cycles it measured plus 25 percent. On the live run of 2026-12-04, where that day's overhead test measured a transfer at 76,990 cycles, a transfer declared 96,238. A mint declared 97,568, the admin's mint to itself 125,308, a freeze of one account 64,014 and its release 64,484, a freeze of the program 37,099 and its release 37,443. The largest is under 6.3 percent of the wallet's default budget of 2,000,000. The admin's mint to itself declares more because the credit at the admin's own actor has a caller too, so the config asks the admin's marker a second time.
- A call that reverts pays for all the gas it declared: the wallet's default 2,000,000 when its own simulation already reverted. At the head, the wallet's dry run of a transfer without the config actor, never sent, prices it at 16,005,944, its whole budget, against 623,000 for the transfer that names it. A public transaction pays its executed cycles times the execution base fee and its bytes times the storage base fee.
- A private transaction is charged a flat 409,764 execution gas for its proof's verification (`PRIVATE_VERIFY_GAS`), a flat 224,063 storage gas (`PRIVATE_GAS_STOR`), and the cycles its public segments run as execution gas. At the head's base fees the flat part alone is 5,070,616. So a private sender's boundary bytes add size but no fee, and its request pays for the clearance at the config and, when it signed, the check at its marker.
