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
              version = "4.5.2";
              src = pkgs.fetchurl {
                url = "https://cmake.org/files/v${lib.versions.majorMinor finalAttrs.version}/cmake-${finalAttrs.version}.tar.gz";
                hash = "sha256-ZD0w0ek56vgnqajE8ew/9nwvbfn4uQ3FI/LDfrVFoqc=";
              };
            }
          );
          vulkanHeaders = (pkgs.vulkan-headers.override { inherit cmake; }).overrideAttrs (
            finalAttrs: _: {
              version = "1.4.372";
              src = pkgs.fetchFromGitHub {
                owner = "KhronosGroup";
                repo = "Vulkan-Headers";
                tag = "v${finalAttrs.version}";
                hash = "sha256-UNo7AX29f10d9tMX+02M5oh2BZzrwrHKGRnmBbVDjf0=";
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
                    hash = "sha256-6LcCOqiiDPqaByz5eJQxY6co8/9gtLtPh6fnuiL0Jrg=";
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
            finalAttrs: previousAttrs: {
              version = "2.19.0";
              src = pkgs.fetchurl {
                url = "https://gitlab.freedesktop.org/api/v4/projects/890/packages/generic/fontconfig/${finalAttrs.version}/fontconfig-${finalAttrs.version}.tar.xz";
                hash = "sha256-cmqo71c8CK46ch7VN96kUHC9I/Uxs2mltlA09ONVMic=";
              };
              nativeBuildInputs = lib.remove pkgs.autoreconfHook previousAttrs.nativeBuildInputs ++ [
                pkgs.gettext
                pkgs.meson
                pkgs.ninja
              ];
              configureFlags = [ ];
              installFlags = [ ];
              mesonFlags = [
                "-Dbaseconfig-dir=${placeholder "out"}/etc/fonts"
                "-Dcache-dir=/var/cache/fontconfig"
                "-Dcache-build=disabled"
                "-Ddefault-fonts-dirs=${pkgs.dejavu_fonts.minimal}"
                "-Ddoc=disabled" # The release archive ships the manual pages.
                "-Dtests-external-fonts=disabled"
                "-Dxml-backend=expat"
              ];
              postPatch = ''
                patchShebangs --build build-aux conf.d fc-case fc-genericfamily fc-lang test
                # Keep the system configuration path while installing into the store.
                substituteInPlace meson.build \
                  --replace-fail "conf.set_quoted('FONTCONFIG_PATH', fc_baseconfigdir)" "conf.set_quoted('FONTCONFIG_PATH', '/etc/fonts')"
                # cache-build also needs to suppress creation of the host cache directory.
                substituteInPlace meson.build \
                  --replace-fail "if host_machine.system() != 'windows'"$'\n'"  install_emptydir(fc_cachedir," \
                    "if host_machine.system() != 'windows' and get_option('cache-build').enabled()"$'\n'"  install_emptydir(fc_cachedir,"
              '';
              postInstall = ''
                install -d "$bin/share/man/man1" "$bin/share/man/man5"
                install -m644 ../doc/*.1 "$bin/share/man/man1/"
                install -m644 ../doc/fonts-conf.5 "$bin/share/man/man5/"
              ''
              # The XSLT rewrite preserves the DTD URN without needing to load it.
              +
                lib.replaceStrings [ "xsltproc " "rm -r $bin/share/man/man3" ] [ "xsltproc --novalid " "" ]
                  previousAttrs.postInstall;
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
