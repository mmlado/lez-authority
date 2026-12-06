//! The `admin` attribute: lez-authority's `guard` with the admin as the program's role.

use lez_authority_macro_support::{RoleAttribute, role_guard};
use proc_macro::TokenStream;

/// Puts the guard in front of a plain LEZ handler, with the admin as the program's one role.
/// The handler stays as it is under `lee_core::actor_entrypoint!`.
///
/// ```ignore
/// #[lez_admin_authority::admin(config = Config, seed = CONFIG_SEED)]
/// fn handle_message(input: &ReceiveInput, message: Message) -> Response {
///     // the program's own code
/// }
///
/// lee_core::actor_entrypoint!(handle_message);
/// ```
///
/// `config` is the state the program keeps on the config account, with the admin slot marked
/// `#[slot(Admin)]`, and `seed` that account's seed. `genesis = KEY` lets only `KEY` install
/// the first admin, instead of the deployer. A program with a second role uses
/// `lez_authority::guard` and names both.
#[proc_macro_attribute]
pub fn admin(args: TokenStream, item: TokenStream) -> TokenStream {
    const ADMIN: RoleAttribute = RoleAttribute {
        package: "lez-admin-authority",
        role: "Admin",
        attribute: "admin",
    };
    role_guard(&ADMIN, args.into(), item.into()).into()
}
