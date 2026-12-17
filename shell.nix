let
  rust-overlay = import (fetchTarball {
    url = "https://github.com/oxalica/rust-overlay/archive/5c68049ceaec8a437a9b51c325e2f6fd40dedd94.tar.gz";
    sha256 = "0qlsvhsmmlba8a4dlsw1cli8l17jnyk0n567xnvz3ksadbdz1438";
  });
  pkgs = import (fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/d6c71932130818840fc8fe9509cf50be8c64634f.tar.gz";
    sha256 = "1klgyhj98j3gfsql5sn9rapyx62qk5g8adk5zh9mnc4d0fj61gdr";
  }) { overlays = [ rust-overlay ]; };
  # The field is compiled for the GPU by rust-gpu, whose compiler backend builds only on this nightly.
  rust = pkgs.rust-bin.nightly."2026-08-15".default.override {
    extensions = [ "rust-src" "rustc-dev" "llvm-tools" "clippy" "rustfmt" ];
  };
in
pkgs.mkShell {
  buildInputs = [ rust pkgs.imagemagick ];
  # wgpu dlopens the Vulkan loader at run time; nothing links it at build time.
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.vulkan-loader ];
}
