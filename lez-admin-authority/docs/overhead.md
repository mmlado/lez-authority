# Overhead

Cycle counts of the sample's guest, measured 2026-12-04 with `sample/methods/tests/overhead.rs`: each hop's `ReceiveInput` fed to the real `admin-sample.bin` under the risc0 executor, the way the sequencer runs it. LEZ at `v0.4.0-rc3`, lez-authority at `main` after `v0.2.0`, risc0 3.0.5, program binary 384,788 bytes.

From the root of the repository:

```sh
RISC0_DEV_MODE=1 cargo test --locked --manifest-path lez-admin-authority/sample/methods/Cargo.toml --test overhead -- --nocapture
```

## Per hop

| Hop | Cycles |
| --- | ---: |
| seat hop, `Init` | 10,506 |
| config hop, `Init` installs the admin | 13,892 |
| config, `SetOpenValue`, no hop | 16,555 |
| seat hop, `SetAdminValue` | 10,239 |
| config hop, `SetAdminValue` | 19,335 |
| config hop, `Nominate` | 16,479 |
| config hop, `SetTargetValue`, sends to the target | 17,684 |
| target hop, `TargetValue` | 11,015 |

## Per operation

| Operation | Hops | Cycles |
| --- | --- | ---: |
| open setter | 1 | 16,555 |
| init | 2 | 24,398 |
| admin setter | 2 | 29,574 |
| nominate | 2 | 26,718 |
| target setter | 3 | 38,938 |

## Reading the numbers

- About 10,000 cycles is the floor of any execution of this guest: decoding the input frame, the Borsh enum, encoding the response. The seat hop and the target hop are that floor plus a little.
- The admin check costs about 2,800 cycles over an open write at the config: `SetOpenValue` at 16,555 against `SetAdminValue` at 19,335.
- A program message at the config pays for the guard's two reads of the config, one before the handler to check the declared holders and one after it to check the slot, on top of the handler's own. The admin's operations skip the handler, so `Init` and `Nominate` cost less than an open write. Each read grows with the config's size, so a program keeps large data on its other actors, not in the config.
- Against `v0.1.0-alpha.1`, which decoded the config once and handed it to the handler, an open write at the config cost about 3,700 cycles more on 2026-11-11 and an admin write about 3,500 more. `Init`, `Nominate` and the target setter cost less.
- Against 2026-10-29, before the guard refused a handler's library message to the config (E135) and stopped refusing a send to another program (E134), every hop that runs the handler cost 100 to 500 cycles more on 2026-11-11, for the check around the handler. The admin's operations and the seat hops were unchanged within 50 cycles.
- A hop costs one execution, so a gated write is two executions and a write to another account three. The transaction is still one, atomic, and these counts do not include the fee program's own executions around it, which the sequencer runs for every charged transaction.
- Against 2026-11-09 at LEZ `7e3f7f7`: every count was the same on 2026-11-11. rc3 changed the client and the fees, not what a guest executes.
- Against 2026-11-11 at `v0.2.0`, before the engine was split into layers: the open write at the config costs 229 cycles less and the admin write 179 less. Every other hop costs 186 to 388 more.
- Against the budgets: the wallet runs each call before sending it and declares the cycles it measured plus 25 percent. On the live run of 2026-12-04 that was 30,498 for init, 36,968 for the admin setter and 49,599 for the target setter, under 2.5 percent of the wallet's default budget of 2,000,000. The live measurement matched these counts for init and the setters at the config, and came out up to 4 percent higher for nominate and the target setter. A call that reverts pays for all the gas it declared: the wallet's default 2,000,000 when its own simulation already reverted. The deployment's header transaction declared 440,605, for the loader's charge of one cycle per byte it reads. A public transaction pays its executed cycles times the execution base fee, so these counts are what an operation costs in execution fee. Kanon's M0 report puts one RedStone price update at about 1.9 million cycles. The admin is noise next to real work.
