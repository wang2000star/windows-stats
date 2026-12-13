# Pulse Metrics download site

[English](https://wfz521.com/pulse/) · [简体中文](https://wfz521.com/pulse/zh-CN/)

Build the static site with Python 3.11 or later. No extra packages are required.
Download the ZIP from the matching [GitHub release](https://github.com/wang2000star/windows-stats/releases) and use it as input.

~~~powershell
python download-site/build.py target/Pulse-Rust-0.15.0-win-x64.zip
~~~

The build verifies the published ZIP against the SHA-256 in `build.py`. It reads the two privacy policies and eight preview images from this repository. Only the generated files under `target/pulse-site/` belong on the web server. Serve that folder under `/pulse/` with directory indexes enabled and UTF-8 HTML.

For a new release, update `VERSION`, the verified release `DIGEST` and the displayed size in `build.py`. Check the installation instructions and privacy policies, then rebuild. Stage the new assets and versioned download before updating the HTML. Keep previous versioned URLs available. Compare the public ZIP with the GitHub checksum after deployment. A push to GitHub does not update the server.
