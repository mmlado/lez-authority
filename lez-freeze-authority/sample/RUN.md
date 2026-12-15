# Running the token sample on a local dev sequencer

What this run proves on a real sequencer: the admin's `Init` from the deployer, a mint the config credits to the owner's actor, the freeze authority appointed by the admin's offer and the nominee's accept, then replaced, revoked and appointed again, and a mint by the admin to its own account. Then a transfer between two owners, which the config clears, the wallet's measure of a transfer with and without the config actor and without the sender's marker, and three transfers refused: one that leaves the config actor out of the transaction, one that leaves the sender's marker out and one the sender did not sign. Then a freeze: a mint and a transfer are refused while the admin's notice, marked exempt, still runs, the admin replaces the freeze authority while the program is frozen, and the successor's release lets a mint and a transfer run again. Then one account frozen: the freeze authority freezes an owner, a second freeze of it is refused, its transfer is refused while a transfer to it lands, also one it co-signs, and after its release its transfer lands again. Each refused call is refused in the wallet's simulation, with its code where the guard refuses it, then included on chain without taking effect. The sequencer's log shows the same text whenever the guest refused it.

## 1. Sequencer

Prepare the machine as LEZ's README says: its build packages, Rust through rustup, and risc0 through rzup. In place of a bare `rzup install`, install the versions LEZ's own image pins, then `just`:

```sh
rzup install rust 1.94.1
rzup install cpp 2024.1.5
rzup install r0vm 3.1.0
rzup install cargo-risczero 3.1.0
cargo install --locked just
```

Each `rzup install` makes that version the default for the whole machine. The guest's image id depends on the compiler, so another rust gives other ids.

Then, in a clone of LEZ at tag `v0.4.1`:

```sh
git clone --branch v0.4.1 https://github.com/logos-blockchain/logos-execution-zone
cd logos-execution-zone
just run-sequencer-standalone
```

It listens on 127.0.0.1:3040. The first start builds the sequencer twice, once to set up its home and once to run it. Leave it running. A refused transaction's text appears in this terminal.

## 2. Wallet

In a second terminal, in the same clone:

```sh
export LEE_WALLET_PASSWORD=<a password>
just wallet-import-test-accounts
```

The first wallet command creates the wallet in `lez/wallet/configs/debug`, encrypted with that password, and prints its recovery phrase. Without `LEE_WALLET_PASSWORD` it asks for a new password twice. The recipe then imports the two genesis-funded accounts and lists the wallet's accounts. Take the first id it prints as PAYER, without its `Public/` prefix.

## 3. Guest binary

From the `lez-freeze-authority` folder of this repository, with the toolchain of section 1:

```sh
cargo build --release --manifest-path sample/methods/Cargo.toml
ls sample/methods/target/riscv-guest/freeze-sample-methods/freeze-sample/riscv32im-risc0-zkvm-elf/release/freeze-sample.bin
```

## 4. Run

With the `LEE_WALLET_PASSWORD` of section 2, and the clone's wallet home:

```sh
export LEE_WALLET_HOME_DIR=<the clone>/lez/wallet/configs/debug
cargo run --release --manifest-path sample/runner/Cargo.toml -- \
  sample/methods/target/riscv-guest/freeze-sample-methods/freeze-sample/riscv32im-risc0-zkvm-elf/release/freeze-sample.bin \
  <PAYER>
```

The wallet runs each call through `r0vm` before sending it, and needs the r0vm 3.1 of section 1.

The runner prints the program, config, authority, successor and stranger account ids, one `included in block` line per step with the gas the wallet declared, and the state read back after a step: the config, a balance, the sender's and the recipient's balances after a transfer, or how many bytes an account's marker holds. A step that must be refused first prints `refused in simulation with` and the refusal's text, with its prefix and code where the guard refuses it: the wallet ran the call, saw it revert and refused to send it. The runner then sends it anyway with reverts allowed. The wallet runs it a second time and declares the whole gas limit, and the runner prints its `included in block` line. The runner reads the state of every actor the transaction names before and after it, and prints `nothing changed in` with their number. The runner stops at the first step that does not behave.

## 5. What to look for

- The deployment: one transaction per segment, then the header.
- `after init`: the admin slot held by the deployer, the freeze slot unset.
- `after the mint`: `Balance { amount: 5 }` at the authority's actor, where the config credited it.
- Seventeen refused steps: `a stranger's mint` with `lez-authority/admin E103`, `the freeze role's init` with `lez-authority/freeze E137`, `a stranger's nomination` with `lez-freeze-authority/freeze E208`, `a stranger's accept` with `lez-authority/freeze E114`, `the replaced freeze authority's nomination` and `the revoked freeze authority's nomination` with `lez-freeze-authority/freeze E208`, `a freeze with no freeze authority` with `lez-authority/freeze E131`, `a transfer without the config actor` and `a transfer without the sender's marker` with the runtime's `which is neither a declared public actor nor private`, `an unsigned transfer` with the guest's `the sender must sign the transfer`, `the admin's freeze` with `lez-authority/freeze E103`, `a mint while frozen` and `a transfer while frozen` with `lez-freeze-authority/freeze E217`, `a stranger's notice while frozen` with `lez-authority/admin E103`, `the replaced freeze authority's release` with `lez-authority/freeze E103`, `a second freeze of the account` with `lez-freeze-authority/freeze E213`, and `a frozen account's transfer` with `lez-freeze-authority/freeze E218`. Each sent anyway declares and pays the wallet's whole gas limit, 10,000,000 by default, and ends with `nothing changed in 2 actors`, or 3 or 4, the actors its transaction names.
- The freeze slot: offered to the authority, then held by the authority, held by the authority with the successor nominated, held by the successor, unset after the revoke, held by the authority again, and, while frozen, held by the authority with the successor nominated and then held by the successor.
- `after the second mint`: `Balance { amount: 8 }`. The config is as it was at the first mint. The two mints' gas differs by 242 in run 25, the balance the second credit adds to.
- `after the admin's mint to itself`: `Balance { amount: 2 }` at the actor of the seat that sent the mint. The credit reaches that actor without the admin's grant, so the config asks the admin's marker once, as for a mint to another account. In run 25 this mint declared 109,042 gas, close to the 109,488 of `a mint after the release`.
- `a transfer` of 3 from the authority to the successor: `Balance { amount: 5 }` at the authority's actor and `Balance { amount: 3 }` at the successor's. Both actors ask the config for clearance, and the config asks the sender's marker, which the guest's host tests pin. While frozen, the credit's request at the recipient's actor refuses first, so the live run shows that one only. The three refused transfers after it and the one while frozen leave both balances as they were, each ending with `nothing changed in` 3 or 4 actors.
- `measure a transfer`, `measure it without the config actor` and `measure it without the sender's marker`: the wallet's dry runs of a transfer of 1, none sent, each with its wire bytes and its fee at the head. The first prints its cycles. The other two revert with the runtime's `UndeclaredActor`, so each prints `charged the whole budget of 10000000`, the wallet's gas limit, in place of its cycles. Only the wire bytes compare: the difference from the first is what naming the config actor, or the sender's marker, adds to a transaction. In run 25 the transfer counted 84,740 cycles and 889 wire bytes, and leaving either actor out saved 65 bytes.
- `after the freeze`: `frozen: true` in the freeze slot, and it stays set through the notice and the replacement.
- `after the notice`: `notice: "frozen for review"` on the frozen config, posted by the admin through the freeze.
- `after the replacement while frozen`: the freeze slot held by the successor, still frozen.
- `after the release`: `frozen: false`, with the notice still there until `after the notice is cleared`.
- `after the mint after the release`: `Balance { amount: 6 }`. Then `a transfer after the release` of 1 from the successor's actor: `Balance { amount: 2 }` at the successor's and `Balance { amount: 7 }` at the authority's.
- `freeze one account`: the successor freezes the authority's account. The config reads back unchanged, and `the marker holds 32 bytes`, the freeze's mark, where `before the account's freeze` showed 0.
- `a frozen account's transfer` is refused and ends with `nothing changed in 4 actors`, so the balances stay at the 7 and 2 that `a transfer after the release` left. `a transfer to the frozen account` of 1 lands: `Balance { amount: 1 }` at the successor's actor and `Balance { amount: 8 }` at the authority's. So does `a transfer to the frozen account, which co-signs it`, of 1 more: `Balance { amount: 0 }` and `Balance { amount: 9 }`. The frozen account signs it, but the credit reaches its actor without its grant, so the config asks no marker for it, and the transaction does not name the frozen account's marker.
- `release the account`: `the marker holds 0 bytes`. Then `the released account's transfer` of 2: `Balance { amount: 7 }` at the authority's actor and `Balance { amount: 2 }` at the successor's.
- In the sequencer terminal, the text of each refusal the guest made, with its code where the guard refused. The transfers without the config actor and without the sender's marker print no refusal text there, since the runtime refuses them and not the guest. The guest's panic line also prints in the runner's terminal twice for each step the guest refuses, once for each simulation.

## If something fails

- `payer account id: InvalidBase58(..)`: pass the payer's id without the wallet's `Public/` prefix.
- `SegmentChain(CountMismatch { .. })`: the runner counts segments from the user ELF inside the program binary. Report the numbers.
- `UnadmittedPublicActor`: the wallet did not attach the config PDA's evidence. Report it, that is a finding about `PublicPda` mentions.
- `SimulatedRevert` on a step that should pass: the error carries the refusal text. Report it.
- `SimulatedRevert` with `which is neither a declared public actor nor private` on a step that should pass: the runtime's `UndeclaredActor`. The step left out an actor its messages reach, such as the config a request for clearance goes to, or the marker the config asks. Report the step.
- `Transaction not found in preconfigured amount of blocks`: the sequencer dropped the transaction, which is its fee screening or an invalid input, not a revert. Check the payer's balance.
- `Your installation of the r0vm server is not compatible with your host's risc0-zkvm crate`, or an error running `r0vm`: rzup has no r0vm 3.1, so the wallet fell back to the `r0vm` on the `PATH`. Run the rzup lines of section 1.
