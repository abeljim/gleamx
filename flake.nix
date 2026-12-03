# SPDX-License-Identifier: Apache-2.0
# SPDX-FileCopyrightText: 2026 The Gleam contributors

{
  description = "gleamx: Gleam with algebraic effects";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          # Needs Rust 1.96 or newer, which nixos-unstable has.
          gleamx = pkgs.rustPlatform.buildRustPackage {
            pname = "gleamx";
            version = "1.19.2";
            src = pkgs.lib.cleanSource ./.;
            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [
              "--package"
              "gleam"
            ];
            # AWS-LC provides the cryptography used for HTTPS.
            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = [ pkgs.aws-lc ];
            # The test suites need Erlang, Node.js and network access.
            doCheck = false;
            meta = {
              description = "Gleam with Koka-style algebraic effects";
              homepage = "https://github.com/abeljim/gleamx";
              license = pkgs.lib.licenses.asl20;
              mainProgram = "gleamx";
            };
          };
        in
        {
          inherit gleamx;
          default = gleamx;
        }
      );
    };
}
