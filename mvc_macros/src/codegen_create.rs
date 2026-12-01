use crate::parse::{extract_generic_inner, normalize_entity_path};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Path, Result};

fn create_scope(model_path: &Path) -> TokenStream {
    if model_path.segments.len() == 1 {
        quote!(ActiveModel)
    } else {
        let mut module = model_path.clone();
        module.segments.pop();
        if let Some(last) = module.segments.last_mut() {
            last.arguments = syn::PathArguments::None;
        }
        quote!(#module::ActiveModel)
    }
}

pub fn expand_mvc_create(input: DeriveInput) -> Result<TokenStream> {
    let dto_ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`MvcCreateDto` ne prend pas en charge les types génériques",
        ));
    }

    let mut model_path: Option<Path> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("mvc_create") {
            attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("model") {
                    model_path = Some(nested.value()?.parse()?);
                    Ok(())
                } else {
                    Err(nested.error("Attribut `#[mvc_create]` inconnu (attendu `model = Entity`)"))
                }
            })?;
        }
    }

    let model_path = model_path.ok_or_else(|| {
        syn::Error::new_spanned(&input, "`#[mvc_create(model = Entity)]` est obligatoire")
    })?;
    let model_path = normalize_entity_path(model_path);
    let active_model_type = create_scope(&model_path);

    let fields = match &input.data {
        Data::Struct(structure) => match &structure.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    &input,
                    "`#[derive(MvcCreateDto)]` requiert des champs nommés",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input,
                "`#[derive(MvcCreateDto)]` ne s'applique qu'aux structs",
            ));
        }
    };

    let mut active_fields = Vec::new();
    let mut pivot_syncs = Vec::new();
    for field in fields {
        let field_ident = field.ident.as_ref().unwrap();
        let field_name = field_ident.to_string();
        if field_name == "id" {
            continue;
        }

        if extract_generic_inner(&field.ty, "Vec").is_some() && field_name.ends_with("_ids") {
            let stem = field_name.strip_suffix("_ids").unwrap();
            let relation_plural = if let Some(base) = stem.strip_suffix('y') {
                format!("{base}ies")
            } else {
                format!("{stem}s")
            };
            let sync_fn = format_ident!("sync_rel_{relation_plural}");
            pivot_syncs.push(quote! {
                #model_path::#sync_fn(
                    &txn,
                    #model_path::mvc_primary_key_value(&inserted),
                    &self.#field_ident,
                ).await?;
            });
        } else {
            active_fields.push(quote! {
                active.#field_ident = ActiveValue::Set(self.#field_ident);
            });
        }
    }

    Ok(quote! {
        #[::mvc::async_trait]
        impl ::mvc::MvcCreate<#model_path> for #dto_ident {
            async fn insert(
                self,
                db: &::mvc::sea_orm::DatabaseConnection,
            ) -> Result<<#model_path as ::mvc::MvcEntity>::PrimaryKeyType, ::mvc::ApiError> {
                <Self as ::mvc::MvcDtoCheck<::mvc::sea_orm::DatabaseConnection>>::check(
                    &self,
                    db,
                )
                .await?;
                use ::mvc::sea_orm::{ActiveModelTrait, ActiveValue, TransactionTrait};
                let txn = db.begin().await?;
                let mut active: #active_model_type = Default::default();
                #(#active_fields)*
                let inserted = active.insert(&txn).await?;
                #(#pivot_syncs)*
                let inserted_id = #model_path::mvc_primary_key_value(&inserted);
                txn.commit().await?;
                Ok(inserted_id)
            }
        }
    })
}
