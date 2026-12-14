//! A program that depends on lez-admin-authority alone, renamed, and uses its attribute.

use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::program::{PdaSeed, ReceiveInput, Response};
use renamed_admin::{Admin, AuthoritySlot, Gated, HasSlot};

const SEED: PdaSeed = renamed_admin::seed(b"program-renamed-admin/v1");

/// The program's config, with the admin's slot.
#[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
pub struct Config {
    #[slot(Admin)]
    admin: AuthoritySlot,
}

/// The program's messages.
#[derive(BorshSerialize, BorshDeserialize, Gated)]
pub enum Message {
    /// Needs the admin.
    #[only(Admin)]
    Set,
}

/// The program's handler, behind the admin attribute.
#[renamed_admin::admin(config = Config, seed = SEED)]
pub fn handle(_input: &ReceiveInput, _message: Message) -> Response {
    Response::keep_state()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use lee_core::account::{AccountId, Actor, ActorState};

    use super::*;

    #[test]
    #[should_panic(expected = "lez-authority/admin E104: the sender must authorize the change")]
    fn the_guard_runs_through_the_renamed_admin_crate() {
        let message = renamed_admin::Wire::from(Message::Set);
        let input = ReceiveInput {
            receiver: Actor::new(AccountId::new([1; 32]), AccountId::new([7; 32])),
            from: None,
            grants: BTreeSet::new(),
            pre_state: ActorState::from(Vec::new()),
            message: borsh::to_vec(&message).unwrap(),
        };
        let _ = handle(&input, message);
    }
}
