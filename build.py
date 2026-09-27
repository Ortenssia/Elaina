"""Migration diagnostic for the retired Python workshop build entry."""
import argparse


def main() -> None:
    parser = argparse.ArgumentParser(description="The Python workshop is retired; build the Rust/Tauri application instead.")
    parser.add_argument("target", nargs="?", choices=["workshop"], help="Retired compatibility argument")
    parser.parse_args()
    parser.exit(2, "The Python workshop build has been retired.\n"
                "Build and deploy the debug client in one step: elaina-rs/build_debug.bat\n"
                "(or pwsh -File elaina-rs/scripts/deploy-debug.ps1).\n"
                "Manual equivalent: npm --prefix elaina-rs/Web run build,\n"
                "then cargo build -p elaina-tauri (from elaina-rs),\n"
                "then deploy the verified debug executable to the repository Startup directory.\n")


if __name__ == "__main__":
    main()
