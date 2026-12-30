fn main() {
    #[cfg(windows)]
    {
        let version = env!("CARGO_PKG_VERSION");
        let mut metadata = winresource::WindowsResource::new();
        metadata
            .set("ProductName", "Layer")
            .set("FileDescription", "Layer music player")
            .set("InternalName", "layer.exe")
            .set("OriginalFilename", "layer.exe")
            .set("FileVersion", version)
            .set("ProductVersion", version);
        metadata
            .compile()
            .expect("could not embed Windows version metadata");
    }
}
