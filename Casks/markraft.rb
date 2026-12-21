cask "markraft" do
  version "1.0.1"
  sha256 "498812c391d3354c47345a30ae3903f0b12e37a7b3221f821250494243ba0421"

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
