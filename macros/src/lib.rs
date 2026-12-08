//! Macros for lez-authority. The `guard` attribute puts the guard in front of a plain LEZ
//! handler. `HasSlot` comes from fields marked `#[slot(Role)]`, and `Gated` from messages
//! marked `#[only(Role)]`, `#[from_config]` or `#[exempt(Role)]`. The derives write only the
//! trait impls a program could write by hand.

use proc_macro::TokenStream;

/// Puts the guard in front of a plain LEZ handler, `fn(&ReceiveInput, Message) -> Response`,
/// which stays as it is under `lee_core::actor_entrypoint!`.
///
/// ```ignore
/// #[guard(roles(Admin), config = Config, seed = CONFIG_SEED)]
/// fn handle_message(input: &ReceiveInput, message: Message) -> Response {
///     // the program's own code
/// }
///
/// lee_core::actor_entrypoint!(handle_message);
/// ```
///
/// `roles(..)` names the program's roles, the first being the one whose `Init` creates the
/// config. `config` is the state the program keeps on the config account, and `seed` that
/// account's seed. `genesis = KEY` lets only `KEY` install the first holder, instead of the
/// deployer.
///
/// The handler becomes the body of an inner function of the same name. The outer one takes
/// `Wire<Message>`, so the library's messages decode next to the program's, and hands the
/// program's to the inner one through `lez_authority::guard`.
#[proc_macro_attribute]
pub fn guard(args: TokenStream, item: TokenStream) -> TokenStream {
    lez_authority_macro_support::guard(args.into(), item.into()).into()
}

/// Implements `HasSlot<R>` for every field marked `#[slot(R)]`. The field holds the role's
/// slot type, `R::Slot`, which is `AuthoritySlot` for a role that keeps only its holder.
///
/// ```ignore
/// #[derive(Default, BorshSerialize, BorshDeserialize, HasSlot)]
/// struct Config {
///     value: u64,
///     #[slot(Admin)]
///     admin: AuthoritySlot,
/// }
/// ```
#[proc_macro_derive(HasSlot, attributes(slot))]
pub fn derive_has_slot(input: TokenStream) -> TokenStream {
    lez_authority_macro_support::has_slot(input.into()).into()
}

/// Implements `Gated` from attributes on the message enum's variants: `#[only(R)]` on a message
/// that needs role `R`'s holder, one role per message, `#[from_config]` on one that only the
/// config account may send, and `#[exempt(R)]` on one that runs where role `R`'s `may_run`
/// would refuse it, one role per message. A role that watches state still looks at the state
/// around its handler.
///
/// ```ignore
/// #[derive(BorshSerialize, BorshDeserialize, Gated)]
/// enum Message {
///     SetOpenValue(u64),
///     #[only(Admin)]
///     SetAdminValue(u64),
///     #[from_config]
///     TargetValue(u64),
///     #[exempt(Freeze)]
///     ExemptValue(u64),
/// }
/// ```
#[proc_macro_derive(Gated, attributes(only, from_config, exempt))]
pub fn derive_gated(input: TokenStream) -> TokenStream {
    lez_authority_macro_support::gated(input.into()).into()
}
