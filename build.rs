fn main() {
    // Give the Windows .exe its icon (taskbar, Start menu, Explorer) and version info.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Clean Gitty");
        res.set("FileDescription", "Clean Gitty");
        if let Err(e) = res.compile() {
            println!("cargo:warning=couldn't embed the Windows icon: {e}");
        }
    }
}
