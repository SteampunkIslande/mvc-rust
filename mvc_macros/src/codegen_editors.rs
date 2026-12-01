use crate::parse::{
    extract_generic_inner, extract_relation_picker, normalize_entity_path, singularize,
};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, Path, Result, Type};

fn has_mvc_context_attr(field: &syn::Field) -> bool {
    field
        .attrs
        .iter()
        .any(|attr| attr.path().is_ident("mvc_context"))
}

fn editor_scope(model_path: &Path) -> (TokenStream, TokenStream, TokenStream) {
    if model_path.segments.len() == 1 {
        (
            quote!(ActiveModel),
            quote!(__mvc_fields),
            quote!(HasEditorField),
        )
    } else {
        let mut module = model_path.clone();
        module.segments.pop();
        if let Some(last) = module.segments.last_mut() {
            last.arguments = syn::PathArguments::None;
        }
        (
            quote!(#module::ActiveModel),
            quote!(#module::__mvc_fields),
            quote!(#module::HasEditorField),
        )
    }
}

pub fn expand_mvc_editor(input: DeriveInput) -> Result<TokenStream> {
    let editor_ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`MvcEditor` ne prend pas en charge les types génériques",
        ));
    }

    let mut model_path: Option<Path> = None;
    let mut custom_dto: Option<Path> = None;
    let mut context_type: Option<Type> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("mvc_editor") {
            attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("model") {
                    model_path = Some(nested.value()?.parse()?);
                    Ok(())
                } else if nested.path.is_ident("dto") {
                    custom_dto = Some(nested.value()?.parse()?);
                    Ok(())
                } else if nested.path.is_ident("context") {
                    context_type = Some(nested.value()?.parse()?);
                    Ok(())
                } else {
                    Err(nested.error(
                        "Attribut `#[mvc_editor]` inconnu (attendu `model`, `dto` ou `context`)",
                    ))
                }
            })?;
        }
    }

    let model_path = model_path.ok_or_else(|| {
        syn::Error::new_spanned(&input, "`#[mvc_editor(model = Entity)]` est obligatoire")
    })?;
    let model_path = normalize_entity_path(model_path);
    let (active_model_type, fields_module, has_editor_field) = editor_scope(&model_path);

    let fields = match &input.data {
        Data::Struct(structure) => match &structure.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    &input,
                    "`#[derive(MvcEditor)]` requiert des champs nommés",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input,
                "`#[derive(MvcEditor)]` ne s'applique qu'aux structs",
            ));
        }
    };

    let dto_ident = format_ident!("{}Dto", editor_ident);
    let mut field_assertions = Vec::new();
    let mut dto_fields = Vec::new();
    let mut load_inits = Vec::new();
    let mut scalar_patch_stmts = Vec::new();
    let mut pivot_patch_stmts = Vec::new();
    let mut context_field: Option<(Ident, Type)> = None;

    for field in fields {
        let field_ident = field.ident.as_ref().unwrap();
        let field_type = &field.ty;
        if has_mvc_context_attr(field) {
            if context_type.is_none() {
                return Err(syn::Error::new_spanned(
                    field,
                    "`#[mvc_context]` requiert `context = ...` sur `#[mvc_editor]`",
                ));
            }
            context_field = Some((field_ident.clone(), field_type.clone()));
            continue;
        }
        field_assertions.push(quote! {
            impl #has_editor_field<#fields_module::#field_ident> for #editor_ident {}
        });

        if let Some(inner_type) = extract_generic_inner(field_type, "Editable") {
            let field_name = field_ident.to_string();
            let inner_type_name = quote!(#inner_type).to_string();
            let (input_kind, value_kind) = match inner_type_name.as_str() {
                "bool" => ("checkbox", "bool"),
                "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" => ("number", "int"),
                _ if field_name == "body" => ("textarea", "string"),
                _ => ("text", "string"),
            };
            dto_fields.push(quote! {
                #[serde(default)]
                pub #field_ident: ::mvc::Patch<#inner_type>,
            });
            load_inits.push(quote! {
                #field_ident: ::mvc::Editable::new(
                    #field_name,
                    #input_kind,
                    #value_kind,
                    model.#field_ident.clone(),
                ),
            });
            scalar_patch_stmts.push(quote! {
                let active_value = ::mvc::IntoActiveValue::into_active_value(
                    self.#field_ident,
                    stringify!(#field_ident),
                )?;
                if !matches!(&active_value, ::mvc::sea_orm::ActiveValue::NotSet) {
                    active_changed = true;
                }
                active.#field_ident = active_value;
            });
        } else if let Some((inner_type, multi)) = extract_relation_picker(field_type) {
            let build_picker_fn = format_ident!("build_picker_{}", field_ident);
            let model_id = quote!(#model_path::mvc_primary_key_value(&model));
            if multi {
                let ids_ident = format_ident!("{}_ids", singularize(&field_ident.to_string()));
                let sync_rel_fn = format_ident!("sync_rel_{}", field_ident);
                dto_fields.push(quote! {
                    #[serde(default)]
                    pub #ids_ident: ::mvc::Patch<Vec<#inner_type>>,
                });
                load_inits.push(quote! {
                    #field_ident: #model_path::#build_picker_fn(db, #model_id, 1, "").await?,
                });
                pivot_patch_stmts.push(quote! {
                    match self.#ids_ident {
                        ::mvc::Patch::Unchanged => {}
                        ::mvc::Patch::Null => {
                            #model_path::#sync_rel_fn(&txn, id.clone(), &[]).await?;
                        }
                        ::mvc::Patch::Set(ids) => {
                            #model_path::#sync_rel_fn(&txn, id.clone(), &ids).await?;
                        }
                    }
                });
            } else {
                let fk_ident = format_ident!("{}_id", field_ident);
                dto_fields.push(quote! {
                    #[serde(default)]
                    pub #fk_ident: ::mvc::Patch<#inner_type>,
                });
                load_inits.push(quote! {
                    #field_ident: #model_path::#build_picker_fn(
                        db,
                        #model_id,
                        model.#fk_ident.clone(),
                        1,
                        "",
                    ).await?,
                });
                scalar_patch_stmts.push(quote! {
                    let active_value = ::mvc::IntoActiveValue::into_active_value(
                        self.#fk_ident,
                        stringify!(#fk_ident),
                    )?;
                    if !matches!(&active_value, ::mvc::sea_orm::ActiveValue::NotSet) {
                        active_changed = true;
                    }
                    active.#fk_ident = active_value;
                });
            }
        } else {
            load_inits.push(quote! {
                #field_ident: model.#field_ident.clone(),
            });
        }
    }

    let has_context_field = context_field.is_some();
    if let Some((field_ident, field_type)) = &context_field {
        let context_type = context_type
            .as_ref()
            .expect("context type checked while parsing fields");
        load_inits.push(quote! {
            #field_ident: <#field_type as ::mvc::MvcContextValue<#context_type>>::from_context(context),
        });
    }
    let editor_context_type: Type = context_type
        .clone()
        .unwrap_or_else(|| syn::parse_quote!(()));
    let context_param = if has_context_field {
        quote!(context)
    } else {
        quote!(_context)
    };

    let generated_dto = if custom_dto.is_none() {
        quote! {
            #[derive(Debug, Clone, Default, ::mvc::serde::Deserialize)]
            #[serde(crate = "::mvc::serde")]
            pub struct #dto_ident {
                #(#dto_fields)*
            }

            #[::mvc::async_trait]
            impl ::mvc::MvcPatch<#model_path> for #dto_ident {
                async fn apply(
                    self,
                    db: &::mvc::sea_orm::DatabaseConnection,
                    id: <#model_path as ::mvc::MvcEntity>::PrimaryKeyType,
                ) -> Result<(), ::mvc::ApiError> {
                    <Self as ::mvc::MvcDtoCheck<::mvc::sea_orm::DatabaseConnection>>::check(
                        &self,
                        db,
                    )
                    .await?;
                    use ::mvc::sea_orm::{ActiveModelTrait, EntityTrait, TransactionTrait};
                    let existing = #model_path::find_by_id(id.clone())
                        .one(db)
                        .await?
                        .ok_or_else(|| ::mvc::ApiError::NotFound(format!(
                            "Entité {:?} introuvable",
                            id
                        )))?;
                    let txn = db.begin().await?;
                    let mut active: #active_model_type = existing.into();
                    let mut active_changed = false;
                    #(#scalar_patch_stmts)*
                    if active_changed {
                        active.update(&txn).await?;
                    }
                    #(#pivot_patch_stmts)*
                    txn.commit().await?;
                    Ok(())
                }
            }
        }
    } else {
        quote! {}
    };

    let target_dto_type = custom_dto
        .map(|path| quote!(#path))
        .unwrap_or_else(|| quote!(#dto_ident));

    Ok(quote! {
        #(#field_assertions)*
        #generated_dto

        #[::mvc::async_trait]
        impl ::mvc::MvcEditor<#model_path> for #editor_ident {
            type Dto = #target_dto_type;
            type Context = #editor_context_type;

            async fn load_editor(
                db: &::mvc::sea_orm::DatabaseConnection,
                #context_param: &Self::Context,
                id: <#model_path as ::mvc::MvcEntity>::PrimaryKeyType,
            ) -> Result<Self, ::mvc::HtmlError> {
                use ::mvc::sea_orm::EntityTrait;
                let error_id = id.clone();
                let model = #model_path::find_by_id(id)
                    .one(db)
                    .await?
                    .ok_or_else(|| ::mvc::ApiError::NotFound(format!(
                        "Entité {:?} introuvable",
                        error_id
                    )))?;
                Ok(Self {
                    #(#load_inits)*
                })
            }
        }
    })
}
