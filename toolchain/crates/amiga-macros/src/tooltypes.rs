//! `#[derive(ToolTypes)]`: icon tool types into a struct, and the defaults
//! the Workbench build writes into the program's icon.

use crate::readargs::{DefaultValue, Field, Kind, Options, parse};
use proc_macro2::TokenStream;
use quote::quote;
use syn::DeriveInput;

/// Starts the defaults in the linked program; `amiga-link icon` looks for it.
const MARKER: &str = "NOVUS_TOOLTYPES_V1\0";

/// The tool type the icon gets for a field: its default, `NO` for a bool
/// without one; none for a field without a default.
fn icon_entry(field: &Field) -> Option<String> {
    let value = match (&field.default, field.kind) {
        (Some(DefaultValue::Str(text)), _) => text.clone(),
        (Some(DefaultValue::Int(number)), _) => number.to_string(),
        (Some(DefaultValue::Bool(true)), _) => "YES".into(),
        (Some(DefaultValue::Bool(false)), _) | (None, Kind::Bool) => "NO".into(),
        (None, _) => return None,
    };
    Some(format!("{}={value}", field.name))
}

/// The marker, then each default as a NUL-terminated entry, then an empty one.
fn manifest(fields: &[Field]) -> String {
    let mut manifest = String::from(MARKER);
    for entry in fields.iter().filter_map(icon_entry) {
        manifest.push_str(&entry);
        manifest.push('\0');
    }
    manifest.push('\0');
    manifest
}

pub(crate) fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    let Options { fields, .. } = parse(&input, "ToolTypes")?;
    let values = fields.iter().map(|field| {
        let Field { ident, name, .. } = field;
        let value = match (field.kind, &field.default) {
            (Kind::String, Some(DefaultValue::Str(text))) => quote!(types.string_or(#name, #text)),
            (Kind::String, _) if field.optional => quote!(types.string(#name)),
            (Kind::String, _) => quote!(::amiga::args::ToolTypeList::require(types.string(#name), #name)?),
            (Kind::Number, Some(DefaultValue::Int(number))) => quote!(types.number_or(#name, #number)?),
            (Kind::Number, _) if field.optional => quote!(types.number(#name)?),
            (Kind::Number, _) => quote!(::amiga::args::ToolTypeList::require(types.number(#name)?, #name)?),
            (Kind::Bool, default) => {
                let on = *default == Some(DefaultValue::Bool(true));
                quote!(types.switch_or(#name, #on)?)
            }
            (Kind::Strings, _) => quote!(types.strings(#name)),
            (Kind::Numbers, _) => quote!(types.numbers(#name)?),
        };
        // A required list needs at least one value, as `/A/M` does.
        let value = if field.required && matches!(field.kind, Kind::Strings | Kind::Numbers) {
            quote!(::amiga::args::ToolTypeList::require(::core::option::Option::Some(#value).filter(|list| !list.is_empty()), #name)?)
        } else {
            value
        };
        quote!(#ident: #value)
    });
    let manifest = manifest(&fields);
    let ident = &input.ident;
    Ok(quote! {
        impl ::amiga::args::ToolTypes for #ident {
            fn from_tool_types(tool_types: &[&str]) -> ::core::result::Result<Self, ::amiga::args::ArgsError> {
                let types = ::amiga::args::ToolTypeList::new(tool_types);
                ::core::result::Result::Ok(Self { #(#values),* })
            }

            fn icon_tool_types() -> &'static &'static str {
                static TOOL_TYPES: &str = #manifest;
                &TOOL_TYPES
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_gets_each_default() {
        let input: DeriveInput = syn::parse2(quote! {
            struct Settings {
                #[arg(name = "CX_PRIORITY", default = -5)] priority: i32,
                #[arg(name = "CX_POPKEY", default = "ctrl alt a")] popkey: String,
                #[arg(name = "CX_POPUP", default = true)] popup: bool,
                donotwait: bool,
                pubscreen: Option<String>,
                files: Vec<String>,
                name: String,
            }
        }).unwrap();
        let fields = parse(&input, "ToolTypes").unwrap().fields;
        assert_eq!(manifest(&fields), "NOVUS_TOOLTYPES_V1\0CX_PRIORITY=-5\0CX_POPKEY=ctrl alt a\0CX_POPUP=YES\0DONOTWAIT=NO\0\0");
    }

    #[test]
    fn a_switch_may_default_on() {
        assert!(expand(quote!(struct A { #[arg(default = true)] a: bool })).is_ok());
        assert!(expand(quote!(struct A { a: u8 })).unwrap_err().to_string().contains("unsupported field type"));
    }
}
