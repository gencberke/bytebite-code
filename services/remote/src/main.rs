use bytebite_code_directory::{Options, serve};
use clap::Parser;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    serve(Options::parse()).await
}
