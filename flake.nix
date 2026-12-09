{
  description = "An offline programming tutor with executable Rust and JavaScript exercises";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      eachSystem = nixpkgs.lib.genAttrs systems;
      package =
        pkgs:
        pkgs.rustPlatform.buildRustPackage {
          pname = "srs";
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./src
              ./courses
            ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.makeWrapper ];
          nativeCheckInputs = [ pkgs.nodejs ];
          postInstall = ''
            wrapProgram "$out/bin/srs" \
              --prefix PATH : "${pkgs.lib.makeBinPath [ pkgs.rustc pkgs.stdenv.cc pkgs.nodejs ]}"
          '';
          meta = {
            description = "Terminal-based spaced review for programming";
            mainProgram = "srs";
            platforms = systems;
          };
        };
    in
    {
      packages = eachSystem (system: {
        srs = package nixpkgs.legacyPackages.${system};
        default = self.packages.${system}.srs;
      });
      apps = eachSystem (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.srs}/bin/srs";
        };
      });
      overlays.default = final: _: { srs = package final; };
    };
}
