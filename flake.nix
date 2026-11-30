{
  description = "gpui development environment";
  inputs = {
    nixpkgs.url = "git+https://github.com/NixOS/nixpkgs?ref=nixos-26.11&shallow=1";
    rust-overlay = {
      url = "git+https://github.com/oxalica/rust-overlay?ref=master&shallow=1";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };
  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      systems = [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      pkgsFor =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
    in
    {
      formatter = forAllSystems (system: (pkgsFor system).nixfmt);
      devShells = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
          inherit (pkgs) lib;
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          cmake = pkgs.cmake.overrideAttrs (
            finalAttrs: _: {
              version = "4.5.1";
              src = pkgs.fetchurl {
                url = "https://cmake.org/files/v${lib.versions.majorMinor finalAttrs.version}/cmake-${finalAttrs.version}.tar.gz";
                hash = "sha256-p5vzPL4FaG/fecK7vP5ejmKtFtPVQPpzfL7f7tQftp4=";
              };
            }
          );
          vulkanHeaders = (pkgs.vulkan-headers.override { inherit cmake; }).overrideAttrs (
            finalAttrs: _: {
              version = "1.4.369";
              src = pkgs.fetchFromGitHub {
                owner = "KhronosGroup";
                repo = "Vulkan-Headers";
                tag = "v${finalAttrs.version}";
                hash = "sha256-TovDv0Aj7HI5FtTFfGuLmjlMt79djZsuyKpGG2lsaoU=";
              };
            }
          );
          vulkanLoader =
            (pkgs.vulkan-loader.override {
              inherit cmake;
              vulkan-headers = vulkanHeaders;
            }).overrideAttrs
              (
                finalAttrs: previousAttrs: {
                  inherit (vulkanHeaders) version;
                  src = pkgs.fetchFromGitHub {
                    owner = "KhronosGroup";
                    repo = "Vulkan-Loader";
                    tag = "v${finalAttrs.version}";
                    hash = "sha256-lnkbBSWzvZqcRpsGldXOJtoIpzCCuaYyV3CG/sCs0xs=";
                  };
                  # Preserve the Nix store paths in the updated pkg-config template.
                  patches = builtins.filter (
                    patch: baseNameOf (toString patch) != "fix-pkgconfig.patch"
                  ) previousAttrs.patches;
                  postPatch = (previousAttrs.postPatch or "") + ''
                    substituteInPlace loader/vulkan.pc.in \
                      --replace-fail 'libdir=''${exec_prefix}/@CMAKE_INSTALL_LIBDIR_PC@' 'libdir=@CMAKE_INSTALL_LIBDIR@' \
                      --replace-fail 'includedir=''${prefix}/@CMAKE_INSTALL_INCLUDEDIR_PC@' 'includedir=@CMAKE_INSTALL_INCLUDEDIR@'
                  '';
                }
              );
          freetype = pkgs.freetype.overrideAttrs (
            finalAttrs: previousAttrs: {
              version = "2.15.0";
              src = pkgs.fetchurl {
                url = "mirror://savannah/freetype/freetype-${finalAttrs.version}.tar.xz";
                hash = "sha256-k81H63GcMlEH8tPPCH0GKZ6UTDtIpAtVU3MCME3qHdU=";
              };
              # FreeType 2.15.0 includes these backports. Keep the Nixpkgs configuration patches.
              patches = builtins.filter (
                patch:
                !(builtins.elem (if builtins.isAttrs patch then patch.name or "" else "") [
                  "truetype-shz-limit-heap-buffer-overflow-part1.patch"
                  "truetype-shz-limit-heap-buffer-overflow-part2.patch"
                  "truetype-iup-integer-overflow.patch"
                  "truetype-variation-handling-signednes-mismatch.patch"
                  "ftobjs-formatting.patch"
                  "sub-byte-bitmaps-heap-buffer-over-read.patch"
                ])
              ) previousAttrs.patches;
            }
          );
          fontconfig = (pkgs.fontconfig.override { inherit freetype; }).overrideAttrs (
            finalAttrs: _: {
              version = "2.18.4";
              src = pkgs.fetchurl {
                url = "https://gitlab.freedesktop.org/api/v4/projects/890/packages/generic/fontconfig/${finalAttrs.version}/fontconfig-${finalAttrs.version}.tar.xz";
                hash = "sha256-lQE2N+/1+B1Icd0WzQmMJzJkwW0PnwsnzEO4GyeUvuM=";
              };
            }
          );
          # Metal comes from the selected host Xcode, not Nix's SDK-only xcrun.
          appleTools = pkgs.writeShellScriptBin "xcrun" ''
            exec /usr/bin/env -u SDKROOT -u DEVELOPER_DIR /usr/bin/xcrun "$@"
          '';
          graphics = with pkgs; [
            wayland
            libxkbcommon
            libGL
            vulkanLoader
            libx11
            libxcursor
            libxi
            libxrandr
          ];
          linuxLibraries =
            with pkgs;
            graphics
            ++ [
              fontconfig
              freetype
              libxcb
              alsa-lib
              libgbm
            ];
        in
        {
          default = pkgs.mkShell {
            packages = [
              rust
              pkgs.pkg-config
              cmake
            ];
            shellHook = lib.optionalString pkgs.stdenv.hostPlatform.isDarwin ''
              export PATH="${appleTools}/bin:$PATH"
            '';
            buildInputs = lib.optionals pkgs.stdenv.hostPlatform.isLinux linuxLibraries;
            LD_LIBRARY_PATH = lib.optionalString pkgs.stdenv.hostPlatform.isLinux (
              lib.makeLibraryPath linuxLibraries
            );
          };
        }
      );
    };
}
