use rustc_abi::Endian;

use crate::spec::{
    Arch, Cc, CodeModel, LinkerFlavor, Lld, Os, RelocModel, StackProbeType, Target,
    TargetMetadata, TargetOptions,
};

pub(crate) fn target() -> Target {
    let options = TargetOptions {
        os: Os::AmigaOs,
        cpu: "M68020".into(),
        // Chip RAM cannot be trusted with CAS bus cycles. Atomics call
        // interrupt-masked helpers in compiler_builtins instead.
        features: "+no-cas,+stack-check".into(),
        max_atomic_width: Some(32),
        endian: Endian::Big,
        // The LLVM-backed linker driver produces Amiga Hunk executables.
        linker: Some("amiga-link".into()),
        linker_flavor: LinkerFlavor::Gnu(Cc::No, Lld::No),
        // Hunk relocations are 32-bit absolute. The small model's 16-bit
        // PC-relative references overflow in ordinary programs.
        code_model: Some(CodeModel::Large),
        relocation_model: RelocModel::Static,
        disable_redzone: true,
        // AmigaOS has no guard page. The backend makes functions call
        // `__amiga_stack_probe`, in the startup objects, on entry.
        stack_probes: StackProbeType::Call,
        eh_frame_header: false,
        has_rpath: false,
        llvm_floatabi: None,
        ..Default::default()
    };

    Target {
        llvm_target: "m68k".into(),
        metadata: TargetMetadata {
            description: Some("Motorola 68020+ AmigaOS 3.x".into()),
            tier: Some(3),
            host_tools: Some(false),
            std: Some(true),
        },
        pointer_width: 32,
        data_layout: "E-m:e-p:32:16:32-i8:8:8-i16:16:16-i32:16:32-n8:16:32-a:0:16-S16".into(),
        arch: Arch::M68k,
        options,
    }
}
