//! CI consumer fixture: a downstream program on the published library, built as a real risc0 guest.

use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::program::{PdaSeed, ReceiveInput, Response};
use lez_freeze_authority::{Admin, AuthoritySlot, Freeze, FreezeSlot, Gated, HasSlot};

const CONFIG_SEED: PdaSeed = lez_freeze_authority::seed(b"lez-freeze-consumer-fixture/v1");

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

#[cfg(test)]
mod tests {
    use lee_core::{
        account::{AccountId, Actor, ActorState},
        program::{SyncMessage, Transition},
    };
    use lez_freeze_authority::{
        FreezeOp, Holder, Op, Slot, Wire, admin_op, freeze_authority_op, freeze_op,
    };

    use super::*;

    const PROGRAM: AccountId = AccountId::new([0xB2; 32]);
    const DEPLOYER: AccountId = PROGRAM;
    const AUTHORITY: AccountId = AccountId::new([1; 32]);

    fn config_actor() -> Actor {
        Actor::new(
            lez_freeze_authority::config_account(PROGRAM, &CONFIG_SEED),
            PROGRAM,
        )
    }

    fn run(
        receiver: Actor,
        from: Option<Actor>,
        authorized: bool,
        pre: Vec<u8>,
        message: Wire<Message>,
    ) -> Transition {
        let input = ReceiveInput {
            receiver,
            from,
            grants: authorized.then_some(receiver).into_iter().collect(),
            pre_state: ActorState::from(pre),
            message: borsh::to_vec(&message).unwrap(),
        };
        handle_message(&input, message).into_transition(input)
    }

    /// A role operation reaches the config only through the sender's own actor.
    fn send(sender: AccountId, pre: Vec<u8>, message: Wire<Message>) -> Config {
        let hop = run(Actor::new(sender, PROGRAM), None, true, Vec::new(), message);
        let [SyncMessage { message, .. }] =
            <[SyncMessage; 1]>::try_from(hop.response.sync_messages).unwrap();
        written(&run(
            config_actor(),
            Some(Actor::new(sender, PROGRAM)),
            false,
            pre,
            borsh::from_slice(&message).unwrap(),
        ))
    }

    fn straight(pre: &Config, message: Message) -> Config {
        written(&run(
            config_actor(),
            None,
            false,
            borsh::to_vec(pre).unwrap(),
            message.into(),
        ))
    }

    fn written(transition: &Transition) -> Config {
        borsh::from_slice(transition.response.post_state.as_ref().unwrap()).unwrap()
    }

    fn frozen_program() -> Config {
        let init = send(DEPLOYER, Vec::new(), admin_op(Op::Init));
        let offered = send(
            DEPLOYER,
            borsh::to_vec(&init).unwrap(),
            freeze_authority_op(Op::Nominate { next: AUTHORITY }),
        );
        let appointed = send(
            AUTHORITY,
            borsh::to_vec(&offered).unwrap(),
            freeze_authority_op(Op::Accept { pda_seed: None }),
        );
        send(
            AUTHORITY,
            borsh::to_vec(&appointed).unwrap(),
            freeze_op(FreezeOp::Freeze),
        )
    }

    #[test]
    fn the_deployer_appoints_a_freeze_authority_that_freezes_and_the_exempt_value_still_runs() {
        let frozen = frozen_program();
        assert!(frozen.freeze.is_frozen());
        assert_eq!(
            *frozen.freeze.authority_slot(),
            AuthoritySlot::held(Holder {
                account: AUTHORITY,
                via: None,
            })
        );
        assert_eq!(
            straight(&frozen, Message::SetExemptValue(5)).exempt_value,
            5
        );
    }

    #[test]
    #[should_panic(expected = "lez-freeze-authority/freeze E217: the program is frozen")]
    fn a_freeze_refuses_the_open_message() {
        straight(&frozen_program(), Message::SetOpenValue(7));
    }
}
