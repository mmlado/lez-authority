# Running the sample on a local dev sequencer

What this run proves on a real sequencer: the deployer gate, the admin check, the three hops to a target, the handover and renounce, and that each refused call is refused with its code in the wallet's simulation, then included on chain without taking effect, with the same code in the sequencer's log.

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

From the `lez-admin-authority` folder of this repository, with the toolchain of section 1:

```sh
cargo build --release --manifest-path sample/methods/Cargo.toml
ls sample/methods/target/riscv-guest/admin-sample-methods/admin-sample/riscv32im-risc0-zkvm-elf/release/admin-sample.bin
```

## 4. Run

With the `LEE_WALLET_PASSWORD` of section 2, and the clone's wallet home:

```sh
export LEE_WALLET_HOME_DIR=<the clone>/lez/wallet/configs/debug
cargo run --release --manifest-path sample/runner/Cargo.toml -- \
  sample/methods/target/riscv-guest/admin-sample-methods/admin-sample/riscv32im-risc0-zkvm-elf/release/admin-sample.bin \
  <PAYER>
```

The wallet runs each call through `r0vm` before sending it, and needs the r0vm 3.1 of section 1.

The runner prints the program, config, stranger and nominee account ids, one `included in block` line per step with the gas the wallet declared, and the config read back after each step that lands. The program's account is the deployer's. A step the guard must refuse first prints `refused in simulation with lez-authority/admin E<code>:`: the wallet ran the call, saw it revert and refused to send it. The runner then sends it anyway with reverts allowed. The wallet runs it a second time and declares the whole gas limit, and the runner prints its `included in block` line. The runner reads the state of every actor the transaction names before and after it, and prints `nothing changed in 2 actors`. The runner stops at the first step that does not behave.

## 5. What to look for

- The deployment: one transaction per segment, then the header.
- Five refused steps: `stranger init` with E117, `stranger`, `nominee before accept` and `old admin` with E103, `after renounce` with E102. Each sent anyway declares and pays the wallet's whole gas limit, 10,000,000 by default, and ends with `nothing changed in 2 actors`.
- `after init`: the admin slot held by the deployer, both values 0.
- `the target's state`: `TargetState { value: 5 }` on the stranger's account.
- In the sequencer terminal, each refused transaction's text with its code. The guest's panic line also prints in the runner's terminal twice per refused step, once for each simulation.

## If something fails

- `payer account id: InvalidBase58(..)`: pass the payer's id without the wallet's `Public/` prefix.
- `SegmentChain(CountMismatch { .. })`: the runner counts segments from the user ELF inside the program binary. Report the numbers.
- `UnadmittedPublicActor`: the wallet did not attach the config PDA's evidence. Report it, that is a finding about `PublicPda` mentions.
- `SimulatedRevert` on a step that should pass: the error carries the refusal text. Report it.
- `Transaction not found in preconfigured amount of blocks`: the sequencer dropped the transaction, which is its fee screening or an invalid input, not a revert. Check the payer's balance.
- `Your installation of the r0vm server is not compatible with your host's risc0-zkvm crate`, or an error running `r0vm`: rzup has no r0vm 3.1, so the wallet fell back to the `r0vm` on the `PATH`. Run the rzup lines of section 1.
