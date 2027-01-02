cask "antterm" do
  arch arm: "arm64", intel: "x86_64"

  version "0.4.0"
  sha256 arm:   "7b607f3ebab948fbd08844d7e967b3cdea5401465f1860b18187455eeb30759f",
         intel: "a9a9ebfec19dfbd6aa334e6086fcac3e98df24a3ac7c552b47fb3558cd1433f1"

  url "https://github.com/antsuite/antterm/releases/download/v#{version}/antTerm-#{version}-macos-#{arch}.zip"
  name "antTerm"
  desc "Terminal emulator with command cards and Git integration"
  homepage "https://antsuite.github.io/antterm/"

  depends_on macos: :sonoma

  app "antTerm.app"
end
