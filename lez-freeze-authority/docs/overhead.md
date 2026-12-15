# Overhead

Cycle counts of the token sample's guest, measured 2026-12-14 with [`sample/methods/tests/overhead.rs`](../sample/methods/tests/overhead.rs): each hop's `ReceiveInput` fed to the real `freeze-sample.bin` under the risc0 executor, the way the sequencer runs it, with the freeze authority appointed and nothing frozen. LEZ at `v0.4.1`, lez-authority `0.3.0-alpha.1` with ark-crypto-primitives 0.5.1, risc0 3.1.0, program binary 457,292 bytes. The wire bytes and the gas come from run 25, the live run of 2026-12-14 described in [`sample/RUN.md`](../sample/RUN.md), on an earlier commit whose marker hops ran 19 cycles fewer.

From the root of the repository:

```sh
RISC0_DEV_MODE=1 cargo test --locked --manifest-path lez-freeze-authority/sample/methods/Cargo.toml --test overhead -- --nocapture
```

## Per hop

| Hop | Cycles |
| --- | ---: |
| seat hop, `Mint` | 14,299 |
| config hop, `Mint`, asks the admin's marker, sends the credit | 26,884 |
| owner hop, `Credit` from the config, asks for clearance | 13,427 |
| sender hop, `Transfer`, sends the credit, asks for clearance | 16,914 |
| recipient hop, `Credit` from the sender, asks for clearance | 12,974 |
| config, clearance without the actor's grant | 15,569 |
| config, clearance with the actor's grant, asks the marker | 22,035 |
| the same with the longest notice, 64 bytes, posted | 22,637 |
| a caller's marker, `Check`, not frozen | 17,073 |
| seat hop, `FreezeAccount` | 14,156 |
| config hop, `FreezeAccount`, sends `Mark` to the marker | 25,777 |
| marker, `Mark` | 17,304 |
| seat hop, `ReleaseAccount` | 14,156 |
| config hop, `ReleaseAccount`, sends `Unmark` to the marker | 25,757 |
| marker, `Unmark` | 17,659 |

## Per operation

| Operation | Executions | Of them clearances | Of them at a marker | Cycles | Of them clearances | Of them at a marker |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mint | 5 | 1 | 1 | 87,252 | 15,569 | 17,073 |
| transfer | 5 | 2 | 1 | 84,565 | 37,604 | 17,073 |
| freeze one account | 3 | 0 | 1 | 57,237 | 0 | 17,304 |
| release one account | 3 | 0 | 1 | 57,572 | 0 | 17,659 |

A mint is the seat hop, the config hop, the owner's hop, the clearance for the owner's credit and the check at the admin's marker. A transfer is the sender's hop, the recipient's hop, a clearance for each and the check at the sender's marker.

## Transaction size

The live run's dry runs of a transfer of 1:

| Transfer | Wire bytes |
| --- | ---: |
| the config actor and the sender's marker named | 889 |
| without the config actor | 824 |
| without the sender's marker | 824 |

Each declared actor is 65 bytes, a pair of 32-byte ids and its authority mark. A transaction that runs a freezable message names the config actor once and the marker of each caller the config checks. The program's messages keep their encoding. At the head's base fees of 8 per byte and 8 per cycle, an actor's 65 bytes cost 520, the price of 65 cycles.

A private sender's request for clearance crosses into a public segment at the config: a 145-byte boundary, `PrivateToPublic` and `EndPublicSubtree`, plus 64 per grant it carries, and the guard's request carries none. Its transaction also declares the config actor once, and the marker of a sender that held its own grant. So one request without the grant adds 210 bytes, and one with it adds 275. A transfer between two private accounts one wallet holds sends one of each. That transfer declares the config actor once, so the two add 420 bytes. `bytes_of_a_private_sender_s_request` computes these from lee_core's own types. No live run has sent one.

## Reading the numbers

- Against rc3's guest built with the same compiler, the hops that hold a grant cost more: the seat hops and the sender's hop 2,865 to 3,456 cycles, and the marker hops 2,399 to 2,450, of which about 2,100 is the grant the config's seed gives a marker. Every other hop costs 173 to 336 more. On rc3 the seat hops were about the floor of any execution of this guest, decoding the input frame, the Borsh message and encoding the response.
- The freeze's share of a transfer is at least 54,677 of its 84,565 cycles: 37,604 for the two clearances and 17,073 for the check at the sender's marker. The requests in the sender's and the recipient's hops add to it, 1,477 and 1,568 cycles when measured on rc3 against a copy of the guard that sends no request. Without the freeze a transfer would be two executions, about 26,800 cycles in all.
- The freeze's share of a mint is about 40,700 of its 87,252: 15,569 for its clearance, 17,073 for the check at the admin's marker, the owner's request, 1,568 on rc3, and 6,466 for asking the marker in the config hop, which is what a clearance with the grant costs over one without.
- No list of frozen accounts exists. Each account's mark sits at its own marker, so no count here grows with how many accounts are frozen. The price is fixed instead: for every caller the config checks, frozen or not, one more execution at the marker, about 17,100 cycles, and about 6,500 at the config to ask it.
- Every read of the config grows with its size. The longest notice, 64 bytes, adds 602 cycles to a clearance with the grant. Every clearance reads the config, so a program keeps large data on its other actors, not in the config.
- Each message an actor receives is one execution, so a transfer is five: the sender's hop, the recipient's hop, two clearances and the check at the sender's marker. The transaction is still one, atomic, and these counts do not include the fee program's own executions around it, which the sequencer runs for every charged transaction.
- Against the budgets: the wallet runs each call before sending it and declares the cycles it measured plus 25 percent. On run 25, whose guest ran a transfer at 84,546 cycles and a mint at 87,233, a transfer declared 105,683 and the admin's mint to itself 109,042, both exactly at the margin. The first mint, before the freeze authority was appointed, declared 107,413. A freeze of one account declared 71,743 and its release 72,162, a freeze of the program 41,100 and its release 41,653. The largest is about 1.1 percent of the wallet's default gas limit of 10,000,000. The credit at the admin's own actor holds no grant, so the config asks the admin's marker once, where rc3 asked it twice.
- The wallet refuses a call whose own simulation reverts, and a call sent anyway declares and pays the whole gas limit, 10,000,000 by default. At the head, the wallet's dry run of a transfer without the config actor, never sent, prices it at 80,006,592, the whole limit and its 824 bytes, against 685,032 for the transfer that names it. A public transaction pays its executed cycles times the execution base fee and its bytes times the storage base fee.
- A private transaction is charged 409,764 execution gas for its proof's verification (`PRIVATE_VERIFY_GAS`), the cycles its public segments run, and its bytes as storage gas, with the proof counted at 223,047 bytes (`PROOF_BYTES`). At the head's base fees of 8, the verification and the proof's bytes alone come to 5,062,488. So a private sender's boundary bytes cost the storage fee like any other byte, and its request pays for the clearance at the config and, when it held its grant, the check at its marker.
