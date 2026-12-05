//! Drives the sample on a local dev sequencer and reads the config back after each step.
//!
//! Usage: admin-sample-runner <admin-sample.bin> <payer account id>

use admin_sample_core::{CONFIG_SEED, Config, Message, TargetState, config_account};
use anyhow::Result;
use lez_admin_authority::{AdminOp, AuthoritySlot, Holder, Wire, admin_op};
use sample_runner_kit::Runner;

#[tokio::main]
async fn main() -> Result<()> {
    let mut runner: Runner<Wire<Message>> =
        Runner::deploy("usage: admin-sample-runner <admin-sample.bin> <payer account id>").await?;
    // The header account is the program's id, and its key is the deployer's.
    let program = runner.program();
    let deployer = program.id();
    let config = config_account(deployer);
    let stranger = runner.new_account()?;
    let nominee = runner.new_account()?;
    println!("config   {config:?}");
    println!("stranger {stranger:?}");
    println!("nominee  {nominee:?}");

    runner
        .refused(
            vec![program.seat(stranger), program.pda(CONFIG_SEED)],
            &admin_op(AdminOp::Init),
            &refusal("E117"),
            "stranger init",
        )
        .await?;

    // The deployer is the program's own account, so the gate lets it through.
    runner
        .call(
            vec![program.seat(deployer), program.pda(CONFIG_SEED)],
            &admin_op(AdminOp::Init),
            "init",
        )
        .await?;
    let expected = Config {
        open_value: 0,
        admin_value: 0,
        admin: AuthoritySlot::held(Holder {
            account: deployer,
            via: None,
        }),
    };
    runner.expect(config, Some(&expected), "after init").await?;

    // No seat: the payer signs only for the fee.
    runner
        .call(
            vec![program.pda(CONFIG_SEED)],
            &Message::SetOpenValue(7).into(),
            "open setter",
        )
        .await?;
    let expected = Config {
        open_value: 7,
        ..expected
    };
    runner
        .expect(config, Some(&expected), "after the open setter")
        .await?;

    runner
        .call(
            vec![program.seat(deployer), program.pda(CONFIG_SEED)],
            &Message::SetAdminValue(9).into(),
            "admin setter",
        )
        .await?;
    let expected = Config {
        admin_value: 9,
        ..expected
    };
    runner
        .expect(config, Some(&expected), "after the admin setter")
        .await?;

    // Three hops, so the target is in the actor list too.
    let set_target = Message::SetTargetValue {
        target: stranger,
        value: 5,
    };
    runner
        .call(
            vec![
                program.seat(deployer),
                program.pda(CONFIG_SEED),
                program.unsigned(stranger),
            ],
            &set_target.into(),
            "target setter",
        )
        .await?;
    runner
        .expect(
            config,
            Some(&expected),
            "after the target setter, config unchanged",
        )
        .await?;
    runner
        .expect(
            stranger,
            Some(&TargetState { value: 5 }),
            "the target's state",
        )
        .await?;

    runner
        .refused(
            vec![program.seat(stranger), program.pda(CONFIG_SEED)],
            &Message::SetAdminValue(1).into(),
            &refusal("E103"),
            "stranger",
        )
        .await?;

    let nominate = admin_op(AdminOp::Nominate { next: nominee });
    runner
        .call(
            vec![program.seat(deployer), program.pda(CONFIG_SEED)],
            &nominate,
            "nominate",
        )
        .await?;
    let expected = Config {
        admin: AuthoritySlot::Held {
            holder: Holder {
                account: deployer,
                via: None,
            },
            nominee: Some(nominee),
        },
        ..expected
    };
    runner
        .expect(config, Some(&expected), "after nominate")
        .await?;

    runner
        .refused(
            vec![program.seat(nominee), program.pda(CONFIG_SEED)],
            &Message::SetAdminValue(1).into(),
            &refusal("E103"),
            "nominee before accept",
        )
        .await?;

    let accept = admin_op(AdminOp::Accept { pda_seed: None });
    runner
        .call(
            vec![program.seat(nominee), program.pda(CONFIG_SEED)],
            &accept,
            "accept",
        )
        .await?;
    let expected = Config {
        admin: AuthoritySlot::held(Holder {
            account: nominee,
            via: None,
        }),
        ..expected
    };
    runner
        .expect(config, Some(&expected), "after accept")
        .await?;

    runner
        .call(
            vec![program.seat(nominee), program.pda(CONFIG_SEED)],
            &Message::SetAdminValue(11).into(),
            "new admin setter",
        )
        .await?;
    let expected = Config {
        admin_value: 11,
        ..expected
    };
    runner
        .expect(config, Some(&expected), "after the new admin's setter")
        .await?;

    runner
        .refused(
            vec![program.seat(deployer), program.pda(CONFIG_SEED)],
            &Message::SetAdminValue(2).into(),
            &refusal("E103"),
            "old admin",
        )
        .await?;

    runner
        .call(
            vec![program.seat(nominee), program.pda(CONFIG_SEED)],
            &admin_op(AdminOp::Renounce),
            "renounce",
        )
        .await?;
    let expected = Config {
        admin: AuthoritySlot::Renounced,
        ..expected
    };
    runner
        .expect(config, Some(&expected), "after renounce")
        .await?;

    runner
        .refused(
            vec![program.seat(nominee), program.pda(CONFIG_SEED)],
            &Message::SetAdminValue(3).into(),
            &refusal("E102"),
            "after renounce",
        )
        .await?;

    println!(
        "all steps behaved. Each refused call carried its code in the wallet's simulation, then was included on chain and changed nothing."
    );
    Ok(())
}

/// The text a refusal by the admin role carries for `code`.
fn refusal(code: &str) -> String {
    format!("lez-authority/admin {code}:")
}
