# Paquete Nix de antTerm para Linux. Se usa con `callPackage`; ver flake.nix.
{ lib
, rustPlatform
, pkg-config
, wrapGAppsHook4
, gtk4
, curl
, gitMinimal
}:

rustPlatform.buildRustPackage {
  ANTTERM_CURL = "${curl}/bin/curl";
  pname = "antterm";
  version = (lib.importTOML ./Cargo.toml).workspace.package.version;

  # Solo lo que influye en el binario.
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./core ./linux ];
  };
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [ pkg-config wrapGAppsHook4 ];
  buildInputs = [ gtk4 ];

  # Las pruebas usan programas en rutas de Debian y macOS (/usr/bin/vim…): se ejecutan con
  # Tools/test-linux.sh. El paquete ya construido se prueba con Tools/test-nix.sh.
  doCheck = false;

  postInstall = ''
    install -Dm644 linux/data/dev.antterm.app.desktop -t $out/share/applications
    for s in 48 128 512; do
      install -Dm644 linux/data/icons/$s.png $out/share/icons/hicolor/''${s}x$s/apps/dev.antterm.app.png
    done
  '';

  # El panel necesita git; al final del PATH, para que gane el que tengas instalado.
  preFixup = ''
    gappsWrapperArgs+=(--suffix PATH : ${lib.makeBinPath [ gitMinimal ]})
  '';

  meta = {
    description = "Terminal with a Git panel (GTK 4)";
    license = lib.licenses.asl20;
    mainProgram = "antterm";
    platforms = lib.platforms.linux;
  };
}
