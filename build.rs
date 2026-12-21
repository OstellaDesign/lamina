fn main() {
    // The CLI does not need desktop resources or Windows tooling.
    #[cfg(all(windows, feature = "desktop"))]
    {
        println!("cargo:rerun-if-changed=assets/lamina.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/lamina.ico")
            .set("FileDescription", "LAMINA · Type Studio")
            .set("ProductName", "ARMISTICE · LAMINA")
            .set("OriginalFilename", "LAMINA.exe")
            .compile_for("lamina")
            .expect("Could not compile the Windows icon and version resource");
    }
}
