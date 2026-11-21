class Squ < Formula
  desc "Manage, track, and update AI agent skills"
  homepage "https://github.com/jierqiu1204-star/Squirrel"
  version "0.1.0"

  assets = "https://api.github.com/repos/jierqiu1204-star/Squirrel/releases/assets"
  headers = ["Accept: application/octet-stream"]
  # Homebrew also sends formula headers to a configured artifact mirror.
  if ENV["HOMEBREW_ARTIFACT_DOMAIN"].to_s.empty? && (token = ENV["HOMEBREW_GITHUB_API_TOKEN"])
    headers << "Authorization: Bearer #{token}"
  end

  on_macos do
    on_arm do
      url "#{assets}/774310132", headers: headers
      sha256 "9cbe3bfb5017b071d95b08ea91b96ec0e8fcc7c1e43b6099c18b18c6643daea4"
    end
    on_intel do
      url "#{assets}/774358099", headers: headers
      sha256 "ad2debab5877d0011ceaf1fe68bc87bdfb73c0350ab1a9c897075ba0e89d60eb"
    end
  end

  on_linux do
    on_arm do
      url "#{assets}/774358101", headers: headers
      sha256 "b1d3bb7f438b46c82322ee854fb6ca825c7451e12bf2fb90c96c277bc4991794"
    end
    on_intel do
      url "#{assets}/774358082", headers: headers
      sha256 "4519e9dd38c21bb921b5728020fc27288b8d65dcbd22bdf9ab6397ace48425af"
    end
  end

  def install
    bin.install "squ"
  end

  test do
    assert_equal "squ #{version}", shell_output("#{bin}/squ --version").strip
  end
end
