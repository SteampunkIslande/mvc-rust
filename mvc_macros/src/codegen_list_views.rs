use crate::parse::normalize_entity_path;
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Path, Result};

pub fn expand_mvc_list_view(input: DeriveInput) -> Result<TokenStream> {
    let view_ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`MvcListView` ne prend pas en charge les types génériques",
        ));
    }

    let mut model_path: Option<Path> = None;
    let mut row_path: Option<Path> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("mvc_list") {
            attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("model") {
                    model_path = Some(nested.value()?.parse()?);
                    Ok(())
                } else if nested.path.is_ident("row") {
                    row_path = Some(nested.value()?.parse()?);
                    Ok(())
                } else {
                    Err(nested.error("Attribut `#[mvc_list]` inconnu (attendu `model` ou `row`)"))
                }
            })?;
        }
    }

    let model_path = model_path.ok_or_else(|| {
        syn::Error::new_spanned(
            &input,
            "`#[mvc_list(model = Entity, row = RowView)]` est obligatoire",
        )
    })?;
    let row_path = row_path.ok_or_else(|| {
        syn::Error::new_spanned(
            &input,
            "`#[mvc_list(model = Entity, row = RowView)]` est obligatoire",
        )
    })?;
    let model_path = normalize_entity_path(model_path);

    let fields = match &input.data {
        Data::Struct(structure) => match &structure.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    &input,
                    "`#[derive(MvcListView)]` requiert des champs nommés",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input,
                "`#[derive(MvcListView)]` ne s'applique qu'aux structs",
            ));
        }
    };

    let page_field = fields
        .iter()
        .find(|field| field.ident.as_ref().is_some_and(|ident| ident == "page"))
        .ok_or_else(|| {
            syn::Error::new_spanned(
                &input,
                "`#[derive(MvcListView)]` requiert un champ `page: ::mvc::Page<RowView>`",
            )
        })?;

    if fields.len() != 1 {
        return Err(syn::Error::new_spanned(
            page_field,
            "`#[derive(MvcListView)]` ne génère `from_page` que pour une struct avec un unique champ `page` ; implémente `MvcListView` manuellement pour des champs supplémentaires",
        ));
    }

    Ok(quote! {
        impl ::mvc::MvcListView<#model_path> for #view_ident {
            type Row = #row_path;
            type Context = ();
            type Filter = <#row_path as ::mvc::MvcViewList<#model_path>>::Filter;

            fn from_page(
                page: ::mvc::Page<Self::Row>,
                _context: &Self::Context,
                _filter: &Self::Filter,
            ) -> Self {
                Self { page }
            }
        }
    })
}
