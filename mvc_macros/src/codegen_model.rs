use crate::parse::{
    detect_sea_orm_field, entity_parent_module, parse_field_mvc_attrs, singularize, to_pascal_case,
    value_kind_for_type, MvcArgs, RelationKind, RouteSpec,
};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Expr, Fields, ItemStruct, LitStr, Path, Result};

fn qualify_path(path: &Path) -> TokenStream {
    let first = path
        .segments
        .first()
        .map(|segment| segment.ident.to_string());
    if path.leading_colon.is_some() || matches!(first.as_deref(), Some("crate" | "self" | "super"))
    {
        return quote!(#path);
    }
    quote!(super::#path)
}

fn qualify_check(expr: &Expr) -> TokenStream {
    if let Expr::Path(path_expr) = expr {
        if path_expr.qself.is_none() {
            return qualify_path(&path_expr.path);
        }
    }
    quote!(#expr)
}

fn target_primary_key_type(target_entity: &syn::Type) -> TokenStream {
    quote! {
        <<#target_entity as ::mvc::sea_orm::EntityTrait>::PrimaryKey as ::mvc::sea_orm::PrimaryKeyTrait>::ValueType
    }
}

#[derive(Clone)]
struct PickerField {
    field_ident: syn::Ident,
    build_fn: syn::Ident,
    fk_ident: Option<syn::Ident>,
}

fn target_primary_key_column(target_entity: &syn::Type) -> TokenStream {
    quote! {
        <<#target_entity as ::mvc::sea_orm::EntityTrait>::PrimaryKey as ::mvc::sea_orm::PrimaryKeyToColumn>::into_column(
            <<#target_entity as ::mvc::sea_orm::EntityTrait>::PrimaryKey as ::mvc::sea_orm::Iterable>::iter()
                .next()
                .expect("related entity must have a primary key"),
        )
    }
}

fn target_primary_key_value(target_entity: &syn::Type) -> TokenStream {
    let target_pk_ty = target_primary_key_type(target_entity);
    quote! {
        <#target_pk_ty as ::mvc::sea_orm::sea_query::FromValueTuple>::from_value_tuple(
            ::mvc::sea_orm::ModelTrait::get_primary_key_value(&row),
        )
    }
}

pub fn expand_mvc_model(mut args: MvcArgs, mut item_struct: ItemStruct) -> Result<TokenStream> {
    if !item_struct.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item_struct.generics,
            "`#[mvc]` ne prend pas en charge les structs génériques",
        ));
    }

    let mut table_name = String::from("items");
    for attr in &item_struct.attrs {
        if attr.path().is_ident("sea_orm") {
            let _ = attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("table_name") {
                    table_name = nested.value()?.parse::<LitStr>()?.value();
                }
                Ok(())
            });
        }
    }

    let singular_resource = singularize(&crate::parse::to_snake_case(&table_name));
    let model_prefix = to_pascal_case(&singular_resource);
    let prefix = args
        .prefix
        .take()
        .unwrap_or_else(|| format!("/{table_name}"));
    let api_prefix = args
        .api_prefix
        .take()
        .unwrap_or_else(|| format!("/api/{table_name}"));
    let guard = args.guard.take();
    let write_guard = args.write_guard.take();
    let access = args.access.take();
    if access.is_some() && guard.is_none() {
        return Err(syn::Error::new_spanned(
            &item_struct,
            "`access = ...` requiert aussi `guard = ...`",
        ));
    }

    let mut pk_ident = format_ident!("id");
    let mut pk_ty: syn::Type = syn::parse_str("i32")?;
    let mut field_tags = Vec::new();
    let mut field_meta_impls = Vec::new();
    let mut relation_helpers = Vec::new();
    let mut picker_fields = Vec::new();

    let fields = match &mut item_struct.fields {
        Fields::Named(named) => &mut named.named,
        _ => {
            return Err(syn::Error::new_spanned(
                &item_struct,
                "`#[mvc]` requiert une struct avec des champs nommés",
            ));
        }
    };

    let mut field_types = ::std::collections::HashMap::new();
    for field in fields.iter() {
        if let Some(ident) = &field.ident {
            field_types.insert(ident.to_string(), field.ty.clone());
        }
    }

    for field in fields.iter_mut() {
        let field_ident = field.ident.clone().unwrap();
        let field_type = field.ty.clone();
        let mvc_meta = parse_field_mvc_attrs(field)?;
        let (is_primary_key, relation) = detect_sea_orm_field(field);

        if is_primary_key {
            pk_ident = field_ident.clone();
            pk_ty = field_type.clone();
        }

        field_tags.push(quote! {
            #[allow(non_camel_case_types)]
            pub struct #field_ident;
        });

        match relation {
            None => {
                field_meta_impls.push(quote! {
                    impl ::mvc::MvcFieldMeta<__mvc_fields::#field_ident> for Entity {
                        type Value = #field_type;
                    }
                });
            }
            Some(RelationKind::BelongsTo {
                target_entity,
                from_col,
            }) => {
                let target_module = entity_parent_module(&target_entity).ok_or_else(|| {
                    syn::Error::new_spanned(&target_entity, "Chemin d'entité cible invalide")
                })?;
                let fk_ident = format_ident!("{from_col}");
                let label_field = mvc_meta
                    .label
                    .as_ref()
                    .map(|label| format_ident!("{label}"));
                let label_column = label_field
                    .as_ref()
                    .map(|field| format_ident!("{}", to_pascal_case(&field.to_string())));
                let load_single_fn = format_ident!("load_rel_{}", field_ident);
                let batch_load_fn = format_ident!("batch_load_rel_{}", field_ident);
                let build_picker_fn = format_ident!("build_picker_{}", field_ident);
                let target_pk_ty = target_primary_key_type(&target_entity);
                let target_pk_column = target_primary_key_column(&target_entity);
                let target_pk_value = target_primary_key_value(&target_entity);
                let page_size = mvc_meta.page_size.unwrap_or(20).max(1);
                let field_name = field_ident.to_string();
                let field_key = format!("{}_id", field_ident);
                let value_kind = mvc_meta.value_kind.clone().unwrap_or_else(|| {
                    field_types
                        .get(&from_col)
                        .map(|ty| value_kind_for_type(ty).to_owned())
                        .unwrap_or_else(|| "int".to_owned())
                });
                let pk_column_init = if label_field.is_none() {
                    quote!(let pk_column = #target_pk_column;)
                } else {
                    quote!()
                };
                let (order_by, search_filter, label_expr) = match (&label_field, &label_column) {
                    (Some(label_field), Some(label_column)) => (
                        quote!(#target_module::Column::#label_column),
                        quote!(#target_module::Column::#label_column.contains(search)),
                        quote!(row.#label_field.to_string()),
                    ),
                    _ => (
                        quote!(pk_column.clone()),
                        quote!(pk_column.clone().contains(search)),
                        quote!(id.to_string()),
                    ),
                };

                field_meta_impls.push(quote! {
                    impl ::mvc::MvcFieldMeta<__mvc_fields::#field_ident> for Entity {
                        type Value = #target_module::Model;
                    }
                });

                picker_fields.push(PickerField {
                    field_ident: field_ident.clone(),
                    build_fn: build_picker_fn.clone(),
                    fk_ident: Some(fk_ident.clone()),
                });

                relation_helpers.push(quote! {
                    impl Entity {
                        pub async fn #load_single_fn(
                            db: &::mvc::sea_orm::DatabaseConnection,
                            model: &Model,
                        ) -> Result<#target_module::Model, ::mvc::ApiError> {
                            use ::mvc::sea_orm::ModelTrait;
                            model
                                .find_related(#target_entity)
                                .one(db)
                                .await?
                                .ok_or_else(|| ::mvc::ApiError::NotFound(format!(
                                    "Relation {} introuvable",
                                    stringify!(#field_ident)
                                )))
                        }

                        pub async fn #batch_load_fn(
                            db: &::mvc::sea_orm::DatabaseConnection,
                            models: &[Model],
                        ) -> Result<Vec<Option<#target_module::Model>>, ::mvc::ApiError> {
                            use ::mvc::sea_orm::LoaderTrait;
                            Ok(models.load_one(#target_entity, db).await?)
                        }

                        pub async fn #build_picker_fn(
                            db: &::mvc::sea_orm::DatabaseConnection,
                            model_id: #pk_ty,
                            current_fk: #target_pk_ty,
                            page: u64,
                            search: &str,
                        ) -> Result<::mvc::RelationPicker<#target_pk_ty>, ::mvc::ApiError> {
                            use ::mvc::sea_orm::{EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};
                            let current_page = page.max(1);
                            #pk_column_init
                            let mut query = #target_entity::find();
                            if !search.is_empty() {
                                query = query.filter(#search_filter);
                            }
                            let paginator = query
                                .order_by_asc(#order_by)
                                .paginate(db, #page_size);
                            let total_count = paginator.num_items().await?;
                            let rows = paginator.fetch_page(current_page - 1).await?;
                            let items = rows
                                .into_iter()
                                .map(|row| {
                                    let id = #target_pk_value;
                                    ::mvc::SelectOption {
                                        selected: id == current_fk,
                                        value: id.clone(),
                                        label: #label_expr,
                                    }
                                })
                                .collect();
                            let lookup_url = format!(
                                "{}/{}/edit/lookup/{}",
                                #prefix,
                                model_id,
                                #field_name,
                            );
                            Ok(::mvc::RelationPicker::new(
                                #field_name,
                                #field_key,
                                #value_kind,
                                lookup_url,
                                search.to_owned(),
                                current_page,
                                #page_size,
                                total_count,
                                vec![current_fk],
                                items,
                            ))
                        }
                    }
                });
            }
            Some(RelationKind::HasMany {
                target_entity,
                via_module,
            }) => {
                let target_module = entity_parent_module(&target_entity).ok_or_else(|| {
                    syn::Error::new_spanned(&target_entity, "Chemin d'entité cible invalide")
                })?;
                let via_module = format_ident!(
                    "{}",
                    via_module.unwrap_or_else(|| {
                        format!(
                            "{}_{}",
                            singular_resource,
                            singularize(&field_ident.to_string())
                        )
                    })
                );
                let via_from_col = format_ident!(
                    "{}",
                    mvc_meta
                        .via_from
                        .unwrap_or_else(|| format!("{}_id", singular_resource))
                );
                let via_to_col = format_ident!(
                    "{}",
                    mvc_meta
                        .via_to
                        .unwrap_or_else(|| format!("{}_id", singularize(&field_ident.to_string())))
                );
                let via_from_column =
                    format_ident!("{}", to_pascal_case(&via_from_col.to_string()));
                let label_field = mvc_meta
                    .label
                    .as_ref()
                    .map(|label| format_ident!("{label}"));
                let label_column = label_field
                    .as_ref()
                    .map(|field| format_ident!("{}", to_pascal_case(&field.to_string())));
                let page_size = mvc_meta.page_size.unwrap_or(20).max(1);
                let field_name = field_ident.to_string();
                let field_key = format!("{}_ids", singularize(&field_name));
                let load_single_fn = format_ident!("load_rel_{}", field_ident);
                let batch_load_fn = format_ident!("batch_load_rel_{}", field_ident);
                let build_picker_fn = format_ident!("build_picker_{}", field_ident);
                let sync_rel_fn = format_ident!("sync_rel_{}", field_ident);
                let target_pk_ty = target_primary_key_type(&target_entity);
                let target_pk_column = target_primary_key_column(&target_entity);
                let target_pk_value = target_primary_key_value(&target_entity);
                let value_kind = mvc_meta
                    .value_kind
                    .clone()
                    .unwrap_or_else(|| "int".to_owned());
                let pk_column_init = if label_field.is_none() {
                    quote!(let pk_column = #target_pk_column;)
                } else {
                    quote!()
                };
                let (order_by, search_filter, label_expr) = match (&label_field, &label_column) {
                    (Some(label_field), Some(label_column)) => (
                        quote!(#target_module::Column::#label_column),
                        quote!(#target_module::Column::#label_column.contains(search)),
                        quote!(row.#label_field.to_string()),
                    ),
                    _ => (
                        quote!(pk_column.clone()),
                        quote!(pk_column.clone().contains(search)),
                        quote!(id.to_string()),
                    ),
                };

                field_meta_impls.push(quote! {
                    impl ::mvc::MvcFieldMeta<__mvc_fields::#field_ident> for Entity {
                        type Value = Vec<#target_module::Model>;
                    }
                });

                picker_fields.push(PickerField {
                    field_ident: field_ident.clone(),
                    build_fn: build_picker_fn.clone(),
                    fk_ident: None,
                });

                relation_helpers.push(quote! {
                    impl Entity {
                        pub async fn #load_single_fn(
                            db: &::mvc::sea_orm::DatabaseConnection,
                            model: &Model,
                        ) -> Result<Vec<#target_module::Model>, ::mvc::ApiError> {
                            use ::mvc::sea_orm::ModelTrait;
                            Ok(model.find_related(#target_entity).all(db).await?)
                        }

                        pub async fn #batch_load_fn(
                            db: &::mvc::sea_orm::DatabaseConnection,
                            models: &[Model],
                        ) -> Result<Vec<Vec<#target_module::Model>>, ::mvc::ApiError> {
                            use ::mvc::sea_orm::LoaderTrait;
                            Ok(models.load_many(#target_entity, db).await?)
                        }

                        pub async fn #build_picker_fn(
                            db: &::mvc::sea_orm::DatabaseConnection,
                            model_id: #pk_ty,
                            page: u64,
                            search: &str,
                        ) -> Result<::mvc::RelationPicker<#target_pk_ty, true>, ::mvc::ApiError> {
                            use ::mvc::sea_orm::{
                                ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
                            };
                            let current_page = page.max(1);
                            let selected_ids: Vec<#target_pk_ty> =
                                super::#via_module::Entity::find()
                                    .filter(
                                        super::#via_module::Column::#via_from_column
                                            .eq(model_id.clone()),
                                    )
                                    .all(db)
                                    .await?
                                    .into_iter()
                                    .map(|pivot| pivot.#via_to_col)
                                    .collect();
                            #pk_column_init
                            let mut query = #target_entity::find();
                            if !search.is_empty() {
                                query = query.filter(#search_filter);
                            }
                            let paginator = query
                                .order_by_asc(#order_by)
                                .paginate(db, #page_size);
                            let total_count = paginator.num_items().await?;
                            let rows = paginator.fetch_page(current_page - 1).await?;
                            let items = rows
                                .into_iter()
                                .map(|row| {
                                    let id = #target_pk_value;
                                    ::mvc::SelectOption {
                                        selected: selected_ids.contains(&id),
                                        value: id.clone(),
                                        label: #label_expr,
                                    }
                                })
                                .collect();
                            let lookup_url = format!(
                                "{}/{}/edit/lookup/{}",
                                #prefix,
                                model_id,
                                #field_name,
                            );
                            Ok(::mvc::RelationPicker::new(
                                #field_name,
                                #field_key,
                                #value_kind,
                                lookup_url,
                                search.to_owned(),
                                current_page,
                                #page_size,
                                total_count,
                                selected_ids,
                                items,
                            ))
                        }

                        pub async fn #sync_rel_fn<C: ::mvc::sea_orm::ConnectionTrait>(
                            db: &C,
                            model_id: #pk_ty,
                            target_ids: &[#target_pk_ty],
                        ) -> Result<(), ::mvc::ApiError> {
                            use ::mvc::sea_orm::{ActiveValue, ColumnTrait, EntityTrait, QueryFilter};
                            super::#via_module::Entity::delete_many()
                                .filter(
                                    super::#via_module::Column::#via_from_column
                                        .eq(model_id.clone()),
                                )
                                .exec(db)
                                .await?;
                            if target_ids.is_empty() {
                                return Ok(());
                            }
                            let rows: Vec<super::#via_module::ActiveModel> = target_ids
                                .iter()
                                .cloned()
                                .map(|target_id| super::#via_module::ActiveModel {
                                    #via_from_col: ActiveValue::Set(model_id.clone()),
                                    #via_to_col: ActiveValue::Set(target_id),
                                })
                                .collect();
                            super::#via_module::Entity::insert_many(rows).exec(db).await?;
                            Ok(())
                        }
                    }
                });
            }
        }
    }

    let mut static_assertions = Vec::new();
    for editor in &args.editors {
        let editor_type = if editor.name == "default" {
            format_ident!("{}Editor", model_prefix)
        } else {
            format_ident!(
                "{}{}Editor",
                model_prefix,
                to_pascal_case(&editor.name.to_string())
            )
        };
        static_assertions.push(quote! {
            const _: fn() = || {
                fn assert_editor<T: ::mvc::MvcEditor<Entity>>() {}
                assert_editor::<#editor_type>();
            };
        });
        if let Some(fields) = &editor.fields {
            for field in fields {
                static_assertions.push(quote! {
                    const _: fn() = || {
                        fn assert_editor_field<T: HasEditorField<__mvc_fields::#field>>() {}
                        assert_editor_field::<#editor_type>();
                    };
                });
            }
        }
    }
    let mut list_view_names = ::std::collections::HashSet::new();
    let mut detail_view_names = ::std::collections::HashSet::new();
    for route in &args.routes {
        match route {
            RouteSpec::List { view, .. } => {
                list_view_names.insert(view.to_string());
            }
            RouteSpec::Show { view, .. } => {
                detail_view_names.insert(view.to_string());
            }
            _ => {}
        }
    }

    for view in &args.views {
        let view_type = format_ident!(
            "{}{}View",
            model_prefix,
            to_pascal_case(&view.name.to_string())
        );
        let view_name = view.name.to_string();
        let is_list_view = list_view_names.contains(&view_name);
        let is_detail_view = detail_view_names.contains(&view_name);

        if is_list_view {
            static_assertions.push(quote! {
                const _: fn() = || {
                    fn assert_list_view<T: ::mvc::MvcListView<Entity>>() {}
                    assert_list_view::<#view_type>();
                };
            });
        }
        if is_detail_view || !is_list_view {
            static_assertions.push(quote! {
                const _: fn() = || {
                    fn assert_view<T: ::mvc::MvcViewDetail<Entity>>() {}
                    assert_view::<#view_type>();
                };
            });
        }
        if !is_list_view {
            if let Some(fields) = &view.fields {
                for field in fields {
                    static_assertions.push(quote! {
                        const _: fn() = || {
                            fn assert_view_field<T: HasViewField<__mvc_fields::#field>>() {}
                            assert_view_field::<#view_type>();
                        };
                    });
                }
            }
        }
    }

    let mut frontend_handlers = Vec::new();
    let mut frontend_route_idents = Vec::new();
    let mut api_handlers = Vec::new();
    let mut api_route_idents = Vec::new();
    let mut registered_lookup_fields = ::std::collections::HashSet::new();
    let default_detail_view = format_ident!("{}DetailView", model_prefix);

    let guard_param = guard
        .as_ref()
        .map(|guard| {
            let guard = qualify_path(guard);
            quote!(_mvc_actor: #guard,)
        })
        .unwrap_or_default();

    let write_guard_param = write_guard
        .as_ref()
        .map(|guard| {
            let guard = qualify_path(guard);
            quote!(_mvc_write: #guard,)
        })
        .unwrap_or_default();

    let page_context = |enabled: bool| {
        if enabled {
            quote!(&_mvc_actor)
        } else {
            quote!(&())
        }
    };

    let access_check = |action: TokenStream| {
        access
            .as_ref()
            .map(|access| {
                let access = qualify_path(access);
                quote! {
                    <#access as ::mvc::MvcAccess<super::Entity>>::check(
                        &_mvc_actor,
                        db.inner(),
                        #action,
                    ).await?;
                }
            })
            .unwrap_or_default()
    };

    for (route_index, route) in args.routes.iter().enumerate() {
        match route {
            RouteSpec::List {
                view,
                context,
                filters,
            } => {
                let view_type =
                    format_ident!("{}{}View", model_prefix, to_pascal_case(&view.to_string()));
                let access = access_check(quote!(::mvc::MvcAction::List));
                if *context && guard.is_none() {
                    return Err(syn::Error::new_spanned(
                        view,
                        "`list(..., context = true)` requiert `guard = ...`",
                    ));
                }
                let list_context = if *context {
                    quote!(&_mvc_actor)
                } else {
                    quote!(&())
                };
                let filter_type = filters
                    .as_ref()
                    .map(qualify_path)
                    .unwrap_or_else(|| quote!(::mvc::EmptyFilter));
                let (filter_param, filter_init) = if filters.is_some() {
                    (
                        quote!(
                            __mvc_query: ::mvc::MvcQuery,
                        ),
                        quote! {
                            let filter = <#filter_type as ::mvc::MvcFilter>::from_query(
                                __mvc_query.0.as_deref(),
                            )?;
                        },
                    )
                } else {
                    (quote!(), quote!(let filter = ::mvc::EmptyFilter;))
                };
                frontend_route_idents.push(format_ident!("list_html"));
                api_route_idents.push(format_ident!("list_json"));
                frontend_handlers.push(quote! {
                    #[get("/?<page>&<per_page>")]
                    pub async fn list_html(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        #filter_param
                        page: Option<u64>,
                        per_page: Option<u64>,
                    ) -> Result<::mvc::rocket::response::content::RawHtml<String>, ::mvc::HtmlError> {
                        #access
                        #filter_init
                        let template = <super::#view_type as ::mvc::MvcListView<super::Entity>>::load_list_view(
                            db.inner(),
                            #list_context,
                            &filter,
                            page.unwrap_or(1),
                            per_page.unwrap_or(20),
                        ).await?;
                        ::mvc::HtmlError::render(template)
                    }
                });
                api_handlers.push(quote! {
                    #[get("/?<page>&<per_page>")]
                    pub async fn list_json(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        #filter_param
                        page: Option<u64>,
                        per_page: Option<u64>,
                    ) -> Result<::mvc::rocket::serde::json::Json<::mvc::Page<<super::#view_type as ::mvc::MvcListView<super::Entity>>::Row>>, ::mvc::ApiError> {
                        #access
                        #filter_init
                        let mut result = <<super::#view_type as ::mvc::MvcListView<super::Entity>>::Row as ::mvc::MvcViewList<super::Entity>>::load_page(
                            db.inner(),
                            &filter,
                            page.unwrap_or(1),
                            per_page.unwrap_or(20),
                        ).await?;
                        result.query = ::mvc::MvcFilter::to_query(&filter);
                        Ok(::mvc::rocket::serde::json::Json(result))
                    }
                });
            }
            RouteSpec::Show { view, context } => {
                let view_type =
                    format_ident!("{}{}View", model_prefix, to_pascal_case(&view.to_string()));
                let access = access_check(quote!(::mvc::MvcAction::Show(&id)));
                if *context && guard.is_none() {
                    return Err(syn::Error::new_spanned(
                        view,
                        "`show(..., context = true)` requiert `guard = ...`",
                    ));
                }
                let detail_context = page_context(*context);
                frontend_route_idents.push(format_ident!("show_html"));
                api_route_idents.push(format_ident!("show_json"));
                frontend_handlers.push(quote! {
                    #[get("/<id>")]
                    pub async fn show_html(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        id: MvcPrimaryKey,
                    ) -> Result<::mvc::rocket::response::content::RawHtml<String>, ::mvc::HtmlError> {
                        #access
                        let view = <super::#view_type as ::mvc::MvcViewDetail<super::Entity>>::load_detail(
                            db.inner(),
                            #detail_context,
                            id,
                        ).await?;
                        ::mvc::HtmlError::render(view)
                    }
                });
                api_handlers.push(quote! {
                    #[get("/<id>")]
                    pub async fn show_json(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        id: MvcPrimaryKey,
                    ) -> Result<::mvc::rocket::serde::json::Json<super::#view_type>, ::mvc::ApiError> {
                        #access
                        let result = <super::#view_type as ::mvc::MvcViewDetail<super::Entity>>::load_detail(
                            db.inner(),
                            #detail_context,
                            id,
                        ).await?;
                        Ok(::mvc::rocket::serde::json::Json(result))
                    }
                });
            }
            RouteSpec::Create {
                dto,
                check,
                page,
                context,
            } => {
                let check = qualify_check(check);
                let access = access_check(quote!(::mvc::MvcAction::Create));
                if *context && guard.is_none() {
                    return Err(syn::Error::new_spanned(
                        dto,
                        "`create(..., context = true)` requiert `guard = ...`",
                    ));
                }
                let create_context = page_context(*context);
                api_route_idents.push(format_ident!("create_json"));
                api_handlers.push(quote! {
                    #[post("/", data = "<dto>")]
                    pub async fn create_json(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        #write_guard_param
                        dto: ::mvc::rocket::serde::json::Json<super::#dto>,
                    ) -> Result<::mvc::rocket::serde::json::Json<super::#default_detail_view>, ::mvc::ApiError> {
                        #access
                        let inner = dto.into_inner();
                        (#check)(&inner, db.inner()).await?;
                        let new_id = <super::#dto as ::mvc::MvcCreate<super::Entity>>::insert(
                            inner,
                            db.inner(),
                        ).await?;
                        let created = <super::#default_detail_view as ::mvc::MvcViewDetail<super::Entity>>::load_detail(
                            db.inner(),
                            #create_context,
                            new_id,
                        ).await?;
                        Ok(::mvc::rocket::serde::json::Json(created))
                    }
                });
                if let Some(page) = page {
                    let page_type = qualify_path(page);
                    static_assertions.push(quote! {
                        const _: fn() = || {
                            fn assert_create_page<T: ::mvc::MvcCreatePage<Entity>>() {}
                            assert_create_page::<#page>();
                        };
                    });
                    frontend_route_idents.push(format_ident!("create_html"));
                    frontend_handlers.push(quote! {
                        #[get("/new")]
                        pub async fn create_html(
                            db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                            #guard_param
                        ) -> Result<::mvc::rocket::response::content::RawHtml<String>, ::mvc::HtmlError> {
                            #access
                            let page = <#page_type as ::mvc::MvcCreatePage<super::Entity>>::load_page(
                                db.inner(),
                                #create_context,
                            ).await?;
                            ::mvc::HtmlError::render(page)
                        }
                    });
                }
            }
            RouteSpec::Edit {
                editor,
                check,
                context,
            } => {
                let check = qualify_check(check);
                let is_default = editor == "default";
                let editor_type = if is_default {
                    format_ident!("{}Editor", model_prefix)
                } else {
                    format_ident!(
                        "{}{}Editor",
                        model_prefix,
                        to_pascal_case(&editor.to_string())
                    )
                };
                let get_fn = format_ident!("get_edit_{}", editor);
                let post_fn = format_ident!("post_edit_{}", editor);
                let path = if is_default {
                    "/<id>/edit".to_owned()
                } else {
                    format!("/<id>/edit/{editor}")
                };
                frontend_route_idents.push(get_fn.clone());
                api_route_idents.push(post_fn.clone());
                let access = access_check(quote!(::mvc::MvcAction::Edit(&id)));
                if *context && guard.is_none() {
                    return Err(syn::Error::new_spanned(
                        editor,
                        "`edit(..., context = true)` requiert `guard = ...`",
                    ));
                }
                let editor_context = page_context(*context);
                frontend_handlers.push(quote! {
                    #[get(#path)]
                    pub async fn #get_fn(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        id: MvcPrimaryKey,
                    ) -> Result<::mvc::rocket::response::content::RawHtml<String>, ::mvc::HtmlError> {
                        #access
                        let editor = <super::#editor_type as ::mvc::MvcEditor<super::Entity>>::load_editor(
                            db.inner(),
                            #editor_context,
                            id,
                        ).await?;
                        ::mvc::HtmlError::render(editor)
                    }
                });
                api_handlers.push(quote! {
                    #[post(#path, data = "<dto>")]
                    pub async fn #post_fn(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        #write_guard_param
                        id: MvcPrimaryKey,
                        dto: ::mvc::rocket::serde::json::Json<<super::#editor_type as ::mvc::MvcEditor<super::Entity>>::Dto>,
                    ) -> Result<::mvc::rocket::serde::json::Json<super::#default_detail_view>, ::mvc::ApiError> {
                        #access
                        let inner = dto.into_inner();
                        (#check)(&inner, db.inner()).await?;
                        <<super::#editor_type as ::mvc::MvcEditor<super::Entity>>::Dto as ::mvc::MvcPatch<super::Entity>>::apply(
                            inner,
                            db.inner(),
                            id.clone(),
                        ).await?;
                        let updated = <super::#default_detail_view as ::mvc::MvcViewDetail<super::Entity>>::load_detail(
                            db.inner(),
                            #editor_context,
                            id,
                        ).await?;
                        Ok(::mvc::rocket::serde::json::Json(updated))
                    }
                });

                for picker in &picker_fields {
                    let field_ident = &picker.field_ident;
                    let build_fn = &picker.build_fn;
                    if !registered_lookup_fields.insert(field_ident.to_string()) {
                        continue;
                    }
                    let lookup_fn = format_ident!("get_edit_{}_lookup_{}", editor, field_ident);
                    let lookup_path = format!("/<id>/edit/lookup/{field_ident}?<page>&<q>");
                    let build_call = if let Some(fk_ident) = &picker.fk_ident {
                        quote! {
                            let model = <super::Entity as ::mvc::sea_orm::EntityTrait>::find_by_id(
                                id.clone(),
                            )
                            .one(db.inner())
                            .await?
                            .ok_or_else(|| ::mvc::ApiError::NotFound(
                                "Enregistrement introuvable".to_owned(),
                            ))?;
                            super::Entity::#build_fn(
                                db.inner(),
                                id,
                                model.#fk_ident,
                                page.unwrap_or(1),
                                q.as_deref().unwrap_or(""),
                            )
                        }
                    } else {
                        quote! {
                            super::Entity::#build_fn(
                                db.inner(),
                                id,
                                page.unwrap_or(1),
                                q.as_deref().unwrap_or(""),
                            )
                        }
                    };
                    frontend_route_idents.push(lookup_fn.clone());
                    frontend_handlers.push(quote! {
                        #[get(#lookup_path)]
                        pub async fn #lookup_fn(
                            db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                            #guard_param
                            id: MvcPrimaryKey,
                            page: Option<u64>,
                            q: Option<String>,
                        ) -> Result<::mvc::rocket::response::content::RawHtml<String>, ::mvc::HtmlError> {
                            #access
                            let picker = { #build_call }.await?;
                            ::mvc::HtmlError::render(picker)
                        }
                    });
                }
            }
            RouteSpec::Destroy { check, delete, dto } => {
                let check = qualify_check(check);
                let dto_type = dto.as_ref().map(qualify_path);
                let (html_attr, api_attr, dto_param, check_call, delete_call) =
                    if let Some(dto_type) = dto_type {
                        let check_call = quote! {
                            (#check)(&*dto, db.inner(), id.clone()).await?;
                        };
                        let delete_call = delete.as_ref().map(|delete| {
                            let delete = qualify_check(delete);
                            quote! {
                                (#delete)(&*dto, db.inner(), id.clone()).await?;
                            }
                        });
                        (
                            quote!(#[post("/<id>/delete", data = "<dto>")]),
                            quote!(#[delete("/<id>", data = "<dto>")]),
                            quote! {, dto: ::mvc::rocket::serde::json::Json<#dto_type>},
                            check_call,
                            delete_call,
                        )
                    } else {
                        let check_call = quote! {
                            (#check)(db.inner(), id.clone()).await?;
                        };
                        let delete_call = delete.as_ref().map(|delete| {
                            let delete = qualify_check(delete);
                            quote! {
                                (#delete)(db.inner(), id.clone()).await?;
                            }
                        });
                        (
                            quote!(#[post("/<id>/delete")]),
                            quote!(#[delete("/<id>")]),
                            quote!(),
                            check_call,
                            delete_call,
                        )
                    };
                let delete_stmt = if let Some(delete_call) = delete_call {
                    delete_call
                } else {
                    quote! {
                        use ::mvc::sea_orm::EntityTrait;
                        super::Entity::delete_by_id(id).exec(db.inner()).await?;
                    }
                };
                let access = access_check(quote!(::mvc::MvcAction::Delete(&id)));
                frontend_route_idents.push(format_ident!("destroy_html"));
                api_route_idents.push(format_ident!("destroy_json"));
                frontend_handlers.push(quote! {
                    #html_attr
                    pub async fn destroy_html(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        #write_guard_param
                        id: MvcPrimaryKey
                        #dto_param,
                    ) -> Result<::mvc::rocket::response::Redirect, ::mvc::HtmlError> {
                        #access
                        #check_call
                        #delete_stmt
                        Ok(::mvc::rocket::response::Redirect::to(#prefix))
                    }
                });
                api_handlers.push(quote! {
                    #api_attr
                    pub async fn destroy_json(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        #write_guard_param
                        id: MvcPrimaryKey
                        #dto_param,
                    ) -> Result<::mvc::rocket::http::Status, ::mvc::ApiError> {
                        #access
                        #check_call
                        #delete_stmt
                        Ok(::mvc::rocket::http::Status::NoContent)
                    }
                });
            }
            RouteSpec::Custom {
                path,
                page,
                context,
            } => {
                let page_type = qualify_path(page);
                let handler_fn = format_ident!("custom_{}_html", route_index);
                let access = access_check(quote!(::mvc::MvcAction::Custom(#path, &id)));
                if *context && guard.is_none() {
                    return Err(syn::Error::new_spanned(
                        page,
                        "`custom(..., context = true)` requiert `guard = ...`",
                    ));
                }
                let custom_context = page_context(*context);
                frontend_route_idents.push(handler_fn.clone());
                frontend_handlers.push(quote! {
                    #[get(#path)]
                    pub async fn #handler_fn(
                        db: &::mvc::rocket::State<::mvc::sea_orm::DatabaseConnection>,
                        #guard_param
                        id: MvcPrimaryKey,
                    ) -> Result<::mvc::rocket::response::content::RawHtml<String>, ::mvc::HtmlError> {
                        #access
                        let page = <#page_type as ::mvc::MvcCustomPage<super::Entity>>::load_page(
                            db.inner(),
                            #custom_context,
                            id,
                        ).await?;
                        ::mvc::HtmlError::render(page)
                    }
                });
            }
        }
    }

    let route_bundle_submit = if !args.routes.is_empty() {
        quote! {
            pub mod __mvc_routes {
                use ::mvc::rocket::{delete, get, post, routes};
                pub type MvcPrimaryKey = <super::Entity as ::mvc::MvcEntity>::PrimaryKeyType;

                #(#frontend_handlers)*
                #(#api_handlers)*

                pub fn frontend_routes() -> Vec<::mvc::rocket::Route> {
                    routes![#(#frontend_route_idents),*]
                }

                pub fn api_routes() -> Vec<::mvc::rocket::Route> {
                    routes![#(#api_route_idents),*]
                }
            }

            ::mvc::inventory::submit! {
                ::mvc::RouteBundle {
                    frontend_base: #prefix,
                    frontend_routes: __mvc_routes::frontend_routes,
                    api_base: #api_prefix,
                    api_routes: __mvc_routes::api_routes,
                }
            }
        }
    } else {
        quote! {}
    };

    Ok(quote! {
        #item_struct

        pub mod __mvc_fields {
            #(#field_tags)*
        }

        pub trait HasViewField<Field> {}
        pub trait HasEditorField<Field> {}

        #[::mvc::async_trait]
        impl ::mvc::MvcEntity for Entity {
            type PrimaryKeyType = #pk_ty;
            const PREFIX: &'static str = #prefix;
            const API_PREFIX: &'static str = #api_prefix;

            async fn assert_exists(
                db: &::mvc::sea_orm::DatabaseConnection,
                id: Self::PrimaryKeyType,
            ) -> Result<(), ::mvc::ValidationErrors> {
                use ::mvc::sea_orm::EntityTrait;
                match Self::find_by_id(id).one(db).await {
                    Ok(Some(_)) => Ok(()),
                    Ok(None) => Err(::mvc::ValidationErrors::single(
                        stringify!(#pk_ident),
                        "Entité référencée introuvable",
                    )),
                    Err(_) => Err(::mvc::ValidationErrors::single(
                        stringify!(#pk_ident),
                        "Vérification de l'entité impossible",
                    )),
                }
            }
        }

        impl Entity {
            pub fn mvc_primary_key_value(model: &Model) -> #pk_ty {
                model.#pk_ident.clone()
            }
        }

        #(#field_meta_impls)*
        #(#relation_helpers)*
        #(#static_assertions)*
        #route_bundle_submit
    })
}
