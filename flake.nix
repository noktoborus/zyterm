{
  description = "ZYTerm development shell";
  inputs.nixpkgs.url = "https://channels.nixos.org/nixpkgs-unstable/nixexprs.tar.zst";

  outputs = { nixpkgs, ... }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      win = pkgs.pkgsCross.mingw-msvcrt-x86_64;
      libs = with pkgs; [
        udev fontconfig openssl wayland libxkbcommon libGL vulkan-loader
        libx11 libxcursor libxi libxrandr
      ];
    in {
      devShells.x86_64-linux.default = pkgs.mkShell {
        packages = libs ++ (with pkgs; [
          rustup sccache pkg-config git cargo-audit cargo-shear python3 pmd cargo-llvm-cov
          tmux socat lrzsz mesa vim ripgrep xorg-server xdotool imagemagick
          wine64 win.stdenv.cc actionlint nfpm dpkg rpm
        ]);
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libs;
        shellHook = ''
          export PATH="${pkgs.bashInteractive}/bin:$PATH:''${CARGO_HOME:-$HOME/.cargo}/bin"
          export XDG_DATA_DIRS="${pkgs.mesa}/share:''${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
          export __EGL_VENDOR_LIBRARY_DIRS="''${__EGL_VENDOR_LIBRARY_DIRS:-${pkgs.mesa}/share/glvnd/egl_vendor.d}"
        '';
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "x86_64-w64-mingw32-gcc";
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER = "wine";
        CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "-L native=${win.windows.mcfgthreads}/lib -L native=${win.windows.pthreads}/lib";
      };
    };
}
