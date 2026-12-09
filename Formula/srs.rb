class Srs < Formula
  desc "Study programming with spaced repetition in the terminal"
  homepage "https://github.com/dbalatero/srs"
  head "https://github.com/dbalatero/srs.git", branch: "main"

  depends_on "node"
  depends_on "rust"

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "Checked", shell_output("#{bin}/srs check-course")
  end
end
