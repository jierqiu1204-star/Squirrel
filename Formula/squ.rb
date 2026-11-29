class Squ < Formula
  desc "Manage, track, and update AI agent skills"
  homepage "https://github.com/jierqiu1204-star/Squirrel"
  version "0.1.3"

  assets = "https://api.github.com/repos/jierqiu1204-star/Squirrel/releases/assets"
  headers = ["Accept: application/octet-stream"]
  # Homebrew also sends formula headers to a configured artifact mirror.
  if ENV["HOMEBREW_ARTIFACT_DOMAIN"].to_s.empty? && (token = ENV["HOMEBREW_GITHUB_API_TOKEN"])
    headers << "Authorization: Bearer #{token}"
  end

  on_macos do
    on_arm do
      url "#{assets}/808943944", headers: headers
      sha256 "3d73df204ced12024964432bf018351bc847ea14fee6b78fa843fde6f2ce252f"
    end
    on_intel do
      url "#{assets}/808943945", headers: headers
      sha256 "0db49acaf87516c7a33d2329b09247ac7c8c7ec8afa7d06765128e9973e3657f"
    end
  end

  on_linux do
    on_arm do
      url "#{assets}/808943913", headers: headers
      sha256 "20aa92314535a5e5ed399fdd038ce565ff9c654e79569322fd9820f5a3f7f5e4"
    end
    on_intel do
      url "#{assets}/808943927", headers: headers
      sha256 "78c42e5b8f56ad17fe774ac1b472e33aaa762875aac4987f0b5287a69c89e103"
    end
  end

  def install
    bin.install "squ"
  end

  test do
    assert_equal "squ #{version}", shell_output("#{bin}/squ --version").strip
  end
end
