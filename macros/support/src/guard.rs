//! The `guard` attribute's expansion.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Error, Expr, FnArg, ItemFn, Path, Type};

/// The roles a role crate's attribute names itself.
pub(crate) struct Fixed {
    pub(crate) roles: Vec<Path>,
    /// What a program that names roles as well is told.
    pub(crate) refusal: String,
}

#[derive(Default)]
struct GuardArgs {
    roles: Vec<Path>,
    config: Option<Type>,
    seed: Option<Expr>,
    genesis: Option<Expr>,
}

fn guard_args(args: TokenStream2, fixed: Option<Fixed>) -> syn::Result<GuardArgs> {
    let mut parsed = GuardArgs::default();
    let refusal = fixed.map(|fixed| {
        parsed.roles = fixed.roles;
        fixed.refusal
    });
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("roles") {
            if let Some(refusal) = &refusal {
                return Err(meta.error(refusal));
            }
            if !parsed.roles.is_empty() {
                return Err(meta.error("roles(..) is given twice"));
            }
            meta.parse_nested_meta(|role| {
                parsed.roles.push(role.path);
                Ok(())
            })
        } else if meta.path.is_ident("config") {
            parsed.config = Some(meta.value()?.parse()?);
            Ok(())
        } else if meta.path.is_ident("seed") {
            parsed.seed = Some(meta.value()?.parse()?);
            Ok(())
        } else if meta.path.is_ident("genesis") {
            parsed.genesis = Some(meta.value()?.parse()?);
            Ok(())
        } else if refusal.is_some() {
            Err(meta.error("expected config = .., seed = .. or genesis = .."))
        } else {
            Err(meta.error("expected roles(..), config = .., seed = .. or genesis = .."))
        }
    });
    syn::parse::Parser::parse2(parser, args)?;
    Ok(parsed)
}

/// Refuses `args` that name roles or do not parse, as a role crate's attribute does.
pub(crate) fn refuse_roles(args: TokenStream2, refusal: &str) -> syn::Result<()> {
    let fixed = Fixed {
        roles: Vec::new(),
        refusal: refusal.to_owned(),
    };
    guard_args(args, Some(fixed)).map(|_| ())
}

pub(crate) fn guard_handler(
    args: TokenStream2,
    item: TokenStream2,
    krate: &TokenStream2,
    fixed: Option<Fixed>,
) -> syn::Result<TokenStream2> {
    // A role crate's attribute may have no roles(..) to point at, and the first argument misleads.
    let span = if fixed.is_some() {
        Span::call_site()
    } else {
        args.span()
    };
    let GuardArgs {
        roles,
        config,
        seed,
        genesis,
    } = guard_args(args, fixed)?;
    if roles.is_empty() {
        return Err(Error::new(
            span,
            "the guard needs roles(..), as in roles(Admin)",
        ));
    }
    if roles.len() > 2 {
        return Err(Error::new(span, "the guard takes one role or two"));
    }
    let config = config.ok_or_else(|| {
        Error::new(
            span,
            "the guard needs config = the state kept on the config account",
        )
    })?;
    let seed =
        seed.ok_or_else(|| Error::new(span, "the guard needs seed = the config account's seed"))?;
    let gate = match genesis {
        Some(key) => quote!(#krate::InitGate::Genesis(#key)),
        None => quote!(#krate::InitGate::Deployer),
    };

    let handler: ItemFn = syn::parse2(item)?;
    let signature = &handler.sig;
    if !signature.generics.params.is_empty() || signature.asyncness.is_some() {
        return Err(Error::new(
            signature.span(),
            "the guard goes on a plain handler, fn(&ReceiveInput, Message) -> Response",
        ));
    }
    let params: Vec<&FnArg> = signature.inputs.iter().collect();
    let [FnArg::Typed(input), FnArg::Typed(message)] = params.as_slice() else {
        return Err(Error::new(
            signature.inputs.span(),
            "the guard goes on a handler of two parameters, the input and the message",
        ));
    };
    let input_type = &input.ty;
    let message_type = &message.ty;
    let name = &signature.ident;
    let output = &signature.output;
    let visibility = &handler.vis;
    let attributes = &handler.attrs;
    let mut inner = handler.clone();
    inner.attrs.clear();
    inner.vis = syn::Visibility::Inherited;
    // cargo check skips the guard's post-monomorphization assert, so check the roles here too.
    let at_roles = Span::call_site().located_at(roles[0].span());
    let at_message = Span::call_site().located_at(message_type.span());
    let root_check = quote_spanned! {at_roles=>
        const _: () = <(#(#roles,)*) as #krate::Roles<#config, #message_type>>::ROLES_CHECKED;
    };
    let attributes_check = quote_spanned! {at_message=>
        const _: () = <(#(#roles,)*) as #krate::Roles<#config, #message_type>>::ATTRIBUTES_CHECKED;
    };
    Ok(quote! {
        #(#attributes)*
        #visibility fn #name(
            __lez_input: #input_type,
            __lez_message: #krate::Wire<#message_type>,
        ) #output {
            #root_check
            #attributes_check
            #inner
            #krate::guard::<(#(#roles,)*), #config, #message_type>(
                __lez_input,
                &#seed,
                #gate,
                __lez_message,
                #name,
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard_refusal(args: &str, item: &str) -> String {
        guard_handler(
            args.parse().unwrap(),
            item.parse().unwrap(),
            &quote!(::lez_authority),
            None,
        )
        .expect_err("the attribute refuses this input")
        .to_string()
    }

    const HANDLER: &str =
        "fn handle(input: &ReceiveInput, message: Message) -> Response { todo!() }";

    #[test]
    fn the_guard_checks_its_roles_in_consts_cargo_check_evaluates() {
        let expanded: String = guard_handler(
            "roles(Admin, Freeze), config = Config, seed = SEED"
                .parse()
                .unwrap(),
            HANDLER.parse().unwrap(),
            &quote!(::lez_authority),
            None,
        )
        .unwrap()
        .to_string()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
        for checked in ["ROLES_CHECKED", "ATTRIBUTES_CHECKED"] {
            let line = format!(
                "const_:()=<(Admin,Freeze,)as::lez_authority::Roles<Config,Message>>::{checked};"
            );
            assert!(expanded.contains(&line), "{expanded}");
        }
    }

    #[test]
    fn the_guard_needs_its_arguments_and_a_plain_handler() {
        assert_eq!(
            guard_refusal("config = Config, seed = SEED", HANDLER),
            "the guard needs roles(..), as in roles(Admin)"
        );
        assert_eq!(
            guard_refusal("roles(Admin), seed = SEED", HANDLER),
            "the guard needs config = the state kept on the config account"
        );
        assert_eq!(
            guard_refusal("roles(Admin), config = Config", HANDLER),
            "the guard needs seed = the config account's seed"
        );
        assert_eq!(
            guard_refusal("roles(A, B, C), config = Config, seed = SEED", HANDLER),
            "the guard takes one role or two"
        );
        assert_eq!(
            guard_refusal(
                "roles(Admin), config = Config, seed = SEED, owner = X",
                HANDLER
            ),
            "expected roles(..), config = .., seed = .. or genesis = .."
        );
        assert_eq!(
            guard_refusal(
                "roles(Admin), config = Config, seed = SEED",
                "fn handle(message: Message) -> Response { todo!() }"
            ),
            "the guard goes on a handler of two parameters, the input and the message"
        );
        assert_eq!(
            guard_refusal(
                "roles(Admin), config = Config, seed = SEED",
                "fn handle<T>(input: &ReceiveInput, message: T) -> Response { todo!() }"
            ),
            "the guard goes on a plain handler, fn(&ReceiveInput, Message) -> Response"
        );
    }

    fn admin() -> Option<Fixed> {
        Some(Fixed {
            roles: vec![syn::parse_quote!(::lez_admin_authority::Admin)],
            refusal: "the admin is the role here".to_owned(),
        })
    }

    #[test]
    fn a_role_attribute_names_its_role_itself() {
        let refusal = |args: &str| {
            guard_handler(
                args.parse().unwrap(),
                HANDLER.parse().unwrap(),
                &quote!(::lez_admin_authority::lez_authority),
                admin(),
            )
            .expect_err("the attribute refuses these arguments")
            .to_string()
        };
        assert_eq!(
            refusal("roles(Admin), config = Config, seed = SEED"),
            "the admin is the role here"
        );
        assert_eq!(
            refusal("config = Config, seed = SEED, owner = X"),
            "expected config = .., seed = .. or genesis = .."
        );
        assert_eq!(
            refusal("seed = SEED"),
            "the guard needs config = the state kept on the config account"
        );
    }

    #[test]
    fn a_role_attribute_expands_as_the_guard_with_its_role() {
        let expand = |args: &str, fixed| {
            guard_handler(
                args.parse().unwrap(),
                HANDLER.parse().unwrap(),
                &quote!(::lez_admin_authority::lez_authority),
                fixed,
            )
            .unwrap()
            .to_string()
        };
        assert_eq!(
            expand("config = Config, seed = SEED, genesis = KEY", admin()),
            expand(
                "roles(::lez_admin_authority::Admin), config = Config, seed = SEED, genesis = KEY",
                None
            )
        );
    }
}
