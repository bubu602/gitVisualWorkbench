fn main() -> Result<(), Box<dyn std::error::Error>> {
    let schema = "../protocol/gitdock.proto";
    println!("cargo:rerun-if-changed={schema}");
    std::env::set_var("PROTOC", protoc_bin_vendored::protoc_bin_path()?);
    prost_build::compile_protos(&[schema], &["../protocol"])?;
    Ok(())
}
