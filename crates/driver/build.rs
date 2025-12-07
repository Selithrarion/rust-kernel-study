fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wdk_config = wdk_build::Config::from_env_auto()?;
    let include_paths = wdk_config.include_paths()?;
    println!("cargo:rerun-if-changed=c_wrappers/memory_wrapper.c");

    let mut build = cc::Build::new();
    for path in include_paths {
        build.include(path);
    }
    for (key, value) in wdk_config.preprocessor_definitions() {
        build.define(&key, value.as_deref());
    }

    build
        .file("c_wrappers/memory_wrapper.c")
        .compile("c_wrappers");

    wdk_build::configure_wdk_binary_build()?;

    Ok(())
}