use borsh::{BorshDeserialize, BorshSerialize};
use lee_core::program::{PdaSeed, ReceiveInput, Response};
use lez_authority::{AuthoritySlot, Gated, HasSlot, Hooks, Policy, Role, guard};

const SEED: PdaSeed = lez_authority::seed(b"must-fail/v1");

struct Plain;

impl Role for Plain {
    const NAME: &'static str = "plain";
    type Slot = AuthoritySlot;
}

impl<C: HasSlot<Plain>> Policy<C> for Plain {}
impl<C: HasSlot<Plain>> Hooks<C> for Plain {}

struct Refusing;

impl Role for Refusing {
    const NAME: &'static str = "refusing";
    type Slot = AuthoritySlot;
}

impl<C: HasSlot<Refusing>> Policy<C> for Refusing {}

impl<C: HasSlot<Refusing>> Hooks<C> for Refusing {
    const REFUSES_MESSAGES: bool = true;
}

#[derive(BorshSerialize, BorshDeserialize, Gated)]
enum Open {
    Go,
}

mod root_by_nomination_only {
    use super::*;

    struct Nominated;

    impl Role for Nominated {
        const NAME: &'static str = "nominated";
        type Slot = AuthoritySlot;
    }

    impl<C: HasSlot<Nominated>> Policy<C> for Nominated {
        const BY_NOMINATION_ONLY: bool = true;
    }

    impl<C: HasSlot<Nominated>> Hooks<C> for Nominated {}

    #[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
    struct Config {
        #[slot(Nominated)]
        nominated: AuthoritySlot,
    }

    #[guard(roles(Nominated), config = Config, seed = SEED)]
    fn handle(_input: &ReceiveInput, _message: Open) -> Response {
        Response::keep_state()
    }
}

mod two_roles_of_one_name {
    use super::*;

    struct Twin;

    impl Role for Twin {
        const NAME: &'static str = "plain";
        type Slot = AuthoritySlot;
    }

    impl<C: HasSlot<Twin>> Policy<C> for Twin {}
    impl<C: HasSlot<Twin>> Hooks<C> for Twin {}

    #[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
    struct Config {
        #[slot(Plain)]
        plain: AuthoritySlot,
        #[slot(Twin)]
        twin: AuthoritySlot,
    }

    #[guard(roles(Plain, Twin), config = Config, seed = SEED)]
    fn handle(_input: &ReceiveInput, _message: Open) -> Response {
        Response::keep_state()
    }
}

mod two_roles_that_refuse {
    use super::*;

    struct AlsoRefusing;

    impl Role for AlsoRefusing {
        const NAME: &'static str = "also-refusing";
        type Slot = AuthoritySlot;
    }

    impl<C: HasSlot<AlsoRefusing>> Policy<C> for AlsoRefusing {}

    impl<C: HasSlot<AlsoRefusing>> Hooks<C> for AlsoRefusing {
        const REFUSES_MESSAGES: bool = true;
    }

    #[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
    struct Config {
        #[slot(Refusing)]
        refusing: AuthoritySlot,
        #[slot(AlsoRefusing)]
        also_refusing: AuthoritySlot,
    }

    #[guard(roles(Refusing, AlsoRefusing), config = Config, seed = SEED)]
    fn handle(_input: &ReceiveInput, _message: Open) -> Response {
        Response::keep_state()
    }
}

mod an_attribute_for_an_unlisted_role {
    use super::*;

    #[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
    struct Config {
        #[slot(Plain)]
        plain: AuthoritySlot,
    }

    #[derive(BorshSerialize, BorshDeserialize, Gated)]
    enum Message {
        #[only(Refusing)]
        Go,
    }

    #[guard(roles(Plain), config = Config, seed = SEED)]
    fn handle(_input: &ReceiveInput, _message: Message) -> Response {
        Response::keep_state()
    }
}

mod an_exemption_from_a_role_that_refuses_nothing {
    use super::*;

    #[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
    struct Config {
        #[slot(Plain)]
        plain: AuthoritySlot,
    }

    #[derive(BorshSerialize, BorshDeserialize, Gated)]
    enum Message {
        #[exempt(Plain)]
        Go,
    }

    #[guard(roles(Plain), config = Config, seed = SEED)]
    fn handle(_input: &ReceiveInput, _message: Message) -> Response {
        Response::keep_state()
    }
}
