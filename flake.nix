{
  description = "Raix Files - Rust + Slint file manager";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      lib = pkgs.lib;
      libs = with pkgs; [
        wayland libxkbcommon libGL vulkan-loader fontconfig freetype
        libx11 libxcursor libxi libxrandr libxinerama libxext
      ];
      raix-files = pkgs.rustPlatform.buildRustPackage {
        pname = "raix-files";
        version = "0.2.0";
        src = lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./build.rs ./src ./ui ];
        };
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = with pkgs; [ pkg-config makeWrapper copyDesktopItems ];
        buildInputs = libs;
        desktopItems = [
          (pkgs.makeDesktopItem {
            name = "raix-files";
            desktopName = "Raix Files";
            exec = "raix-files";
            icon = "system-file-manager";
            categories = [ "System" "FileManager" ];
          })
        ];
        postInstall = ''
          wrapProgram $out/bin/raix-files \
            --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath libs}
        '';
      };
    in {
      packages.${system}.default = raix-files;
      devShells.${system}.default = pkgs.mkShell {
        inputsFrom = [ raix-files ];
        packages = with pkgs; [ cargo rustc clang ];
        LD_LIBRARY_PATH = lib.makeLibraryPath libs;
      };
    };
}