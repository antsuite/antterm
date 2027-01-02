cask "antterm" do
  arch arm: "arm64", intel: "x86_64"

  version "0.3.0"
  sha256 arm:   "1c8fbef637c0d07e7b54746df647e67c3e1938eb0fbc4c2ab0030b1784bd12f1",
         intel: "72a1f930868a98f53992d2cee4c73b13e8efd6ab12d15b7f26b9960c9447544a"

  url "https://github.com/antsuite/antterm/releases/download/v#{version}/antTerm-#{version}-macos-#{arch}.zip"
  name "antTerm"
  desc "Terminal emulator with command cards and Git integration"
  homepage "https://antsuite.github.io/antterm/"

  depends_on macos: :sonoma

  app "antTerm.app"
end
