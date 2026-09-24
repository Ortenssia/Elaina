"""Migration diagnostic for the retired Python workshop build entry."""
import argparse


def main() -> None:
    parser = argparse.ArgumentParser(description="The Python workshop is retired; build the Rust/Tauri application instead.")
    parser.add_argument("target", nargs="?", choices=["workshop"], help="Retired compatibility argument")
    parser.parse_args()
    parser.exit(2, "The Python workshop build has been retired.\n"
                "Run: npm --prefix elaina-rs/Web run build\n"
                "Then run: cargo build -p elaina-tauri (from elaina-rs).\n"
                "Deploy the verified debug executable to the repository Startup directory.\n")


if __name__ == "__main__":
    main()
