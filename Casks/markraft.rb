cask "markraft" do
  version "1.2.0"
  sha256 "49d8fc0fa0a8aac9cd8f9390bfd2a676d9365f9df9f738aeb34738e87c1cfafb"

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
