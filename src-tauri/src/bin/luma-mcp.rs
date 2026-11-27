fn main() {
    match luma_core::mcp::run(std::env::args_os().skip(1)) {
        Ok(()) => (),
        Err(error) => {
            eprintln!("luma-mcp: {error}");
            std::process::exit(1);
        }
    }
}
