mod codegen_create;
mod codegen_editors;
mod codegen_list_views;
mod codegen_model;
mod codegen_views;
mod parse;

use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput, ItemStruct};

#[proc_macro_attribute]
pub fn mvc(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as parse::MvcArgs);
    let item_struct = parse_macro_input!(item as ItemStruct);

    match codegen_model::expand_mvc_model(args, item_struct) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

#[proc_macro_derive(MvcView, attributes(mvc_view, mvc_context))]
pub fn derive_mvc_view(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match codegen_views::expand_mvc_view(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

#[proc_macro_derive(MvcListView, attributes(mvc_list))]
pub fn derive_mvc_list_view(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match codegen_list_views::expand_mvc_list_view(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

#[proc_macro_derive(MvcEditor, attributes(mvc_editor, mvc_field, mvc_context))]
pub fn derive_mvc_editor(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match codegen_editors::expand_mvc_editor(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

#[proc_macro_derive(MvcCreateDto, attributes(mvc_create))]
pub fn derive_mvc_create_dto(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match codegen_create::expand_mvc_create(input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}
