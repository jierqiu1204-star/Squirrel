class Squ < Formula
  desc "Manage, track, and update AI agent skills"
  homepage "https://github.com/jierqiu1204-star/Squirrel"
  version "0.1.1"

  assets = "https://api.github.com/repos/jierqiu1204-star/Squirrel/releases/assets"
  headers = ["Accept: application/octet-stream"]
  # Homebrew also sends formula headers to a configured artifact mirror.
  if ENV["HOMEBREW_ARTIFACT_DOMAIN"].to_s.empty? && (token = ENV["HOMEBREW_GITHUB_API_TOKEN"])
    headers << "Authorization: Bearer #{token}"
  end

  on_macos do
    on_arm do
      url "#{assets}/804044182", headers: headers
      sha256 "70f922452fcf5ea5f66144c25da7a7a50c56c2c36d37c71046ac7d36a7d456a5"
    end
    on_intel do
      url "#{assets}/804044166", headers: headers
      sha256 "118b32a2b6aecec66578a5153b878002d20404de9ca5c693bbc536b7e4bc82ba"
    end
  end

  on_linux do
    on_arm do
      url "#{assets}/804044187", headers: headers
      sha256 "4ebb8f869db6247eef97003fad8bec8a0872cbb3c732c812be94f44eda4f2378"
    end
    on_intel do
      url "#{assets}/804044170", headers: headers
      sha256 "025adf5d77e546c61c5b19d3d79c4a7285e75989c56c0893fbadf4ab26bca110"
    end
  end

  def install
    bin.install "squ"
  end

  test do
    assert_equal "squ #{version}", shell_output("#{bin}/squ --version").strip
  end
end
