let
  pkgs = import (fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/d6c71932130818840fc8fe9509cf50be8c64634f.tar.gz";
    sha256 = "1klgyhj98j3gfsql5sn9rapyx62qk5g8adk5zh9mnc4d0fj61gdr";
  }) { };
in
pkgs.mkShell {
  buildInputs = with pkgs; [ cargo rustc clippy rustfmt imagemagick ];
  # wgpu dlopens the Vulkan loader at run time; nothing links it at build time.
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.vulkan-loader ];
}
