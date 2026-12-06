//! The `HasSlot` derive's expansion.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Path};

use crate::key;

pub(crate) fn has_slot(input: &DeriveInput, krate: &TokenStream2) -> syn::Result<TokenStream2> {
    let Data::Struct(data) = &input.data else {
        return Err(Error::new(
            input.ident.span(),
            "HasSlot derives on the config struct",
        ));
    };
    if let Some(attr) = input.attrs.iter().find(|attr| attr.path().is_ident("slot")) {
        return Err(Error::new(
            attr.span(),
            "#[slot(Role)] goes on a field of the config struct",
        ));
    }
    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let mut roles: Vec<String> = Vec::new();
    let mut impls = Vec::new();
    for (index, field) in data.fields.iter().enumerate() {
        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("slot"))
        {
            let role: Path = attr.parse_args()?;
            let key = key(&role);
            if roles.contains(&key) {
                return Err(Error::new(attr.span(), format!("a second slot for {key}")));
            }
            roles.push(key);
            // Call-site hygiene so `self` resolves in macro_rules! configs, errors on the type.
            let ty = Span::call_site().located_at(field.ty.span());
            let member = match &field.ident {
                Some(ident) => quote!(#ident),
                None => {
                    let index = syn::Index {
                        span: ty,
                        ..syn::Index::from(index)
                    };
                    quote!(#index)
                }
            };
            let slot = quote_spanned!(ty=> &self.#member);
            let slot_mut = quote_spanned!(ty=> &mut self.#member);
            impls.push(quote! {
                impl #impl_generics #krate::HasSlot<#role> for #name #type_generics #where_clause {
                    fn slot(&self) -> &<#role as #krate::Role>::Slot {
                        #slot
                    }
                    fn slot_mut(&mut self) -> &mut <#role as #krate::Role>::Slot {
                        #slot_mut
                    }
                }
            });
        }
    }
    if impls.is_empty() {
        return Err(Error::new(
            name.span(),
            "HasSlot needs a field marked #[slot(Role)]",
        ));
    }
    Ok(quote!(#(#impls)*))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refusal;

    #[test]
    fn has_slot_needs_a_struct_with_a_marked_field() {
        assert_eq!(
            refusal(has_slot, "enum Config { A }"),
            "HasSlot derives on the config struct"
        );
        assert_eq!(
            refusal(has_slot, "struct Config { admin: AuthoritySlot }"),
            "HasSlot needs a field marked #[slot(Role)]"
        );
        assert_eq!(
            refusal(
                has_slot,
                "#[slot(Admin)] struct Config { #[slot(Admin)] admin: AuthoritySlot }"
            ),
            "#[slot(Role)] goes on a field of the config struct"
        );
        assert_eq!(
            refusal(
                has_slot,
                "struct Config { #[slot(Admin)] a: AuthoritySlot, #[slot(Admin)] b: AuthoritySlot }"
            ),
            "a second slot for Admin"
        );
    }
}
