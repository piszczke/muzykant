#[path = "../../tools/build_info.rs"]
mod build_info;

fn main() -> std::io::Result<()> {
    build_info::embed("muzykant", "muzykant: stroik do pianina")
}
