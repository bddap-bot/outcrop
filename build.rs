fn main() {
    #[cfg(feature = "gpu")]
    {
        use spirv_builder::{ShaderPanicStrategy, SpirvBuilder};
        use std::fmt::Write;
        // The linker inlines the whole field into each entry point, one after another; a module per entry point lets those
        // builds run side by side.
        let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let manifest = std::fs::read_to_string(std::path::Path::new(&here).join("Cargo.toml")).unwrap();
        let entries: Vec<&str> = manifest.lines().filter_map(|l| Some(l.strip_prefix("entry-")?.split_once([' ', '='])?.0)).collect();
        let modules: Vec<_> = std::thread::scope(|s| {
            let built: Vec<_> = entries
                .iter()
                .map(|&entry| {
                    let here = &here;
                    s.spawn(move || {
                        // A function that can panic (any indexing can) is inlined into every caller, up to the entry point,
                        // so the module grows to megabytes and the driver takes a minute to compile it. The CPU runs the
                        // same code with its checks.
                        let mut b = SpirvBuilder::new(here, "spirv-unknown-vulkan1.1")
                            .shader_crate_default_features(false)
                            .shader_crate_features([format!("entry-{entry}")])
                            .target_dir_path(format!("spirv-builder/{entry}"))
                            .shader_panic_strategy(ShaderPanicStrategy::UNSOUND_DO_NOT_USE_UndefinedBehaviorViaUnreachable);
                        b.build_script.defaults = true;
                        b.build_script.env_shader_spv_path = Some(false);
                        let built = b.build().unwrap_or_else(|e| panic!("the field's entry point {entry} does not compile for the GPU: {e}"));
                        (entry, built.module.unwrap_single().to_path_buf())
                    })
                })
                .collect();
            built.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut table = String::from("[");
        for (entry, path) in modules {
            write!(table, "(\"shader::{entry}\", include_bytes!({path:?}).as_slice()),").unwrap();
        }
        table.push(']');
        std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("modules.rs"), table).unwrap();
    }
}
