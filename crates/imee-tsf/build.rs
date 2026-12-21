//! Embed the Imee branding icon into the text-service PE image.
//!
//! Windows' native input indicator loads the branding icon from the language
//! profile's registered `IconFile` resource. The compiled resource is checked
//! in (generated from resources/imee_tsf.rc) so building Imee does not depend
//! on rc.exe being on PATH.

fn main() {
    let resource = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("imee_tsf.res");
    println!("cargo:rerun-if-changed={}", resource.display());
    println!("cargo:rustc-link-arg={}", resource.display());
}
