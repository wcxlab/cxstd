use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use quote::{format_ident, quote};
use syn::{Item, parse_macro_input, parse_quote};

/// Mark a type as an ECS component.
#[proc_macro_attribute]
pub fn component(args: TokenStream, input: TokenStream) -> TokenStream {
    marker(args, input, "IComponent")
}

/// Mark a type as an ECS resource. On a trait, marks its trait object.
#[proc_macro_attribute]
pub fn resource(args: TokenStream, input: TokenStream) -> TokenStream {
    marker(args, input, "IResource")
}

fn marker(args: TokenStream, input: TokenStream, name: &str) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    let item = parse_macro_input!(input as Item);
    let (ident, generics, attrs) = match &item {
        Item::Struct(item) => (&item.ident, &item.generics, &item.attrs),
        Item::Enum(item) => (&item.ident, &item.generics, &item.attrs),
        Item::Union(item) => (&item.ident, &item.generics, &item.attrs),
        Item::Trait(item) if name == "IResource" => (&item.ident, &item.generics, &item.attrs),
        _ => {
            let message = if name == "IResource" {
                "expected a struct, enum, union, or object-safe trait"
            } else {
                "expected a struct, enum, or union"
            };
            return syn::Error::new_spanned(item, message)
                .into_compile_error()
                .into();
        }
    };
    let crate_ident = match crate_name("cxstd") {
        Ok(FoundCrate::Itself) => format_ident!("cxstd"),
        Ok(FoundCrate::Name(alias)) => format_ident!("{alias}"),
        Err(error) => {
            return syn::Error::new_spanned(ident, error)
                .into_compile_error()
                .into();
        }
    };
    let marker = format_ident!("{name}");
    let dyn_token = matches!(&item, Item::Trait(_)).then(|| quote!(dyn));
    let cfg_attrs = attrs.iter().filter(|attr| attr.path().is_ident("cfg"));
    let mut bounds = generics.clone();
    bounds
        .make_where_clause()
        .predicates
        .push(parse_quote!(Self: 'static));
    let (impl_generics, ty_generics, where_clause) = bounds.split_for_impl();
    quote! {
        #item
        #(#cfg_attrs)*
        impl #impl_generics ::#crate_ident::ecs::#marker
            for #dyn_token #ident #ty_generics #where_clause {}
    }
    .into()
}
