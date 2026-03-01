{
  description = "Lightweight monitoring agent for Raspberry Pi fleets";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-25.11";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f {
            pkgs = import nixpkgs { inherit system; };
          }
        );
    in
    {
      packages = forAllSystems (
        { pkgs }:
        {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = "pimon";
            version = "0.1.0";
            src = ./.;
            cargoHash = "sha256-fRMtHKze9xu0R8ZAmhmI3m+j1GilKZL8vpvG9+K/XdU=";
          };
        }
      );
    };
}
