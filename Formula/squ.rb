class Squ < Formula
  desc "Manage, track, and update AI agent skills"
  homepage "https://github.com/jierqiu1204-star/Squirrel"
  version "0.1.2"

  assets = "https://api.github.com/repos/jierqiu1204-star/Squirrel/releases/assets"
  headers = ["Accept: application/octet-stream"]
  # Homebrew also sends formula headers to a configured artifact mirror.
  if ENV["HOMEBREW_ARTIFACT_DOMAIN"].to_s.empty? && (token = ENV["HOMEBREW_GITHUB_API_TOKEN"])
    headers << "Authorization: Bearer #{token}"
  end

  on_macos do
    on_arm do
      url "#{assets}/808288872", headers: headers
      sha256 "7dd8981274cc1b5597a70edb8880aee95f8c95f068b80f681917c286d827af6b"
    end
    on_intel do
      url "#{assets}/808288871", headers: headers
      sha256 "efec8aff251f374ac1e796d70ca5b932b8513c3fdf4729f07cf1191d1f383b5e"
    end
  end

  on_linux do
    on_arm do
      url "#{assets}/808288870", headers: headers
      sha256 "865dfd27cc165e6a60a9b5f0a8af0d8369cf19845459a4b9071a68172125463e"
    end
    on_intel do
      url "#{assets}/808288902", headers: headers
      sha256 "afe92faacba758a33ee6b6ee6d65b9c18c9919113f240522d1e35787bee9808c"
    end
  end

  def install
    bin.install "squ"
  end

  test do
    assert_equal "squ #{version}", shell_output("#{bin}/squ --version").strip
  end
end
