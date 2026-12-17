fn main() {
    #[cfg(feature = "gpu")]
    {
        use spirv_builder::{ShaderPanicStrategy, SpirvBuilder};
        let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        // A function that can panic (any indexing can) is inlined into every caller, up to the entry point, so the module
        // grows to megabytes and the driver takes a minute to compile it. The CPU runs the same code with its checks.
        let mut b = SpirvBuilder::new(&here, "spirv-unknown-vulkan1.1")
            .shader_crate_default_features(false)
            .shader_panic_strategy(ShaderPanicStrategy::UNSOUND_DO_NOT_USE_UndefinedBehaviorViaUnreachable);
        b.build_script.defaults = true;
        b.build_script.env_shader_spv_path = Some(true);
        b.build().expect("the field does not compile for the GPU");
    }
}
