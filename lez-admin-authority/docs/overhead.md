# Overhead

Cycle counts of the sample's guest, measured 2026-12-14 with [`sample/methods/tests/overhead.rs`](../sample/methods/tests/overhead.rs): each hop's `ReceiveInput` fed to the real `admin-sample.bin` under the risc0 executor, the way the sequencer runs it. LEZ at `v0.4.1`, lez-authority `0.3.0-alpha.1` with ark-crypto-primitives 0.5.1, risc0 3.1.0, program binary 411,808 bytes. The gas figures come from run 24, the live run of 2026-12-14 in [the matrix's Live runs](requirement-test-matrix.md#live-runs), on an earlier commit with the same counts.

From the root of the repository:

```sh
RISC0_DEV_MODE=1 cargo test --locked --manifest-path lez-admin-authority/sample/methods/Cargo.toml --test overhead -- --nocapture
```

## Per hop

| Hop | Cycles |
| --- | ---: |
| seat hop, `Init` | 13,613 |
| config hop, `Init` installs the admin | 13,981 |
| config, `SetOpenValue`, no hop | 16,948 |
| seat hop, `SetAdminValue` | 13,517 |
| config hop, `SetAdminValue` | 19,759 |
| config hop, `Nominate` | 16,376 |
| config hop, `SetTargetValue`, sends to the target | 18,019 |
| target hop, `TargetValue` | 11,324 |

## Per operation

| Operation | Hops | Cycles |
| --- | --- | ---: |
| open setter | 1 | 16,948 |
| init | 2 | 27,594 |
| admin setter | 2 | 33,276 |
| nominate | 2 | 29,893 |
| target setter | 3 | 42,860 |

## Reading the numbers

- The target hop, 11,324 cycles, is the cheapest here, a little over the floor of any execution of this guest: decoding the input frame, the Borsh enum, encoding the response. The seat hops cost about 2,200 to 2,300 more, and they are the only hops here that hold a grant. On rc3 they were the cheapest.
- The admin check costs about 2,800 cycles over an open write at the config: `SetOpenValue` at 16,948 against `SetAdminValue` at 19,759.
- A program message at the config pays for the guard's two reads of the config, one before the handler to check the declared holders and one after it to check the slot, on top of the handler's own. The admin's operations skip the handler, so `Init` and `Nominate` cost less than an open write. Each read grows with the config's size, so a program keeps large data on its other actors, not in the config.
- Against `v0.1.0-alpha.1`, which decoded the config once and handed it to the handler, an open write at the config cost about 3,700 cycles more on 2026-11-11 and an admin write about 3,500 more. `Init`, `Nominate` and the target setter cost less.
- Against 2026-10-29, before the guard refused a handler's library message to the config (E135) and stopped refusing a send to another program (E134), every hop that runs the handler cost 100 to 500 cycles more on 2026-11-11, for the check around the handler. The admin's operations and the seat hops were unchanged within 50 cycles.
- A hop costs one execution, so a gated write is two executions and a write to another account three. The transaction is still one, atomic, and these counts do not include the fee program's own executions around it, which the sequencer runs for every charged transaction.
- Against 2026-11-09 at LEZ `7e3f7f7`: every count was the same on 2026-11-11. rc3 changed the client and the fees, not what a guest executes.
- On 2026-12-12, against 2026-11-11 at `v0.2.0`, the open write at the config cost 264 cycles less, the admin write 213 less and `Nominate` 25 less, and every other hop 59 to 332 more.
- Against 2026-12-12 on LEZ `v0.4.0-rc3`, at `main` `563a7cd` with risc0 3.0.5 and another compiler, the seat hops cost 3,105 and 3,278 cycles more, and every other hop 277 to 519 more. Rebuilt with this compiler, `main` before the re-pin ran the seat hops 3,035 and 3,189 cycles below these and every other hop 11 to 316 below, so LEZ v0.4.1's own share sits at the seat hops.
- Against the budgets: the wallet runs each call before sending it and declares the cycles it measured plus 25 percent. On run 24 that was 34,493 for init, 41,595 for the admin setter and 54,554 for the target setter, under 0.6 percent of the wallet's default gas limit of 10,000,000. What the wallet measured matched the overhead counts for init, the open setter and the admin setter, and came out 1.8 percent higher for the target setter and 2.6 percent higher for nominate. The wallet refuses a call whose own simulation reverts, and a call sent anyway declares and pays the whole limit. The deployment's header transaction declared 474,420, for the loader's charge of one cycle per byte it reads. A public transaction pays its executed cycles times the execution base fee, so the counts in the tables are what an operation costs in execution fee. Kanon's M0 report puts one RedStone price update at about 1.9 million cycles. The admin is noise next to real work.
