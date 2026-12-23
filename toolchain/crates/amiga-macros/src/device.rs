use crate::library::{check_plain, resident_definition};
use proc_macro2::TokenStream;
use quote::{ToTokens, quote, quote_spanned};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Expr, FnArg, Item, ItemMod, Lit, LitByteStr, Meta, ReturnType, Token, Type};

/// Standard command names a `#[command]` may use.
const NAMED: &[(&str, u16)] = &[
    ("CMD_RESET", 1), ("CMD_READ", 2), ("CMD_WRITE", 3), ("CMD_UPDATE", 4), ("CMD_CLEAR", 5),
    ("TD_REMOVE", 12), ("TD_ADDCHANGEINT", 20), ("TD_REMCHANGEINT", 21), ("TD_MOTOR", 9), ("TD_FORMAT", 11), ("TD_CHANGENUM", 13), ("TD_CHANGESTATE", 14),
    ("TD_PROTSTATUS", 15), ("TD_GETDRIVETYPE", 18), ("TD_GETGEOMETRY", 22), ("TD_EJECT", 23),
    ("TD_READ64", 24), ("TD_WRITE64", 25), ("TD_FORMAT64", 27), ("HD_SCSICMD", 28),
    ("ETD_READ", 0x8002), ("ETD_WRITE", 0x8003), ("ETD_FORMAT", 0x800b),
    ("NSCMD_TD_READ64", 0xc000), ("NSCMD_TD_WRITE64", 0xc001), ("NSCMD_TD_FORMAT64", 0xc003),
    ("NSCMD_ETD_READ64", 0xe000), ("NSCMD_ETD_WRITE64", 0xe001), ("NSCMD_ETD_FORMAT64", 0xe003),
];
/// Commands the device runtime always handles.
const BUILT_IN: [(&str, u16); 4] = [("CMD_STOP", 6), ("CMD_START", 7), ("CMD_FLUSH", 8), ("NSCMD_DEVICEQUERY", 0x4000)];

fn integer<T: std::str::FromStr>(value: &Expr, what: &str) -> syn::Result<T>
where T::Err: std::fmt::Display {
    match value {
        Expr::Lit(literal) => match &literal.lit {
            Lit::Int(number) => number.base10_parse(),
            _ => Err(syn::Error::new_spanned(value, format!("{what} must be an integer"))),
        },
        _ => Err(syn::Error::new_spanned(value, format!("{what} must be an integer"))),
    }
}

/// Command number and quick flag from `#[command(N)]`, `#[command(CMD_READ, quick)]`.
fn parse_command(attribute: &syn::Attribute) -> syn::Result<(u16, bool)> {
    let parts = attribute.parse_args_with(Punctuated::<Expr, Token![,]>::parse_terminated)?;
    let mut parts = parts.into_iter();
    let Some(command) = parts.next() else {
        return Err(syn::Error::new_spanned(attribute, "expected #[command(N)] or #[command(N, quick)]"));
    };
    let quick = match parts.next() {
        None => false,
        Some(Expr::Path(path)) if path.path.is_ident("quick") => true,
        Some(other) => return Err(syn::Error::new_spanned(other, "expected `quick`")),
    };
    if let Some(extra) = parts.next() {
        return Err(syn::Error::new_spanned(extra, "expected #[command(N)] or #[command(N, quick)]"));
    }
    let number = match &command {
        Expr::Path(path) => {
            let name = path.path.get_ident().map(|ident| ident.to_string()).unwrap_or_default();
            match NAMED.iter().chain(&BUILT_IN).find(|(known, _)| *known == name) {
                Some((_, number)) => *number,
                None => return Err(syn::Error::new_spanned(&command,
                    "expected a command number or a supported Exec or trackdisk command name")),
            }
        }
        _ => integer::<u16>(&command, "command")?,
    };
    if number == 0 {
        return Err(syn::Error::new_spanned(&command, "command 0 is CMD_INVALID"));
    }
    if let Some((name, _)) = BUILT_IN.iter().find(|(_, built_in)| *built_in == number) {
        return Err(syn::Error::new_spanned(&command, format!("{name} is handled by the device runtime")));
    }
    Ok((number, quick))
}

/// How a handler's parameters map to request fields.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Parameter {
    Unit,
    Offset,
    Data { mutable: bool },
    Request,
}

fn classify(index: usize, ty: &Type, unit: Option<&Type>) -> Option<Parameter> {
    match ty {
        Type::Reference(reference) => match &*reference.elem {
            Type::Slice(slice) if matches!(&*slice.elem, Type::Path(path) if path.path.is_ident("u8")) => {
                Some(Parameter::Data { mutable: reference.mutability.is_some() })
            }
            Type::Slice(_) => None,
            Type::Path(path) if reference.mutability.is_some()
                && path.path.segments.last().is_some_and(|segment| segment.ident == "Request") => {
                // A device may already use a state type named Request.
                if index == 0 && unit.is_some_and(|ty| ty.to_token_stream().to_string() == path.to_token_stream().to_string()) {
                    Some(Parameter::Unit)
                } else {
                    Some(Parameter::Request)
                }
            }
            _ if index == 0 => Some(Parameter::Unit),
            _ => None,
        },
        Type::Path(path) if path.path.is_ident("u32") => Some(Parameter::Offset),
        _ => None,
    }
}

pub(crate) fn expand_device(args: TokenStream, input: TokenStream) -> syn::Result<TokenStream> {
    let mut module: ItemMod = syn::parse2(input)?;
    let definition = resident_definition(args, ".device", &module.ident)?;
    let mut unit: Option<Type> = None;
    let mut units = None;
    let mut exclusive = false;
    let mut trackdisk_changes = false;
    let mut device_type = None;
    let mut stack = None;
    for option in &definition.options {
        let unknown = || syn::Error::new_spanned(option,
            "unknown or repeated device option; expected unit = Type, units = N, exclusive, trackdisk_changes, device_type = N, or stack = N");
        match option {
            Meta::Path(path) if path.is_ident("trackdisk_changes") && !trackdisk_changes => trackdisk_changes = true,
            Meta::Path(path) if path.is_ident("exclusive") && !exclusive => exclusive = true,
            Meta::NameValue(pair) if pair.path.is_ident("unit") && unit.is_none() => {
                unit = Some(syn::parse2(pair.value.to_token_stream())?);
            }
            Meta::NameValue(pair) if pair.path.is_ident("units") && units.is_none() => {
                let count = integer::<u32>(&pair.value, "units")?;
                if count == 0 {
                    return Err(syn::Error::new_spanned(&pair.value, "units must be at least 1"));
                }
                units = Some(count);
            }
            Meta::NameValue(pair) if pair.path.is_ident("device_type") && device_type.is_none() => {
                device_type = Some(integer::<u16>(&pair.value, "device_type")?);
            }
            Meta::NameValue(pair) if pair.path.is_ident("stack") && stack.is_none() => {
                let bytes = integer::<u32>(&pair.value, "stack")?;
                if !(1024..=1 << 20).contains(&bytes) {
                    return Err(syn::Error::new_spanned(&pair.value, "stack must be 1024 to 1048576 bytes"));
                }
                stack = Some(bytes);
            }
            _ => return Err(unknown()),
        }
    }
    if trackdisk_changes && unit.is_none() {
        return Err(syn::Error::new(definition.name.span(), "trackdisk_changes requires unit = Type implementing TrackdiskMedia"));
    }
    let (units, device_type, stack) = (units.unwrap_or(1), device_type.unwrap_or(if trackdisk_changes { 5 } else { 0 }), stack.unwrap_or(4096));

    let module_span = module.ident.span();
    let (_, items) = module.content.as_mut()
        .ok_or_else(|| syn::Error::new(module_span, "device module must be inline"))?;
    let mut needs_request_context = false;
    let mut commands: Vec<(u16, bool)> = Vec::new();
    let mut arms = Vec::new();
    let mut open_hook = None;
    for item in items.iter_mut() {
        let Item::Fn(function) = item else { continue };
        let annotations: Vec<_> = function.attrs.iter().filter(|attr| attr.path().is_ident("command")).cloned().collect();
        let mut hooks = function.attrs.iter().filter(|attr| attr.path().is_ident("on_open"));
        if let Some(hook) = hooks.next() {
            if !matches!(hook.meta, Meta::Path(_)) || hooks.next().is_some() || open_hook.is_some()
                || !annotations.is_empty() || unit.is_none() {
                return Err(syn::Error::new_spanned(hook, "expected one #[on_open] on a separate function with unit = Type"));
            }
            check_plain(function, "on_open")?;
            // The generated function pointer checks the types, including Rust aliases.
            if function.sig.inputs.len() != 1 || matches!(function.sig.output, ReturnType::Default) {
                return Err(syn::Error::new_spanned(&function.sig, "on_open must take u32 and return Option<Unit>"));
            }
            open_hook = Some(function.sig.ident.clone());
            function.attrs.retain(|attr| !attr.path().is_ident("on_open"));
            continue;
        }
        if annotations.is_empty() {
            continue;
        }
        let mut numbers = Vec::new();
        for annotation in &annotations {
            let (number, quick) = parse_command(annotation)?;
            if trackdisk_changes && matches!(number, 12 | 13 | 20 | 21) {
                return Err(syn::Error::new_spanned(annotation, "trackdisk_changes handles this notification command"));
            }
            if commands.iter().any(|(existing, _)| *existing == number) {
                return Err(syn::Error::new_spanned(annotation, "duplicate device command number"));
            }
            commands.push((number, quick));
            numbers.push(number);
        }
        function.attrs.retain(|attr| !attr.path().is_ident("command"));
        check_plain(function, "command")?;
        let mut parameters = Vec::new();
        for (index, input) in function.sig.inputs.iter().enumerate() {
            let FnArg::Typed(argument) = input else {
                return Err(syn::Error::new_spanned(input, "command cannot have a receiver"));
            };
            let parameter = classify(index, &argument.ty, unit.as_ref())
                .filter(|parameter| parameters.last().is_none_or(|last| last < parameter))
                .ok_or_else(|| syn::Error::new_spanned(&argument.ty,
                    "command parameters are (unit: &mut Unit, offset: u32, data: &[u8] or &mut [u8]), each optional in that order, or an optional unit followed by &mut Request"))?;
            if parameter == Parameter::Unit && unit.is_none() {
                return Err(syn::Error::new_spanned(&argument.ty, "command takes unit state, but the device has no `unit = Type`"));
            }
            if parameter == Parameter::Request && parameters.iter().any(|p| *p != Parameter::Unit) {
                return Err(syn::Error::new_spanned(&argument.ty, "use &mut Request without offset or data arguments"));
            }
            needs_request_context |= parameter == Parameter::Request;
            parameters.push(parameter);
        }
        let result = match &function.sig.output {
            ReturnType::Type(_, result) => result.to_token_stream().to_string().split_whitespace().collect(),
            ReturnType::Default => String::new(),
        };
        if !matches!(result.as_str(), "i8" | "Result<u32,i8>" | "Result<(),i8>") {
            return Err(syn::Error::new_spanned(&function.sig, "command must return i8, Result<u32, i8>, or Result<(), i8>"));
        }
        let ident = &function.sig.ident;
        let arguments = parameters.iter().map(|parameter| match parameter {
            Parameter::Unit => quote!(__novus_unit),
            Parameter::Offset => quote!(__novus_offset),
            Parameter::Request => quote!(__novus_request),
            Parameter::Data { .. } => quote!(__novus_data),
        });
        let offset = if parameters.contains(&Parameter::Offset) { quote!(__novus_offset) } else { quote!(_) };
        let call = quote!(#ident(#(#arguments),*));
        arms.push(match parameters.last() {
            Some(Parameter::Request) => quote!(#(#numbers)|* => ::amiga::device::Outcome::finish(#call, __novus_request),),
            Some(Parameter::Data { mutable: true }) => quote!(#(#numbers)|* => __novus_request.read(|#offset, __novus_data| #call),),
            Some(Parameter::Data { mutable: false }) => quote!(#(#numbers)|* => __novus_request.write(|#offset, __novus_data| #call),),
            _ if parameters.contains(&Parameter::Offset) => quote!(#(#numbers)|* => __novus_request.offset(|__novus_offset| #call),),
            _ => quote!(#(#numbers)|* => __novus_request.plain(|| #call),),
        });
    }
    if commands.is_empty() {
        return Err(syn::Error::new(module_span, "device must have at least one #[command(N)] function"));
    }
    let modes = commands.iter().map(|(number, quick)| quote!(#number => ::core::option::Option::Some(#quick),));
    let mut supported: Vec<u16> = commands.iter().map(|(number, _)| *number).chain([1]).chain(BUILT_IN.map(|(_, number)| number)).collect();
    if trackdisk_changes { supported.extend([12, 13, 20, 21]); }
    supported.sort_unstable();
    supported.dedup();
    supported.push(0);
    let unit_type = match &unit {
        Some(ty) => quote_spanned!(ty.span()=> #ty),
        None => quote!(()),
    };
    let name = definition.name.value();
    let manifest = format!("NOVUS_DEVICE_V2\0{name}\0{}\0{}\0", definition.version, definition.revision);
    let manifest_bytes = LitByteStr::new(manifest.as_bytes(), definition.name.span());
    let manifest_len = manifest.len();
    let open = match open_hook {
        Some(create) => quote!(::amiga::device::device_open_with::<__NovusDevice>(device, request, unit, #create)),
        None => quote!(::amiga::device::device_open::<__NovusDevice>(device, request, unit, flags)),
    };
    let media = trackdisk_changes.then(|| quote! {
        const TRACKDISK_CHANGES: bool = true;
        fn refresh_media(unit: &mut Self::Unit, worker: &mut ::amiga::device::DmaWorker<'_>) -> Result<(), i8> {
            ::amiga::device::TrackdiskMedia::refresh_media(unit, worker)
        }
        fn change_count(unit: &Self::Unit) -> u32 { ::amiga::device::TrackdiskMedia::change_count(unit) }
    });
    let generated = quote! {
        #[doc(hidden)]
        pub struct __NovusDevice;
        impl ::amiga::device::DeviceDefinition for __NovusDevice {
            type Unit = #unit_type;
            #media
            const REQUEST_CONTEXT: bool = #needs_request_context;
            const UNITS: u32 = #units;
            const EXCLUSIVE: bool = #exclusive;
            const STACK: u32 = #stack;
            const DEVICE_TYPE: u16 = #device_type;
            const COMMANDS: &'static [u16] = &[#(#supported),*];
            fn mode(command: u16) -> ::core::option::Option<bool> {
                match command {
                    #(#modes)*
                    _ => ::core::option::Option::None,
                }
            }
            #[allow(unused_variables)]
            fn run(__novus_unit: &mut #unit_type, __novus_request: &mut ::amiga::device::Request) {
                match __novus_request.command() {
                    #(#arms)*
                    _ => {}
                }
            }
        }
        #[doc(hidden)]
        extern "C" fn __novus_device_open(device: ::amiga::device::DeviceHandle, request: ::amiga::device::RequestHandle,
                                          unit: u32, flags: u32) -> i32 {
            #open
        }
        #[doc(hidden)]
        extern "C" fn __novus_device_close(device: ::amiga::device::DeviceHandle, request: ::amiga::device::RequestHandle) -> i32 {
            ::amiga::device::device_close::<__NovusDevice>(device, request);
            0
        }
        #[doc(hidden)]
        extern "C" fn __novus_device_begin_io(request: ::amiga::device::RequestHandle) -> i32 {
            ::amiga::device::device_begin_io::<__NovusDevice>(request)
        }
        #[doc(hidden)]
        extern "C" fn __novus_device_abort_io(request: ::amiga::device::RequestHandle) -> i32 {
            ::amiga::device::device_abort_io::<__NovusDevice>(request)
        }
        #[doc(hidden)]
        #[allow(dead_code)]
        #[used]
        pub static __NOVUS_DEVICE_OPEN: extern "C" fn(::amiga::device::DeviceHandle, ::amiga::device::RequestHandle, u32, u32) -> i32 = __novus_device_open;
        #[doc(hidden)]
        #[allow(dead_code)]
        #[used]
        pub static __NOVUS_DEVICE_CLOSE: extern "C" fn(::amiga::device::DeviceHandle, ::amiga::device::RequestHandle) -> i32 = __novus_device_close;
        #[doc(hidden)]
        #[allow(dead_code)]
        #[used]
        pub static __NOVUS_DEVICE_BEGIN_IO: extern "C" fn(::amiga::device::RequestHandle) -> i32 = __novus_device_begin_io;
        #[doc(hidden)]
        #[allow(dead_code)]
        #[used]
        pub static __NOVUS_DEVICE_ABORT_IO: extern "C" fn(::amiga::device::RequestHandle) -> i32 = __novus_device_abort_io;
        #[doc(hidden)]
        #[allow(dead_code)]
        #[used]
        pub static __NOVUS_DEVICE_MANIFEST: [u8; #manifest_len] = *#manifest_bytes;
    };
    items.push(Item::Verbatim(generated));
    Ok(quote!(#module))
}

#[cfg(test)]
mod tests {
    use super::expand_device;
    use quote::quote;

    fn error(options: proc_macro2::TokenStream, module: proc_macro2::TokenStream) -> String {
        expand_device(options, module).unwrap_err().to_string()
    }

    fn basic() -> proc_macro2::TokenStream {
        quote!(name = "example.device", version = 1, revision = 0)
    }

    #[test]
    fn rejects_duplicate_device_commands() {
        assert!(error(basic(), quote!(mod example {
            #[command(1)] pub fn first() -> i8 { 0 }
            #[command(CMD_RESET)] pub fn second() -> i8 { 0 }
        })).contains("duplicate device command"));
    }

    #[test]
    fn multiple_commands_can_share_a_handler() {
        let device = quote!(mod example {
            #[command(CMD_READ)] #[command(TD_READ64, quick)]
            pub fn read() -> i8 { 0 }
        });
        assert!(expand_device(basic(), device).is_ok());
        assert!(error(basic(), quote!(mod example {
            #[command(CMD_READ)] #[command(2)] pub fn read() -> i8 { 0 }
        })).contains("duplicate device command"));
    }

    #[test]
    fn rejects_unsafe_device_commands() {
        assert!(error(basic(), quote!(mod example { #[command(1)] pub unsafe fn reset() -> i8 { 0 } })).contains("public, safe"));
    }

    #[test]
    fn rejects_built_in_and_invalid_commands() {
        assert!(error(basic(), quote!(mod e { #[command(CMD_STOP)] pub fn f() -> i8 { 0 } })).contains("CMD_STOP is handled by the device runtime"));
        assert!(error(basic(), quote!(mod e { #[command(16384)] pub fn f() -> i8 { 0 } })).contains("NSCMD_DEVICEQUERY is handled"));
        assert!(error(basic(), quote!(mod e { #[command(0)] pub fn f() -> i8 { 0 } })).contains("CMD_INVALID"));
        assert!(error(basic(), quote!(mod e { #[command(CMD_BOGUS)] pub fn f() -> i8 { 0 } })).contains("expected a command number"));
        assert!(error(basic(), quote!(mod e { #[command(9, slow)] pub fn f() -> i8 { 0 } })).contains("expected `quick`"));
    }

    #[test]
    fn rejects_bad_handlers_and_options() {
        assert!(error(basic(), quote!(mod e {})).contains("at least one #[command(N)]"));
        assert!(error(basic(), quote!(mod e { #[command(9)] pub fn f(d: &mut [u8], o: u32) -> i8 { 0 } })).contains("in that order"));
        assert!(error(basic(), quote!(mod e { #[command(9)] pub fn f(u: &mut U) -> i8 { 0 } })).contains("no `unit = Type`"));
        assert!(error(basic(), quote!(mod e { #[command(9)] pub fn f() -> u32 { 0 } })).contains("must return i8"));
        let options = quote!(name = "example.device", version = 1, revision = 0, units = 0);
        assert!(error(options, quote!(mod e { #[command(9)] pub fn f() -> i8 { 0 } })).contains("units must be at least 1"));
        let options = quote!(name = "example.device", version = 1, revision = 0, stack = 100);
        assert!(error(options, quote!(mod e { #[command(9)] pub fn f() -> i8 { 0 } })).contains("stack must be"));
        let options = quote!(name = "example.device", version = 1, revision = 0, shared);
        assert!(error(options, quote!(mod e { #[command(9)] pub fn f() -> i8 { 0 } })).contains("unknown or repeated device option"));
    }

    #[test]
    fn trackdisk_runtime_owns_change_commands_only_for_opted_in_units() {
        let opts = quote!(name = "example.device", version = 1, revision = 0, unit = Disk, trackdisk_changes);
        let expanded = expand_device(opts.clone(), quote!(mod d {
            #[command(9)] pub fn motor() -> i8 { 0 }
        })).unwrap().to_string();
        assert!(expanded.contains("TrackdiskMedia") && expanded.contains("TRACKDISK_CHANGES"));
        assert!(error(opts, quote!(mod d {
            #[command(TD_ADDCHANGEINT)] pub fn add() -> i8 { 0 }
        })).contains("handles this notification command"));
    }

    #[test]
    fn optional_unit_constructor() {
        let options = quote!(name = "example.device", version = 1, revision = 0, unit = Disk);
        let generated = expand_device(options.clone(), quote!(mod d {
            pub struct Disk;
            #[on_open] pub fn open(unit: u32) -> Option<Disk> { (unit == 0).then_some(Disk) }
            #[command(9)] pub fn io() -> i8 { 0 }
        })).unwrap().to_string();
        assert!(generated.contains("device_open_with"), "{generated}");
        assert!(error(options.clone(), quote!(mod d {
            #[on_open] #[command(9)] pub fn io() -> i8 { 0 }
        })).contains("separate function"));
        assert!(error(options, quote!(mod d {
            #[on_open] pub fn open() -> Option<Disk> { None }
        })).contains("take u32"));
        assert!(error(basic(), quote!(mod d {
            #[on_open] pub fn open(unit: u32) -> Option<()> { None }
        })).contains("unit = Type"));
    }

    #[test]
    fn request_argument_is_distinct_from_unit_and_slice_arguments() {
        let options = quote!(name = "example.device", version = 1, revision = 0, unit = Request);
        let generated = expand_device(options, quote!(mod e {
            pub struct Request;
            #[command(9)] pub fn f(unit: &mut Request, req: &mut amiga::device::Request) -> i8 { 0 }
        })).unwrap().to_string();
        assert!(generated.contains("f (__novus_unit , __novus_request)"), "{generated}");
        assert!(error(basic(), quote!(mod e {
            #[command(9)] pub fn f(offset: u32, req: &mut amiga::device::Request) -> i8 { 0 }
        })).contains("without offset or data"));
    }

    #[test]
    fn device_defaults_use_cargo_name_and_version_one_zero() {
        let tokens = expand_device(quote!(), quote!(mod disk {
            #[command(9)] pub fn motor() -> i8 { 0 }
        })).unwrap().to_string();
        let manifest = format!("NOVUS_DEVICE_V2\0{}.device\0{}\0{}\0", env!("CARGO_PKG_NAME"), 1, 0);
        let literal = syn::LitByteStr::new(manifest.as_bytes(), proc_macro2::Span::call_site());
        assert!(tokens.contains(&quote!(#literal).to_string()), "{tokens}");
    }

    #[test]
    fn dispatch_lists_commands_and_modes() {
        let tokens = expand_device(
            quote!(name = "example.device", version = 2, revision = 1, unit = Disk, units = 3, exclusive, device_type = 5),
            quote!(mod e {
                #[derive(Default)] pub struct Disk;
                #[command(CMD_READ)] pub fn read(disk: &mut Disk, offset: u32, data: &mut [u8]) -> Result<u32, i8> { Ok(0) }
                #[command(20, quick)] pub fn size(disk: &Disk) -> Result<u32, i8> { Ok(1) }
            }),
        ).unwrap().to_string();
        assert!(tokens.contains("const COMMANDS : & 'static [u16] = & [1u16 , 2u16 , 6u16 , 7u16 , 8u16 , 20u16 , 16384u16 , 0u16]"), "{tokens}");
        assert!(tokens.contains("2u16 => :: core :: option :: Option :: Some (false)"), "{tokens}");
        assert!(tokens.contains("20u16 => :: core :: option :: Option :: Some (true)"), "{tokens}");
        assert!(tokens.contains("__novus_request . read (| __novus_offset , __novus_data | read (__novus_unit , __novus_offset , __novus_data))"), "{tokens}");
        assert!(tokens.contains("const EXCLUSIVE : bool = true"), "{tokens}");
        assert!(tokens.contains("const UNITS : u32 = 3u32"), "{tokens}");
        assert!(tokens.contains("NOVUS_DEVICE_V2\\0example.device"), "{tokens}");
    }
}
