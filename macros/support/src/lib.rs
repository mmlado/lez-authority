//! What lez-authority's macros expand to, as functions over token streams, so a role crate's
//! attribute calls the guard's expansion instead of emitting the attribute. For this
//! repository's macro crates only, and outside the versioning promise.

mod gated;
mod guard;
mod has_slot;
mod lookup;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, Error, Path};

/// The `guard` attribute on `item`, with `args` as the program wrote them.
pub fn guard(args: TokenStream2, item: TokenStream2) -> TokenStream2 {
    lookup::krate()
        .and_then(|krate| guard::guard_handler(args, item, &krate, None))
        .unwrap_or_else(Error::into_compile_error)
}

/// A role crate's attribute: the guard with that crate's role as the program's one role.
pub struct RoleAttribute {
    /// The role crate's package, as in `lez-admin-authority`.
    pub package: &'static str,
    /// The role's type at the role crate's root, as in `Admin`.
    pub role: &'static str,
    /// The role as its attribute's messages name it, as in `admin`.
    pub attribute: &'static str,
}

/// A role crate's attribute on `item`: the guard with `role` as the program's one role, and
/// lez-authority reached through the role crate.
pub fn role_guard(role: &RoleAttribute, args: TokenStream2, item: TokenStream2) -> TokenStream2 {
    role_guard_through(role, args, item, || lookup::role_crate(role.package))
        .unwrap_or_else(Error::into_compile_error)
}

fn role_guard_through(
    role: &RoleAttribute,
    args: TokenStream2,
    item: TokenStream2,
    role_crate: impl FnOnce() -> syn::Result<TokenStream2>,
) -> syn::Result<TokenStream2> {
    let refusal = format!(
        "the {} is the role here; a program with more roles uses lez_authority::guard",
        role.attribute
    );
    // A program without the role crate that names roles is told about the roles, not the crate.
    guard::refuse_roles(args.clone(), &refusal)?;
    let krate = role_crate()?;
    let name = quote::format_ident!("{}", role.role);
    let fixed = guard::Fixed {
        roles: vec![syn::parse_quote!(#krate::#name)],
        refusal,
    };
    guard::guard_handler(args, item, &quote!(#krate::lez_authority), Some(fixed))
}

/// The `HasSlot` derive on `input`.
pub fn has_slot(input: TokenStream2) -> TokenStream2 {
    derive(input, has_slot::has_slot)
}

/// The `Gated` derive on `input`.
pub fn gated(input: TokenStream2) -> TokenStream2 {
    derive(input, gated::gated)
}

fn derive(
    input: TokenStream2,
    expand: fn(&DeriveInput, &TokenStream2) -> syn::Result<TokenStream2>,
) -> TokenStream2 {
    syn::parse2::<DeriveInput>(input)
        .and_then(|input| expand(&input, &lookup::krate()?))
        .unwrap_or_else(Error::into_compile_error)
}

/// A role named the way the program wrote it, for comparing the roles that attributes name.
fn key(role: &Path) -> String {
    quote!(#role).to_string().replace(' ', "")
}

#[cfg(test)]
fn refusal(
    derive: fn(&DeriveInput, &TokenStream2) -> syn::Result<TokenStream2>,
    source: &str,
) -> String {
    let input: DeriveInput = syn::parse_str(source).unwrap();
    derive(&input, &quote!(::lez_authority))
        .expect_err("the derive refuses this input")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADMIN: RoleAttribute = RoleAttribute {
        package: "lez-admin-authority",
        role: "Admin",
        attribute: "admin",
    };

    const HANDLER: &str =
        "fn handle(input: &ReceiveInput, message: Message) -> Response { todo!() }";

    fn admin(args: &str, role_crate: fn() -> syn::Result<TokenStream2>) -> Result<String, String> {
        role_guard_through(
            &ADMIN,
            args.parse().unwrap(),
            HANDLER.parse().unwrap(),
            role_crate,
        )
        .map(|expanded| expanded.to_string().replace(' ', ""))
        .map_err(|error| error.to_string())
    }

    fn found() -> syn::Result<TokenStream2> {
        Ok(quote!(::lez_admin_authority))
    }

    fn missing() -> syn::Result<TokenStream2> {
        Err(Error::new(
            proc_macro2::Span::call_site(),
            "no dependency named lez-admin-authority",
        ))
    }

    #[test]
    fn a_role_attribute_guards_with_its_role_at_the_role_crate() {
        let expanded = admin("config = Config, seed = SEED", found).unwrap();
        assert!(
            expanded.contains(
                "::lez_admin_authority::lez_authority::guard::<(::lez_admin_authority::Admin,),Config,Message>("
            ),
            "{expanded}"
        );
    }

    #[test]
    fn a_role_attribute_refuses_roles_in_its_own_name() {
        let refusal =
            "the admin is the role here; a program with more roles uses lez_authority::guard";
        let args = "roles(Admin, Freeze), config = Config, seed = SEED";
        assert_eq!(admin(args, found), Err(refusal.to_owned()));
        assert_eq!(admin(args, missing), Err(refusal.to_owned()));
        assert_eq!(
            admin("config = Config, seed = SEED", missing),
            Err("no dependency named lez-admin-authority".to_owned())
        );
    }
}
