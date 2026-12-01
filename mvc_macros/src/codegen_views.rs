use crate::parse::normalize_entity_path;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, Path, Result, Type};

fn is_primitive(ty: &Type) -> bool {
    let Type::Path(type_path) = ty else {
        return false;
    };
    let Some(segment) = type_path.path.segments.last() else {
        return false;
    };
    if segment.ident == "Option" {
        if let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments {
            if let Some(syn::GenericArgument::Type(inner)) = arguments.args.first() {
                return is_primitive(inner);
            }
        }
    }
    matches!(
        segment.ident.to_string().as_str(),
        "bool"
            | "String"
            | "str"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f32"
            | "f64"
            | "OffsetDateTime"
            | "DateTime"
            | "DateTimeUtc"
            | "DateTimeWithTimeZone"
            | "NaiveDateTime"
            | "NaiveDate"
            | "Decimal"
            | "Uuid"
    )
}

fn has_mvc_context_attr(field: &syn::Field) -> bool {
    field
        .attrs
        .iter()
        .any(|attr| attr.path().is_ident("mvc_context"))
}

fn view_scope(model_path: &Path) -> (TokenStream, TokenStream) {
    let is_local = model_path.segments.len() == 1;
    if is_local {
        (quote!(__mvc_fields), quote!(HasViewField))
    } else {
        let mut module = model_path.clone();
        module.segments.pop();
        if let Some(last) = module.segments.last_mut() {
            last.arguments = syn::PathArguments::None;
        }
        (quote!(#module::__mvc_fields), quote!(#module::HasViewField))
    }
}

pub fn expand_mvc_view(input: DeriveInput) -> Result<TokenStream> {
    let view_ident = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`MvcView` ne prend pas en charge les types génériques",
        ));
    }

    let mut model_path: Option<Path> = None;
    let mut filter_type: Option<Path> = None;
    let mut filter_with: Option<Path> = None;
    let mut context_type: Option<Type> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("mvc_view") {
            attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("model") {
                    model_path = Some(nested.value()?.parse()?);
                    Ok(())
                } else if nested.path.is_ident("filter") {
                    filter_type = Some(nested.value()?.parse()?);
                    Ok(())
                } else if nested.path.is_ident("filter_with") {
                    filter_with = Some(nested.value()?.parse()?);
                    Ok(())
                } else if nested.path.is_ident("context") {
                    context_type = Some(nested.value()?.parse()?);
                    Ok(())
                } else {
                    Err(nested.error(
                        "Attribut `#[mvc_view]` inconnu (attendu `model`, `filter`, `filter_with` ou `context`)",
                    ))
                }
            })?;
        }
    }

    let model_path = model_path.ok_or_else(|| {
        syn::Error::new_spanned(&input, "`#[mvc_view(model = Entity)]` est obligatoire")
    })?;
    if filter_type.is_some() != filter_with.is_some() {
        return Err(syn::Error::new_spanned(
            &input,
            "`filter = ...` et `filter_with = ...` doivent être fournis ensemble",
        ));
    }
    let filter_type = filter_type.unwrap_or_else(|| syn::parse_quote!(::mvc::EmptyFilter));
    let filter_query = filter_with.as_ref().map(|filter_with| {
        quote! {
            query = #filter_with(query, filter);
        }
    });
    let model_path = normalize_entity_path(model_path);
    let (fields_module, has_view_field) = view_scope(&model_path);

    let fields = match &input.data {
        Data::Struct(structure) => match &structure.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    &input,
                    "`#[derive(MvcView)]` requiert des champs nommés",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input,
                "`#[derive(MvcView)]` ne s'applique qu'aux structs",
            ));
        }
    };

    let mut field_assertions = Vec::new();
    let mut detail_inits = Vec::new();
    let mut batch_preloads = Vec::new();
    let mut row_inits = Vec::new();
    let mut context_field: Option<(Ident, Type)> = None;

    for field in fields {
        let field_ident = field.ident.as_ref().unwrap();
        let field_type = &field.ty;
        if has_mvc_context_attr(field) {
            if context_type.is_none() {
                return Err(syn::Error::new_spanned(
                    field,
                    "`#[mvc_context]` requiert `context = ...` sur `#[mvc_view]`",
                ));
            }
            context_field = Some((field_ident.clone(), field_type.clone()));
            continue;
        }
        field_assertions.push(quote! {
            impl #has_view_field<#fields_module::#field_ident> for #view_ident {}
        });

        if is_primitive(field_type) {
            detail_inits.push(quote! {
                #field_ident: model.#field_ident.clone(),
            });
            row_inits.push(quote! {
                #field_ident: model.#field_ident.clone(),
            });
        } else if crate::parse::extract_generic_inner(field_type, "Vec").is_some() {
            let load_fn = format_ident!("load_rel_{}", field_ident);
            let batch_fn = format_ident!("batch_load_rel_{}", field_ident);
            let map_ident = format_ident!("__batch_{}", field_ident);
            detail_inits.push(quote! {
                #field_ident: #model_path::#load_fn(db, &model)
                    .await?
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            });
            batch_preloads.push(quote! {
                let mut #map_ident = #model_path::#batch_fn(db, &models).await?;
            });
            row_inits.push(quote! {
                #field_ident: #map_ident
                    .get(__mvc_index)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            });
        } else {
            let load_fn = format_ident!("load_rel_{}", field_ident);
            let batch_fn = format_ident!("batch_load_rel_{}", field_ident);
            let map_ident = format_ident!("__batch_{}", field_ident);
            detail_inits.push(quote! {
                #field_ident: #model_path::#load_fn(db, &model).await?.into(),
            });
            batch_preloads.push(quote! {
                let #map_ident = #model_path::#batch_fn(db, &models).await?;
            });
            row_inits.push(quote! {
                #field_ident: #map_ident
                    .get(__mvc_index)
                    .cloned()
                    .flatten()
                    .ok_or_else(|| ::mvc::ApiError::NotFound(format!(
                        "Relation {} manquante",
                        stringify!(#field_ident)
                    )))?
                    .into(),
            });
        }
    }

    let has_context_field = context_field.is_some();
    if let Some((field_ident, field_type)) = &context_field {
        let context_type = context_type
            .as_ref()
            .expect("context type checked while parsing fields");
        detail_inits.push(quote! {
            #field_ident: <#field_type as ::mvc::MvcContextValue<#context_type>>::from_context(context),
        });
    }
    let detail_context_type: Type = context_type
        .clone()
        .unwrap_or_else(|| syn::parse_quote!(()));
    let context_param = if has_context_field {
        quote!(context)
    } else {
        quote!(_context)
    };
    let list_wrapper_ident = format_ident!("{}List", view_ident);

    let detail_impl = quote! {
        #[::mvc::async_trait]
        impl ::mvc::MvcViewDetail<#model_path> for #view_ident {
            type Context = #detail_context_type;

            async fn load_detail(
                db: &::mvc::sea_orm::DatabaseConnection,
                #context_param: &Self::Context,
                id: <#model_path as ::mvc::MvcEntity>::PrimaryKeyType,
            ) -> Result<Self, ::mvc::ApiError> {
                use ::mvc::sea_orm::EntityTrait;
                let error_id = id.clone();
                let model = #model_path::find_by_id(id)
                    .one(db)
                    .await?
                    .ok_or_else(|| ::mvc::ApiError::NotFound(format!(
                        "Enregistrement {:?} introuvable",
                        error_id
                    )))?;
                Ok(Self {
                    #(#detail_inits)*
                })
            }
        }
    };

    let list_impl = if has_context_field {
        quote! {}
    } else {
        quote! {
            pub struct #list_wrapper_ident {
                pub page: ::mvc::Page<#view_ident>,
            }

            impl ::std::fmt::Display for #list_wrapper_ident {
                fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                    <Self as ::mvc::askama::Template>::render_into(self, formatter)
                        .map_err(|_| ::std::fmt::Error)
                }
            }

            impl ::mvc::askama::Template for #list_wrapper_ident {
                const SIZE_HINT: usize = 0;

                fn render_into(
                    &self,
                    writer: &mut dyn ::std::fmt::Write,
                ) -> ::mvc::askama::Result<()> {
                    let json = ::mvc::serde_json::to_string_pretty(&self.page)
                        .map_err(|_| ::mvc::askama::Error::Fmt)?;
                    let escaped = ::mvc::error::escape_html(&json);
                    write!(writer, "<pre class=\"mvc-list-fallback\">{}</pre>", escaped)?;
                    Ok(())
                }

                fn render_into_with_values(
                    &self,
                    writer: &mut dyn ::std::fmt::Write,
                    _values: &dyn ::mvc::askama::Values,
                ) -> ::mvc::askama::Result<()> {
                    self.render_into(writer)
                }
            }

            impl ::mvc::askama::FastWritable for #list_wrapper_ident {
                fn write_into(
                    &self,
                    dest: &mut dyn ::std::fmt::Write,
                    values: &dyn ::mvc::askama::Values,
                ) -> ::mvc::askama::Result<()> {
                    self.render_into_with_values(dest, values)
                }
            }

            #[::mvc::async_trait]
            impl ::mvc::MvcViewList<#model_path> for #view_ident {
                type ListTemplate = #list_wrapper_ident;
                type Filter = #filter_type;

                async fn load_page(
                    db: &::mvc::sea_orm::DatabaseConnection,
                    filter: &Self::Filter,
                    page: u64,
                    page_size: u64,
                ) -> Result<::mvc::Page<Self>, ::mvc::ApiError> {
                    use ::mvc::sea_orm::{EntityTrait, PaginatorTrait};
                    let current_page = page.max(1);
                    let page_size = page_size.max(1);
                    let mut query = #model_path::find();
                    #filter_query
                    let paginator = query.paginate(db, page_size);
                    let total_items = paginator.num_items().await?;
                    let total_pages = if total_items == 0 {
                        1
                    } else {
                        total_items.div_ceil(page_size)
                    };
                    let models = paginator.fetch_page(current_page - 1).await?;
                    #(#batch_preloads)*
                    let mut items = Vec::with_capacity(models.len());
                    for (__mvc_index, model) in models.iter().enumerate() {
                        items.push(Self {
                            #(#row_inits)*
                        });
                    }
                    Ok(::mvc::Page {
                        items,
                        page: current_page,
                        page_size,
                        total_items,
                        total_pages,
                        query: String::new(),
                    })
                }

                async fn load_list_template(
                    db: &::mvc::sea_orm::DatabaseConnection,
                    filter: &Self::Filter,
                    page: u64,
                    page_size: u64,
                ) -> Result<Self::ListTemplate, ::mvc::HtmlError> {
                    let page = <Self as ::mvc::MvcViewList<#model_path>>::load_page(
                        db,
                        filter,
                        page,
                        page_size,
                    )
                    .await?;
                    Ok(#list_wrapper_ident { page })
                }
            }
        }
    };

    Ok(quote! {
        #(#field_assertions)*
        #detail_impl
        #list_impl
    })
}
