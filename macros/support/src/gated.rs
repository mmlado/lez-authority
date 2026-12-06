//! The `Gated` derive's expansion.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Meta, Path, Token};

use crate::key;

const ONE_ROLE: &str =
    "#[only] takes one role, as in #[only(Admin)]: a message for two roles is not supported yet";

const EXEMPT_ONE_ROLE: &str = "#[exempt] takes one role, as in #[exempt(Freeze)]";

pub(crate) fn gated(input: &DeriveInput, krate: &TokenStream2) -> syn::Result<TokenStream2> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new(
            input.ident.span(),
            "Gated derives on the message enum",
        ));
    };
    if data.variants.len() >= 255 {
        return Err(Error::new(
            input.ident.span(),
            "the message enum must stay below 255 variants: the first byte 255 marks the library's messages",
        ));
    }
    // rustc takes a derive's helpers anywhere in the item, and only a variant's are read.
    let fields = data.variants.iter().flat_map(|variant| &variant.fields);
    for attr in input
        .attrs
        .iter()
        .chain(fields.flat_map(|field| &field.attrs))
    {
        if ["only", "from_config", "exempt"]
            .iter()
            .any(|marker| attr.path().is_ident(marker))
        {
            return Err(Error::new(
                attr.span(),
                "a marker goes on a variant of the message enum",
            ));
        }
    }
    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let mut needs = Vec::new();
    let mut from_config = Vec::new();
    let mut exempt = Vec::new();
    let mut marked: Vec<(String, Path)> = Vec::new();
    let mut exempted: Vec<(String, Path)> = Vec::new();
    for variant in &data.variants {
        let ident = &variant.ident;
        let mut role: Option<Path> = None;
        let mut config_only = false;
        let mut exempt_from: Option<Path> = None;
        for attr in &variant.attrs {
            if attr.path().is_ident("only") {
                let one_role = || Error::new(attr.span(), ONE_ROLE);
                let listed = attr
                    .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                    .map_err(|_| one_role())?;
                let mut listed = listed.into_iter();
                match (listed.next(), listed.next(), &role) {
                    (Some(only), None, None) => role = Some(only),
                    _ => return Err(one_role()),
                }
            } else if attr.path().is_ident("from_config") {
                if !matches!(attr.meta, Meta::Path(_)) {
                    return Err(Error::new(attr.span(), "#[from_config] takes no arguments"));
                }
                config_only = true;
            } else if attr.path().is_ident("exempt") {
                let one_role = || Error::new(attr.span(), EXEMPT_ONE_ROLE);
                let listed = attr
                    .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                    .map_err(|_| one_role())?;
                let mut listed = listed.into_iter();
                match (listed.next(), listed.next(), &exempt_from) {
                    (Some(from), None, None) => exempt_from = Some(from),
                    _ => return Err(one_role()),
                }
            }
        }
        if config_only && role.is_some() {
            return Err(Error::new(
                variant.span(),
                "a message is either #[only(..)], sent through the sender's seat, or #[from_config], sent by the config",
            ));
        }
        // By name, as the compile-time check and a client's operation know a role.
        if let Some(role) = &role {
            needs.push(quote! {
                Self::#ident { .. } => <__LezRole as #krate::Role>::NAME == <#role as #krate::Role>::NAME,
            });
        }
        if config_only {
            from_config.push(ident);
        }
        if let Some(role) = &exempt_from {
            exempt.push(quote! {
                Self::#ident { .. } => <__LezRole as #krate::Role>::NAME == <#role as #krate::Role>::NAME,
            });
        }
        if let Some(marker) = &exempt_from {
            let named = key(marker);
            if !exempted.iter().any(|(seen, _)| *seen == named) {
                exempted.push((named, marker.clone()));
            }
        }
        for marker in role.iter().chain(&exempt_from) {
            let named = key(marker);
            if !marked.iter().any(|(seen, _)| *seen == named) {
                marked.push((named, marker.clone()));
            }
        }
    }
    let needs = (!needs.is_empty()).then(|| {
        quote! {
            fn needs<__LezRole: #krate::Role>(&self) -> bool {
                #[allow(unreachable_patterns)]
                match self {
                    #(#needs)*
                    _ => false,
                }
            }
        }
    });
    let from_config = (!from_config.is_empty()).then(|| {
        quote! {
            fn only_from_config(&self) -> bool {
                ::core::matches!(self, #(Self::#from_config { .. })|*)
            }
        }
    });
    let exempt = (!exempt.is_empty()).then(|| {
        quote! {
            fn exempt<__LezRole: #krate::Role>(&self) -> bool {
                #[allow(unreachable_patterns)]
                match self {
                    #(#exempt)*
                    _ => false,
                }
            }
        }
    });
    let marked = (!marked.is_empty()).then(|| {
        let roles = marked.iter().map(|(_, role)| role);
        quote! {
            const MARKED: &'static [&'static str] = &[#(<#roles as #krate::Role>::NAME),*];
        }
    });
    let exempted = (!exempted.is_empty()).then(|| {
        let roles = exempted.iter().map(|(_, role)| role);
        quote! {
            const EXEMPTED: &'static [&'static str] = &[#(<#roles as #krate::Role>::NAME),*];
        }
    });
    Ok(quote! {
        impl #impl_generics #krate::Gated for #name #type_generics #where_clause {
            #marked
            #exempted
            #needs
            #from_config
            #exempt
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refusal;

    #[test]
    fn gated_refuses_misplaced_markers() {
        assert_eq!(
            refusal(gated, "struct Message;"),
            "Gated derives on the message enum"
        );
        assert_eq!(
            refusal(
                gated,
                "enum Message { #[only(Admin)] #[from_config] Set(u64) }"
            ),
            "a message is either #[only(..)], sent through the sender's seat, or #[from_config], sent by the config"
        );
        assert_eq!(
            refusal(gated, "enum Message { #[from_config(x)] Set(u64) }"),
            "#[from_config] takes no arguments"
        );
        for source in [
            "#[only(Admin)] enum Message { Set(u64) }",
            "#[from_config] enum Message { Set(u64) }",
            "#[exempt(Freeze)] enum Message { Set(u64) }",
            "enum Message { Set(#[only(Admin)] u64) }",
            "enum Message { Set { #[exempt(Freeze)] value: u64 } }",
        ] {
            assert_eq!(
                refusal(gated, source),
                "a marker goes on a variant of the message enum",
                "{source}"
            );
        }
        let many: Vec<String> = (0..255).map(|i| format!("V{i}")).collect();
        assert_eq!(
            refusal(gated, &format!("enum Message {{ {} }}", many.join(", "))),
            "the message enum must stay below 255 variants: the first byte 255 marks the library's messages"
        );
    }

    #[test]
    fn only_takes_one_role() {
        let one_role = "#[only] takes one role, as in #[only(Admin)]: a message for two roles is not supported yet";
        assert_eq!(
            refusal(gated, "enum Message { #[only(Admin, Freeze)] Set(u64) }"),
            one_role
        );
        assert_eq!(
            refusal(gated, "enum Message { #[only] Set(u64) }"),
            one_role
        );
        assert_eq!(
            refusal(
                gated,
                "enum Message { #[only(Admin)] #[only(Freeze)] Set(u64) }"
            ),
            one_role
        );
    }

    #[test]
    fn exempt_takes_one_role_and_sits_beside_the_other_markers() {
        let one_role = "#[exempt] takes one role, as in #[exempt(Freeze)]";
        for source in [
            "enum Message { #[exempt(Admin, Freeze)] Set(u64) }",
            "enum Message { #[exempt] Set(u64) }",
            "enum Message { #[exempt = Freeze] Set(u64) }",
            "enum Message { #[exempt(Freeze)] #[exempt(Freeze)] Set(u64) }",
        ] {
            assert_eq!(refusal(gated, source), one_role, "{source}");
        }
        for source in [
            "enum Message { #[only(Admin)] #[exempt(Freeze)] Set(u64) }",
            "enum Message { #[from_config] #[exempt(Freeze)] Set(u64) }",
        ] {
            let input: DeriveInput = syn::parse_str(source).unwrap();
            assert!(gated(&input, &quote!(::lez_authority)).is_ok(), "{source}");
        }
    }
}
