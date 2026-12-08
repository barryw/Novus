//! `#[arexx_host]`: ARexx commands from the methods of an `impl` block.

use proc_macro2::{Literal, Span, TokenStream};
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Expr, FnArg, ImplItem, ItemImpl, Lit, MetaNameValue, Pat, Token, Type};

fn error<T>(span: Span, message: impl std::fmt::Display) -> syn::Result<T> {
    Err(syn::Error::new(span, message))
}

/// What a template item holds, as far as a parameter's type must match it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Text { required: bool },
    Number { required: bool },
    Switch,
    Multi,
}

/// The parameter types a command may take, and how each is read from `Args`.
fn parameter(ty: &Type, index: usize) -> Option<(Kind, TokenStream)> {
    let index = Literal::usize_unsuffixed(index);
    let text = quote!(#ty).to_string().replace(' ', "");
    Some(match text.as_str() {
        "&str" => (Kind::Text { required: true }, quote!(args.text(#index).unwrap_or_default())),
        "String" => (Kind::Text { required: true },
                     quote!(::core::convert::Into::into(args.text(#index).unwrap_or_default()))),
        "Option<&str>" => (Kind::Text { required: false }, quote!(args.text(#index))),
        "Option<String>" => (Kind::Text { required: false }, quote!(args.text(#index).map(::core::convert::Into::into))),
        "i32" => (Kind::Number { required: true }, quote!(args.number(#index).unwrap_or_default())),
        "Option<i32>" => (Kind::Number { required: false }, quote!(args.number(#index))),
        "bool" => (Kind::Switch, quote!(args.switch(#index))),
        "Vec<String>" => (Kind::Multi, quote!(args.multi(#index).to_vec())),
        "&[String]" => (Kind::Multi, quote!(args.multi(#index))),
        _ => return None,
    })
}

/// The template item a parameter gets when none is written.
pub(crate) fn derived_item(name: &str, kind: Kind) -> String {
    let suffix = match kind {
        Kind::Text { required: true } => "/A",
        Kind::Text { required: false } => "",
        Kind::Number { required: true } => "/A/N",
        Kind::Number { required: false } => "/N",
        Kind::Switch => "/S",
        Kind::Multi => "/M",
    };
    format!("{}{suffix}", name.trim_start_matches('_').to_ascii_uppercase())
}

/// Parses a written template into its keywords and kinds.
fn template_items(template: &str, span: Span) -> syn::Result<Vec<(Vec<String>, Kind)>> {
    if template.is_empty() {
        return Ok(Vec::new());
    }
    template.split(',').map(|item| {
        let mut parts = item.split('/');
        let names: Vec<String> = parts.next().unwrap_or("").split('=').map(str::to_ascii_uppercase).collect();
        if names.iter().any(|name| name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
            return error(span, format!("template item `{item}` needs a keyword of letters, digits, or _"));
        }
        let mut flags = String::new();
        for modifier in parts {
            let modifier = modifier.to_ascii_uppercase();
            if !matches!(modifier.as_str(), "A" | "K" | "S" | "N" | "M" | "F") || flags.contains(&modifier) {
                return error(span, format!("template item `{item}`: modifiers are /A /K /S /N /M /F, each once"));
            }
            flags.push_str(&modifier);
        }
        let has = |flag| flags.contains(flag);
        let kind = if has('S') {
            if has('A') || has('N') || has('M') || has('F') {
                return error(span, format!("template item `{item}`: /S takes no other type"));
            }
            Kind::Switch
        } else if has('M') {
            if has('N') || has('F') {
                return error(span, format!("template item `{item}`: /M takes text only"));
            }
            Kind::Multi
        } else if has('N') {
            if has('F') {
                return error(span, format!("template item `{item}`: /N and /F do not combine"));
            }
            Kind::Number { required: has('A') }
        } else {
            Kind::Text { required: has('A') }
        };
        Ok((names, kind))
    }).collect()
}

fn check_port(port: &str, span: Span) -> syn::Result<()> {
    if port.is_empty() || port.len() > 24 || !port.starts_with(|c: char| c.is_ascii_uppercase())
        || !port.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
        return error(span, "ARexx port name must be 1 to 24 upper-case letters, digits, or _, starting with a letter");
    }
    Ok(())
}

fn parse_port(args: TokenStream) -> syn::Result<String> {
    let arguments = Punctuated::<MetaNameValue, Token![,]>::parse_terminated.parse2(args)?;
    let mut port = None;
    for argument in arguments {
        if !argument.path.is_ident("port") || port.is_some() {
            return error(argument.path.span(), "expected one `port = \"NAME\"`");
        }
        let Expr::Lit(syn::ExprLit { lit: Lit::Str(text), .. }) = &argument.value else {
            return error(argument.value.span(), "port must be a string");
        };
        check_port(&text.value(), text.span())?;
        port = Some(text.value());
    }
    port.ok_or_else(|| syn::Error::new(Span::call_site(), "missing `port = \"NAME\"`"))
}

/// `#[arexx(name = "...", template = "...")]` on a method.
fn options(function: &mut syn::ImplItemFn) -> syn::Result<(Option<String>, Option<(String, Span)>)> {
    let (mut name, mut template) = (None, None);
    for attribute in function.attrs.iter().filter(|attribute| attribute.path().is_ident("arexx")) {
        let arguments = attribute.parse_args_with(Punctuated::<MetaNameValue, Token![,]>::parse_terminated)?;
        for argument in arguments {
            let Expr::Lit(syn::ExprLit { lit: Lit::Str(text), .. }) = &argument.value else {
                return error(argument.value.span(), "expected a string");
            };
            match argument.path.get_ident().map(ToString::to_string).as_deref() {
                Some("name") if name.is_none() => name = Some(text.value()),
                Some("template") if template.is_none() => template = Some((text.value(), text.span())),
                _ => return error(argument.path.span(), "expected `name` or `template`, each once"),
            }
        }
    }
    function.attrs.retain(|attribute| !attribute.path().is_ident("arexx"));
    Ok((name, template))
}

pub(crate) fn expand(args: TokenStream, input: TokenStream) -> syn::Result<TokenStream> {
    let port = parse_port(args)?;
    let mut item: ItemImpl = syn::parse2(input)
        .map_err(|error| syn::Error::new(error.span(), "#[arexx_host] goes on an `impl Type` block"))?;
    if item.trait_.is_some() || !item.generics.params.is_empty() {
        return error(item.self_ty.span(), "#[arexx_host] goes on an `impl Type` block of a type that is not generic");
    }
    let mut commands: Vec<(String, String)> = Vec::new();
    let mut arms = Vec::new();
    for member in &mut item.items {
        let ImplItem::Fn(function) = member else { continue };
        let (name, template) = options(function)?;
        let signature = &function.sig;
        if signature.unsafety.is_some() || signature.asyncness.is_some() || signature.abi.is_some()
            || !signature.generics.params.is_empty() || signature.variadic.is_some() {
            return error(signature.span(), "an ARexx command must be a safe, synchronous method without generics");
        }
        if !matches!(signature.inputs.first(), Some(FnArg::Receiver(receiver)) if receiver.reference.is_some()) {
            return error(signature.span(), "an ARexx command takes `&mut self` or `&self`");
        }
        let mut kinds = Vec::new();
        let mut values = Vec::new();
        for (index, input) in signature.inputs.iter().skip(1).enumerate() {
            let FnArg::Typed(typed) = input else { unreachable!("only the first input can be a receiver") };
            let Pat::Ident(ident) = &*typed.pat else {
                return error(typed.pat.span(), "ARexx command arguments must be plain names");
            };
            let Some((kind, value)) = parameter(&typed.ty, index) else {
                return error(typed.ty.span(), "unsupported ARexx argument type; use &str, String, i32, bool, \
                    Option<&str>, Option<String>, Option<i32>, Vec<String>, or &[String]");
            };
            kinds.push((ident.ident.to_string(), kind, typed.ty.span()));
            values.push(value);
        }
        let template = match template {
            Some((template, span)) => {
                let items = template_items(&template, span)?;
                if items.len() != kinds.len() {
                    return error(span, format!("template has {} items for {} arguments", items.len(), kinds.len()));
                }
                for ((names, kind), (parameter, expected, _)) in items.iter().zip(&kinds) {
                    if kind != expected {
                        return error(span, format!("template item `{}` does not fit argument `{parameter}`", names[0]));
                    }
                }
                template
            }
            None => {
                if kinds.iter().filter(|(_, kind, _)| *kind == Kind::Multi).count() > 1 {
                    return error(signature.span(), "an ARexx command takes at most one Vec<String> or &[String]");
                }
                kinds.iter().map(|(name, kind, _)| derived_item(name, *kind)).collect::<Vec<_>>().join(",")
            }
        };
        let mut keywords: Vec<String> = template_items(&template, Span::call_site())?.into_iter().flat_map(|(names, _)| names).collect();
        keywords.sort();
        if keywords.windows(2).any(|pair| pair[0] == pair[1]) {
            return error(signature.span(), "two template items have the same keyword");
        }
        let method = &signature.ident;
        let name = name.unwrap_or_else(|| method.to_string().trim_start_matches("r#").to_ascii_uppercase());
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return error(signature.span(), "an ARexx command name is letters, digits, or _");
        }
        if commands.iter().any(|(existing, _)| existing.eq_ignore_ascii_case(&name)) {
            return error(signature.span(), format!("duplicate ARexx command `{}`", name.to_ascii_uppercase()));
        }
        let index = Literal::usize_unsuffixed(commands.len());
        arms.push(quote!(#index => ::amiga::arexx::IntoReply::into_reply(self.#method(#(#values),*)),));
        commands.push((name, template));
    }
    if commands.is_empty() {
        return error(item.self_ty.span(), "an ARexx host needs at least one command method");
    }
    let self_ty = &item.self_ty;
    let names = commands.iter().map(|(name, _)| name);
    let templates = commands.iter().map(|(_, template)| template);
    Ok(quote! {
        #item
        impl ::amiga::arexx::Commands for #self_ty {
            const PORT: &'static str = #port;
            const COMMANDS: &'static [::amiga::arexx::Command] = &[
                #(::amiga::arexx::Command { name: #names, template: #templates },)*
            ];
            fn call(&mut self, index: usize, args: &::amiga::arexx::Args) -> ::amiga::arexx::Reply {
                let _ = args;
                match index {
                    #(#arms)*
                    _ => ::core::result::Result::Err(
                        ::amiga::arexx::RexxError::error(::amiga::arexx::ERROR_ACTION_NOT_KNOWN)),
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand_error(args: TokenStream, input: TokenStream) -> String {
        expand(args, input).unwrap_err().to_string()
    }

    #[test]
    fn derives_templates_from_signatures() {
        let output = expand(quote!(port = "COUNTER"), quote!(impl Counter {
            fn add(&mut self, amount: i32, label: Option<&str>) -> i32 { 0 }
            fn say(&self, text: String, loud: bool, _count: Option<i32>) {}
            fn files(&mut self, names: Vec<String>, to: &str) {}
            #[arexx(name = "QUIT", template = "FORCE/S")]
            fn stop(&mut self, force: bool) {}
            fn r#move(&mut self) {}
        })).unwrap().to_string();
        for (name, template) in [("ADD", "AMOUNT/A/N,LABEL"), ("SAY", "TEXT/A,LOUD/S,COUNT/N"),
                                 ("FILES", "NAMES/M,TO/A"), ("QUIT", "FORCE/S"), ("MOVE", "")] {
            assert!(output.contains(&format!("name : \"{name}\" , template : \"{template}\"")), "{name} in {output}");
        }
        assert!(!output.contains("# [arexx"));
    }

    #[test]
    fn rejects_bad_hosts() {
        let host = |body: TokenStream| expand_error(quote!(port = "HOST"), quote!(impl Host { #body }));
        assert!(expand_error(quote!(port = "host"), quote!(impl Host { fn a(&self) {} })).contains("upper-case"));
        assert!(expand_error(quote!(port = "MY HOST"), quote!(impl Host { fn a(&self) {} })).contains("upper-case"));
        assert!(expand_error(quote!(port = ""), quote!(impl Host { fn a(&self) {} })).contains("upper-case"));
        assert!(expand_error(quote!(), quote!(impl Host { fn a(&self) {} })).contains("missing `port"));
        assert!(expand_error(quote!(name = "X"), quote!(impl Host { fn a(&self) {} })).contains("port"));
        assert!(expand_error(quote!(port = "H"), quote!(impl Trait for Host { fn a(&self) {} })).contains("impl Type"));
        assert!(expand_error(quote!(port = "H"), quote!(impl<T> Host<T> { fn a(&self) {} })).contains("not generic"));
        assert!(host(quote!()).contains("at least one command"));
        assert!(host(quote!(fn a(&self) {} fn A(&self) {})).contains("duplicate ARexx command `A`"));
        assert!(host(quote!(fn a(&self) {} #[arexx(name = "a")] fn b(&self) {})).contains("duplicate"));
        assert!(host(quote!(fn a(&self, x: f32) {})).contains("unsupported ARexx argument type"));
        assert!(host(quote!(fn a(&self, (x, y): (i32, i32)) {})).contains("plain names"));
        assert!(host(quote!(fn a(x: i32) {})).contains("&mut self"));
        assert!(host(quote!(fn a(self) {})).contains("&mut self"));
        assert!(host(quote!(unsafe fn a(&self) {})).contains("safe"));
        assert!(host(quote!(fn a<T>(&self) {})).contains("generics"));
        assert!(host(quote!(fn a(&self, x: Vec<String>, y: Vec<String>) {})).contains("at most one"));
        assert!(host(quote!(fn a(&self, n: i32, N: i32) {})).contains("same keyword"));
        assert!(host(quote!(#[arexx(template = "X/A")] fn a(&self, x: i32) {})).contains("does not fit"));
        assert!(host(quote!(#[arexx(template = "X,Y")] fn a(&self, x: Option<&str>) {})).contains("2 items for 1"));
        assert!(host(quote!(#[arexx(template = "X/T")] fn a(&self, x: bool) {})).contains("modifiers"));
        assert!(host(quote!(#[arexx(template = "X/S/A")] fn a(&self, x: bool) {})).contains("/S"));
        assert!(host(quote!(#[arexx(colour = "red")] fn a(&self) {})).contains("`name` or `template`"));
        assert!(host(quote!(#[arexx(name = "A B")] fn a(&self) {})).contains("letters, digits"));
    }

    #[test]
    fn accepts_written_templates_that_fit() {
        expand(quote!(port = "HOST"), quote!(impl Host {
            #[arexx(template = "TEXT/A/F")] fn say(&self, text: &str) {}
            #[arexx(template = "FROM/M,TO/A/K")] fn copy(&self, from: &[String], to: String) {}
            #[arexx(template = "N=NUMBER/N,Q=QUIET/S")] fn count(&self, n: Option<i32>, q: bool) {}
        })).unwrap();
    }
}
