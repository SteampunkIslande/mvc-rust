use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    bracketed, parenthesized, Expr, Field, Ident, LitInt, LitStr, Path, Result, Token, Type,
};

#[derive(Debug, Clone)]
pub struct NamedFieldsSpec {
    pub name: Ident,
    pub fields: Option<Vec<Ident>>,
}

impl Parse for NamedFieldsSpec {
    fn parse(input: ParseStream) -> Result<Self> {
        let name = input.parse()?;
        let mut fields = None;
        if input.peek(syn::token::Paren) {
            let content;
            parenthesized!(content in input);
            let key: Ident = content.parse()?;
            if key != "fields" {
                return Err(syn::Error::new(key.span(), "Attendu `fields = [...]`"));
            }
            content.parse::<Token![=]>()?;
            let bracket_content;
            bracketed!(bracket_content in content);
            let list = Punctuated::<Ident, Token![,]>::parse_terminated(&bracket_content)?;
            fields = Some(list.into_iter().collect());
            if !content.is_empty() {
                return Err(content.error("Entrée inattendue après la liste de champs"));
            }
        }
        Ok(Self { name, fields })
    }
}

#[derive(Debug, Clone)]
pub enum RouteSpec {
    List {
        view: Ident,
        context: bool,
        filters: Option<Path>,
    },
    Show {
        view: Ident,
        context: bool,
    },
    Create {
        dto: Path,
        check: Expr,
        page: Option<Path>,
        context: bool,
    },
    Edit {
        editor: Ident,
        check: Expr,
        context: bool,
    },
    Destroy {
        check: Expr,
        delete: Option<Expr>,
        dto: Option<Path>,
    },
    Custom {
        path: String,
        page: Path,
        context: bool,
    },
}

impl Parse for RouteSpec {
    fn parse(input: ParseStream) -> Result<Self> {
        let kind: Ident = input.parse()?;
        let content;
        parenthesized!(content in input);

        match kind.to_string().as_str() {
            "list" => {
                let mut view = None;
                let mut context = false;
                let mut filters = None;
                while !content.is_empty() {
                    let key: Ident = content.parse()?;
                    content.parse::<Token![=]>()?;
                    if key == "view" {
                        view = Some(content.parse()?);
                    } else if key == "context" {
                        context = content.parse::<syn::LitBool>()?.value();
                    } else if key == "filters" {
                        filters = Some(content.parse()?);
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "Attendu `view`, `context` ou `filters`",
                        ));
                    }
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else if !content.is_empty() {
                        return Err(content.error("Attendu `,` entre les paramètres de route"));
                    }
                }
                Ok(Self::List {
                    view: view.ok_or_else(|| syn::Error::new(kind.span(), "`view` manquant"))?,
                    context,
                    filters,
                })
            }
            "show" => {
                let mut view = None;
                let mut context = false;
                while !content.is_empty() {
                    let key: Ident = content.parse()?;
                    content.parse::<Token![=]>()?;
                    if key == "view" {
                        view = Some(content.parse()?);
                    } else if key == "context" {
                        context = content.parse::<syn::LitBool>()?.value();
                    } else {
                        return Err(syn::Error::new(key.span(), "Attendu `view` ou `context`"));
                    }
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else if !content.is_empty() {
                        return Err(content.error("Attendu `,` entre les paramètres de route"));
                    }
                }
                Ok(Self::Show {
                    view: view.ok_or_else(|| syn::Error::new(kind.span(), "`view` manquant"))?,
                    context,
                })
            }
            "create" => {
                let mut dto = None;
                let mut check = None;
                let mut page = None;
                let mut context = false;
                while !content.is_empty() {
                    let key: Ident = content.parse()?;
                    content.parse::<Token![=]>()?;
                    if key == "dto" {
                        dto = Some(content.parse()?);
                    } else if key == "check" {
                        check = Some(content.parse()?);
                    } else if key == "page" {
                        page = Some(content.parse()?);
                    } else if key == "context" {
                        context = content.parse::<syn::LitBool>()?.value();
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "Attendu `dto`, `check`, `page` ou `context`",
                        ));
                    }
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else if !content.is_empty() {
                        return Err(content.error("Attendu `,` entre les paramètres de route"));
                    }
                }
                Ok(Self::Create {
                    dto: dto.ok_or_else(|| syn::Error::new(kind.span(), "`dto` manquant"))?,
                    check: check.ok_or_else(|| syn::Error::new(kind.span(), "`check` manquant"))?,
                    page,
                    context,
                })
            }
            "edit" => {
                let mut editor = None;
                let mut check = None;
                let mut context = false;
                while !content.is_empty() {
                    let key: Ident = content.parse()?;
                    content.parse::<Token![=]>()?;
                    if key == "editor" {
                        editor = Some(content.parse()?);
                    } else if key == "check" {
                        check = Some(content.parse()?);
                    } else if key == "context" {
                        context = content.parse::<syn::LitBool>()?.value();
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "Attendu `editor`, `check` ou `context`",
                        ));
                    }
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else if !content.is_empty() {
                        return Err(content.error("Attendu `,` entre les paramètres de route"));
                    }
                }
                Ok(Self::Edit {
                    editor: editor
                        .ok_or_else(|| syn::Error::new(kind.span(), "`editor` manquant"))?,
                    check: check.ok_or_else(|| syn::Error::new(kind.span(), "`check` manquant"))?,
                    context,
                })
            }
            "destroy" => {
                let mut check = None;
                let mut delete = None;
                let mut dto = None;
                while !content.is_empty() {
                    let key: Ident = content.parse()?;
                    content.parse::<Token![=]>()?;
                    if key == "check" {
                        check = Some(content.parse()?);
                    } else if key == "delete" {
                        delete = Some(content.parse()?);
                    } else if key == "dto" {
                        dto = Some(content.parse()?);
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "Attendu `check`, `delete` ou `dto`",
                        ));
                    }
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else if !content.is_empty() {
                        return Err(content.error("Attendu `,` entre les paramètres de route"));
                    }
                }
                Ok(Self::Destroy {
                    check: check.ok_or_else(|| syn::Error::new(kind.span(), "`check` manquant"))?,
                    delete,
                    dto,
                })
            }
            "custom" => {
                let mut path = None;
                let mut page = None;
                let mut context = false;
                while !content.is_empty() {
                    let key: Ident = content.parse()?;
                    content.parse::<Token![=]>()?;
                    if key == "path" {
                        path = Some(content.parse::<LitStr>()?);
                    } else if key == "page" {
                        page = Some(content.parse::<Path>()?);
                    } else if key == "context" {
                        context = content.parse::<syn::LitBool>()?.value();
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "Attendu `path`, `page` ou `context`",
                        ));
                    }
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else if !content.is_empty() {
                        return Err(content.error("Attendu `,` entre les paramètres de route"));
                    }
                }
                let path = path.ok_or_else(|| syn::Error::new(kind.span(), "`path` manquant"))?;
                let page = page.ok_or_else(|| syn::Error::new(kind.span(), "`page` manquant"))?;
                let value = path.value();
                if !value.starts_with('/')
                    || !value.contains("<id>")
                    || value.matches('<').count() != 1
                {
                    return Err(syn::Error::new(
                        path.span(),
                        "`path` doit commencer par `/` et contenir exactement le paramètre `<id>`",
                    ));
                }
                Ok(Self::Custom {
                    path: value,
                    page,
                    context,
                })
            }
            _ => Err(syn::Error::new(
                kind.span(),
                "Route inconnue : attendu `list`, `show`, `create`, `edit`, `destroy` ou `custom`",
            )),
        }
    }
}

#[derive(Debug, Default)]
pub struct MvcArgs {
    pub prefix: Option<String>,
    pub api_prefix: Option<String>,
    pub guard: Option<Path>,
    pub write_guard: Option<Path>,
    pub access: Option<Path>,
    pub editors: Vec<NamedFieldsSpec>,
    pub views: Vec<NamedFieldsSpec>,
    pub routes: Vec<RouteSpec>,
}

impl Parse for MvcArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut args = Self::default();
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "prefix" => {
                    input.parse::<Token![=]>()?;
                    args.prefix = Some(input.parse::<LitStr>()?.value());
                }
                "api_prefix" => {
                    input.parse::<Token![=]>()?;
                    args.api_prefix = Some(input.parse::<LitStr>()?.value());
                }
                "guard" => {
                    input.parse::<Token![=]>()?;
                    args.guard = Some(input.parse::<Path>()?);
                }
                "write_guard" => {
                    input.parse::<Token![=]>()?;
                    args.write_guard = Some(input.parse::<Path>()?);
                }
                "access" => {
                    input.parse::<Token![=]>()?;
                    args.access = Some(input.parse::<Path>()?);
                }
                "editors" => {
                    let content;
                    parenthesized!(content in input);
                    args.editors =
                        Punctuated::<NamedFieldsSpec, Token![,]>::parse_terminated(&content)?
                            .into_iter()
                            .collect();
                }
                "views" => {
                    let content;
                    parenthesized!(content in input);
                    args.views =
                        Punctuated::<NamedFieldsSpec, Token![,]>::parse_terminated(&content)?
                            .into_iter()
                            .collect();
                }
                "routes" => {
                    let content;
                    parenthesized!(content in input);
                    args.routes = Punctuated::<RouteSpec, Token![,]>::parse_terminated(&content)?
                        .into_iter()
                        .collect();
                }
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        "Paramètre `#[mvc]` inconnu (attendu: prefix, api_prefix, guard, write_guard, access, editors, views, routes)",
                    ));
                }
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else if !input.is_empty() {
                return Err(input.error("Attendu `,` entre les paramètres `#[mvc]`"));
            }
        }
        Ok(args)
    }
}

#[derive(Debug, Clone, Default)]
pub struct FieldMvcMeta {
    pub label: Option<String>,
    pub page_size: Option<u64>,
    pub via_from: Option<String>,
    pub via_to: Option<String>,
    pub value_kind: Option<String>,
}

pub fn parse_field_mvc_attrs(field: &mut Field) -> Result<FieldMvcMeta> {
    let mut meta = FieldMvcMeta::default();
    let mut retained = Vec::new();

    for attr in field.attrs.drain(..) {
        if attr.path().is_ident("mvc") {
            attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("label") {
                    meta.label = Some(nested.value()?.parse::<LitStr>()?.value());
                } else if nested.path.is_ident("page_size") {
                    meta.page_size = Some(nested.value()?.parse::<LitInt>()?.base10_parse()?);
                } else if nested.path.is_ident("via_from") {
                    meta.via_from = Some(nested.value()?.parse::<LitStr>()?.value());
                } else if nested.path.is_ident("via_to") {
                    meta.via_to = Some(nested.value()?.parse::<LitStr>()?.value());
                } else if nested.path.is_ident("value_kind") {
                    meta.value_kind = Some(nested.value()?.parse::<LitStr>()?.value());
                } else {
                    return Err(nested.error("Attribut `#[mvc]` de champ inconnu"));
                }
                Ok(())
            })?;
        } else {
            retained.push(attr);
        }
    }

    field.attrs = retained;
    Ok(meta)
}

#[derive(Debug, Clone)]
pub enum RelationKind {
    BelongsTo {
        target_entity: Type,
        from_col: String,
    },
    HasMany {
        target_entity: Type,
        via_module: Option<String>,
    },
}

pub fn detect_sea_orm_field(field: &Field) -> (bool, Option<RelationKind>) {
    let mut is_primary_key = false;
    let mut is_belongs_to = false;
    let mut is_has_many = false;
    let mut from_col = None;
    let mut via_module = None;

    for attr in &field.attrs {
        if attr.path().is_ident("sea_orm") {
            let _ = attr.parse_nested_meta(|nested| {
                if nested.path.is_ident("primary_key") {
                    is_primary_key = true;
                } else if nested.path.is_ident("belongs_to") {
                    is_belongs_to = true;
                } else if nested.path.is_ident("has_many") {
                    is_has_many = true;
                } else if nested.path.is_ident("from") {
                    from_col = nested.value().ok().and_then(|value| {
                        value.parse::<LitStr>().ok().map(|literal| literal.value())
                    });
                } else if nested.path.is_ident("via") {
                    via_module = nested.value().ok().and_then(|value| {
                        value.parse::<LitStr>().ok().map(|literal| literal.value())
                    });
                }
                Ok(())
            });
        }
    }

    if is_belongs_to {
        if let Some(target_entity) = extract_generic_inner(&field.ty, "BelongsTo") {
            let field_name = field
                .ident
                .as_ref()
                .map(Ident::to_string)
                .unwrap_or_else(|| "relation".to_owned());
            let from_col = from_col.unwrap_or_else(|| format!("{field_name}_id"));
            return (
                is_primary_key,
                Some(RelationKind::BelongsTo {
                    target_entity,
                    from_col,
                }),
            );
        }
    }

    if is_has_many {
        if let Some(target_entity) = extract_generic_inner(&field.ty, "HasMany") {
            return (
                is_primary_key,
                Some(RelationKind::HasMany {
                    target_entity,
                    via_module,
                }),
            );
        }
    }

    (is_primary_key, None)
}

pub fn extract_relation_picker(ty: &Type) -> Option<(Type, bool)> {
    let Type::Path(type_path) = ty else {
        return None;
    };
    let segment = type_path.path.segments.last()?;
    if segment.ident != "RelationPicker" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    let inner = arguments.args.iter().find_map(|argument| {
        if let syn::GenericArgument::Type(inner) = argument {
            Some(inner.clone())
        } else {
            None
        }
    })?;
    let multi = arguments.args.iter().any(|argument| {
        matches!(
            argument,
            syn::GenericArgument::Const(syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Bool(value),
                ..
            })) if value.value
        )
    });
    Some((inner, multi))
}

pub fn extract_generic_inner(ty: &Type, wrapper_name: &str) -> Option<Type> {
    if let Type::Path(type_path) = ty {
        let segment = type_path.path.segments.last()?;
        if segment.ident == wrapper_name {
            if let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments {
                if let Some(syn::GenericArgument::Type(inner)) = arguments.args.first() {
                    return Some(inner.clone());
                }
            }
        }
    }
    None
}

pub fn value_kind_for_type(ty: &Type) -> &'static str {
    if let Type::Path(type_path) = ty {
        if let Some(segment) = type_path.path.segments.last() {
            if segment.ident == "Option" {
                if let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments {
                    if let Some(syn::GenericArgument::Type(inner)) = arguments.args.first() {
                        return value_kind_for_type(inner);
                    }
                }
            }
            return match segment.ident.to_string().as_str() {
                "bool" => "bool",
                "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64"
                | "u128" | "usize" => "int",
                _ => "string",
            };
        }
    }
    "string"
}

pub fn to_pascal_case(value: &str) -> String {
    value
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Converts `FormDefs` or `formDefs` to `form_defs` before singularization.
pub fn to_snake_case(value: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = value.chars().collect();
    for (index, character) in chars.iter().enumerate() {
        if character.is_uppercase() {
            let previous_is_lower_or_digit = index
                .checked_sub(1)
                .and_then(|previous| chars.get(previous))
                .is_some_and(|previous| previous.is_lowercase() || previous.is_ascii_digit());
            let next_is_lower = chars.get(index + 1).is_some_and(|next| next.is_lowercase());
            if !result.is_empty() && (previous_is_lower_or_digit || next_is_lower) {
                result.push('_');
            }
            result.extend(character.to_lowercase());
        } else {
            result.push(*character);
        }
    }
    result
}

pub fn singularize(value: &str) -> String {
    if let Some(stem) = value.strip_suffix("ies") {
        format!("{stem}y")
    } else if let Some(stem) = value.strip_suffix('s') {
        stem.to_owned()
    } else {
        value.to_owned()
    }
}

pub fn entity_parent_module(entity_ty: &Type) -> Option<syn::Path> {
    if let Type::Path(type_path) = entity_ty {
        let mut path = type_path.path.clone();
        path.segments.pop()?;
        path.segments.pop_punct();
        if let Some(last) = path.segments.last_mut() {
            last.arguments = syn::PathArguments::None;
        }
        return Some(path);
    }
    None
}

pub fn normalize_entity_path(mut path: Path) -> Path {
    if let Some(last) = path.segments.last_mut() {
        if last.ident == "Model" {
            last.ident = Ident::new("Entity", last.ident.span());
            last.arguments = syn::PathArguments::None;
        }
    }
    path
}
