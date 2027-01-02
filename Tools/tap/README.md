# antSuite Homebrew tap

Install [antTerm](https://antsuite.github.io/antterm/en/) on macOS 14 or later.

```sh
brew tap antsuite/tap
brew install --cask antterm
```

The cask tracks previews until the first stable release. Current builds are not notarized.
See the [installation notes](https://antsuite.github.io/antterm/en/#mac) before opening the app.

```sh
brew upgrade --cask antterm
brew uninstall --cask antterm
```

The update workflow checks GitHub Releases every six hours and can also run manually.
