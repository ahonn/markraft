cask "markraft" do
  version "1.1.0"
  sha256 "5b0e0da36113adf36f48a2c94294be7c6036011b67032987423ddf4dcb720c2e"

  url "https://github.com/ahonn/markraft/releases/download/v#{version}/Markraft-#{version}-universal.dmg"
  name "Markraft"
  desc "Floating Markdown notepad"
  homepage "https://markraft.app/"

  livecheck do
    url "https://updates.markraft.app/appcast.xml"
    strategy :sparkle, &:short_version
  end

  auto_updates true
  depends_on macos: :ventura

  app "Markraft.app"

  zap trash: [
    "~/Library/Application Support/Markraft",
    "~/Library/Logs/Markraft",
    "~/Library/Preferences/app.markraft.mac.plist",
  ]
end
